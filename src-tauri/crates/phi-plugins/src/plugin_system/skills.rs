//! Skill discovery and progressive disclosure.
//!
//! A skill is a directory with a `SKILL.md` (YAML frontmatter + instructions)
//! plus optional resources. Only the frontmatter enters the system prompt as a
//! compact index; the body and resources are read on demand by the `Skill`
//! tool. This keeps unrelated skills out of the model context.

use phi_contracts::plugin::{
    MAX_SKILL_CHARS, MAX_SKILL_RESOURCE_BYTES, SkillContent, SkillSummary,
};
use phi_contracts::util::truncate_chars;

use super::PluginSource;
use super::assets;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Invocation {
    Model,
    User,
    Both,
}

impl Invocation {
    pub fn as_str(self) -> &'static str {
        match self {
            Invocation::Model => "model",
            Invocation::User => "user",
            Invocation::Both => "both",
        }
    }

    fn parse(value: &str) -> Self {
        match value.trim().to_ascii_lowercase().as_str() {
            "user" => Invocation::User,
            "both" | "all" => Invocation::Both,
            _ => Invocation::Model,
        }
    }
}

#[derive(Clone, Debug)]
pub struct SkillMeta {
    pub summary: SkillSummary,
    /// Relative path to `SKILL.md`.
    pub skill_rel: String,
    /// Skill directory relative to the package root.
    pub dir_rel: String,
}

pub struct Frontmatter {
    pub name: Option<String>,
    pub description: Option<String>,
    pub invocation: Invocation,
    pub body: String,
}

/// Parse the YAML-ish frontmatter used by `SKILL.md` files.
///
/// The format in the wild is small and predictable: scalar `key: value` lines,
/// occasional quoted strings, and `description: >` / `|` folded blocks. The
/// parser is deliberately strict about structure and tolerant about scalar
/// syntax; it never evaluates anything.
pub fn parse_skill_md(text: &str, fallback_name: &str) -> Result<Frontmatter, String> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut lines = text.lines().peekable();
    let mut name = None;
    let mut description = None;
    let mut invocation = Invocation::Model;
    let body_start;
    let mut consumed = 0usize;

    let first = lines.peek().copied().unwrap_or_default().trim_end();
    if first == "---" {
        lines.next();
        consumed += first.len() + 1;
        let mut fields: Vec<(String, String)> = Vec::new();
        let mut current: Option<(String, String)> = None;
        let mut closed = false;
        for line in lines.by_ref() {
            consumed += line.len() + 1;
            let trimmed = line.trim_end();
            if trimmed == "---" {
                closed = true;
                break;
            }
            if line.starts_with(' ') || line.starts_with('\t') {
                if let Some((_, value)) = current.as_mut() {
                    if !value.is_empty() {
                        value.push(' ');
                    }
                    value.push_str(line.trim());
                }
                continue;
            }
            if let Some(field) = current.take() {
                fields.push(field);
            }
            let Some((key, value)) = line.split_once(':') else {
                continue;
            };
            let key = key.trim().to_ascii_lowercase();
            let value = value.trim();
            if value == ">" || value == "|" || value == ">-" || value == "|-" {
                current = Some((key, String::new()));
            } else {
                fields.push((key, unquote(value)));
            }
        }
        if let Some(field) = current {
            fields.push(field);
        }
        if !closed {
            return Err("SKILL.md frontmatter is not closed with ---".to_string());
        }
        body_start = consumed;
        for (key, value) in fields {
            match key.as_str() {
                "name" if !value.is_empty() => name = Some(value),
                "description" if !value.is_empty() => description = Some(value),
                "invocation" | "activation" if !value.is_empty() => {
                    invocation = Invocation::parse(&value)
                }
                _ => {}
            }
        }
    } else {
        body_start = 0;
    }

    let body: String = text
        .get(body_start..)
        .unwrap_or_default()
        .trim_start_matches(['\r', '\n'])
        .to_string();
    let name = name.unwrap_or_else(|| fallback_name.to_string());
    let description = description.unwrap_or_else(|| {
        body.lines()
            .map(str::trim)
            .find(|line| !line.is_empty())
            .unwrap_or("")
            .chars()
            .take(240)
            .collect()
    });
    Ok(Frontmatter {
        name: Some(name),
        description: Some(description),
        invocation,
        body,
    })
}

fn unquote(value: &str) -> String {
    let value = value.trim();
    if value.len() >= 2 {
        let bytes = value.as_bytes();
        if (bytes[0] == b'"' && bytes[value.len() - 1] == b'"')
            || (bytes[0] == b'\'' && bytes[value.len() - 1] == b'\'')
        {
            return value[1..value.len() - 1].to_string();
        }
    }
    value.to_string()
}

/// Validate a skill name against the shared identifier rules.
pub fn valid_skill_name(name: &str) -> bool {
    let mut chars = name.chars();
    match chars.next() {
        Some(first) if first.is_ascii_lowercase() || first.is_ascii_digit() => {}
        _ => return false,
    }
    name.len() <= 64
        && chars.all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || matches!(ch, '-' | '_'))
}

/// Frontmatter-only load for a package that does not have an entry yet.
pub fn load_for(
    source: &PluginSource,
    plugin_id: &str,
    plugin_name: &str,
    rel_path: &str,
) -> Result<SkillMeta, String> {
    let rel_path = rel_path.trim_start_matches("./");
    let text = assets::read_source_text(source, rel_path)?;
    let directory = rel_path
        .rsplit_once('/')
        .map(|(dir, _)| dir.to_string())
        .unwrap_or_default();
    let fallback = PathName(directory.as_str())
        .last_segment()
        .unwrap_or("skill")
        .to_string();
    let parsed = parse_skill_md(&text, &fallback)?;
    let name = parsed.name.unwrap_or(fallback);
    if !valid_skill_name(&name) {
        return Err(format!(
            "Skill name `{name}` must be lowercase letters, digits, - or _ (max 64)"
        ));
    }
    let description = parsed
        .description
        .unwrap_or_default()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    Ok(SkillMeta {
        summary: SkillSummary {
            name,
            description,
            plugin_id: plugin_id.to_string(),
            plugin_name: plugin_name.to_string(),
            invocation: parsed.invocation.as_str().to_string(),
            path: rel_path.to_string(),
        },
        skill_rel: rel_path.to_string(),
        dir_rel: directory,
    })
}

struct PathName<'a>(&'a str);

impl<'a> PathName<'a> {
    fn last_segment(self) -> Option<&'a str> {
        self.0
            .rsplit(['/', '\\'])
            .find(|segment| !segment.is_empty())
    }
}

/// Read the skill body plus its resource listing.
pub fn read(entry: &super::PluginEntry, meta: &SkillMeta) -> Result<SkillContent, String> {
    let text = assets::read_text(entry, &meta.skill_rel)?;
    let parsed = parse_skill_md(&text, &meta.summary.name)?;
    Ok(SkillContent {
        name: meta.summary.name.clone(),
        body: truncate_chars(&parsed.body, MAX_SKILL_CHARS),
        resources: resources(entry, meta),
    })
}

/// Read one text resource inside the skill directory.
pub fn read_resource(
    entry: &super::PluginEntry,
    meta: &SkillMeta,
    resource: &str,
) -> Result<String, String> {
    let safe = assets::safe_relative(resource)?;
    let allowed = safe
        .components()
        .all(|component| matches!(component, std::path::Component::Normal(_)));
    if !allowed || safe.to_string_lossy().contains("..") {
        return Err("Resource must be a file inside the skill directory".to_string());
    }
    let joined = if meta.dir_rel.is_empty() {
        safe.to_string_lossy().replace('\\', "/")
    } else {
        format!(
            "{}/{}",
            meta.dir_rel.trim_end_matches('/'),
            safe.to_string_lossy().replace('\\', "/")
        )
    };
    let bytes = assets::read_bytes(entry, &joined)?;
    if bytes.len() > MAX_SKILL_RESOURCE_BYTES {
        return Err(format!(
            "Resource is larger than {} KB",
            MAX_SKILL_RESOURCE_BYTES / 1024
        ));
    }
    String::from_utf8(bytes).map_err(|_| "Resource is not a UTF-8 text file".to_string())
}

/// List text resources in the skill directory (excluding `SKILL.md`).
pub fn resources(entry: &super::PluginEntry, meta: &SkillMeta) -> Vec<String> {
    let prefix = if meta.dir_rel.is_empty() {
        String::new()
    } else {
        format!("{}/", meta.dir_rel)
    };
    let mut files = match &entry.source {
        super::PluginSource::Builtin(index) => assets::BUILTIN_PLUGINS
            .get(*index)
            .map(|builtin| {
                builtin
                    .files
                    .iter()
                    .map(|(path, _)| *path)
                    .filter(|path| path.starts_with(&prefix))
                    .map(|path| path[prefix.len()..].to_string())
                    .filter(|path| path != "SKILL.md" && !path.ends_with("/SKILL.md"))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default(),
        super::PluginSource::User(base) => walk_files(&base.join(&meta.dir_rel), &meta.dir_rel),
    };
    files.sort();
    files.truncate(200);
    files
}

fn walk_files(base: &std::path::Path, rel: &str) -> Vec<String> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(base) else {
        return out;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if name == "SKILL.md" && rel.is_empty() {
            continue;
        }
        let child_rel = if rel.is_empty() {
            name.clone()
        } else {
            format!("{rel}/{name}")
        };
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_dir() {
            out.extend(walk_files(&entry.path(), &child_rel));
        } else if file_type.is_file() && !child_rel.ends_with("SKILL.md") {
            out.push(child_rel);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_frontmatter_and_body() {
        let text = "---\nname: pdf-tools\ndescription: >\n  Extract and process\n  PDF files.\ninvocation: user\n---\n\n# PDF\nUse the script.\n";
        let parsed = parse_skill_md(text, "fallback").unwrap();
        assert_eq!(parsed.name.as_deref(), Some("pdf-tools"));
        assert_eq!(
            parsed.description.as_deref(),
            Some("Extract and process PDF files.")
        );
        assert_eq!(parsed.invocation, Invocation::User);
        assert!(parsed.body.contains("# PDF"));
    }

    #[test]
    fn parses_plain_markdown_without_frontmatter() {
        let parsed = parse_skill_md("# Title\nFirst line.\n", "dir-name").unwrap();
        assert_eq!(parsed.name.as_deref(), Some("dir-name"));
        assert_eq!(parsed.description.as_deref(), Some("# Title"));
        assert_eq!(parsed.invocation, Invocation::Model);
    }

    #[test]
    fn validates_names() {
        assert!(valid_skill_name("pdf-tools"));
        assert!(valid_skill_name("a1"));
        assert!(!valid_skill_name("PDF"));
        assert!(!valid_skill_name("../x"));
        assert!(!valid_skill_name(""));
    }
}
