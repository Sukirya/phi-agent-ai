use serde_json::json;

use phi_contracts::ports::{SideEffect, ToolCapability, ToolDefinition};

use super::tool_definition::tool;

const DEFAULT_MAX_RESULTS: usize = 5;

pub(crate) fn definition() -> ToolDefinition {
    tool(
        "ToolSearch",
        "Search additional tools that extensions and MCP servers have marked as not loaded by default. Built-in tools are always loaded. Use \"select:<tool_name>\" for a direct lookup, or keywords matched against tool names and descriptions. Matching tools become callable on later steps.",
        json!({
            "query": { "type": "string", "description": "Keywords, or select:<tool_name>[,<tool_name>]" },
            "max_results": { "type": "integer", "description": "Maximum matches, default 5" }
        }),
        vec!["query"],
        SideEffect::None,
        vec![ToolCapability::ToolDiscovery],
    )
}

pub(crate) fn matches(
    definitions: &[ToolDefinition],
    query: &str,
    max_results: usize,
) -> Vec<ToolDefinition> {
    let query = query.trim();
    if query.is_empty() {
        return Vec::new();
    }
    let limit = max_results.max(1);
    let deferred: Vec<&ToolDefinition> = definitions.iter().filter(|d| d.deferred).collect();
    if let Some(select) = query.strip_prefix("select:") {
        let names: Vec<String> = select
            .split(',')
            .map(|name| name.trim().to_ascii_lowercase())
            .filter(|name| !name.is_empty())
            .collect();
        return deferred
            .into_iter()
            .filter(|definition| {
                let id = definition.id.to_ascii_lowercase();
                names.iter().any(|name| *name == id)
            })
            .take(limit)
            .cloned()
            .collect();
    }

    let tokens: Vec<String> = query
        .to_ascii_lowercase()
        .split_whitespace()
        .map(str::to_string)
        .collect();
    if tokens.is_empty() {
        return Vec::new();
    }
    let mut scored: Vec<(usize, &ToolDefinition)> = deferred
        .into_iter()
        .filter_map(|definition| {
            let haystack =
                format!("{} {}", definition.id, definition.description).to_ascii_lowercase();
            let score = tokens
                .iter()
                .filter(|token| haystack.contains(token.as_str()))
                .count();
            (score > 0).then_some((score, definition))
        })
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.id.cmp(&b.1.id)));
    scored
        .into_iter()
        .take(limit)
        .map(|(_, definition)| definition.clone())
        .collect()
}

pub(crate) fn render(matches: &[ToolDefinition]) -> String {
    if matches.is_empty() {
        return "No matching tools found.".to_string();
    }
    let mut out = String::from("Matched tools (now callable):\n");
    for definition in matches {
        out.push_str(&format!(
            "\n{}: {}\nInput schema: {}\n",
            definition.id, definition.description, definition.input_schema
        ));
    }
    out
}

pub(crate) fn default_max_results() -> usize {
    DEFAULT_MAX_RESULTS
}

#[cfg(test)]
mod tests {
    use super::*;

    fn definition(id: &str, description: &str, deferred: bool) -> ToolDefinition {
        let mut definition = tool(id, description, json!({}), vec![], SideEffect::None, vec![]);
        definition.deferred = deferred;
        definition
    }

    #[test]
    fn keyword_search_only_returns_deferred_tools() {
        let definitions = vec![
            definition("Read", "Read a file", false),
            definition("MemorySearch", "Search long-term memory", true),
            definition("MemoryWrite", "Save a durable fact to memory", true),
            definition("ImageGenerate", "Generate images", true),
        ];
        let found = matches(&definitions, "memory", 5);
        let ids: Vec<&str> = found.iter().map(|d| d.id.as_str()).collect();
        assert_eq!(ids, vec!["MemorySearch", "MemoryWrite"]);
    }

    #[test]
    fn select_uses_exact_names() {
        let definitions = vec![
            definition("MemorySearch", "Search memory", true),
            definition("MemoryWrite", "Write memory", true),
        ];
        let found = matches(&definitions, "select:MemorySearch", 5);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].id, "MemorySearch");
        assert!(matches(&definitions, "select:MemorySearch,ImageGenerate", 5).len() == 1);
    }

    #[test]
    fn empty_query_finds_nothing() {
        let definitions = vec![definition("MemorySearch", "Search memory", true)];
        assert!(matches(&definitions, "   ", 5).is_empty());
        assert_eq!(render(&[]), "No matching tools found.");
    }
}
