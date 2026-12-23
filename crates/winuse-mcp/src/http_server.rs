use std::net::SocketAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::Result;
use axum::body::Body;
use axum::extract::{ConnectInfo, DefaultBodyLimit, FromRequestParts, Path, Query, State};
use axum::http::request::Parts;
use axum::http::{header, HeaderMap, HeaderValue, Method, StatusCode};
use axum::middleware;
use axum::response::{Html, IntoResponse, Redirect, Response};
use axum::routing::{get, head, post};
use axum::{Form, Json, Router};
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use dashmap::DashMap;
use serde::Deserialize;
use serde_json::{json, Value};
use tower_http::cors::{Any, CorsLayer};
use uuid::Uuid;
use winuse_common::{AppConfig, ApprovalDecisionKind, Locale, RuntimeState, UiMessage};
use winuse_security::{
    constant_time_eq, ApprovalBroker, AuthorizeError, AuthorizeQuery, AuthorizeSubmit,
    ClientRegistrationRequest, OAuthServer, PolicyEngine, RegisterError, TokenRequest,
};

use crate::console_api::{self, ConsoleContext, Frame, LocalRoutes};
use crate::protocol::{
    negotiate_protocol_version, JsonRpcRequest, JsonRpcResponse, McpDispatcher,
    MCP_PROTOCOL_VERSION,
};
use crate::tunnel::TunnelManager;
use crate::web;

const MAX_HTTP_BODY_BYTES: usize = 4 * 1024 * 1024;
const MAX_MCP_SESSIONS: usize = 1024;
const MCP_SESSION_TTL: Duration = Duration::from_secs(24 * 3600);

#[derive(Debug, Clone)]
pub struct McpSession {
    pub last_seen: Instant,
    pub protocol_version: &'static str,
    /// The client ended the session (DELETE): its id is refused from then on.
    pub ended: bool,
}

/// Address of the other end of the connection, when the request came over one.
pub(crate) struct OptionalPeer(pub(crate) Option<SocketAddr>);

impl<S> FromRequestParts<S> for OptionalPeer
where
    S: Send + Sync,
{
    type Rejection = std::convert::Infallible;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        let addr = parts
            .extensions
            .get::<ConnectInfo<SocketAddr>>()
            .map(|ci| ci.0);
        Ok(Self(addr))
    }
}

pub struct HttpAppState {
    pub cfg: AppConfig,
    pub runtime: Arc<RuntimeState>,
    pub policy: Arc<PolicyEngine>,
    pub approvals: Arc<ApprovalBroker>,
    pub oauth: Arc<OAuthServer>,
    pub dispatcher: Arc<McpDispatcher>,
    pub sessions: DashMap<String, McpSession>,
    pub tunnel: Option<Arc<TunnelManager>>,
    pub console: ConsoleContext,
}

async fn add_console_security_headers(mut resp: Response) -> Response {
    let headers = resp.headers_mut();
    headers.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    // MUST be `same-origin` (never `no-referrer`), because browsers send `Origin: null` on
    // same-origin POST form submissions under `no-referrer`, which would break `/oauth/authorize`.
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("same-origin"),
    );
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    // Deliberately omit `form-action 'self'` so Chromium allows the OAuth 303 redirect from
    // `/oauth/authorize` back to the registered client callback (e.g. `https://gemini.google.com/...`).
    // Allow `blob:` in `img-src` so the console fetches `/api/local/latest-frame` with auth headers
    // and displays it via `URL.createObjectURL` without relying on cross-port-shared cookies.
    headers.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(
            "default-src 'self'; script-src 'self' 'unsafe-inline'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; connect-src 'self'; frame-ancestors 'none'; base-uri 'self'",
        ),
    );
    resp
}

/// Rotate the traffic log when it grows past this size (one older file is kept).
const TRAFFIC_LOG_MAX_BYTES: u64 = 5 * 1024 * 1024;
static TRAFFIC_LOG_LOCK: parking_lot::Mutex<()> = parking_lot::Mutex::new(());

/// A value for a traffic log line, cut to at most `max_chars` characters.
///
/// The text can come from a client (a JSON-RPC method name, a user agent, an error message
/// that quotes the request), so it is cut by characters, never in the middle of one
/// (`String::truncate` panics there), and control
/// characters, line breaks above all, become spaces so that it cannot start a line of its own.
fn log_text(text: &str, max_chars: usize) -> String {
    text.chars()
        .take(max_chars)
        .map(|c| {
            if c.is_control() || matches!(c, '\u{2028}' | '\u{2029}') {
                ' '
            } else {
                c
            }
        })
        .collect()
}

/// Like [`log_text`] for a value that is one word of the line (a method, a tool, an action):
/// white space becomes `_`, so that the value cannot pass for further fields of the line.
fn log_word(text: &str, max_chars: usize) -> String {
    text.chars()
        .take(max_chars)
        .map(|c| {
            if c.is_control() || c.is_whitespace() {
                '_'
            } else {
                c
            }
        })
        .collect()
}

/// `rpc=` part of a traffic log line: the JSON-RPC methods of a POST body, with the tool and
/// its action for `tools/call`. Never arguments.
fn describe_rpc(body: &[u8]) -> String {
    let Ok(payload) = serde_json::from_slice::<Value>(body) else {
        return format!("rpc=<not json, {} bytes>", body.len());
    };
    let one = |v: &Value| -> String {
        let method = v
            .get("method")
            .and_then(|m| m.as_str())
            .unwrap_or("<response>");
        if method != "tools/call" {
            return method.to_string();
        }
        let params = v.get("params");
        let name = params
            .and_then(|p| p.get("name"))
            .and_then(|n| n.as_str())
            .unwrap_or("?");
        match params
            .and_then(|p| p.get("arguments"))
            .and_then(|a| a.get("action"))
            .and_then(|a| a.as_str())
        {
            Some(action) => format!("tools/call:{name}/{action}"),
            None => format!("tools/call:{name}"),
        }
    };
    let methods: Vec<String> = match &payload {
        Value::Array(items) => items.iter().map(one).collect(),
        other => vec![one(other)],
    };
    log_word(&format!("rpc={}", methods.join(",")), 160)
}

/// The JSON-RPC error of a small response body, or a tool error flag.
fn describe_reply(body: &[u8]) -> String {
    if body.len() > 16 * 1024 {
        return String::new();
    }
    let Ok(v) = serde_json::from_slice::<Value>(body) else {
        return String::new();
    };
    if let Some(err) = v.get("error") {
        // An OAuth error (RFC 6749 §5.2) or a 401 of this server: `error` is a code word, and
        // the reason, if any, is in `error_description`.
        if let Some(code) = err.as_str() {
            let desc = log_text(
                v.get("error_description")
                    .and_then(|d| d.as_str())
                    .unwrap_or(""),
                160,
            );
            let desc = if desc.trim().is_empty() {
                String::new()
            } else {
                format!(" {desc}")
            };
            return format!(" error={}{desc}", log_word(code, 60));
        }
        let msg = log_text(
            err.get("message")
                .and_then(|m| m.as_str())
                .or_else(|| err.as_str())
                .unwrap_or(""),
            160,
        );
        return format!(
            " error={} {msg}",
            err.get("code").cloned().unwrap_or(Value::Null)
        );
    }
    if v.pointer("/result/isError") == Some(&Value::Bool(true)) {
        return " tool_error".into();
    }
    String::new()
}

fn append_traffic_log(data_dir: &str, line: &str) {
    use std::io::Write;
    let dir = std::path::Path::new(data_dir).join("logs");
    let path = dir.join("mcp-http.log");
    let _guard = TRAFFIC_LOG_LOCK.lock();
    let _ = std::fs::create_dir_all(&dir);
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > TRAFFIC_LOG_MAX_BYTES) {
        let _ = std::fs::rename(&path, dir.join("mcp-http.log.1"));
    }
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
    {
        let _ = f.write_all(line.as_bytes());
    }
}

/// One line per request to the public endpoints (MCP, OAuth, discovery) in
/// `<data_dir>/logs/mcp-http.log`: what a client asked and what it got back, so that a client
/// reporting a lost connection can be checked against what really happened. It holds no
/// arguments, tokens or page content: methods, the tool action, the first characters of the
/// session id, the status and the client's user agent.
async fn log_public_traffic(
    State(st): State<Arc<HttpAppState>>,
    req: axum::extract::Request,
    next: middleware::Next,
) -> Response {
    let t0 = Instant::now();
    let method = req.method().clone();
    let path = req.uri().path().to_string();
    // Health probes come every few seconds and tell nothing about a client.
    if path == "/health" {
        return next.run(req).await;
    }
    let header_text = |headers: &HeaderMap, name: &str, max: usize| -> String {
        log_text(
            headers
                .get(name)
                .and_then(|v| v.to_str().ok())
                .unwrap_or("")
                .trim(),
            max,
        )
    };
    let user_agent = header_text(req.headers(), "user-agent", 60);
    let sid = header_text(req.headers(), "mcp-session-id", 128);
    let session = if sid.is_empty() {
        "-".to_string()
    } else {
        let state = match st.sessions.get(&sid) {
            Some(s) if s.ended => "ended",
            Some(_) => "known",
            None => "unknown",
        };
        format!("{}({state})", sid.chars().take(8).collect::<String>())
    };
    let auth = if req.headers().contains_key(header::AUTHORIZATION) {
        "bearer"
    } else {
        "none"
    };
    let (req, rpc_body) = if method == Method::POST && path.starts_with("/mcp") {
        let (parts, body) = req.into_parts();
        let Ok(bytes) = axum::body::to_bytes(body, MAX_HTTP_BODY_BYTES).await else {
            return StatusCode::PAYLOAD_TOO_LARGE.into_response();
        };
        (
            axum::extract::Request::from_parts(parts, Body::from(bytes.clone())),
            Some(bytes),
        )
    } else {
        (req, None)
    };

    let resp = next.run(req).await;

    let status = resp.status();
    // The body of a request that was turned away for its token is counted, not parsed: this
    // server reads JSON only from clients it has let in (see `h_mcp_post`).
    let rpc = match &rpc_body {
        Some(bytes) if status == StatusCode::UNAUTHORIZED => {
            format!("rpc=<not read, {} bytes>", bytes.len())
        }
        Some(bytes) => describe_rpc(bytes),
        None => String::new(),
    };
    let new_sid = resp
        .headers()
        .get("mcp-session-id")
        .and_then(|v| v.to_str().ok())
        .filter(|s| *s != sid)
        .map(|s| format!(" new_sid={}", s.chars().take(8).collect::<String>()))
        .unwrap_or_default();
    let (parts, body) = resp.into_parts();
    let (resp, reply) = match axum::body::to_bytes(body, 64 * 1024 * 1024).await {
        Ok(bytes) => {
            let reply = format!(" {}B{}", bytes.len(), describe_reply(&bytes));
            (Response::from_parts(parts, Body::from(bytes)), reply)
        }
        Err(_) => (
            StatusCode::INTERNAL_SERVER_ERROR.into_response(),
            " <reply body failed>".into(),
        ),
    };
    let line = format!(
        "{} {method} {path} {rpc} sid={session} auth={auth} -> {}{reply}{new_sid} {}ms ua={user_agent}\n",
        winuse_common::UtcTimestamp::now(),
        status.as_u16(),
        t0.elapsed().as_millis(),
    );
    let data_dir = st.cfg.data_dir.clone();
    tokio::task::spawn_blocking(move || append_traffic_log(&data_dir, &line));
    resp
}

/// Build the Axum router serving Streamable HTTP `/mcp`, OAuth 2.1 (RFC 9728/8414/7591),
/// `/health`, and the built-in dark Fluent control dashboard at `/ui`.
///
/// Security boundary:
/// - `CorsLayer` is ONLY attached to the MCP & OAuth token/discovery/DCR endpoints.
/// - `/oauth/authorize`, `/ui`, and `/api/local/*` NEVER send CORS headers and attach strict
///   framing/caching security headers.
pub fn build_http_router(state: Arc<HttpAppState>) -> Router {
    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods([
            Method::GET,
            Method::POST,
            Method::HEAD,
            Method::DELETE,
            Method::OPTIONS,
        ])
        .allow_headers(Any)
        .expose_headers([
            header::WWW_AUTHENTICATE,
            header::HeaderName::from_static("mcp-session-id"),
            header::HeaderName::from_static("mcp-protocol-version"),
        ]);

    let public_api_router = Router::new()
        .route("/health", get(h_health))
        // Streamable HTTP MCP endpoints
        .route("/mcp", post(h_mcp_post).get(h_mcp_get).delete(h_mcp_delete))
        .route("/mcp", head(h_mcp_head))
        .route(
            "/mcp/",
            post(h_mcp_post).get(h_mcp_get).delete(h_mcp_delete),
        )
        .route("/mcp/", head(h_mcp_head))
        // OAuth 2.1 Discovery (all RFC 9728 / RFC 8414 / OpenID variants Gemini probes)
        .route(
            "/.well-known/oauth-protected-resource",
            get(h_protected_resource_meta),
        )
        .route(
            "/.well-known/oauth-protected-resource/mcp",
            get(h_protected_resource_meta),
        )
        .route(
            "/mcp/.well-known/oauth-protected-resource",
            get(h_protected_resource_meta),
        )
        .route(
            "/.well-known/oauth-authorization-server",
            get(h_auth_server_meta),
        )
        .route(
            "/.well-known/oauth-authorization-server/mcp",
            get(h_auth_server_meta),
        )
        .route(
            "/mcp/.well-known/oauth-authorization-server",
            get(h_auth_server_meta),
        )
        .route("/.well-known/openid-configuration", get(h_auth_server_meta))
        .route(
            "/.well-known/openid-configuration/mcp",
            get(h_auth_server_meta),
        )
        .route(
            "/mcp/.well-known/openid-configuration",
            get(h_auth_server_meta),
        )
        // OAuth 2.1 machine-to-machine endpoints
        .route("/oauth/register", post(h_oauth_register))
        .route("/oauth/token", post(h_oauth_token))
        .route("/oauth/revoke", post(h_oauth_revoke))
        .layer(middleware::from_fn_with_state(
            Arc::clone(&state),
            log_public_traffic,
        ))
        .layer(cors);

    let protected_ui_router = Router::new()
        // Interactive OAuth consent page (no CORS, anti-clickjacking headers)
        .route(
            "/oauth/authorize",
            get(h_oauth_authorize_get).post(h_oauth_authorize_post),
        )
        // Local Control Console UI & Control APIs (strict loopback + session cookie + CSRF header, NO CORS)
        .route("/", get(h_root_redirect))
        .route("/ui", get(h_ui_dashboard))
        .route("/ui/auth", get(h_ui_auth_get).post(h_ui_auth_post))
        .merge(local_routes().into_router())
        .layer(middleware::map_response(add_console_security_headers));

    Router::new()
        .merge(public_api_router)
        .merge(protected_ui_router)
        .layer(DefaultBodyLimit::max(MAX_HTTP_BODY_BYTES))
        .with_state(state)
}

/// Everything under `/api/local/`: strictly loopback, the console's key, and a CSRF header.
pub(crate) fn local_routes() -> LocalRoutes {
    console_api::routes()
        .route("/api/local/status", get(h_local_status))
        .route(
            "/api/local/autostart",
            get(h_local_autostart_get).post(h_local_autostart_set),
        )
        .route("/api/local/latest-frame", get(h_local_latest_frame))
        .route("/api/local/pairing/rotate", post(h_local_rotate_pairing))
        .route("/api/local/control/takeover", post(h_local_takeover))
        .route("/api/local/control/emergency-stop", post(h_local_estop))
        .route("/api/local/control/resume", post(h_local_resume))
        .route("/api/local/tunnel/reset-tsnet", post(h_local_reset_tsnet))
        .route("/api/local/tunnel/restart", post(h_local_restart_tunnel))
        .route(
            "/api/local/approvals/{ticket_id}",
            post(h_local_resolve_approval),
        )
}

pub async fn bind_http_listener(cfg: &AppConfig) -> Result<tokio::net::TcpListener> {
    let addr: SocketAddr = format!("{}:{}", cfg.server.host, cfg.server.port).parse()?;
    let listener = tokio::net::TcpListener::bind(addr).await?;
    tracing::info!("DeskUse: Streamable HTTP MCP listening on http://{addr}/mcp");
    Ok(listener)
}

pub async fn serve_http_listener_with_shutdown<F>(
    listener: tokio::net::TcpListener,
    state: Arc<HttpAppState>,
    shutdown: F,
) -> Result<()>
where
    F: std::future::Future<Output = ()> + Send + 'static,
{
    let app = build_http_router(Arc::clone(&state));
    let shutdown = async move {
        shutdown.await;
        // The server now waits for the open responses, and a stream has no end of its own.
        state.console.end_streams();
    };
    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(shutdown)
    .await?;
    Ok(())
}

pub async fn run_http_server(state: Arc<HttpAppState>) -> Result<()> {
    run_http_server_with_shutdown(state, std::future::pending::<()>()).await
}

pub async fn run_http_server_with_shutdown<F>(state: Arc<HttpAppState>, shutdown: F) -> Result<()>
where
    F: std::future::Future<Output = ()> + Send + 'static,
{
    let listener = bind_http_listener(&state.cfg).await?;
    serve_http_listener_with_shutdown(listener, state, shutdown).await
}

/// Accurately detect public origin across Tailscale Funnel (`.ts.net`), Cloudflare Tunnel (`.trycloudflare.com`),
/// custom reverse proxies, or localhost.
pub fn detect_origin(headers: &HeaderMap, state: &HttpAppState) -> String {
    let host = headers
        .get("x-forwarded-host")
        .or_else(|| headers.get(header::HOST))
        .and_then(|v| v.to_str().ok())
        .map(|s| s.split(',').next().unwrap_or(s).trim().to_string())
        .unwrap_or_default();

    let host_l = host.to_ascii_lowercase();
    let is_public_https_host = host_l.ends_with(".trycloudflare.com")
        || host_l.ends_with(".ts.net")
        || (!host_l.is_empty()
            && !host_l.starts_with("127.0.0.1")
            && !host_l.starts_with("localhost")
            && !host_l.starts_with("[::1]"));

    if is_public_https_host {
        let proto = headers
            .get("x-forwarded-proto")
            .and_then(|v| v.to_str().ok())
            .map(|s| s.split(',').next().unwrap_or(s).trim().to_ascii_lowercase())
            .filter(|p| p == "http" || p == "https")
            .unwrap_or_else(|| "https".to_string());
        // Tailscale Funnel and Cloudflare Tunnel always terminate TLS externally.
        let effective_proto =
            if host_l.ends_with(".trycloudflare.com") || host_l.ends_with(".ts.net") {
                "https"
            } else {
                proto.as_str()
            };
        return format!("{effective_proto}://{host}");
    }

    if let Some(pub_url) = state.runtime.public_url() {
        if !pub_url.is_empty() {
            return pub_url.trim_end_matches('/').to_string();
        }
    }
    if !state.cfg.server.public_base_url.trim().is_empty() {
        return state
            .cfg
            .server
            .public_base_url
            .trim()
            .trim_end_matches('/')
            .to_string();
    }
    if !host.is_empty() {
        return format!("http://{host}");
    }
    format!("http://{}:{}", state.cfg.server.host, state.cfg.server.port)
}

fn is_direct_loopback_mcp_request(
    headers: &HeaderMap,
    peer: Option<SocketAddr>,
    port: u16,
) -> bool {
    for proxy_hdr in [
        "x-forwarded-host",
        "x-forwarded-for",
        "x-forwarded-proto",
        "cf-connecting-ip",
        "forwarded",
    ] {
        if headers.contains_key(proxy_hdr) {
            return false;
        }
    }
    if let Some(addr) = peer {
        if !addr.ip().is_loopback() {
            return false;
        }
    }
    if let Some(host) = headers.get(header::HOST).and_then(|v| v.to_str().ok()) {
        let host_l = host.trim().to_ascii_lowercase();
        if !host_l.is_empty()
            && !is_exact_loopback_host(&host_l, port)
            && !matches!(host_l.as_str(), "127.0.0.1" | "localhost" | "[::1]")
        {
            return false;
        }
    }
    true
}

fn check_mcp_bearer(
    headers: &HeaderMap,
    peer: Option<SocketAddr>,
    state: &HttpAppState,
) -> Result<(), Response> {
    if !state.oauth.require_auth() {
        return Ok(());
    }
    let token = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| {
            s.strip_prefix("Bearer ")
                .or_else(|| s.strip_prefix("bearer "))
        });

    let provided_invalid = if let Some(tok) = token {
        let tok_trimmed = tok.trim();
        // OAuth 2.1 access tokens are valid both locally and over public tunnels.
        if state.oauth.validate_oauth_access_token(tok_trimmed) {
            return Ok(());
        }
        // Disk-persisted `local_bearer_token` is ONLY accepted on direct loopback connections
        // (never via Tunnel / reverse-proxy headers or non-loopback hosts) so even an accidental
        // local leak cannot be leveraged for remote tunnel control.
        if is_direct_loopback_mcp_request(headers, peer, state.cfg.server.port)
            && state.oauth.validate_local_bearer(tok_trimmed)
        {
            return Ok(());
        }
        true
    } else {
        false
    };

    let origin = detect_origin(headers, state);
    let challenge = if provided_invalid {
        format!(
            r#"Bearer error="invalid_token", error_description="The access token is invalid or expired", resource_metadata="{origin}/.well-known/oauth-protected-resource/mcp""#
        )
    } else {
        format!(r#"Bearer resource_metadata="{origin}/.well-known/oauth-protected-resource/mcp""#)
    };
    let mut resp = (
        StatusCode::UNAUTHORIZED,
        Json(json!({
            "error": if provided_invalid { "invalid_token" } else { "unauthorized" },
            "message": "Valid OAuth 2.1 Bearer token required"
        })),
    )
        .into_response();
    if let Ok(val) = HeaderValue::from_str(&challenge) {
        resp.headers_mut().insert(header::WWW_AUTHENTICATE, val);
    }
    Err(resp)
}

fn extract_client_key(headers: &HeaderMap, peer: Option<SocketAddr>) -> String {
    // Never trust `CF-Connecting-IP` unconditionally: Tailscale Funnel does not strip it, so an
    // external attacker could forge arbitrary values to bypass per-IP rate limiting.
    // Use the LAST hop in X-Forwarded-For (appended by the trusted reverse proxy / Funnel sidecar),
    // falling back to the TCP peer address.
    if let Some(xff) = headers.get("x-forwarded-for").and_then(|v| v.to_str().ok()) {
        if let Some(last) = xff.rsplit(',').map(str::trim).find(|s| !s.is_empty()) {
            return last.to_string();
        }
    }
    if let Some(addr) = peer {
        return addr.ip().to_string();
    }
    "direct".to_string()
}

fn evict_stale_sessions(sessions: &DashMap<String, McpSession>, now: Instant) {
    if sessions.len() < MAX_MCP_SESSIONS {
        return;
    }
    sessions.retain(|_, s| now.saturating_duration_since(s.last_seen) < MCP_SESSION_TTL);
    if sessions.len() >= MAX_MCP_SESSIONS {
        let mut entries: Vec<(String, Instant)> = sessions
            .iter()
            .map(|r| (r.key().clone(), r.value().last_seen))
            .collect();
        entries.sort_by_key(|(_, ts)| *ts);
        let evict_n = (MAX_MCP_SESSIONS / 4).max(1);
        for (k, _) in entries.into_iter().take(evict_n) {
            sessions.remove(&k);
        }
    }
}

fn create_mcp_session(
    sessions: &DashMap<String, McpSession>,
    protocol_version: &'static str,
) -> String {
    let now = Instant::now();
    evict_stale_sessions(sessions, now);
    let fresh = Uuid::new_v4().to_string();
    sessions.insert(
        fresh.clone(),
        McpSession {
            last_seen: now,
            protocol_version,
            ended: false,
        },
    );
    fresh
}

/// Take on a session id this server does not know, unless the client ended it itself.
///
/// A client keeps its session id when this server restarts (an update, a restart from the
/// tray), but the restarted server has forgotten every session. The protocol has the client
/// initialize again after the 404, yet some clients (Gemini among them) instead report the
/// conversation's connection as terminated for good. So an unknown id becomes a session of its
/// own. The id is no credential: every request is authenticated by its bearer token first, and
/// a session holds nothing but the protocol version.
fn adopt_unknown_session(
    sessions: &DashMap<String, McpSession>,
    sid: &str,
    requested_version: Option<&str>,
) -> Option<&'static str> {
    // Session ids are visible ASCII; ours are UUIDs.
    if sid.is_empty() || sid.len() > 128 || !sid.bytes().all(|b| (0x21..=0x7e).contains(&b)) {
        return None;
    }
    if sessions.get(sid).is_some_and(|s| s.ended) {
        return None;
    }
    let now = Instant::now();
    evict_stale_sessions(sessions, now);
    let protocol_version = negotiate_protocol_version(requested_version);
    sessions.insert(
        sid.to_string(),
        McpSession {
            last_seen: now,
            protocol_version,
            ended: false,
        },
    );
    Some(protocol_version)
}

fn validate_existing_session(
    sessions: &DashMap<String, McpSession>,
    sid: &str,
) -> Option<&'static str> {
    let now = Instant::now();
    if let Some(mut entry) = sessions.get_mut(sid) {
        if entry.ended {
            return None;
        }
        if now.saturating_duration_since(entry.last_seen) >= MCP_SESSION_TTL {
            drop(entry);
            sessions.remove(sid);
            return None;
        }
        entry.last_seen = now;
        return Some(entry.protocol_version);
    }
    None
}

async fn h_health(State(st): State<Arc<HttpAppState>>) -> Json<Value> {
    let snap = st.runtime.snapshot(5);
    Json(json!({
        "ok": true,
        "service": "deskuse",
        "version": env!("CARGO_PKG_VERSION"),
        "state": snap.state,
        "isolation_mode": snap.isolation_mode,
        "public_url": snap.public_url,
        "tunnel_provider": snap.tunnel_provider,
        "tools_count": st.dispatcher.tools().definitions().len()
    }))
}

async fn h_protected_resource_meta(
    State(st): State<Arc<HttpAppState>>,
    headers: HeaderMap,
) -> Json<Value> {
    let origin = detect_origin(&headers, &st);
    Json(st.oauth.protected_resource_metadata(&origin))
}

async fn h_auth_server_meta(
    State(st): State<Arc<HttpAppState>>,
    headers: HeaderMap,
) -> Json<Value> {
    let origin = detect_origin(&headers, &st);
    Json(st.oauth.authorization_server_metadata(&origin))
}

async fn h_oauth_register(
    State(st): State<Arc<HttpAppState>>,
    Json(req): Json<ClientRegistrationRequest>,
) -> impl IntoResponse {
    match st.oauth.register_client(req) {
        Ok(val) => (StatusCode::CREATED, Json(val)).into_response(),
        Err(RegisterError::BadRequest(msg)) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "invalid_client_metadata", "error_description": msg })),
        )
            .into_response(),
        Err(RegisterError::RateLimited {
            retry_after_sec,
            message,
        }) => {
            let mut resp = (
                StatusCode::TOO_MANY_REQUESTS,
                Json(json!({ "error": "temporarily_unavailable", "error_description": message })),
            )
                .into_response();
            if let Ok(val) = HeaderValue::from_str(&retry_after_sec.to_string()) {
                resp.headers_mut().insert(header::RETRY_AFTER, val);
            }
            resp
        }
    }
}

async fn h_oauth_authorize_get(
    State(st): State<Arc<HttpAppState>>,
    Query(q): Query<AuthorizeQuery>,
) -> Response {
    if let Some(rt) = q.response_type.as_deref() {
        if rt != "code" {
            return (
                StatusCode::BAD_REQUEST,
                Html(web::oauth_error_page(
                    st.runtime.locale(),
                    &UiMessage::plain("unsupported response_type; only 'code' is supported"),
                )),
            )
                .into_response();
        }
    }
    let client_id = q.client_id.as_deref().unwrap_or("");
    let redirect_uri = q.redirect_uri.as_deref().unwrap_or("");
    let code_challenge = q.code_challenge.as_deref().unwrap_or("");
    let code_challenge_method = q.code_challenge_method.as_deref().unwrap_or("");
    if let Err(err) = st.oauth.validate_authorize_request(
        client_id,
        redirect_uri,
        code_challenge,
        code_challenge_method,
    ) {
        return (
            StatusCode::BAD_REQUEST,
            Html(web::oauth_error_page(
                st.runtime.locale(),
                &UiMessage::plain(err),
            )),
        )
            .into_response();
    }
    Html(web::oauth_consent_page(
        st.runtime.locale(),
        &st.oauth.consent_page_data(&q),
        None,
    ))
    .into_response()
}

async fn h_oauth_authorize_post(
    State(st): State<Arc<HttpAppState>>,
    OptionalPeer(peer): OptionalPeer,
    headers: HeaderMap,
    Form(form): Form<AuthorizeSubmit>,
) -> Response {
    // Reject cross-origin form POSTs when a browser sends an Origin header.
    // Allow direct loopback OAuth consent when accessed on 127.0.0.1/localhost even while a public
    // tunnel is active (no X-Forwarded-Host header present).
    if let Some(origin) = headers.get(header::ORIGIN).and_then(|v| v.to_str().ok()) {
        let expected = detect_origin(&headers, &st);
        let direct_loopback_ok = !headers.contains_key("x-forwarded-host")
            && !headers.contains_key("x-forwarded-for")
            && headers
                .get(header::HOST)
                .and_then(|v| v.to_str().ok())
                .map(|h| h.trim().to_ascii_lowercase())
                .is_some_and(|h| {
                    is_exact_loopback_host(&h, st.cfg.server.port)
                        && origin.trim().eq_ignore_ascii_case(&format!("http://{h}"))
                });
        if !origin.trim().eq_ignore_ascii_case(&expected) && !direct_loopback_ok {
            return (
                StatusCode::FORBIDDEN,
                Html(web::oauth_error_page(
                    st.runtime.locale(),
                    &UiMessage::plain("cross-origin consent submission rejected"),
                )),
            )
                .into_response();
        }
    }

    let client_key = extract_client_key(&headers, peer);
    match st.oauth.handle_authorize_submit(&form, &client_key) {
        Ok(redirect_url) => Redirect::to(&redirect_url).into_response(),
        Err(AuthorizeError::RateLimited {
            retry_after_sec,
            message,
        }) => {
            let q = AuthorizeQuery {
                response_type: Some("code".into()),
                client_id: Some(form.client_id),
                redirect_uri: Some(form.redirect_uri),
                scope: Some(form.scope),
                state: Some(form.state),
                code_challenge: Some(form.code_challenge),
                code_challenge_method: Some(form.code_challenge_method),
                resource: Some(form.resource),
            };
            let mut resp = (
                StatusCode::TOO_MANY_REQUESTS,
                Html(web::oauth_consent_page(
                    st.runtime.locale(),
                    &st.oauth.consent_page_data(&q),
                    Some(&message),
                )),
            )
                .into_response();
            if let Ok(val) = HeaderValue::from_str(&retry_after_sec.to_string()) {
                resp.headers_mut().insert(header::RETRY_AFTER, val);
            }
            resp
        }
        Err(AuthorizeError::BadRequest(err_msg)) => {
            let valid_params = st
                .oauth
                .validate_authorize_request(
                    &form.client_id,
                    &form.redirect_uri,
                    &form.code_challenge,
                    &form.code_challenge_method,
                )
                .is_ok();
            if !valid_params {
                return (
                    StatusCode::BAD_REQUEST,
                    Html(web::oauth_error_page(st.runtime.locale(), &err_msg)),
                )
                    .into_response();
            }
            let q = AuthorizeQuery {
                response_type: Some("code".into()),
                client_id: Some(form.client_id),
                redirect_uri: Some(form.redirect_uri),
                scope: Some(form.scope),
                state: Some(form.state),
                code_challenge: Some(form.code_challenge),
                code_challenge_method: Some(form.code_challenge_method),
                resource: Some(form.resource),
            };
            (
                StatusCode::BAD_REQUEST,
                Html(web::oauth_consent_page(
                    st.runtime.locale(),
                    &st.oauth.consent_page_data(&q),
                    Some(&err_msg),
                )),
            )
                .into_response()
        }
    }
}

async fn h_oauth_token(
    State(st): State<Arc<HttpAppState>>,
    headers: HeaderMap,
    body: axum::body::Bytes,
) -> Response {
    let basic_auth = parse_basic_auth(&headers);
    let req: Option<TokenRequest> = serde_urlencoded::from_bytes(&body)
        .ok()
        .or_else(|| serde_json::from_slice(&body).ok());

    let Some(token_req) = req else {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "invalid_request", "error_description": "malformed token request" })),
        )
            .into_response();
    };

    match st.oauth.exchange_token(&token_req, basic_auth) {
        Ok(tok) => {
            let mut resp = (StatusCode::OK, Json(tok)).into_response();
            resp.headers_mut()
                .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
            resp
        }
        Err((err, desc)) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": err, "error_description": desc })),
        )
            .into_response(),
    }
}

#[derive(Deserialize)]
struct RevokeForm {
    token: String,
    #[serde(default)]
    client_id: Option<String>,
    #[serde(default)]
    client_secret: Option<String>,
}

async fn h_oauth_revoke(
    State(st): State<Arc<HttpAppState>>,
    headers: HeaderMap,
    Form(form): Form<RevokeForm>,
) -> Response {
    let basic_auth = parse_basic_auth(&headers);
    match st.oauth.revoke_token_checked(
        &form.token,
        form.client_id.as_deref(),
        form.client_secret.as_deref(),
        basic_auth.as_ref(),
    ) {
        Ok(()) => StatusCode::OK.into_response(),
        Err((err, desc)) => {
            let code = if err == "invalid_client" {
                StatusCode::UNAUTHORIZED
            } else {
                StatusCode::BAD_REQUEST
            };
            (
                code,
                Json(json!({ "error": err, "error_description": desc })),
            )
                .into_response()
        }
    }
}

async fn h_mcp_head(
    State(st): State<Arc<HttpAppState>>,
    OptionalPeer(peer): OptionalPeer,
    headers: HeaderMap,
) -> Response {
    if let Err(resp) = check_mcp_bearer(&headers, peer, &st) {
        return resp;
    }
    let mut resp = StatusCode::OK.into_response();
    resp.headers_mut().insert(
        header::HeaderName::from_static("mcp-protocol-version"),
        HeaderValue::from_static(MCP_PROTOCOL_VERSION),
    );
    resp
}

async fn h_mcp_get(
    State(st): State<Arc<HttpAppState>>,
    OptionalPeer(peer): OptionalPeer,
    headers: HeaderMap,
) -> Response {
    if let Err(resp) = check_mcp_bearer(&headers, peer, &st) {
        return resp;
    }
    // Streamable HTTP MCP 2025-03-26: return 405 Method Not Allowed when server-initiated GET SSE stream is not offered.
    Response::builder()
        .status(StatusCode::METHOD_NOT_ALLOWED)
        .header(header::ALLOW, "POST, HEAD, DELETE")
        .header("mcp-protocol-version", MCP_PROTOCOL_VERSION)
        .body(Body::empty())
        .unwrap()
}

async fn h_mcp_delete(
    State(st): State<Arc<HttpAppState>>,
    OptionalPeer(peer): OptionalPeer,
    headers: HeaderMap,
) -> Response {
    if let Err(resp) = check_mcp_bearer(&headers, peer, &st) {
        return resp;
    }
    if let Some(sid) = headers
        .get("mcp-session-id")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        // The ended session stays known, so that its id is not taken on again
        // (see adopt_unknown_session); it is evicted like any other session.
        match st.sessions.get_mut(sid) {
            Some(mut s) if !s.ended => {
                s.ended = true;
                s.last_seen = Instant::now();
            }
            _ => return StatusCode::NOT_FOUND.into_response(),
        }
        // Nobody could take a call of this session back any more.
        st.dispatcher.call_off_all(sid);
    }
    StatusCode::NO_CONTENT.into_response()
}

fn accept_wants_sse_only(headers: &HeaderMap) -> bool {
    let Some(accept) = headers.get(header::ACCEPT).and_then(|v| v.to_str().ok()) else {
        return false;
    };
    let lower = accept.to_ascii_lowercase();
    lower.contains("text/event-stream")
        && !lower.contains("application/json")
        && !lower.contains("*/*")
}

fn detect_initialize_version(payload: &Value) -> Option<&'static str> {
    let check_obj = |obj: &Value| -> Option<&'static str> {
        if obj.get("method").and_then(|v| v.as_str()) == Some("initialize") {
            let requested = obj
                .get("params")
                .and_then(|p| p.get("protocolVersion"))
                .and_then(|v| v.as_str());
            return Some(negotiate_protocol_version(requested));
        }
        None
    };
    if let Some(arr) = payload.as_array() {
        arr.iter().find_map(check_obj)
    } else {
        check_obj(payload)
    }
}

async fn h_mcp_post(
    State(st): State<Arc<HttpAppState>>,
    OptionalPeer(peer): OptionalPeer,
    headers: HeaderMap,
    body: axum::body::Bytes,
) -> Response {
    // Authenticate BEFORE parsing JSON body so unauthenticated empty/probe POSTs
    // always receive 401 + WWW-Authenticate (never 400).
    if let Err(resp) = check_mcp_bearer(&headers, peer, &st) {
        return resp;
    }

    let payload: Value = match serde_json::from_slice(&body) {
        Ok(v) => v,
        Err(e) => {
            let err_json = serde_json::to_value(JsonRpcResponse::err(
                None,
                -32700,
                format!("Parse error: {e}"),
            ))
            .unwrap_or(Value::Null);
            return (StatusCode::BAD_REQUEST, Json(err_json)).into_response();
        }
    };

    if !payload.is_object() && !payload.is_array() {
        let err_json = serde_json::to_value(JsonRpcResponse::err(
            None,
            -32600,
            "Invalid Request: JSON-RPC payload must be an object or array",
        ))
        .unwrap_or(Value::Null);
        return (StatusCode::BAD_REQUEST, Json(err_json)).into_response();
    }
    if let Some(arr) = payload.as_array() {
        if arr.is_empty() {
            let err_json = serde_json::to_value(JsonRpcResponse::err(
                None,
                -32600,
                "Invalid Request: empty JSON-RPC batch",
            ))
            .unwrap_or(Value::Null);
            return (StatusCode::BAD_REQUEST, Json(err_json)).into_response();
        }
        // MCP spec: `initialize` MUST NOT be part of a JSON-RPC batch.
        if arr
            .iter()
            .any(|item| item.get("method").and_then(|v| v.as_str()) == Some("initialize"))
        {
            let err_json = serde_json::to_value(JsonRpcResponse::err(
                None,
                -32600,
                "Invalid Request: 'initialize' must not be sent inside a JSON-RPC batch",
            ))
            .unwrap_or(Value::Null);
            return (StatusCode::BAD_REQUEST, Json(err_json)).into_response();
        }
    }

    let init_ver = detect_initialize_version(&payload);
    let incoming_sid = headers
        .get("mcp-session-id")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from);

    let (session_id, protocol_version) = if let Some(ver) = init_ver {
        // `initialize` establishes a fresh session (or resets an existing one) with the negotiated protocol version.
        let sid = create_mcp_session(&st.sessions, ver);
        (sid, ver)
    } else if let Some(sid) = incoming_sid {
        // A session the client ended returns 404 Not Found (Streamable HTTP MCP). An unknown
        // one, which after a restart of this server is every session, is taken on instead.
        let requested_version = headers
            .get("mcp-protocol-version")
            .and_then(|v| v.to_str().ok())
            .map(str::trim);
        let Some(ver) = validate_existing_session(&st.sessions, &sid)
            .or_else(|| adopt_unknown_session(&st.sessions, &sid, requested_version))
        else {
            return (
                StatusCode::NOT_FOUND,
                Json(json!({ "error": "session_not_found", "message": "This MCP session was ended by the client; call initialize again." })),
            )
                .into_response();
        };
        (sid, ver)
    } else {
        // Stateless / legacy client call without Mcp-Session-Id header: allocate a session transparently.
        let sid = create_mcp_session(&st.sessions, MCP_PROTOCOL_VERSION);
        (sid, MCP_PROTOCOL_VERSION)
    };

    // Support both single JSON-RPC request and batch arrays.
    let mut is_invalid_single = false;
    let body_json = if let Some(arr) = payload.as_array() {
        let mut results = Vec::new();
        for item in arr {
            if item.get("id") == Some(&Value::Null) {
                let err_resp = JsonRpcResponse::err(
                    Some(Value::Null),
                    -32600,
                    "Invalid Request: 'id' must not be null",
                );
                results.push(serde_json::to_value(err_resp).unwrap_or(Value::Null));
                continue;
            }
            match serde_json::from_value::<JsonRpcRequest>(item.clone()) {
                Ok(req) => {
                    if let Some(resp) = st.dispatcher.handle(&session_id, req).await {
                        results.push(serde_json::to_value(resp).unwrap_or(Value::Null));
                    }
                }
                Err(e) => {
                    let req_id = item.get("id").cloned();
                    let err_resp =
                        JsonRpcResponse::err(req_id, -32600, format!("Invalid Request: {e}"));
                    results.push(serde_json::to_value(err_resp).unwrap_or(Value::Null));
                }
            }
        }
        if results.is_empty() {
            let mut resp = StatusCode::ACCEPTED.into_response();
            if let Ok(val) = HeaderValue::from_str(&session_id) {
                resp.headers_mut()
                    .insert(header::HeaderName::from_static("mcp-session-id"), val);
            }
            resp.headers_mut().insert(
                header::HeaderName::from_static("mcp-protocol-version"),
                HeaderValue::from_static(protocol_version),
            );
            return resp;
        }
        Value::Array(results)
    } else if payload.get("id") == Some(&Value::Null) {
        is_invalid_single = true;
        serde_json::to_value(JsonRpcResponse::err(
            Some(Value::Null),
            -32600,
            "Invalid Request: 'id' must not be null",
        ))
        .unwrap_or(Value::Null)
    } else {
        let req_id = payload.get("id").cloned();
        match serde_json::from_value::<JsonRpcRequest>(payload) {
            Ok(req) => match st.dispatcher.handle(&session_id, req).await {
                Some(resp) => serde_json::to_value(resp).unwrap_or(Value::Null),
                None => {
                    let mut resp = StatusCode::ACCEPTED.into_response();
                    if let Ok(val) = HeaderValue::from_str(&session_id) {
                        resp.headers_mut()
                            .insert(header::HeaderName::from_static("mcp-session-id"), val);
                    }
                    resp.headers_mut().insert(
                        header::HeaderName::from_static("mcp-protocol-version"),
                        HeaderValue::from_static(protocol_version),
                    );
                    return resp;
                }
            },
            Err(e) => {
                is_invalid_single = true;
                serde_json::to_value(JsonRpcResponse::err(
                    req_id,
                    -32600,
                    format!("Invalid Request: {e}"),
                ))
                .unwrap_or(Value::Null)
            }
        }
    };

    let mut resp = if is_invalid_single {
        (StatusCode::BAD_REQUEST, Json(body_json)).into_response()
    } else if accept_wants_sse_only(&headers) {
        let serialized = serde_json::to_string(&body_json).unwrap_or_else(|_| "{}".into());
        Response::builder()
            .status(StatusCode::OK)
            .header(header::CONTENT_TYPE, "text/event-stream")
            .header(header::CACHE_CONTROL, "no-cache")
            .body(Body::from(format!(
                "event: message\ndata: {serialized}\n\n"
            )))
            .unwrap()
    } else {
        (StatusCode::OK, Json(body_json)).into_response()
    };
    if let Ok(val) = HeaderValue::from_str(&session_id) {
        resp.headers_mut()
            .insert(header::HeaderName::from_static("mcp-session-id"), val);
    }
    resp.headers_mut().insert(
        header::HeaderName::from_static("mcp-protocol-version"),
        HeaderValue::from_static(protocol_version),
    );
    resp
}

// ======================== LOCAL CONTROL CONSOLE & API ========================

fn is_exact_loopback_host(host_lower: &str, port: u16) -> bool {
    let h1 = format!("127.0.0.1:{port}");
    let h2 = format!("localhost:{port}");
    let h3 = format!("[::1]:{port}");
    if host_lower == h1 || host_lower == h2 || host_lower == h3 {
        return true;
    }
    if port == 80 && matches!(host_lower, "127.0.0.1" | "localhost" | "[::1]") {
        return true;
    }
    false
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LocalAccessLevel {
    /// Loopback + anti-proxy + anti-DNS-rebinding + anti-CSRF checks only (used for `/`, static `/ui`, `/ui/auth`).
    PublicLoopback,
    /// Requires EITHER the ephemeral in-memory `X-WinUse-Console-Token` header OR `Authorization: Bearer <local_bearer_token>`.
    AuthenticatedRead,
    /// Mutating local maintenance endpoint: accepts `local_bearer_token` OR (`X-WinUse-Local: 1` + `X-WinUse-Console-Token`).
    AuthenticatedWrite,
    /// Highest-trust human arbitration endpoints (`resume`, `takeover`, `approvals/{id}`):
    /// ONLY accepts `X-WinUse-Local: 1` + the ephemeral in-memory `X-WinUse-Console-Token`
    /// (stored exclusively in origin-isolated `sessionStorage`, NEVER in cross-port-shared cookies).
    /// Disk-persisted `local_bearer_token` is deliberately NOT accepted.
    HumanControlOnly,
}

fn has_valid_console_token_header(headers: &HeaderMap, state: &HttpAppState) -> bool {
    let provided_token = headers
        .get("x-winuse-console-token")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .unwrap_or("");
    !provided_token.is_empty()
        && constant_time_eq(
            provided_token.as_bytes(),
            state.runtime.console_token().as_bytes(),
        )
}

fn has_valid_local_bearer(headers: &HeaderMap, state: &HttpAppState) -> bool {
    let Some(tok) = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| {
            s.strip_prefix("Bearer ")
                .or_else(|| s.strip_prefix("bearer "))
        })
    else {
        return false;
    };
    !state.cfg.auth.local_bearer_token.is_empty()
        && constant_time_eq(
            tok.trim().as_bytes(),
            state.cfg.auth.local_bearer_token.as_bytes(),
        )
}

/// Strictly gate `/ui` and `/api/local/*` against external proxy traffic, LAN clients when bound
/// to `0.0.0.0`, DNS rebinding, cross-site reads, CSRF simple POSTs, cross-port localhost cookie
/// leakage, and unauthenticated local processes.
pub(crate) fn ensure_local_console_access(
    headers: &HeaderMap,
    peer: Option<SocketAddr>,
    state: &HttpAppState,
    level: LocalAccessLevel,
) -> Result<(), StatusCode> {
    // 0. If real TCP peer info is present, strictly enforce loopback IP (blocks LAN access under `--host 0.0.0.0`).
    if let Some(addr) = peer {
        if !addr.ip().is_loopback() {
            return Err(StatusCode::FORBIDDEN);
        }
    }

    // 1. NEVER allow proxied/tunneled traffic into the local control surface.
    for proxy_hdr in [
        "x-forwarded-host",
        "x-forwarded-for",
        "x-forwarded-proto",
        "cf-connecting-ip",
        "forwarded",
    ] {
        if headers.contains_key(proxy_hdr) {
            return Err(StatusCode::FORBIDDEN);
        }
    }

    // 2. Local static Bearer token (constant-time) is accepted for direct local CLI/automation
    //    reads and maintenance writes, but NEVER for HumanControlOnly endpoints (`resume`/`takeover`/`approvals`).
    if level != LocalAccessLevel::HumanControlOnly && has_valid_local_bearer(headers, state) {
        return Ok(());
    }

    // 3. Exact loopback Host:Port check (blocks DNS rebinding like `localhost.evil.com`).
    let host = headers
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    if !is_exact_loopback_host(&host, state.cfg.server.port) {
        return Err(StatusCode::FORBIDDEN);
    }

    // 4. Block cross-site / same-site browser requests via Fetch Metadata.
    if let Some(sfs) = headers.get("sec-fetch-site").and_then(|v| v.to_str().ok()) {
        let sfs_l = sfs.trim().to_ascii_lowercase();
        if sfs_l != "same-origin" && sfs_l != "none" {
            return Err(StatusCode::FORBIDDEN);
        }
    }

    // 5. If Origin or Referer is present, it MUST match this exact loopback origin (scheme + host + port).
    let expected_origin = format!("http://{host}");
    if let Some(origin) = headers.get(header::ORIGIN).and_then(|v| v.to_str().ok()) {
        if !origin.trim().eq_ignore_ascii_case(&expected_origin) {
            return Err(StatusCode::FORBIDDEN);
        }
    }
    if let Some(referer) = headers.get(header::REFERER).and_then(|v| v.to_str().ok()) {
        let ref_l = referer.trim().to_ascii_lowercase();
        let prefix = format!("{expected_origin}/");
        if ref_l != expected_origin && !ref_l.starts_with(&prefix) {
            return Err(StatusCode::FORBIDDEN);
        }
    }

    if level == LocalAccessLevel::PublicLoopback {
        return Ok(());
    }

    // 6. All authenticated `/api/local/*` requests require the ephemeral in-memory
    //    `X-WinUse-Console-Token` header (held in origin-bound sessionStorage, zero cookies).
    if !has_valid_console_token_header(headers, state) {
        return Err(StatusCode::FORBIDDEN);
    }

    // 7. All mutating `/api/local/*` POST endpoints also require the non-CORS-safelisted
    //    `X-WinUse-Local: 1` marker header.
    if matches!(
        level,
        LocalAccessLevel::AuthenticatedWrite | LocalAccessLevel::HumanControlOnly
    ) {
        let has_marker = headers
            .get("x-winuse-local")
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v.trim() == "1");
        if !has_marker {
            return Err(StatusCode::FORBIDDEN);
        }
    }

    Ok(())
}

async fn h_root_redirect(
    State(st): State<Arc<HttpAppState>>,
    OptionalPeer(peer): OptionalPeer,
    headers: HeaderMap,
) -> Result<Redirect, StatusCode> {
    ensure_local_console_access(&headers, peer, &st, LocalAccessLevel::PublicLoopback)?;
    Ok(Redirect::temporary("/ui"))
}

async fn h_local_status(
    State(st): State<Arc<HttpAppState>>,
    OptionalPeer(peer): OptionalPeer,
    headers: HeaderMap,
) -> Result<Json<Value>, StatusCode> {
    ensure_local_console_access(&headers, peer, &st, LocalAccessLevel::AuthenticatedRead)?;
    Ok(Json(local_status(&st)))
}

/// Everything the console shows, as it is now.
pub(crate) fn local_status(st: &HttpAppState) -> Value {
    let snap = st.runtime.snapshot(30);
    let pairing = st.runtime.current_pairing_code();
    let pending = st.approvals.list_pending();
    let mcp_url = snap
        .public_url
        .as_ref()
        .map(|u| format!("{}/mcp", u.trim_end_matches('/')))
        .unwrap_or_else(|| format!("http://{}:{}/mcp", st.cfg.server.host, st.cfg.server.port));
    // Read-only: what the desktop guards reported. The console names the emergency-stop
    // hotkey only when it works (`hotkey_registered` is null until the guard thread has asked
    // Windows). When another program has it, the keys still stop an AI that is at work.
    let guards = st.runtime.guard_status();
    let resumes = st.runtime.resumes_in();
    let seen = st.runtime.recent_observations();
    let frames: Vec<Frame> = seen.iter().map(|o| Frame::from(&**o)).collect();

    json!({
        "runtime": snap,
        "pairing": pairing,
        "mcp_url": mcp_url,
        "pending_approvals": pending,
        "tools_count": st.dispatcher.tools().definitions().len(),
        "autonomous_mode": st.cfg.autonomous_mode,
        "compact_tool_mode": st.cfg.compact_tool_mode,
        "uptime_sec": st.runtime.uptime().as_secs(),
        "autostart": winuse_win32::autostart_status(),
        "ui_lang": st.runtime.locale().tag(),
        "version": env!("CARGO_PKG_VERSION"),
        "last_mcp_request_sec": last_mcp_request_sec(st),
        "session_grant_ttl_sec": st.policy.session_grant_ttl_sec(),
        "require_auth": st.oauth.require_auth(),
        "require_pairing_code": st.oauth.require_pairing_code(),
        "look_only": st.runtime.is_look_only(),
        "guards_enabled": guards.guards_enabled,
        "hotkey_registered": guards.hotkey_registered,
        "hotkey_at_work": guards.hotkey_at_work,
        // What the AI needs the person to do, while they are in control because of it.
        "asked_for": st.runtime.asked_for(),
        // While the person's input has paused the AI: the time until it goes on by itself,
        // and the whole wait.
        "resumes_in_ms": resumes.map(|(left, _)| left.as_millis() as u64),
        "resumes_after_ms": resumes.map(|(_, whole)| whole.as_millis() as u64),
        // What runs now, and the pictures that can be read, both with the oldest first.
        "running": st.runtime.running_actions(),
        "frames": frames
    })
}

/// Seconds since the newest authenticated MCP request of a live session (`None` when no session
/// exists). Deliberately not a client count: a request without `Mcp-Session-Id` opens a session
/// of its own, so the number of sessions means little.
pub(crate) fn last_mcp_request_sec(st: &HttpAppState) -> Option<u64> {
    let newest = st.sessions.iter().map(|s| s.last_seen).max();
    newest.map(|seen| seen.elapsed().as_secs())
}

#[derive(Deserialize)]
struct AutostartReq {
    enabled: bool,
}

async fn h_local_autostart_get(
    State(st): State<Arc<HttpAppState>>,
    OptionalPeer(peer): OptionalPeer,
    headers: HeaderMap,
) -> Result<Json<Value>, StatusCode> {
    ensure_local_console_access(&headers, peer, &st, LocalAccessLevel::AuthenticatedRead)?;
    Ok(Json(json!(winuse_win32::autostart_status())))
}

async fn h_local_autostart_set(
    State(st): State<Arc<HttpAppState>>,
    OptionalPeer(peer): OptionalPeer,
    headers: HeaderMap,
    Json(req): Json<AutostartReq>,
) -> Result<Response, StatusCode> {
    ensure_local_console_access(&headers, peer, &st, LocalAccessLevel::AuthenticatedWrite)?;
    match winuse_win32::set_autostart_enabled(req.enabled) {
        Ok(status) => Ok((
            StatusCode::OK,
            Json(json!({ "ok": true, "autostart": status })),
        )
            .into_response()),
        Err(e) => Ok((
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "ok": false, "error": e.to_string() })),
        )
            .into_response()),
    }
}

async fn h_local_latest_frame(
    State(st): State<Arc<HttpAppState>>,
    OptionalPeer(peer): OptionalPeer,
    headers: HeaderMap,
) -> Result<Response, StatusCode> {
    ensure_local_console_access(&headers, peer, &st, LocalAccessLevel::AuthenticatedRead)?;
    let Some(obs) = st.runtime.latest_observation() else {
        return Err(StatusCode::NOT_FOUND);
    };
    console_api::image_response(&obs)
}

async fn h_local_rotate_pairing(
    State(st): State<Arc<HttpAppState>>,
    OptionalPeer(peer): OptionalPeer,
    headers: HeaderMap,
) -> Result<Json<Value>, StatusCode> {
    ensure_local_console_access(&headers, peer, &st, LocalAccessLevel::AuthenticatedWrite)?;
    let fresh = st.runtime.rotate_pairing_code();
    st.oauth.reset_pairing_lock();
    Ok(Json(json!(fresh)))
}

#[derive(Deserialize)]
struct TakeoverReq {
    active: bool,
}

async fn h_local_takeover(
    State(st): State<Arc<HttpAppState>>,
    OptionalPeer(peer): OptionalPeer,
    headers: HeaderMap,
    Json(req): Json<TakeoverReq>,
) -> Result<Json<Value>, StatusCode> {
    ensure_local_console_access(&headers, peer, &st, LocalAccessLevel::HumanControlOnly)?;
    // Taking control is always possible. Ending a takeover gives control back, like a resume.
    if !req.active && refused_after_own_input(&st, "to give control back to the AI") {
        return Ok(own_input_resume_refused(&st));
    }
    st.runtime.set_human_takeover(req.active);
    Ok(Json(json!({ "ok": true, "state": st.runtime.state() })))
}

async fn h_local_estop(
    State(st): State<Arc<HttpAppState>>,
    OptionalPeer(peer): OptionalPeer,
    headers: HeaderMap,
) -> Result<Json<Value>, StatusCode> {
    ensure_local_console_access(&headers, peer, &st, LocalAccessLevel::AuthenticatedWrite)?;
    winuse_win32::release_held_input();
    winuse_win32::release_all_modifiers();
    st.runtime.stop_everywhere("Triggered from local console");
    Ok(Json(json!({ "ok": true, "state": st.runtime.state() })))
}

/// The console's answers that give the AI more room are taken from a person only: not while,
/// or right after, this server sent input of its own, which may have pressed the button. The
/// tray icon, the pill on the desktop and the Windows dialog ask the same.
pub(crate) fn refused_after_own_input(st: &HttpAppState, what: &str) -> bool {
    let refused = st
        .runtime
        .own_input_just_sent(winuse_common::OWN_INPUT_GUARD_WINDOW);
    if refused {
        tracing::warn!(
            "Refused a request of the console {what}: it arrived while or right after this server sent mouse or keyboard input, and no physical input was seen in between."
        );
    }
    refused
}

fn own_input_resume_refused(st: &HttpAppState) -> Json<Value> {
    Json(json!({ "ok": false, "refused": "own_input", "state": st.runtime.state() }))
}

async fn h_local_resume(
    State(st): State<Arc<HttpAppState>>,
    OptionalPeer(peer): OptionalPeer,
    headers: HeaderMap,
) -> Result<Json<Value>, StatusCode> {
    ensure_local_console_access(&headers, peer, &st, LocalAccessLevel::HumanControlOnly)?;
    if refused_after_own_input(&st, "to give control back to the AI") {
        return Ok(own_input_resume_refused(&st));
    }
    st.runtime.reset_emergency_stop();
    st.runtime.clear_user_yield();
    Ok(Json(json!({ "ok": true, "state": st.runtime.state() })))
}

async fn h_local_reset_tsnet(
    State(st): State<Arc<HttpAppState>>,
    OptionalPeer(peer): OptionalPeer,
    headers: HeaderMap,
) -> Result<Json<Value>, StatusCode> {
    ensure_local_console_access(&headers, peer, &st, LocalAccessLevel::AuthenticatedWrite)?;
    let Some(ref tm) = st.tunnel else {
        return Ok(Json(
            json!({ "ok": false, "detail": "tunnel manager unavailable" }),
        ));
    };
    let info = tm.reset_tsnet_and_restart().await;
    Ok(Json(json!({
        "ok": true,
        "provider": info.provider,
        "phase": info.phase,
        "public_url": info.public_url,
        "action_url": info.action_url,
        "detail": info.detail
    })))
}

async fn h_local_restart_tunnel(
    State(st): State<Arc<HttpAppState>>,
    OptionalPeer(peer): OptionalPeer,
    headers: HeaderMap,
) -> Result<Json<Value>, StatusCode> {
    ensure_local_console_access(&headers, peer, &st, LocalAccessLevel::AuthenticatedWrite)?;
    let Some(ref tm) = st.tunnel else {
        return Ok(Json(
            json!({ "ok": false, "detail": "tunnel manager unavailable" }),
        ));
    };
    // Call `start()` directly (never `stop()` beforehand), so the manager cleanly stops and awaits
    // the previous sidecar inside its serialized lifecycle instead of leaking two concurrent tsnet processes.
    let info = tm.start().await;
    Ok(Json(json!({
        "ok": true,
        "provider": info.provider,
        "phase": info.phase,
        "public_url": info.public_url,
        "action_url": info.action_url,
        "detail": info.detail
    })))
}

#[derive(Deserialize)]
struct ApprovalDecisionReq {
    decision: ApprovalDecisionKind,
    feedback: Option<String>,
}

async fn h_local_resolve_approval(
    State(st): State<Arc<HttpAppState>>,
    OptionalPeer(peer): OptionalPeer,
    headers: HeaderMap,
    Path(ticket_id): Path<String>,
    Json(req): Json<ApprovalDecisionReq>,
) -> Result<Json<Value>, StatusCode> {
    ensure_local_console_access(&headers, peer, &st, LocalAccessLevel::HumanControlOnly)?;
    let allows = matches!(
        req.decision,
        ApprovalDecisionKind::ApproveOnce | ApprovalDecisionKind::ApproveSession
    );
    if allows && refused_after_own_input(&st, "to allow an action") {
        // The request still waits. A No is always taken.
        return Ok(Json(
            json!({ "ok": false, "refused": "own_input", "ticket_id": ticket_id }),
        ));
    }
    let ok = st.approvals.resolve(
        &ticket_id,
        req.decision,
        req.feedback,
        st.policy.session_grant_ttl_sec(),
    );
    Ok(Json(json!({ "ok": ok, "ticket_id": ticket_id })))
}

#[derive(Deserialize)]
struct UiAuthQuery {
    ticket: Option<String>,
}

#[derive(Deserialize)]
struct UiAuthPayload {
    token: String,
}

fn render_console_auth_bridge(locale: Locale, console_token: &str) -> Response {
    let html = web::auth_bridge_page(locale, console_token);
    let mut resp = Html(html).into_response();
    resp.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    resp
}

async fn h_ui_auth_get(
    State(st): State<Arc<HttpAppState>>,
    OptionalPeer(peer): OptionalPeer,
    headers: HeaderMap,
    Query(q): Query<UiAuthQuery>,
) -> Result<Response, StatusCode> {
    ensure_local_console_access(&headers, peer, &st, LocalAccessLevel::PublicLoopback)?;
    let Some(ticket) = q.ticket.as_deref() else {
        return Err(StatusCode::FORBIDDEN);
    };
    if !st.runtime.consume_console_boot_ticket(ticket) {
        return Err(StatusCode::FORBIDDEN);
    }
    // Store the ephemeral in-memory console token strictly in origin-isolated `sessionStorage`
    // (NEVER in cookies, which browsers share across localhost ports) and replace URL history.
    Ok(render_console_auth_bridge(
        st.runtime.locale(),
        st.runtime.console_token(),
    ))
}

async fn h_ui_auth_post(
    State(st): State<Arc<HttpAppState>>,
    OptionalPeer(peer): OptionalPeer,
    headers: HeaderMap,
    body: axum::body::Bytes,
) -> Result<Response, StatusCode> {
    ensure_local_console_access(&headers, peer, &st, LocalAccessLevel::PublicLoopback)?;
    let is_json = headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(|ct| ct.to_ascii_lowercase().contains("application/json"))
        .unwrap_or(false);
    let parsed: UiAuthPayload = if is_json {
        serde_json::from_slice(&body).map_err(|_| StatusCode::BAD_REQUEST)?
    } else {
        serde_urlencoded::from_bytes(&body)
            .ok()
            .or_else(|| serde_json::from_slice(&body).ok())
            .ok_or(StatusCode::BAD_REQUEST)?
    };
    if !constant_time_eq(
        parsed.token.trim().as_bytes(),
        st.runtime.console_token().as_bytes(),
    ) {
        return Err(StatusCode::FORBIDDEN);
    }
    if is_json {
        let mut resp = (StatusCode::OK, Json(json!({ "ok": true }))).into_response();
        resp.headers_mut()
            .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
        Ok(resp)
    } else {
        Ok(render_console_auth_bridge(
            st.runtime.locale(),
            st.runtime.console_token(),
        ))
    }
}

#[derive(Deserialize)]
struct UiQuery {
    lang: Option<String>,
}

async fn h_ui_dashboard(
    State(st): State<Arc<HttpAppState>>,
    OptionalPeer(peer): OptionalPeer,
    headers: HeaderMap,
    Query(query): Query<UiQuery>,
) -> Result<Html<&'static str>, StatusCode> {
    ensure_local_console_access(&headers, peer, &st, LocalAccessLevel::PublicLoopback)?;
    // Always serve static, token-free console HTML. The frontend reads its ephemeral token
    // strictly from origin-isolated `sessionStorage` and presents it via `X-WinUse-Console-Token`.
    // The page is pre-rendered in the server's resolved UI locale. Its language switcher reads
    // the texts of another language from the page in that language; the choice is kept in the
    // browser (localStorage) and changes nothing here.
    let asked = query.lang.as_deref().and_then(Locale::from_tag);
    Ok(Html(web::console_page(
        asked.unwrap_or_else(|| st.runtime.locale()),
    )))
}

fn parse_basic_auth(headers: &HeaderMap) -> Option<(String, String)> {
    let raw = headers
        .get(header::AUTHORIZATION)?
        .to_str()
        .ok()?
        .strip_prefix("Basic ")?;
    let decoded = B64.decode(raw.trim()).ok()?;
    let text = String::from_utf8(decoded).ok()?;
    let (id, secret) = text.split_once(':')?;
    Some((id.to_string(), secret.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::to_bytes;
    use axum::http::Request;
    use tower::ServiceExt;
    use winuse_common::IsolationMode;
    use winuse_isolation::IsolationManager;
    use winuse_sys::ShellManager;

    /// A client chooses the method name of a request, and an error message can quote it. A
    /// log line once cut such text by bytes: with a multi-byte character across the cut that
    /// panicked, and a release build, which ended on a panic then, exited on one request.
    #[test]
    fn traffic_log_values_are_cut_by_characters_and_cannot_break_the_line() {
        // "rpc=" + "a" puts every "é" (two bytes) across an even byte offset, 160 included.
        let method = format!("a{}", "é".repeat(200));
        let body =
            serde_json::to_vec(&json!({ "jsonrpc": "2.0", "id": 1, "method": method })).unwrap();
        let rpc = describe_rpc(&body);
        assert_eq!(rpc.chars().count(), 160);
        assert!(rpc.starts_with("rpc=aé"));

        // Three-byte and four-byte characters, at every offset around the cut.
        for pad in 0..8 {
            for ch in ["日", "😀"] {
                let method = format!("{}{}", "x".repeat(pad), ch.repeat(200));
                let body = serde_json::to_vec(&json!({ "method": method })).unwrap();
                assert_eq!(describe_rpc(&body).chars().count(), 160);
                let reply = serde_json::to_vec(&json!({
                    "jsonrpc": "2.0", "id": 1,
                    "error": { "code": -32601, "message": format!("Method not found: {method}") }
                }))
                .unwrap();
                assert!(describe_reply(&reply).starts_with(" error=-32601 Method not found: "));
            }
        }

        // Neither a line break nor a blank in a name can start a line or add a field.
        let body = serde_json::to_vec(&json!({
            "method": "tools/call",
            "params": { "name": "x\n2026-01-01T00:00:00Z POST /mcp", "arguments": { "action": "a b\r\nc\u{2028}d" } }
        }))
        .unwrap();
        let rpc = describe_rpc(&body);
        assert!(!rpc.contains(['\n', '\r', ' ', '\u{2028}']), "{rpc:?}");
        assert!(rpc.starts_with("rpc=tools/call:x_2026-01-01T00:00:00Z_POST_/mcp/a_b"));
        let reply =
            serde_json::to_vec(&json!({ "error": { "code": 1, "message": "a\r\nb\u{0}c" } }))
                .unwrap();
        assert_eq!(describe_reply(&reply), " error=1 a  b c");

        // An OAuth refusal names its reason; a 401 of this server names only its code word.
        let reply = serde_json::to_vec(&json!({
            "error": "invalid_grant",
            "error_description": "refresh_token expired\nX"
        }))
        .unwrap();
        assert_eq!(
            describe_reply(&reply),
            " error=invalid_grant refresh_token expired X"
        );
        let reply = serde_json::to_vec(&json!({
            "error": "invalid token",
            "message": "Valid OAuth 2.1 Bearer token required"
        }))
        .unwrap();
        assert_eq!(describe_reply(&reply), " error=invalid_token");

        assert_eq!(log_text("héllo", 2), "hé");
        assert_eq!(log_word("a\tb c", 10), "a_b_c");
        assert_eq!(describe_rpc(b"not json"), "rpc=<not json, 8 bytes>");
    }

    #[test]
    fn unknown_session_ids_are_taken_on_but_ended_ones_stay_refused() {
        let sessions = DashMap::new();
        assert_eq!(
            adopt_unknown_session(&sessions, "abc-123", Some("2025-06-18")),
            Some("2025-06-18")
        );
        assert_eq!(
            validate_existing_session(&sessions, "abc-123"),
            Some("2025-06-18")
        );
        assert_eq!(
            adopt_unknown_session(&sessions, "other", None),
            Some(MCP_PROTOCOL_VERSION)
        );
        assert_eq!(adopt_unknown_session(&sessions, "", None), None);
        assert_eq!(adopt_unknown_session(&sessions, "has space", None), None);
        assert_eq!(adopt_unknown_session(&sessions, "ü", None), None);
        assert_eq!(
            adopt_unknown_session(&sessions, &"a".repeat(129), None),
            None
        );
        sessions.get_mut("abc-123").unwrap().ended = true;
        assert_eq!(validate_existing_session(&sessions, "abc-123"), None);
        assert_eq!(adopt_unknown_session(&sessions, "abc-123", None), None);
    }

    #[tokio::test]
    async fn full_oauth_and_streamable_http_mcp_e2e() {
        let mut cfg = AppConfig::default();
        let tmp = std::env::temp_dir().join(format!("winuse_mcp_e2e_{}", Uuid::new_v4()));
        cfg.data_dir = tmp.to_string_lossy().into_owned();
        cfg.ensure_dirs().unwrap();

        let runtime = RuntimeState::new(IsolationMode::Host);
        let policy = Arc::new(PolicyEngine::from_default());
        let approvals = ApprovalBroker::new(Arc::clone(&runtime));
        let isolation =
            IsolationManager::new(cfg.clone(), Arc::clone(&runtime), Arc::clone(&policy));
        let shell = ShellManager::new();
        let oauth = OAuthServer::new(
            cfg.auth.clone(),
            cfg.oauth_store_path(),
            Arc::clone(&runtime),
        );
        let tools = crate::tools::ToolRegistry::new(
            cfg.clone(),
            Arc::clone(&runtime),
            Arc::clone(&policy),
            Arc::clone(&approvals),
            isolation,
            shell,
        );
        let dispatcher = McpDispatcher::new(tools);
        let console = ConsoleContext::new(crate::SettingsStore::new(&cfg));
        let state = Arc::new(HttpAppState {
            cfg: cfg.clone(),
            runtime: Arc::clone(&runtime),
            policy,
            approvals,
            oauth,
            dispatcher,
            sessions: DashMap::new(),
            tunnel: None,
            console,
        });
        let console_token = state.runtime.console_token().to_string();
        let app = build_http_router(state);
        let local_host = format!("127.0.0.1:{}", cfg.server.port);

        // 1. Unauthenticated /mcp returns 401 with WWW-Authenticate pointing to .ts.net HTTPS metadata
        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/mcp")
                    .header("host", "desktop-test.tail123.ts.net")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        r#"{"jsonrpc":"2.0","id":1,"method":"initialize"}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
        let www = res
            .headers()
            .get(header::WWW_AUTHENTICATE)
            .unwrap()
            .to_str()
            .unwrap();
        assert!(www.contains(
            "https://desktop-test.tail123.ts.net/.well-known/oauth-protected-resource/mcp"
        ));

        // 1b. Unauthenticated empty-body POST /mcp MUST still return 401 + WWW-Authenticate (never 400)
        let empty_probe = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/mcp")
                    .header("host", "desktop-test.tail123.ts.net")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(empty_probe.status(), StatusCode::UNAUTHORIZED);
        assert!(empty_probe.headers().contains_key(header::WWW_AUTHENTICATE));

        // 2. Discovery metadata returns accurate https:// origin across all RFC 9728 / 8414 / OIDC variants
        for path in [
            "/.well-known/oauth-protected-resource/mcp",
            "/mcp/.well-known/oauth-protected-resource",
            "/.well-known/oauth-authorization-server",
            "/mcp/.well-known/oauth-authorization-server",
            "/.well-known/openid-configuration/mcp",
            "/mcp/.well-known/openid-configuration",
        ] {
            let meta_res = app
                .clone()
                .oneshot(
                    Request::builder()
                        .method("GET")
                        .uri(path)
                        .header("host", "desktop-test.tail123.ts.net")
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(
                meta_res.status(),
                StatusCode::OK,
                "failed discovery path: {path}"
            );
            let meta_body: Value =
                serde_json::from_slice(&to_bytes(meta_res.into_body(), 1024 * 64).await.unwrap())
                    .unwrap();
            if path.contains("protected-resource") {
                assert_eq!(
                    meta_body["resource"],
                    "https://desktop-test.tail123.ts.net/mcp"
                );
                // Shown by clients as the name of what they connect to: the product name only.
                assert_eq!(meta_body["resource_name"], "DeskUse");
            } else {
                assert_eq!(meta_body["issuer"], "https://desktop-test.tail123.ts.net");
            }
        }

        // 3. Authenticated initialize + tools/list + SSE accept handling
        let bearer = format!("Bearer {}", cfg.auth.local_bearer_token);
        let init_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/mcp")
                    .header("authorization", &bearer)
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26"}}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(init_res.status(), StatusCode::OK);
        assert!(init_res.headers().contains_key("mcp-session-id"));
        // `serverInfo.name` is what MCP clients list the server under: the product name, without
        // the former "RS" suffix or a slogan. The instructions carry no brand or speed claim.
        let init_json: Value =
            serde_json::from_slice(&to_bytes(init_res.into_body(), 1024 * 64).await.unwrap())
                .unwrap();
        assert_eq!(init_json["result"]["serverInfo"]["name"], "DeskUse");
        assert_eq!(
            init_json["result"]["serverInfo"]["name"],
            crate::protocol::SERVER_INFO_NAME
        );
        let instructions = init_json["result"]["instructions"].as_str().unwrap();
        assert!(instructions.starts_with("Windows 11 computer use, terminal, filesystem"));
        assert!(instructions.contains("Call the unified 'deskuse' tool"));
        assert!(instructions
            .contains("if USER_CONTROL, HUMAN_TAKEOVER, EMERGENCY_STOPPED or POLICY_DENIED"));
        assert!(instructions.contains("After FOCUS_FAILED send no input"));

        let sse_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/mcp")
                    .header("authorization", &bearer)
                    .header("accept", "text/event-stream")
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"jsonrpc":"2.0","id":3,"method":"ping"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(sse_res.status(), StatusCode::OK);
        assert_eq!(
            sse_res
                .headers()
                .get(header::CONTENT_TYPE)
                .unwrap()
                .to_str()
                .unwrap(),
            "text/event-stream"
        );
        let sse_text = String::from_utf8(
            to_bytes(sse_res.into_body(), 1024 * 16)
                .await
                .unwrap()
                .to_vec(),
        )
        .unwrap();
        assert!(sse_text.starts_with("event: message\ndata: "));

        let list_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/mcp")
                    .header("authorization", &bearer)
                    .header("content-type", "application/json")
                    .body(Body::from(
                        r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(list_res.status(), StatusCode::OK);
        let list_json: Value =
            serde_json::from_slice(&to_bytes(list_res.into_body(), 1024 * 256).await.unwrap())
                .unwrap();
        let tools_arr = list_json["result"]["tools"].as_array().unwrap();
        assert_eq!(
            tools_arr.len(),
            1,
            "default compact_tool_mode should expose 1 unified deskuse tool"
        );
        assert_eq!(tools_arr[0]["name"], "deskuse");

        // 3b. Call unified 'deskuse' tool (status + batch) and backward-compatible 'desktop_status'
        let call_unified = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/mcp")
                    .header("authorization", &bearer)
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"deskuse","arguments":{"action":"status"}}}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(call_unified.status(), StatusCode::OK);
        let unified_json: Value =
            serde_json::from_slice(&to_bytes(call_unified.into_body(), 1024 * 64).await.unwrap())
                .unwrap();
        assert_eq!(unified_json["result"]["isError"], false);

        let call_batch = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/mcp")
                    .header("authorization", &bearer)
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"deskuse","arguments":{"action":"batch","return_screenshot":false,"steps":[{"action":"wait","ms":50}]}}}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(call_batch.status(), StatusCode::OK);
        let batch_json: Value =
            serde_json::from_slice(&to_bytes(call_batch.into_body(), 1024 * 64).await.unwrap())
                .unwrap();
        assert_eq!(batch_json["result"]["isError"], false);

        let call_legacy = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/mcp")
                    .header("authorization", &bearer)
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"desktop_status","arguments":{}}}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(call_legacy.status(), StatusCode::OK);
        let legacy_json: Value =
            serde_json::from_slice(&to_bytes(call_legacy.into_body(), 1024 * 64).await.unwrap())
                .unwrap();
        assert_eq!(legacy_json["result"]["isError"], false);

        // 3c. With approval prompts off (the default), an L3 shell command runs without asking
        let call_shell = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/mcp")
                    .header("authorization", &bearer)
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"deskuse","arguments":{"action":"shell_start","command":"echo winuse_agi_ok","shell":"cmd"}}}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(call_shell.status(), StatusCode::OK);
        let shell_json: Value =
            serde_json::from_slice(&to_bytes(call_shell.into_body(), 1024 * 64).await.unwrap())
                .unwrap();
        assert_eq!(shell_json["result"]["isError"], false);

        // 3d. Full-tools mode exposes all 41 tools (deskuse + 40 fine-grained tools)
        let mut full_cfg = cfg.clone();
        full_cfg.compact_tool_mode = false;
        let full_rt = RuntimeState::new(IsolationMode::Host);
        let full_pol = Arc::new(PolicyEngine::from_default());
        let full_appr = ApprovalBroker::new(Arc::clone(&full_rt));
        let full_iso = IsolationManager::new(
            full_cfg.clone(),
            Arc::clone(&full_rt),
            Arc::clone(&full_pol),
        );
        let full_tools = crate::tools::ToolRegistry::new(
            full_cfg,
            full_rt,
            full_pol,
            full_appr,
            full_iso,
            ShellManager::new(),
        );
        assert!(
            full_tools.definitions().len() >= 41,
            "full mode expected >= 41 tools, got {}",
            full_tools.definitions().len()
        );

        // 4. Cookie-free origin-isolated sessionStorage console auth, single-use boot ticket, language isolation, and security headers (NO CORS, ZERO Set-Cookie)
        // 4a. `GET /ui` MUST ALWAYS return static token-free HTML and ZERO Set-Cookie headers
        let ui_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("GET")
                    .uri("/ui")
                    .header("host", &local_host)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(ui_res.status(), StatusCode::OK);
        assert!(ui_res
            .headers()
            .get(header::ACCESS_CONTROL_ALLOW_ORIGIN)
            .is_none());
        assert!(ui_res.headers().get(header::SET_COOKIE).is_none());
        assert_eq!(
            ui_res.headers().get(header::X_FRAME_OPTIONS).unwrap(),
            "DENY"
        );
        // P0-1: Referrer-Policy MUST be `same-origin` (never `no-referrer`, which breaks OAuth POST)
        assert_eq!(
            ui_res.headers().get(header::REFERRER_POLICY).unwrap(),
            "same-origin"
        );
        let csp = ui_res
            .headers()
            .get(header::CONTENT_SECURITY_POLICY)
            .unwrap()
            .to_str()
            .unwrap();
        assert!(
            csp.contains("blob:"),
            "CSP img-src must allow blob: for header-authenticated frame preview"
        );
        let ui_html = String::from_utf8(
            to_bytes(ui_res.into_body(), 1024 * 512)
                .await
                .unwrap()
                .to_vec(),
        )
        .unwrap();
        assert!(
            !ui_html.contains(&console_token),
            "Static GET /ui must NEVER leak CONSOLE_TOKEN to arbitrary local processes"
        );
        assert!(!ui_html.contains("__WINUSE_CONSOLE_TOKEN__"));

        // 4b. Unauthenticated `GET /api/local/status` -> 403 (prevents scraping pairing code / approval ticket IDs)
        let anon_status = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("GET")
                    .uri("/api/local/status")
                    .header("host", &local_host)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(anon_status.status(), StatusCode::FORBIDDEN);

        // 4c. Single-use tray/startup bootstrap ticket returns a sessionStorage bootstrap bridge with
        //     ZERO Set-Cookie (prevents localhost cross-port cookie leakage); replaying MUST return 403.
        let boot_ticket = runtime.issue_console_boot_ticket();
        let boot_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("GET")
                    .uri(format!("/ui/auth?ticket={boot_ticket}"))
                    .header("host", &local_host)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(boot_res.status(), StatusCode::OK);
        assert!(
            boot_res.headers().get(header::SET_COOKIE).is_none(),
            "GET /ui/auth MUST NEVER emit Set-Cookie"
        );
        let boot_html = String::from_utf8(
            to_bytes(boot_res.into_body(), 1024 * 256)
                .await
                .unwrap()
                .to_vec(),
        )
        .unwrap();
        assert!(boot_html.contains("sessionStorage.setItem('winuse_console_token'"));
        assert!(boot_html.contains(&console_token));
        assert!(boot_html.contains("location.replace('/ui')"));

        let replay_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("GET")
                    .uri(format!("/ui/auth?ticket={boot_ticket}"))
                    .header("host", &local_host)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(replay_res.status(), StatusCode::FORBIDDEN);

        // 4d. JSON POST /ui/auth validates token and returns 200 with ZERO Set-Cookie; wrong token -> 403
        let auth_bad = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/ui/auth")
                    .header("host", &local_host)
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"token":"wrong-token"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(auth_bad.status(), StatusCode::FORBIDDEN);

        let auth_ok = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/ui/auth")
                    .header("host", &local_host)
                    .header("content-type", "application/json")
                    .body(Body::from(
                        serde_json::to_string(&json!({"token": console_token})).unwrap(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(auth_ok.status(), StatusCode::OK);
        assert!(auth_ok.headers().get(header::SET_COOKIE).is_none());

        // 4e. Authenticated `/api/local/status` & `/api/local/autostart` with X-WinUse-Console-Token -> 200
        let status_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("GET")
                    .uri("/api/local/status")
                    .header("host", &local_host)
                    .header("origin", format!("http://{local_host}"))
                    .header("sec-fetch-site", "same-origin")
                    .header("x-winuse-local", "1")
                    .header("x-winuse-console-token", &console_token)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(status_res.status(), StatusCode::OK);
        assert!(status_res
            .headers()
            .get(header::ACCESS_CONTROL_ALLOW_ORIGIN)
            .is_none());
        let status_json: Value =
            serde_json::from_slice(&to_bytes(status_res.into_body(), 1024 * 64).await.unwrap())
                .unwrap();
        assert!(status_json["autostart"].is_object());
        assert_eq!(status_json["autonomous_mode"], true);
        assert_eq!(status_json["compact_tool_mode"], true);
        assert_eq!(status_json["tools_count"], 1);
        // Read-only console fields: version, age of the newest MCP request, grant duration.
        assert_eq!(status_json["version"], env!("CARGO_PKG_VERSION"));
        let last_request = &status_json["last_mcp_request_sec"];
        assert!(last_request.is_null() || last_request.is_u64());
        assert_eq!(status_json["session_grant_ttl_sec"], 600);
        assert!(status_json["require_auth"].is_boolean());
        assert!(status_json["require_pairing_code"].is_boolean());
        // No desktop guards run in this test (as with --no-guards): the console must not be
        // told that the emergency-stop hotkey works.
        assert_eq!(status_json["guards_enabled"], false);
        assert_eq!(status_json["hotkey_registered"], false);
        // The model-facing snapshot does not carry these fields; they are console-only.
        assert!(status_json["runtime"].get("guards_enabled").is_none());
        // What the guard thread reports shows up as it is: unknown, then the result for F12.
        runtime.mark_guards_enabled();
        let fetch_status = || async {
            let res = app
                .clone()
                .oneshot(
                    Request::builder()
                        .method("GET")
                        .uri("/api/local/status")
                        .header("host", &local_host)
                        .header("origin", format!("http://{local_host}"))
                        .header("sec-fetch-site", "same-origin")
                        .header("x-winuse-local", "1")
                        .header("x-winuse-console-token", &console_token)
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(res.status(), StatusCode::OK);
            serde_json::from_slice::<Value>(&to_bytes(res.into_body(), 1024 * 256).await.unwrap())
                .unwrap()
        };
        let pending = fetch_status().await;
        assert_eq!(pending["guards_enabled"], true);
        assert!(pending["hotkey_registered"].is_null());
        let keys = Arc::new(parking_lot::Mutex::new(winuse_common::StopKeys {
            seen_at_work: true,
            ..Default::default()
        }));
        let now = Arc::clone(&keys);
        runtime.install_stop_keys(move || *now.lock());
        let status = fetch_status().await;
        assert_eq!(status["hotkey_registered"], false);
        assert_eq!(status["hotkey_at_work"], true);
        keys.lock().f12 = true;
        assert_eq!(fetch_status().await["hotkey_registered"], true);

        let as_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("GET")
                    .uri("/api/local/autostart")
                    .header("host", &local_host)
                    .header("x-winuse-console-token", &console_token)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(as_res.status(), StatusCode::OK);

        // 5. Security hardening checks (P0-1, P0-6, P1-1, RFC 6750 invalid_token, GET /mcp 405)
        // 5a. DNS rebinding host prefix `localhost.evil.com` -> 403
        let evil_host = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("GET")
                    .uri("/api/local/status")
                    .header("host", "localhost.evil.com")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(evil_host.status(), StatusCode::FORBIDDEN);

        // 5b. Cross-site Origin & Sec-Fetch-Site -> 403
        let cross_origin = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("GET")
                    .uri("/api/local/status")
                    .header("host", &local_host)
                    .header("origin", "https://evil.example")
                    .header("x-winuse-console-token", &console_token)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(cross_origin.status(), StatusCode::FORBIDDEN);

        let cross_sfs = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("GET")
                    .uri("/api/local/status")
                    .header("host", &local_host)
                    .header("sec-fetch-site", "cross-site")
                    .header("x-winuse-console-token", &console_token)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(cross_sfs.status(), StatusCode::FORBIDDEN);

        // 5c. Proxied traffic via Funnel/CF cannot access local API -> 403
        let proxied = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("GET")
                    .uri("/api/local/status")
                    .header("host", &local_host)
                    .header("x-forwarded-host", "desktop.tail123.ts.net")
                    .header("x-winuse-console-token", &console_token)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(proxied.status(), StatusCode::FORBIDDEN);

        // 5d. POST /api/local/control/resume without X-WinUse-Local / X-WinUse-Console-Token -> 403
        let csrf_resume = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/local/control/resume")
                    .header("host", &local_host)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(csrf_resume.status(), StatusCode::FORBIDDEN);

        // Missing ephemeral X-WinUse-Console-Token -> 403
        let no_tok_resume = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/local/control/resume")
                    .header("host", &local_host)
                    .header("origin", format!("http://{local_host}"))
                    .header("sec-fetch-site", "same-origin")
                    .header("x-winuse-local", "1")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(no_tok_resume.status(), StatusCode::FORBIDDEN);

        // Non-loopback peer IP (e.g. LAN client under --host 0.0.0.0) -> 403 even with valid Host & token
        let lan_req = Request::builder()
            .method("POST")
            .uri("/api/local/control/resume")
            .header("host", &local_host)
            .header("origin", format!("http://{local_host}"))
            .header("sec-fetch-site", "same-origin")
            .header("x-winuse-local", "1")
            .header("x-winuse-console-token", &console_token)
            .extension(ConnectInfo(SocketAddr::from(([192, 168, 1, 50], 54321))))
            .body(Body::empty())
            .unwrap();
        let lan_res = app.clone().oneshot(lan_req).await.unwrap();
        assert_eq!(lan_res.status(), StatusCode::FORBIDDEN);

        // Disk-persisted local_bearer_token alone MUST NOT be able to call HumanControlOnly /resume
        let bearer_resume = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/local/control/resume")
                    .header("host", &local_host)
                    .header("authorization", &bearer)
                    .extension(ConnectInfo(SocketAddr::from(([127, 0, 0, 1], 54323))))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(bearer_resume.status(), StatusCode::FORBIDDEN);

        // Missing X-WinUse-Local marker header -> 403 even with valid X-WinUse-Console-Token
        let no_marker_resume = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/local/control/resume")
                    .header("host", &local_host)
                    .header("origin", format!("http://{local_host}"))
                    .header("sec-fetch-site", "same-origin")
                    .header("x-winuse-console-token", &console_token)
                    .extension(ConnectInfo(SocketAddr::from(([127, 0, 0, 1], 54324))))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(no_marker_resume.status(), StatusCode::FORBIDDEN);

        // With valid X-WinUse-Local: 1 + X-WinUse-Console-Token from loopback (zero cookies) -> 200
        let ok_resume = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/local/control/resume")
                    .header("host", &local_host)
                    .header("origin", format!("http://{local_host}"))
                    .header("sec-fetch-site", "same-origin")
                    .header("x-winuse-local", "1")
                    .header("x-winuse-console-token", &console_token)
                    .extension(ConnectInfo(SocketAddr::from(([127, 0, 0, 1], 54322))))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(ok_resume.status(), StatusCode::OK);

        // 5d-2. Streamable HTTP MCP session lifecycle: deleted mcp-session-id -> 404, an
        //       unknown one (as after a restart of the server) is taken on;
        //       negotiated protocol version echoed; invalid JSON-RPC payload -> 400/-32600.
        let init_2025_06 = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/mcp")
                    .header("authorization", &bearer)
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"jsonrpc":"2.0","id":101,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(init_2025_06.status(), StatusCode::OK);
        assert_eq!(
            init_2025_06
                .headers()
                .get("mcp-protocol-version")
                .unwrap()
                .to_str()
                .unwrap(),
            "2025-06-18"
        );
        let sid_06 = init_2025_06
            .headers()
            .get("mcp-session-id")
            .unwrap()
            .to_str()
            .unwrap()
            .to_string();

        let ping_with_sid = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/mcp")
                    .header("authorization", &bearer)
                    .header("mcp-session-id", &sid_06)
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"jsonrpc":"2.0","id":102,"method":"ping"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(ping_with_sid.status(), StatusCode::OK);
        assert_eq!(
            ping_with_sid
                .headers()
                .get("mcp-protocol-version")
                .unwrap()
                .to_str()
                .unwrap(),
            "2025-06-18"
        );

        let del_sid = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("DELETE")
                    .uri("/mcp")
                    .header("authorization", &bearer)
                    .header("mcp-session-id", &sid_06)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(del_sid.status(), StatusCode::NO_CONTENT);

        let after_del = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/mcp")
                    .header("authorization", &bearer)
                    .header("mcp-session-id", &sid_06)
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"jsonrpc":"2.0","id":103,"method":"ping"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(after_del.status(), StatusCode::NOT_FOUND);

        // A session id from before a restart of the server goes on working.
        let from_before_restart = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/mcp")
                    .header("authorization", &bearer)
                    .header("mcp-session-id", "3f0c-from-before-a-restart")
                    .header("mcp-protocol-version", "2025-06-18")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        r#"{"jsonrpc":"2.0","id":104,"method":"tools/list"}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(from_before_restart.status(), StatusCode::OK);
        assert_eq!(
            from_before_restart
                .headers()
                .get("mcp-session-id")
                .unwrap()
                .to_str()
                .unwrap(),
            "3f0c-from-before-a-restart"
        );
        assert_eq!(
            from_before_restart
                .headers()
                .get("mcp-protocol-version")
                .unwrap()
                .to_str()
                .unwrap(),
            "2025-06-18"
        );
        // Without a bearer token an unknown session id gets no further than any other request.
        let unauthenticated = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/mcp")
                    .header("host", "desktop-test.tail123.ts.net")
                    .header("mcp-session-id", "3f0c-from-before-a-restart")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        r#"{"jsonrpc":"2.0","id":105,"method":"tools/list"}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(unauthenticated.status(), StatusCode::UNAUTHORIZED);

        // The traffic log tells what each client asked and got, without arguments or tokens.
        // Every line is appended by a blocking task of its own, so the line of an earlier
        // request can arrive after the line of the last one: wait for all three lines.
        let listed = "POST /mcp rpc=tools/list sid=3f0c-fro(unknown) auth=bearer -> 200";
        let refused = "POST /mcp rpc=<not read, 48 bytes> sid=3f0c-fro(known) auth=none -> 401";
        let ended = "DELETE /mcp  sid=";
        let log_path = tmp.join("logs").join("mcp-http.log");
        let mut log = String::new();
        for _ in 0..125 {
            log = std::fs::read_to_string(&log_path).unwrap_or_default();
            if [listed, refused, ended]
                .iter()
                .all(|line| log.contains(*line))
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(40)).await;
        }
        assert!(log.contains(listed), "{log}");
        // The body of the request without a token was not parsed, only counted.
        assert!(log.contains(refused), "{log}");
        assert!(log.contains(ended), "{log}");
        assert!(!log.contains(&bearer["Bearer ".len()..]));

        // Non-object JSON-RPC body returns 400 + -32600 Invalid Request
        let bad_rpc = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/mcp")
                    .header("authorization", &bearer)
                    .header("content-type", "application/json")
                    .body(Body::from("123"))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(bad_rpc.status(), StatusCode::BAD_REQUEST);
        let bad_rpc_json: Value =
            serde_json::from_slice(&to_bytes(bad_rpc.into_body(), 1024 * 16).await.unwrap())
                .unwrap();
        assert_eq!(bad_rpc_json["error"]["code"], -32600);

        // Notification (missing `id`) on `tools/call` must NOT execute and returns 202 Accepted
        let notif_call = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/mcp")
                    .header("authorization", &bearer)
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"jsonrpc":"2.0","method":"tools/call","params":{"name":"desktop_status","arguments":{}}}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(notif_call.status(), StatusCode::ACCEPTED);

        // Explicit `"id": null` MUST return 400/-32600 instead of silently returning 202
        let null_id_call = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/mcp")
                    .header("authorization", &bearer)
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"jsonrpc":"2.0","id":null,"method":"ping"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(null_id_call.status(), StatusCode::BAD_REQUEST);
        let null_id_json: Value =
            serde_json::from_slice(&to_bytes(null_id_call.into_body(), 1024 * 16).await.unwrap())
                .unwrap();
        assert_eq!(null_id_json["error"]["code"], -32600);

        // `initialize` inside a JSON-RPC batch MUST be rejected with 400/-32600
        let batch_init = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/mcp")
                    .header("authorization", &bearer)
                    .header("content-type", "application/json")
                    .body(Body::from(r#"[{"jsonrpc":"2.0","id":1,"method":"initialize"},{"jsonrpc":"2.0","id":2,"method":"ping"}]"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(batch_init.status(), StatusCode::BAD_REQUEST);
        let batch_init_json: Value =
            serde_json::from_slice(&to_bytes(batch_init.into_body(), 1024 * 16).await.unwrap())
                .unwrap();
        assert_eq!(batch_init_json["error"]["code"], -32600);

        // 5e. Invalid Bearer token returns 401 with RFC 6750 error="invalid_token"
        let bad_tok = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/mcp")
                    .header("host", "desktop-test.tail123.ts.net")
                    .header("authorization", "Bearer wuat_definitely_invalid_token")
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"jsonrpc":"2.0","id":9,"method":"ping"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(bad_tok.status(), StatusCode::UNAUTHORIZED);
        let www_bad = bad_tok
            .headers()
            .get(header::WWW_AUTHENTICATE)
            .unwrap()
            .to_str()
            .unwrap();
        assert!(www_bad.contains(r#"error="invalid_token""#));

        // 5e-2. Disk `local_bearer_token` MUST be rejected over tunneled/proxied or non-loopback requests,
        //       even with the exact valid secret (prevents remote tunnel takeover if leaked locally).
        let tunneled_local_bearer = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/mcp")
                    .header("host", "desktop-test.tail123.ts.net")
                    .header("x-forwarded-host", "desktop-test.tail123.ts.net")
                    .header("authorization", &bearer)
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"jsonrpc":"2.0","id":10,"method":"ping"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(tunneled_local_bearer.status(), StatusCode::UNAUTHORIZED);

        let remote_peer_local_bearer = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/mcp")
                    .header("host", &local_host)
                    .header("authorization", &bearer)
                    .header("content-type", "application/json")
                    .extension(ConnectInfo(SocketAddr::from(([203, 0, 113, 5], 54321))))
                    .body(Body::from(r#"{"jsonrpc":"2.0","id":11,"method":"ping"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(remote_peer_local_bearer.status(), StatusCode::UNAUTHORIZED);

        // 5f. GET /mcp returns 405 Method Not Allowed with Allow header
        let get_mcp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("GET")
                    .uri("/mcp")
                    .header("authorization", &bearer)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(get_mcp.status(), StatusCode::METHOD_NOT_ALLOWED);
        assert!(get_mcp
            .headers()
            .get(header::ALLOW)
            .unwrap()
            .to_str()
            .unwrap()
            .contains("POST"));

        // 5g. GET /oauth/authorize rejects unregistered client / missing PKCE with 400 (no form)
        let bad_auth = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("GET")
                    .uri("/oauth/authorize?response_type=code&client_id=unregistered&redirect_uri=https://evil.example/cb")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(bad_auth.status(), StatusCode::BAD_REQUEST);
        let bad_auth_html = String::from_utf8(
            to_bytes(bad_auth.into_body(), 1024 * 256)
                .await
                .unwrap()
                .to_vec(),
        )
        .unwrap();
        assert!(!bad_auth_html.contains("<form"));

        // Runtime i18n: pages are pre-rendered in the server's resolved UI locale (English unless
        // the CLI resolved another one) and `ui_lang` reports it.
        assert_eq!(status_json["ui_lang"], "en");
        assert!(ui_html.contains(r#"<html lang="en""#));
        assert!(boot_html.contains(r#"<html lang="en""#));
        assert!(ui_html.contains(&format!("<title>{}</title>", Locale::EN.t("title.console"))));
        assert!(boot_html.contains(&format!(
            "<title>{}</title>",
            Locale::EN.t("title.auth_bridge")
        )));

        // Every compiled locale: `/ui`, `/ui/auth`, `/api/local/status` and the OAuth error page
        // follow the server locale, never leak the console token into the static page, and
        // always carry a protected control-window title.
        for loc in Locale::all() {
            runtime.set_locale(loc);
            let fetch_html = |uri: String| {
                let app = app.clone();
                let host = local_host.clone();
                async move {
                    let res = app
                        .oneshot(
                            Request::builder()
                                .method("GET")
                                .uri(uri)
                                .header("host", host)
                                .body(Body::empty())
                                .unwrap(),
                        )
                        .await
                        .unwrap();
                    let status = res.status();
                    assert!(res.headers().get(header::SET_COOKIE).is_none());
                    assert!(res.headers().get(header::CONTENT_SECURITY_POLICY).is_some());
                    let body = to_bytes(res.into_body(), 1024 * 512).await.unwrap();
                    (status, String::from_utf8(body.to_vec()).unwrap())
                }
            };
            let lang_attr = format!("<html lang=\"{}\"", loc.tag());

            // The language switcher reads another language from the page in that language. The
            // server's own language does not change by it, and an unknown one is ignored.
            for other in Locale::all() {
                let (status, html) = fetch_html(format!("/ui?lang={}", other.tag())).await;
                assert_eq!(status, StatusCode::OK);
                assert!(html.contains(&format!("<html lang=\"{}\"", other.tag())));
                assert!(html.contains(&format!("<title>{}</title>", other.t("title.console"))));
                assert!(!html.contains(&console_token));
            }
            let (status, html) = fetch_html("/ui?lang=tlh%22%3E".to_string()).await;
            assert_eq!(status, StatusCode::OK);
            assert!(html.contains(&lang_attr), "{loc}: unknown language");

            let (status, html) = fetch_html("/ui".to_string()).await;
            assert_eq!(status, StatusCode::OK);
            let title = loc.t("title.console");
            assert!(html.contains(&lang_attr), "{loc}: /ui language");
            assert!(html.contains(&format!("<title>{title}</title>")));
            assert!(winuse_common::is_protected_control_window_title(title));
            assert!(html.contains(loc.t("web.btn.takeover")));
            assert!(!html.contains(&console_token));

            let ticket = runtime.issue_console_boot_ticket();
            let (status, html) = fetch_html(format!("/ui/auth?ticket={ticket}")).await;
            assert_eq!(status, StatusCode::OK);
            let title = loc.t("title.auth_bridge");
            assert!(html.contains(&lang_attr), "{loc}: /ui/auth language");
            assert!(html.contains(&format!("<title>{title}</title>")));
            assert!(winuse_common::is_protected_control_window_title(title));
            assert!(html.contains(&console_token));

            let (status, html) = fetch_html(
                "/oauth/authorize?response_type=code&client_id=unregistered&redirect_uri=https://evil.example/cb"
                    .to_string(),
            )
            .await;
            assert_eq!(status, StatusCode::BAD_REQUEST);
            assert!(
                html.contains(&lang_attr),
                "{loc}: OAuth error page language"
            );
            assert!(html.contains(&format!("<title>{}</title>", loc.t("title.oauth_error"))));
            assert!(!html.contains("<form"));

            let status_res = app
                .clone()
                .oneshot(
                    Request::builder()
                        .method("GET")
                        .uri("/api/local/status")
                        .header("host", &local_host)
                        .header("x-winuse-local", "1")
                        .header("x-winuse-console-token", &console_token)
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(status_res.status(), StatusCode::OK);
            let localized_status: Value =
                serde_json::from_slice(&to_bytes(status_res.into_body(), 1024 * 64).await.unwrap())
                    .unwrap();
            assert_eq!(localized_status["ui_lang"], loc.tag());
        }
        runtime.set_locale(Locale::EN);

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
