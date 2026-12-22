use std::net::SocketAddr;
use std::sync::Arc;

use anyhow::Result;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use serde_json::{json, Value};
use winuse_common::{AppConfig, IsolationMode, RuntimeState, WinUseResult};
use winuse_isolation::{
    ActionOutcome, ClickInput, DragInput, HostDriver, IsolationDriver, KeysInput, ScrollInput,
    TypeInput, INPUT_VERSION,
};
use winuse_security::{constant_time_eq, PolicyEngine};

struct GuestState {
    token: String,
    driver: HostDriver,
}

/// The guest agent clicks, types and launches programs for whoever presents its bearer token,
/// so it never runs without one. `guest-agent --token ""` used to start an agent that accepted
/// every request.
fn require_guest_token(token: &str) -> Result<()> {
    if token.trim().is_empty() {
        anyhow::bail!(
            "refusing to start the guest agent without a token: pass --token <secret> or set              isolation.guest_agent_token in config.json (an agent without a token would accept              input-control requests from anyone who can reach its port)"
        );
    }
    Ok(())
}

/// Run lightweight Guest Agent inside Hyper-V VM or Windows Sandbox.
pub async fn run_guest_agent_server(
    cfg: AppConfig,
    host: &str,
    port: u16,
    token: String,
) -> Result<()> {
    require_guest_token(&token)?;
    let runtime = RuntimeState::new(IsolationMode::Host);
    let policy = Arc::new(PolicyEngine::from_default());
    let driver = HostDriver::new(cfg, runtime, policy, IsolationMode::Host);
    let state = Arc::new(GuestState { token, driver });

    let app = Router::new()
        .route(
            "/health",
            get(|| async {
                let about = json!({ "ok": true, "role": "guest_agent", "input": INPUT_VERSION });
                Json(about)
            }),
        )
        .route("/api/list_windows", post(h_list_windows))
        .route("/api/observe", post(h_observe))
        .route("/api/click", post(h_click))
        .route("/api/move", post(h_move))
        .route("/api/type", post(h_type))
        .route("/api/hotkey", post(h_hotkey))
        .route("/api/scroll", post(h_scroll))
        .route("/api/drag", post(h_drag))
        .route("/api/window_control", post(h_window_control))
        .route("/api/launch_app", post(h_launch_app))
        .route("/api/clipboard_read", post(h_clipboard_read))
        .route("/api/clipboard_write", post(h_clipboard_write))
        .with_state(state);

    let addr: SocketAddr = format!("{host}:{port}").parse()?;
    tracing::info!("DeskUse guest agent listening on http://{addr}");
    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, app).await?;
    Ok(())
}

fn check_auth(headers: &HeaderMap, expected: &str) -> Result<(), (StatusCode, Json<Value>)> {
    // An empty expected token authenticates nobody. The server does not start without a token
    // (`require_guest_token`); this is the second line of defense, not an "auth off" switch.
    let ok = !expected.trim().is_empty()
        && headers
            .get("authorization")
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.strip_prefix("Bearer "))
            .is_some_and(|tok| constant_time_eq(tok.as_bytes(), expected.as_bytes()));
    if ok {
        Ok(())
    } else {
        Err((
            StatusCode::UNAUTHORIZED,
            Json(json!({ "error": "unauthorized" })),
        ))
    }
}

async fn h_list_windows(
    State(st): State<Arc<GuestState>>,
    headers: HeaderMap,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    check_auth(&headers, &st.token)?;
    let wins = st.driver.list_windows().await.map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        )
    })?;
    Ok(Json(json!({ "windows": wins })))
}

async fn h_observe(
    State(st): State<Arc<GuestState>>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    check_auth(&headers, &st.token)?;
    let obs = st
        .driver
        .observe(
            body.get("hwnd")
                .and_then(|v| v.as_i64())
                .map(|v| v as isize),
            body.get("monitor_index")
                .and_then(|v| v.as_i64())
                .unwrap_or(0) as i32,
            body.get("include_som")
                .and_then(|v| v.as_bool())
                .unwrap_or(true),
            body.get("include_ocr").and_then(|v| v.as_bool()),
            body.get("draw_grid")
                .and_then(|v| v.as_bool())
                .unwrap_or(false),
        )
        .await
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": e.to_string() })),
            )
        })?;
    let image_b64 = B64.encode(&obs.image_bytes);
    Ok(Json(json!({ "observation": obs, "image_b64": image_b64 })))
}

type Answer = Result<Json<Value>, (StatusCode, Json<Value>)>;

/// The request of an action. Checked after the token, so a caller without one learns nothing.
fn read<T: serde::de::DeserializeOwned>(body: Value) -> Result<T, (StatusCode, Json<Value>)> {
    serde_json::from_value(body).map_err(|e| {
        (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": format!("invalid request: {e}") })),
        )
    })
}

fn answer(done: WinUseResult<ActionOutcome>) -> Answer {
    match done {
        Ok(done) => Ok(Json(json!({ "ok": true, "detail": done.detail }))),
        Err(e) => Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        )),
    }
}

async fn h_click(
    State(st): State<Arc<GuestState>>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Answer {
    check_auth(&headers, &st.token)?;
    let input: ClickInput = read(body)?;
    answer(st.driver.click(&input).await)
}

async fn h_move(
    State(st): State<Arc<GuestState>>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Answer {
    check_auth(&headers, &st.token)?;
    #[derive(serde::Deserialize)]
    struct To {
        x: i32,
        y: i32,
    }
    let to: To = read(body)?;
    answer(st.driver.move_pointer(to.x, to.y).await)
}

async fn h_type(
    State(st): State<Arc<GuestState>>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Answer {
    check_auth(&headers, &st.token)?;
    let input: TypeInput = read(body)?;
    answer(st.driver.type_text(&input).await)
}

async fn h_hotkey(
    State(st): State<Arc<GuestState>>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Answer {
    check_auth(&headers, &st.token)?;
    let input: KeysInput = read(body)?;
    answer(st.driver.hotkey(&input).await)
}

async fn h_scroll(
    State(st): State<Arc<GuestState>>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Answer {
    check_auth(&headers, &st.token)?;
    let input: ScrollInput = read(body)?;
    answer(st.driver.scroll(&input).await)
}

async fn h_drag(
    State(st): State<Arc<GuestState>>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Answer {
    check_auth(&headers, &st.token)?;
    // A server of version 2.1 or older sends the first and the last point only.
    let corner = |name: &str| body[name].as_i64().unwrap_or(0) as i32;
    let ends = [(corner("sx"), corner("sy")), (corner("ex"), corner("ey"))];
    let mut input: DragInput = read(body)?;
    if input.path.is_empty() {
        input.path = ends.to_vec();
    }
    answer(st.driver.drag(&input).await)
}

async fn h_window_control(
    State(st): State<Arc<GuestState>>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    check_auth(&headers, &st.token)?;
    let out = st
        .driver
        .window_control(
            body["hwnd"].as_i64().unwrap_or(0) as isize,
            body["action"].as_str().unwrap_or("focus"),
            body.get("x").and_then(|v| v.as_i64()).map(|v| v as i32),
            body.get("y").and_then(|v| v.as_i64()).map(|v| v as i32),
            body.get("width").and_then(|v| v.as_i64()).map(|v| v as i32),
            body.get("height")
                .and_then(|v| v.as_i64())
                .map(|v| v as i32),
        )
        .await
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": e.to_string() })),
            )
        })?;
    Ok(Json(json!({ "ok": true, "detail": out.detail })))
}

async fn h_launch_app(
    State(st): State<Arc<GuestState>>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    check_auth(&headers, &st.token)?;
    let args: Vec<String> = serde_json::from_value(body["args"].clone()).unwrap_or_default();
    let trackable = body
        .get("trackable_interpreter")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let out = st
        .driver
        .launch_app(body["target"].as_str().unwrap_or(""), &args, trackable)
        .await
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": e.to_string() })),
            )
        })?;
    Ok(Json(json!({ "ok": true, "detail": out.detail })))
}

async fn h_clipboard_read(
    State(st): State<Arc<GuestState>>,
    headers: HeaderMap,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    check_auth(&headers, &st.token)?;
    let text = st.driver.clipboard_read().await.map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        )
    })?;
    Ok(Json(json!({ "text": text })))
}

async fn h_clipboard_write(
    State(st): State<Arc<GuestState>>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    check_auth(&headers, &st.token)?;
    st.driver
        .clipboard_write(body["text"].as_str().unwrap_or(""))
        .await
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": e.to_string() })),
            )
        })?;
    Ok(Json(json!({ "ok": true })))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn headers_with(auth: Option<&str>) -> HeaderMap {
        let mut headers = HeaderMap::new();
        if let Some(value) = auth {
            headers.insert("authorization", value.parse().unwrap());
        }
        headers
    }

    #[test]
    fn empty_expected_token_never_authenticates_a_request() {
        for expected in ["", "   "] {
            for auth in [
                None,
                Some("Bearer "),
                Some("Bearer"),
                Some("Bearer x"),
                Some(""),
            ] {
                let err = check_auth(&headers_with(auth), expected).unwrap_err();
                assert_eq!(
                    err.0,
                    StatusCode::UNAUTHORIZED,
                    "expected={expected:?} auth={auth:?}"
                );
            }
        }
        // A real token still works, and only the exact token does.
        assert!(check_auth(&headers_with(Some("Bearer s3cret-token")), "s3cret-token").is_ok());
        for auth in [
            None,
            Some("Bearer wrong"),
            Some("Bearer "),
            Some("s3cret-token"),
            Some("Basic s3cret-token"),
        ] {
            assert!(
                check_auth(&headers_with(auth), "s3cret-token").is_err(),
                "auth={auth:?}"
            );
        }
    }

    #[tokio::test]
    async fn guest_agent_refuses_to_start_without_a_token() {
        // Port 0 would be an ephemeral port, but the refusal happens before anything is bound.
        for token in [
            "", "  ", "	
",
        ] {
            let err = run_guest_agent_server(AppConfig::default(), "127.0.0.1", 0, token.into())
                .await
                .unwrap_err();
            assert!(
                err.to_string().contains("without a token"),
                "token {token:?}: {err}"
            );
        }
        assert!(require_guest_token("s3cret-token").is_ok());
    }
}
