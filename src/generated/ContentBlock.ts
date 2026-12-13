import type { JsonValue } from "./serde_json/JsonValue";

export type ContentBlock = { "type": "text", text: string, } | { "type": "thinking", thinking: string, signature: string, } | { "type": "redacted_thinking", data: string, } | { "type": "tool_use", id: string, name: string, input: JsonValue, } | { "type": "tool_result", tool_use_id: string, content: string, is_error: boolean, } | { "type": "image", asset_id: string, mime: string, };
