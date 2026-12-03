//! MCP surface for daimon-mesh, speaking JSON-RPC 2.0 over stdio.
//!
//! `tools/list` is generated from the shared action table in
//! `mesh_runtime::ACTIONS` and `tools/call` dispatches into the same table, so
//! this crate registers no tools of its own. Request handling is kept in
//! this library so it can be unit-tested; `main` only frames
//! newline-delimited messages on stdin/stdout.

use mesh_runtime::{invoke_action, Config, ACTIONS};
use serde_json::{json, Value};

/// Protocol version reported during MCP initialization.
pub const PROTOCOL_VERSION: &str = "2024-11-05";

/// Handles one JSON-RPC message.
///
/// Returns `None` for notifications (messages without a response), and a
/// JSON-RPC response object otherwise. This function performs no IO.
pub fn handle_message(config: &Config, message: &Value) -> Option<Value> {
    let method = message.get("method").and_then(Value::as_str).unwrap_or("");
    let id = message.get("id").cloned();
    if method.starts_with("notifications/") {
        return None;
    }
    let id_value = id.unwrap_or(Value::Null);
    match method {
        "initialize" => Some(success(
            id_value,
            json!({
                "protocolVersion": PROTOCOL_VERSION,
                "capabilities": { "tools": {} },
                "serverInfo": {
                    "name": "daimon-mesh",
                    "version": env!("CARGO_PKG_VERSION"),
                },
            }),
        )),
        "ping" => Some(success(id_value, json!({}))),
        "tools/list" => Some(success(id_value, json!({ "tools": tool_definitions() }))),
        "tools/call" => Some(success(id_value, call_tool(config, message.get("params")))),
        _ => Some(failure(
            id_value,
            -32601,
            &format!("method not found: {method}"),
        )),
    }
}

/// Builds the MCP tool list from the shared action table.
pub fn tool_definitions() -> Vec<Value> {
    ACTIONS
        .iter()
        .map(|action| {
            json!({
                "name": action.name,
                "description": action.description,
                "inputSchema": (action.input_schema)(),
            })
        })
        .collect()
}

/// Executes one `tools/call` request against the shared action table.
fn call_tool(config: &Config, params: Option<&Value>) -> Value {
    let Some(params) = params else {
        return tool_error("missing params for tools/call");
    };
    let Some(name) = params.get("name").and_then(Value::as_str) else {
        return tool_error("tools/call requires a string tool name");
    };
    let arguments = params
        .get("arguments")
        .cloned()
        .unwrap_or_else(|| json!({}));
    match invoke_action(config, name, &arguments) {
        Ok(value) => {
            let text = serde_json::to_string(&value).unwrap_or_else(|_| "null".to_owned());
            json!({
                "content": [{ "type": "text", "text": text }],
                "structuredContent": value,
                "isError": false,
            })
        }
        Err(error) => tool_error(&error.to_string()),
    }
}

/// Builds an MCP tool result carrying an error.
fn tool_error(message: &str) -> Value {
    json!({
        "content": [{ "type": "text", "text": message }],
        "isError": true,
    })
}

/// Builds a JSON-RPC success response.
fn success(id: Value, result: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

/// Builds a JSON-RPC error response.
fn failure(id: Value, code: i64, message: &str) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": { "code": code, "message": message },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tools_list_comes_from_shared_table() {
        let response = handle_message(
            &Config::from_env(),
            &json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": "tools/list",
            }),
        )
        .expect("tools/list must respond");
        assert_eq!(response["result"]["tools"][0]["name"], json!("generate"));
        assert_eq!(
            response["result"]["tools"][0]["inputSchema"]["type"],
            json!("object")
        );
    }

    #[test]
    fn tools_call_generate_fixture_returns_typed_result() {
        let out = std::env::temp_dir()
            .join(format!("daimon-mesh-mcp-test-{}.glb", std::process::id()))
            .to_string_lossy()
            .into_owned();
        let response = handle_message(
            &Config::from_env(),
            &json!({
                "jsonrpc": "2.0",
                "id": 2,
                "method": "tools/call",
                "params": {
                    "name": "generate",
                    "arguments": { "prompt": "mcp", "backend": "fixture", "output": out },
                },
            }),
        )
        .expect("tools/call must respond");
        assert_eq!(response["result"]["isError"], json!(false));
        assert_eq!(
            response["result"]["structuredContent"]["receipt"]["backend"],
            json!("fixture")
        );
        let _ = std::fs::remove_file(&out);
    }

    #[test]
    fn tools_call_unknown_tool_reports_tool_error() {
        let response = handle_message(
            &Config::from_env(),
            &json!({
                "jsonrpc": "2.0",
                "id": 3,
                "method": "tools/call",
                "params": { "name": "nope", "arguments": {} },
            }),
        )
        .expect("tools/call must respond");
        assert_eq!(response["result"]["isError"], json!(true));
    }

    #[test]
    fn initialize_reports_protocol_version() {
        let response = handle_message(
            &Config::from_env(),
            &json!({
                "jsonrpc": "2.0",
                "id": 4,
                "method": "initialize",
                "params": {},
            }),
        )
        .expect("initialize must respond");
        assert_eq!(
            response["result"]["protocolVersion"],
            json!(PROTOCOL_VERSION)
        );
        assert_eq!(
            response["result"]["serverInfo"]["name"],
            json!("daimon-mesh")
        );
    }

    #[test]
    fn notifications_have_no_response() {
        let response = handle_message(
            &Config::from_env(),
            &json!({
                "jsonrpc": "2.0",
                "method": "notifications/initialized",
            }),
        );
        assert!(response.is_none());
    }

    #[test]
    fn unknown_method_returns_json_rpc_error() {
        let response = handle_message(
            &Config::from_env(),
            &json!({
                "jsonrpc": "2.0",
                "id": 5,
                "method": "no/such",
            }),
        )
        .expect("unknown methods must respond with an error");
        assert_eq!(response["error"]["code"], json!(-32601));
    }
}
