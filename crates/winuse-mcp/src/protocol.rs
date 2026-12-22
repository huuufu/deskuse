use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::tools::ToolRegistry;

pub const MCP_PROTOCOL_VERSION: &str = "2025-03-26";

/// `serverInfo.name` of the `initialize` result: the product name and nothing else. Clients
/// show it in their server lists and permission prompts.
pub const SERVER_INFO_NAME: &str = "DeskUse";

pub fn negotiate_protocol_version(requested: Option<&str>) -> &'static str {
    match requested.unwrap_or(MCP_PROTOCOL_VERSION) {
        "2024-11-05" => "2024-11-05",
        "2025-03-26" => "2025-03-26",
        "2025-06-18" => "2025-06-18",
        _ => MCP_PROTOCOL_VERSION,
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct JsonRpcRequest {
    #[serde(default = "default_jsonrpc")]
    pub jsonrpc: String,
    #[serde(default)]
    pub id: Option<Value>,
    pub method: String,
    #[serde(default)]
    pub params: Option<Value>,
}

fn default_jsonrpc() -> String {
    "2.0".to_string()
}

#[derive(Debug, Clone, Serialize)]
pub struct JsonRpcResponse {
    pub jsonrpc: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<Value>,
}

impl JsonRpcResponse {
    pub fn ok(id: Option<Value>, result: Value) -> Self {
        Self {
            jsonrpc: "2.0",
            id,
            result: Some(result),
            error: None,
        }
    }

    pub fn err(id: Option<Value>, code: i32, message: impl Into<String>) -> Self {
        Self {
            jsonrpc: "2.0",
            id,
            result: None,
            error: Some(json!({
                "code": code,
                "message": message.into(),
            })),
        }
    }
}

/// Core MCP JSON-RPC 2.0 dispatcher shared seamlessly across Streamable HTTP and stdio transports.
pub struct McpDispatcher {
    tools: Arc<ToolRegistry>,
}

impl McpDispatcher {
    pub fn new(tools: Arc<ToolRegistry>) -> Arc<Self> {
        Arc::new(Self { tools })
    }

    pub fn tools(&self) -> &Arc<ToolRegistry> {
        &self.tools
    }

    /// Dispatch a single JSON-RPC request. Returns `None` for notifications that expect no reply.
    pub async fn handle(&self, req: JsonRpcRequest) -> Option<JsonRpcResponse> {
        let is_notification = req.id.is_none() || req.method.starts_with("notifications/");
        let id = req.id.clone();

        if req.jsonrpc != "2.0" {
            return if is_notification {
                None
            } else {
                Some(JsonRpcResponse::err(
                    id,
                    -32600,
                    "Invalid Request: jsonrpc must be '2.0'",
                ))
            };
        }

        // JSON-RPC 2.0 notifications (no `id`) MUST NOT execute side-effecting RPC requests
        // or return a response object.
        req.id.as_ref()?;

        match req.method.as_str() {
            "initialize" => {
                let requested_ver = req
                    .params
                    .as_ref()
                    .and_then(|p| p.get("protocolVersion"))
                    .and_then(|v| v.as_str());
                let negotiated = negotiate_protocol_version(requested_ver);
                Some(JsonRpcResponse::ok(
                    id,
                    json!({
                        "protocolVersion": negotiated,
                        "capabilities": {
                            "tools": { "listChanged": false },
                            "resources": { "listChanged": false },
                            "prompts": { "listChanged": false }
                        },
                        "serverInfo": {
                            "name": SERVER_INFO_NAME,
                            "version": env!("CARGO_PKG_VERSION")
                        },
                        "instructions": "Windows 11 computer use, terminal, filesystem, Office/PDF and browser MCP server. Call the unified 'deskuse' tool (e.g. action='observe', 'click', 'type', 'hotkey', 'batch', 'fs_*', 'doc_*', 'shell_*'). Always pass target_window (or hwnd) on GUI actions to prevent focus stealing. Name what you know (click with find='Save') instead of observing first, put several steps into one batch, and use the screenshot that every action returns instead of observing again. Pass observation_id when referencing an older screenshot, prefer direct fs_*/doc_*/shell_* actions when faster than clicking, and disambiguate candidates on AMBIGUOUS. After CONTROL_RETURNED observe and go on; stop immediately if USER_CONTROL, EMERGENCY_STOPPED, POLICY_DENIED, or FOCUS_FAILED is returned."
                    }),
                ))
            }
            "notifications/initialized" | "notifications/cancelled" => None,
            "ping" => Some(JsonRpcResponse::ok(id, json!({}))),
            "tools/list" => Some(JsonRpcResponse::ok(
                id,
                json!({ "tools": self.tools.definitions() }),
            )),
            "resources/list" => Some(JsonRpcResponse::ok(id, json!({ "resources": [] }))),
            "prompts/list" => Some(JsonRpcResponse::ok(id, json!({ "prompts": [] }))),
            "tools/call" => {
                let params = req.params.unwrap_or_else(|| json!({}));
                let name = params
                    .get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let args = params
                    .get("arguments")
                    .cloned()
                    .unwrap_or_else(|| json!({}));
                if name.is_empty() {
                    return Some(JsonRpcResponse::err(id, -32602, "missing tool name"));
                }
                let result = self.tools.call(&name, args).await;
                Some(JsonRpcResponse::ok(id, result))
            }
            other => {
                if is_notification {
                    None
                } else {
                    Some(JsonRpcResponse::err(
                        id,
                        -32601,
                        format!("Method not found: {other}"),
                    ))
                }
            }
        }
    }
}
