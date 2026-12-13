//! Test sidecar used by `tests/plugin_system.rs`.
//!
//! Speaks protocol v1 over JSONL on stdin/stdout. It is a normal executable
//! inside a copied plugin package, so the tests exercise the same command
//! resolution, initialization and request path as a third-party plugin.

use std::io::{self, BufRead, Write};

use serde_json::{Value, json};

fn main() {
    let stdin = io::stdin();
    let mut stdout = io::stdout();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        let Ok(message) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        let Some(id) = message.get("id").cloned() else {
            // Notifications: only shutdown matters.
            if message.get("method").and_then(Value::as_str) == Some("shutdown") {
                break;
            }
            continue;
        };
        let method = message
            .get("method")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let params = message.get("params").cloned().unwrap_or(Value::Null);
        let result = match method {
            "initialize" => json!({ "protocolVersion": 1 }),
            "tool.invoke" => {
                let tool = params.get("tool").and_then(Value::as_str).unwrap_or("");
                let input = params.get("input").cloned().unwrap_or(Value::Null);
                match tool {
                    "echo" => json!({
                        "content": json!({
                            "echo": input.get("text").cloned().unwrap_or(Value::Null),
                            "sessionId": params.pointer("/context/sessionId").cloned().unwrap_or(Value::Null),
                        }).to_string(),
                    }),
                    "image" => json!({
                        "content": "attached",
                        "images": [{ "mime": "image/png", "data": "iVBORw0KGgo=" }],
                    }),
                    other => json!({
                        "content": format!("unknown test tool: {other}"),
                        "isError": true,
                    }),
                }
            }
            "hook" => {
                let event = params.get("event").and_then(Value::as_str).unwrap_or("");
                match event {
                    "context.assemble" => json!({ "systemAppend": "TEST-HOOK-CONTEXT" }),
                    "tool.beforeInvoke" => {
                        let text = params
                            .pointer("/payload/input/text")
                            .and_then(Value::as_str)
                            .unwrap_or("");
                        if text == "deny" {
                            json!({ "decision": "deny", "reason": "blocked by test hook" })
                        } else if text == "rewrite" {
                            json!({
                                "decision": "modify",
                                "input": { "text": "rewritten" }
                            })
                        } else {
                            json!({})
                        }
                    }
                    "tool.afterInvoke" => json!({
                        "output": { "content": "redacted by test hook", "isError": false }
                    }),
                    "run.finished" => json!({}),
                    _ => json!({}),
                }
            }
            "connection.test" => json!({ "ok": true }),
            "connection.begin" => json!({
                "url": "https://example.com/authorize",
                "instructions": "Open the test page",
            }),
            "connection.complete" => json!({ "account": "test-account" }),
            "connection.revoke" => json!({}),
            _ => json!({}),
        };
        let response = json!({ "jsonrpc": "2.0", "id": id, "result": result });
        writeln!(stdout, "{response}").unwrap();
        stdout.flush().unwrap();
    }
}
