use std::collections::HashMap;
use std::future::Future;
use std::sync::Arc;

use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use winuse_common::CallSwitch;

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

impl JsonRpcRequest {
    /// Read one request, which may be a part of a batch. What is none gets the answer that is
    /// returned instead.
    pub fn read(message: Value) -> Result<Self, JsonRpcResponse> {
        let id = message.get("id").cloned();
        if id == Some(Value::Null) {
            let why = "Invalid Request: 'id' must not be null";
            return Err(JsonRpcResponse::err(id, -32600, why));
        }
        serde_json::from_value(message)
            .map_err(|e| JsonRpcResponse::err(id, -32600, format!("Invalid Request: {e}")))
    }

    pub fn is_tool_call(&self) -> bool {
        self.id.is_some() && self.method == "tools/call"
    }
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
    running: Arc<Running>,
}

/// The tool calls that have come in and are not finished: the client, the id it gave the
/// request, and the switch that calls it off.
#[derive(Default)]
struct Running(Mutex<HashMap<(String, String), Arc<CallSwitch>>>);

impl Running {
    /// Enter a call. It is in the list until the returned guard is dropped.
    fn enter(self: &Arc<Self>, client: &str, id: &Value) -> Listed {
        let key = (client.to_string(), id.to_string());
        let switch = Arc::new(CallSwitch::default());
        self.0.lock().insert(key.clone(), Arc::clone(&switch));
        Listed {
            list: Arc::clone(self),
            key,
            switch,
        }
    }
}

struct Listed {
    list: Arc<Running>,
    key: (String, String),
    switch: Arc<CallSwitch>,
}

impl Drop for Listed {
    fn drop(&mut self) {
        let mut running = self.list.0.lock();
        // The client may have used the id again.
        let same = |other: &Arc<CallSwitch>| Arc::ptr_eq(other, &self.switch);
        if running.get(&self.key).is_some_and(same) {
            running.remove(&self.key);
        }
    }
}

impl McpDispatcher {
    pub fn new(tools: Arc<ToolRegistry>) -> Arc<Self> {
        Arc::new(Self {
            tools,
            running: Arc::default(),
        })
    }

    pub fn tools(&self) -> &Arc<ToolRegistry> {
        &self.tools
    }

    /// End every call of a client that no longer wants any answer.
    pub fn call_off_all(&self, client: &str) {
        let running = self.running.0.lock();
        for (_, switch) in running.iter().filter(|((c, _), _)| c == client) {
            switch.call_off();
        }
    }

    /// Dispatch a single JSON-RPC request. Returns `None` for notifications that expect no
    /// reply, and for a tool call that the client has taken back.
    pub async fn handle(&self, client: &str, req: JsonRpcRequest) -> Option<JsonRpcResponse> {
        self.accept(client, req).await
    }

    /// Take a request in. What is left to do is returned. A tool call can be taken back from
    /// now on (`notifications/cancelled`), also before its turn has come. `client` tells the
    /// requests of several clients apart, which may use the same ids.
    pub fn accept(
        &self,
        client: &str,
        req: JsonRpcRequest,
    ) -> impl Future<Output = Option<JsonRpcResponse>> + Send + 'static {
        let listed = match (&req.id, req.is_tool_call()) {
            (Some(id), true) => Some(self.running.enter(client, id)),
            _ => None,
        };
        if req.method == "notifications/cancelled" {
            let id = req.params.as_ref().and_then(|p| p.get("requestId"));
            let key = (
                client.to_string(),
                id.map(Value::to_string).unwrap_or_default(),
            );
            if let Some(switch) = self.running.0.lock().get(&key) {
                switch.call_off();
            }
        }
        Self::answer(Arc::clone(&self.tools), req, listed)
    }

    async fn answer(
        tools: Arc<ToolRegistry>,
        req: JsonRpcRequest,
        listed: Option<Listed>,
    ) -> Option<JsonRpcResponse> {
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
                        "instructions": "Windows 11 computer use, terminal, filesystem, Office/PDF and browser MCP server. Call the unified 'deskuse' tool (e.g. action='observe', 'click', 'type', 'hotkey', 'batch', 'fs_*', 'doc_*', 'shell_*'). Always pass target_window (or hwnd) on GUI actions to prevent focus stealing. Name what you know (click with find='Save') instead of observing first, put several steps into one batch, and use the screenshot that every action returns instead of observing again. Pass observation_id when referencing an older screenshot, prefer direct fs_*/doc_*/shell_* actions when faster than clicking, and disambiguate candidates on AMBIGUOUS. After CONTROL_RETURNED observe and go on. After FOCUS_FAILED send no input: call list_windows and name the window again. Stop immediately if USER_CONTROL, HUMAN_TAKEOVER, EMERGENCY_STOPPED or POLICY_DENIED is returned."
                    }),
                ))
            }
            "notifications/initialized" | "notifications/cancelled" => None,
            "ping" => Some(JsonRpcResponse::ok(id, json!({}))),
            "tools/list" => Some(JsonRpcResponse::ok(
                id,
                json!({ "tools": tools.definitions() }),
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
                let switch = listed.as_ref().map(|l| Arc::clone(&l.switch));
                // In a task of its own: when the connection breaks, the action still comes to
                // an end, and one that panics costs its answer and not the server.
                let call = tokio::spawn(async move {
                    let _listed = listed;
                    tools
                        .call_with(&name, args, switch.unwrap_or_default())
                        .await
                });
                match call.await {
                    Ok(answer) => answer.map(|result| JsonRpcResponse::ok(id, result)),
                    Err(e) => {
                        tracing::error!("a tool call ended with a panic: {e}");
                        Some(JsonRpcResponse::err(
                            id,
                            -32603,
                            "Internal error in this tool call",
                        ))
                    }
                }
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
