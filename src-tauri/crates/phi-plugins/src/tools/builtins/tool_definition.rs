use serde_json::Value;

use crate::tools::api::{SideEffect, ToolCapability, ToolDefinition};
pub(crate) fn tool(
    id: &str,
    description: &str,
    properties: Value,
    required: Vec<&str>,
    side_effect: SideEffect,
    capabilities: Vec<ToolCapability>,
) -> ToolDefinition {
    ToolDefinition::new(
        id,
        description,
        properties,
        required,
        side_effect,
        capabilities,
    )
}

pub(crate) fn optional_u64(args: &Value, key: &str) -> Result<Option<u64>, String> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(value) => value
            .as_u64()
            .map(Some)
            .ok_or_else(|| format!("{key} must be a non-negative integer")),
    }
}

pub(crate) fn optional_bool(args: &Value, key: &str) -> Result<Option<bool>, String> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(value) => value
            .as_bool()
            .map(Some)
            .ok_or_else(|| format!("{key} must be a boolean")),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn optional_u64_handles_missing_null_and_valid_values() {
        assert_eq!(optional_u64(&json!({}), "offset"), Ok(None));
        assert_eq!(optional_u64(&json!({ "offset": null }), "offset"), Ok(None));
        assert_eq!(optional_u64(&json!({ "offset": 5 }), "offset"), Ok(Some(5)));
    }

    #[test]
    fn optional_u64_rejects_wrong_types_and_negative_numbers() {
        assert_eq!(
            optional_u64(&json!({ "offset": "5" }), "offset"),
            Err("offset must be a non-negative integer".to_string())
        );
        assert_eq!(
            optional_u64(&json!({ "offset": -1 }), "offset"),
            Err("offset must be a non-negative integer".to_string())
        );
    }

    #[test]
    fn optional_bool_handles_missing_null_and_valid_values() {
        assert_eq!(optional_bool(&json!({}), "block"), Ok(None));
        assert_eq!(optional_bool(&json!({ "block": null }), "block"), Ok(None));
        assert_eq!(
            optional_bool(&json!({ "block": true }), "block"),
            Ok(Some(true))
        );
    }

    #[test]
    fn optional_bool_rejects_wrong_types() {
        assert_eq!(
            optional_bool(&json!({ "block": "true" }), "block"),
            Err("block must be a boolean".to_string())
        );
    }
}
