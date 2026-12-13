use std::sync::OnceLock;

use serde::Deserialize;

use phi_domain::contracts::provider::ModelSpec;

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct CatalogEntry {
    patterns: Vec<String>,
    requires: Vec<String>,
    name: String,
    display: Option<String>,
    anchor: Option<String>,
    description: String,
    tags: Vec<String>,
    context_window: Option<u64>,
    max_output_tokens: Option<u32>,
    scale: u8,
}

fn entries() -> &'static [CatalogEntry] {
    static ENTRIES: OnceLock<Vec<CatalogEntry>> = OnceLock::new();
    ENTRIES.get_or_init(|| {
        let raw = include_str!("../../../../assets/model-catalog.json");
        serde_json::from_str(raw).expect("assets/model-catalog.json must be valid JSON")
    })
}

fn normalized(id: &str) -> String {
    let lower = id.trim().to_ascii_lowercase();
    lower.rsplit('/').next().unwrap_or(&lower).to_string()
}

fn match_entry<'a>(entries: &'a [CatalogEntry], id: &str) -> Option<&'a CatalogEntry> {
    let id = normalized(id);
    let mut best: Option<(usize, &CatalogEntry)> = None;
    for entry in entries {
        let mut longest = 0;
        for pattern in &entry.patterns {
            let pattern = pattern.to_ascii_lowercase();
            if id.contains(&pattern) {
                longest = longest.max(pattern.len());
            }
        }
        if longest == 0
            || !entry
                .requires
                .iter()
                .all(|needle| id.contains(&needle.to_ascii_lowercase()))
        {
            continue;
        }
        let score = longest * 100
            + entry
                .requires
                .iter()
                .map(|needle| needle.len())
                .sum::<usize>();
        if best.is_none_or(|(best_score, _)| score > best_score) {
            best = Some((score, entry));
        }
    }
    best.map(|(_, entry)| entry)
}

fn version_after(id: &str, anchor: &str) -> Option<String> {
    let lower = id.to_ascii_lowercase();
    let start = lower.find(&anchor.to_ascii_lowercase())? + anchor.len();
    let mut parts: Vec<String> = Vec::new();
    let mut current = String::new();
    for ch in lower[start..].chars() {
        if ch.is_ascii_digit() {
            current.push(ch);
        } else if ch == '.' || ch == '-' {
            if current.is_empty() {
                break;
            }
            parts.push(std::mem::take(&mut current));
            if parts.len() == 2 {
                break;
            }
        } else {
            break;
        }
    }
    if !current.is_empty() && parts.len() < 2 {
        parts.push(current);
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join("."))
    }
}

fn display_name(entry: &CatalogEntry, id: &str) -> String {
    if let (Some(anchor), Some(template)) = (entry.anchor.as_deref(), entry.display.as_deref())
        && let Some(version) = version_after(id, anchor)
    {
        return template.replace("{version}", &version);
    }
    if entry.name.is_empty() {
        id.to_string()
    } else {
        entry.name.clone()
    }
}

fn describe_with(entries: &[CatalogEntry], id: &str) -> ModelSpec {
    let id = id.trim();
    let Some(entry) = match_entry(entries, id) else {
        return ModelSpec::from_id(id);
    };
    ModelSpec {
        id: id.to_string(),
        name: display_name(entry, id),
        description: entry.description.clone(),
        tags: entry.tags.clone(),
        context_window: entry.context_window,
        max_output_tokens: entry.max_output_tokens,
        scale: if entry.scale == 0 {
            3
        } else {
            entry.scale.clamp(1, 5)
        },
        temperature: None,
        enabled: true,
        source: "catalog".to_string(),
    }
}

pub fn describe(id: &str) -> ModelSpec {
    describe_with(entries(), id)
}

pub fn describe_many(ids: &[String]) -> Vec<ModelSpec> {
    ids.iter().map(|id| describe(id)).collect()
}

fn enrich_with(entries: &[CatalogEntry], mut spec: ModelSpec) -> ModelSpec {
    spec.normalize();
    if spec.id.is_empty() {
        return spec;
    }
    let suggested = describe_with(entries, &spec.id);
    if suggested.source != "catalog" {
        return spec;
    }
    let manual = spec.source == "manual";
    let mut filled = false;
    if spec.name.is_empty() || spec.name == spec.id {
        spec.name = suggested.name;
        filled = true;
    }
    if spec.description.is_empty() {
        spec.description = suggested.description;
        filled = true;
    }
    if spec.tags.is_empty() {
        spec.tags = suggested.tags;
        filled = true;
    }
    if spec.scale == 3 && suggested.scale != 3 {
        spec.scale = suggested.scale;
        filled = true;
    }
    if !manual {
        if spec.context_window.is_none() {
            spec.context_window = suggested.context_window;
            filled = spec.context_window.is_some() || filled;
        }
        if spec.max_output_tokens.is_none() {
            spec.max_output_tokens = suggested.max_output_tokens;
            filled = spec.max_output_tokens.is_some() || filled;
        }
    }
    if filled && !manual {
        spec.source = "catalog".to_string();
    }
    spec
}

pub fn enrich(spec: ModelSpec) -> ModelSpec {
    enrich_with(entries(), spec)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_ignore_dated_snapshots() {
        let spec = describe("claude-opus-5-5-20260101");
        assert_eq!(spec.name, "Claude Opus 5.5");
        assert_eq!(
            version_after("claude-opus-5-5", "claude-opus-"),
            Some("5.5".into())
        );
        assert_eq!(version_after("gpt-6.5-luna", "gpt-"), Some("6.5".into()));
        assert_eq!(version_after("no-version-here", "gpt-"), None);
    }

    #[test]
    fn unknown_models_stay_manual() {
        let spec = describe_with(&[], "my-private-model");
        assert_eq!(spec.source, "manual");
        assert_eq!(spec.id, "my-private-model");
        assert!(spec.description.is_empty());
    }
}
