use std::sync::Arc;

use axum::body::{to_bytes, Body};
use axum::http::{Request, StatusCode};
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use dashmap::DashMap;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tower::ServiceExt;
use uuid::Uuid;
use winuse_common::{AppConfig, IsolationMode, RuntimeState};
use winuse_isolation::IsolationManager;
use winuse_mcp::{
    build_http_router, ConsoleContext, HttpAppState, McpDispatcher, SettingsStore, ToolRegistry,
};
use winuse_security::{ApprovalBroker, OAuthServer, PolicyEngine};
use winuse_sys::ShellManager;

fn make_test_app() -> (
    axum::Router,
    AppConfig,
    Arc<RuntimeState>,
    std::path::PathBuf,
) {
    let tmp = std::env::temp_dir().join(format!("winuse_e2e_full_{}", Uuid::new_v4()));
    let cfg = AppConfig {
        data_dir: tmp.to_string_lossy().into_owned(),
        ..Default::default()
    };
    cfg.ensure_dirs().unwrap();

    let runtime = RuntimeState::new(IsolationMode::Host);
    let policy = Arc::new(PolicyEngine::from_default());
    let approvals = ApprovalBroker::new(Arc::clone(&runtime));
    let isolation = IsolationManager::new(cfg.clone(), Arc::clone(&runtime), Arc::clone(&policy));
    let shell = ShellManager::new();
    let oauth = OAuthServer::new(
        cfg.auth.clone(),
        cfg.oauth_store_path(),
        Arc::clone(&runtime),
    );
    let tools = ToolRegistry::new(
        cfg.clone(),
        Arc::clone(&runtime),
        Arc::clone(&policy),
        Arc::clone(&approvals),
        isolation,
        shell,
    );
    let dispatcher = McpDispatcher::new(tools);
    let state = Arc::new(HttpAppState {
        cfg: cfg.clone(),
        runtime: Arc::clone(&runtime),
        policy,
        approvals,
        oauth,
        dispatcher,
        sessions: DashMap::new(),
        tunnel: None,
        console: ConsoleContext::new(SettingsStore::new(&cfg)),
    });
    (build_http_router(state), cfg, runtime, tmp)
}

async fn call_mcp_tool(
    app: &axum::Router,
    bearer: &str,
    id: u64,
    name: &str,
    args: Value,
) -> Value {
    let body = json!({
        "jsonrpc": "2.0",
        "id": id,
        "method": "tools/call",
        "params": { "name": name, "arguments": args }
    });
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/mcp")
                .header("authorization", format!("Bearer {bearer}"))
                .header("content-type", "application/json")
                .body(Body::from(body.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let bytes = to_bytes(res.into_body(), 1024 * 512).await.unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

#[tokio::test]
async fn end_to_end_oauth_pkce_dcr_then_tool_calls_and_policy_guardrails() {
    let (app, _cfg, runtime, tmp) = make_test_app();

    // 1. Dynamic Client Registration (RFC 7591)
    let reg_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/oauth/register")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({
                        "client_name": "Gemini Ultra E2E",
                        "redirect_uris": ["https://gemini.google.com/oauth/callback"],
                        "token_endpoint_auth_method": "none"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(reg_res.status(), StatusCode::CREATED);
    let reg_json: Value =
        serde_json::from_slice(&to_bytes(reg_res.into_body(), 65536).await.unwrap()).unwrap();
    let client_id = reg_json["client_id"].as_str().unwrap();

    // 2. OAuth Consent GET & POST: Referrer-Policy MUST be same-origin; Origin: null rejected; same-origin succeeds
    let verifier = "gemini_winuse_rs_pkce_verifier_0123456789abcdef";
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    let get_auth_uri = format!(
        "/oauth/authorize?response_type=code&client_id={client_id}&redirect_uri=https%3A%2F%2Fgemini.google.com%2Foauth%2Fcallback&code_challenge={challenge}&code_challenge_method=S256&state=xyz999"
    );
    let get_auth_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("GET")
                .uri(&get_auth_uri)
                .header("host", "desktop-test.tail123.ts.net")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(get_auth_res.status(), StatusCode::OK);
    assert_eq!(
        get_auth_res
            .headers()
            .get("referrer-policy")
            .unwrap()
            .to_str()
            .unwrap(),
        "same-origin"
    );

    let pairing = runtime.current_pairing_code().code;
    let form_body = serde_urlencoded::to_string([
        ("client_id", client_id),
        ("redirect_uri", "https://gemini.google.com/oauth/callback"),
        ("scope", "mcp:desktop mcp:system"),
        ("state", "xyz999"),
        ("code_challenge", &challenge),
        ("code_challenge_method", "S256"),
        ("pairing_code", &pairing),
        ("decision", "approve"),
    ])
    .unwrap();

    // Cross-origin or `Origin: null` submission must be rejected with 403
    let null_origin_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/oauth/authorize")
                .header("host", "desktop-test.tail123.ts.net")
                .header("origin", "null")
                .header("content-type", "application/x-www-form-urlencoded")
                .body(Body::from(form_body.clone()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(null_origin_res.status(), StatusCode::FORBIDDEN);

    // Same-origin submission succeeds with 303 redirect
    let auth_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/oauth/authorize")
                .header("host", "desktop-test.tail123.ts.net")
                .header("origin", "https://desktop-test.tail123.ts.net")
                .header("content-type", "application/x-www-form-urlencoded")
                .body(Body::from(form_body))
                .unwrap(),
        )
        .await
        .unwrap();
    assert!(auth_res.status().is_redirection());
    let location = auth_res
        .headers()
        .get("location")
        .unwrap()
        .to_str()
        .unwrap();
    let redir_url = url::Url::parse(location).unwrap();
    let auth_code = redir_url
        .query_pairs()
        .find(|(k, _)| k == "code")
        .unwrap()
        .1
        .into_owned();

    // 3. Exchange auth_code -> OAuth access_token
    let tok_form = serde_urlencoded::to_string([
        ("grant_type", "authorization_code"),
        ("code", &auth_code),
        ("redirect_uri", "https://gemini.google.com/oauth/callback"),
        ("client_id", client_id),
        ("code_verifier", verifier),
    ])
    .unwrap();
    let tok_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/oauth/token")
                .header("content-type", "application/x-www-form-urlencoded")
                .body(Body::from(tok_form))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(tok_res.status(), StatusCode::OK);
    let tok_json: Value =
        serde_json::from_slice(&to_bytes(tok_res.into_body(), 65536).await.unwrap()).unwrap();
    let access_token = tok_json["access_token"].as_str().unwrap();

    // 4. Execute fs_write -> fs_edit -> fs_search -> doc_excel_write -> doc_excel_read via MCP over OAuth token
    let work_file = tmp.join("sample.rs");
    let w_resp = call_mcp_tool(
        &app,
        access_token,
        10,
        "fs_write",
        json!({ "path": work_file, "content": "fn main() { println!(\"hello old\"); }\n" }),
    )
    .await;
    assert_eq!(w_resp["result"]["isError"], false);

    let e_resp = call_mcp_tool(
        &app,
        access_token,
        11,
        "fs_edit",
        json!({ "path": work_file, "old_text": "hello old", "new_text": "hello RUST_V2" }),
    )
    .await;
    assert_eq!(e_resp["result"]["isError"], false);

    let s_resp = call_mcp_tool(
        &app,
        access_token,
        12,
        "fs_search",
        json!({ "path": tmp, "pattern": "RUST_V2", "file_glob": "*.rs" }),
    )
    .await;
    assert_eq!(s_resp["result"]["isError"], false);
    assert!(s_resp["result"]["content"][0]["text"]
        .as_str()
        .unwrap()
        .contains("RUST_V2"));

    let xlsx_file = tmp.join("kpi.xlsx");
    let xw_resp = call_mcp_tool(
        &app,
        access_token,
        13,
        "doc_excel_write",
        json!({
            "path": xlsx_file,
            "sheet_name": "Metrics",
            "headers": ["Metric", "Ms"],
            "rows": [["Capture", "18.5"], ["Search", "2.1"]]
        }),
    )
    .await;
    assert_eq!(xw_resp["result"]["isError"], false);

    let xr_resp = call_mcp_tool(
        &app,
        access_token,
        14,
        "doc_excel_read",
        json!({ "path": xlsx_file, "sheet": "Metrics" }),
    )
    .await;
    assert_eq!(xr_resp["result"]["isError"], false);
    assert!(xr_resp["result"]["content"][0]["text"]
        .as_str()
        .unwrap()
        .contains("Capture"));

    // 5. Security policy MUST deny destructive shell & protected Windows system writes
    let bad_shell = call_mcp_tool(
        &app,
        access_token,
        15,
        "shell_start",
        json!({ "command": "rm -rf /" }),
    )
    .await;
    assert_eq!(bad_shell["result"]["isError"], true);
    assert!(bad_shell["result"]["content"][0]["text"]
        .as_str()
        .unwrap()
        .contains("POLICY_DENIED"));

    // P0-4: launch_app MUST enforce L4 policy on interpreter args (cannot bypass shell L4)
    let bad_launch = call_mcp_tool(
        &app,
        access_token,
        151,
        "desktop_launch_app",
        json!({ "target": "cmd.exe", "args": ["/c", r"rd /s /q C:\Users"] }),
    )
    .await;
    assert_eq!(bad_launch["result"]["isError"], true);
    assert!(bad_launch["result"]["content"][0]["text"]
        .as_str()
        .unwrap()
        .contains("POLICY_DENIED"));

    let bad_fs = call_mcp_tool(
        &app,
        access_token,
        16,
        "fs_write",
        json!({ "path": r"C:\Windows\System32\nope.txt", "content": "x" }),
    )
    .await;
    assert_eq!(bad_fs["result"]["isError"], true);
    assert!(bad_fs["result"]["content"][0]["text"]
        .as_str()
        .unwrap()
        .contains("POLICY_DENIED"));

    // 6. Human-yield interrupt blocks desktop_click with USER_CONTROL
    {
        let _guard = runtime.enter_control_session().unwrap();
        runtime.notify_physical_human_input("physical mouse movement");
    }
    let blocked_click = call_mcp_tool(
        &app,
        access_token,
        17,
        "desktop_click",
        json!({ "x": 100, "y": 100 }),
    )
    .await;
    assert_eq!(blocked_click["result"]["isError"], true);
    assert!(blocked_click["result"]["content"][0]["text"]
        .as_str()
        .unwrap()
        .contains("USER_CONTROL"));

    // 7. Commit-1 hardening checks: path traversal, bare shell, shell_input policy, emergency stop coverage
    runtime.clear_user_yield();

    let traversal_fs = call_mcp_tool(
        &app,
        access_token,
        18,
        "fs_write",
        json!({ "path": r"C:\Temp\..\Windows\System32\nope.txt", "content": "x" }),
    )
    .await;
    assert_eq!(traversal_fs["result"]["isError"], true);
    assert!(traversal_fs["result"]["content"][0]["text"]
        .as_str()
        .unwrap()
        .contains("POLICY_DENIED"));

    let bare_cmd = call_mcp_tool(
        &app,
        access_token,
        19,
        "shell_start",
        json!({ "command": "cmd", "shell": "cmd" }),
    )
    .await;
    assert_eq!(bare_cmd["result"]["isError"], true);
    assert!(bare_cmd["result"]["content"][0]["text"]
        .as_str()
        .unwrap()
        .contains("POLICY_DENIED"));

    // Interactive shell stdin must pass L4 policy even when sent in chunks
    let long_sh = call_mcp_tool(
        &app,
        access_token,
        20,
        "shell_start",
        json!({
            "command": "Start-Sleep -Seconds 20",
            "shell": "powershell",
            "interactive": true,
            "timeout_ms": 300
        }),
    )
    .await;
    assert_eq!(long_sh["result"]["isError"], false);
    let long_sh_payload: Value =
        serde_json::from_str(long_sh["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    let sid = long_sh_payload["session_id"].as_str().unwrap().to_string();

    let bad_stdin = call_mcp_tool(
        &app,
        access_token,
        21,
        "shell_input",
        json!({ "session_id": sid, "input": "rd /s /q C:\\Users\\victim\r\n" }),
    )
    .await;
    assert_eq!(bad_stdin["result"]["isError"], true);
    assert!(bad_stdin["result"]["content"][0]["text"]
        .as_str()
        .unwrap()
        .contains("POLICY_DENIED"));

    // Chunked stdin bypass attempt: part 1 harmless, part 2 completes destructive line
    let chunk1 = call_mcp_tool(
        &app,
        access_token,
        210,
        "shell_input",
        json!({ "session_id": sid, "input": "rd /s /q " }),
    )
    .await;
    assert_eq!(chunk1["result"]["isError"], false);
    let chunk2 = call_mcp_tool(
        &app,
        access_token,
        211,
        "shell_input",
        json!({ "session_id": sid, "input": "C:\\Users\\victim\r\n" }),
    )
    .await;
    assert_eq!(chunk2["result"]["isError"], true);
    assert!(chunk2["result"]["content"][0]["text"]
        .as_str()
        .unwrap()
        .contains("POLICY_DENIED"));

    // Trigger emergency stop: kills background shell and blocks ALL tools except desktop_status
    runtime.trigger_emergency_stop("e2e emergency stop test");

    for (req_id, tool_name, tool_args) in [
        (22, "shell_read", json!({ "session_id": sid })),
        (221, "sys_list_processes", json!({})),
        (23, "shell_start", json!({ "command": "Write-Output ok" })),
        (
            24,
            "fs_write",
            json!({ "path": tmp.join("blocked.txt"), "content": "x" }),
        ),
        (
            25,
            "desktop_window_control",
            json!({ "action": "unlock_target" }),
        ),
        (
            26,
            "desktop_clipboard",
            json!({ "action": "write", "text": "hi" }),
        ),
        (261, "desktop_clipboard", json!({ "action": "read" })),
        (27, "desktop_observe", json!({ "target_window": "Notepad" })),
        (271, "desktop_observe", json!({})),
        (272, "fs_read", json!({ "path": work_file })),
        (
            28,
            "winuse",
            json!({ "action": "focus_window", "target_window": "Notepad" }),
        ),
    ] {
        let resp = call_mcp_tool(&app, access_token, req_id, tool_name, tool_args).await;
        assert_eq!(
            resp["result"]["isError"], true,
            "tool {tool_name} must fail under emergency stop"
        );
        assert!(
            resp["result"]["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains("EMERGENCY_STOPPED"),
            "tool {tool_name} expected EMERGENCY_STOPPED, got {}",
            resp["result"]["content"][0]["text"]
        );
    }

    // Read-only status must still succeed under emergency stop
    let status_ok = call_mcp_tool(&app, access_token, 29, "desktop_status", json!({})).await;
    assert_eq!(status_ok["result"]["isError"], false);

    // After resetting emergency stop, verify the background shell was indeed killed during E-stop
    runtime.reset_emergency_stop();
    let mut stopped = false;
    for _ in 0..40 {
        let sh_after_stop = call_mcp_tool(
            &app,
            access_token,
            30,
            "shell_read",
            json!({ "session_id": sid }),
        )
        .await;
        assert_eq!(sh_after_stop["result"]["isError"], false);
        let sh_after_payload: Value = serde_json::from_str(
            sh_after_stop["result"]["content"][0]["text"]
                .as_str()
                .unwrap(),
        )
        .unwrap();
        if sh_after_payload["running"] == false {
            stopped = true;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(75)).await;
    }
    assert!(
        stopped,
        "emergency stop must terminate running background shell sessions"
    );

    let _ = std::fs::remove_dir_all(&tmp);
}

#[tokio::test]
async fn oauth_http_rate_limit_and_xff_last_hop_e2e() {
    let (app, _cfg, runtime, tmp) = make_test_app();

    let reg_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/oauth/register")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({
                        "client_name": "BruteTest",
                        "redirect_uris": ["https://gemini.google.com/oauth/callback"],
                        "token_endpoint_auth_method": "none"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(reg_res.status(), StatusCode::CREATED);
    let reg_json: Value =
        serde_json::from_slice(&to_bytes(reg_res.into_body(), 65536).await.unwrap()).unwrap();
    let client_id = reg_json["client_id"].as_str().unwrap();

    let verifier = "brute_force_test_pkce_verifier_0123456789abcdef";
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    let initial_code = runtime.current_pairing_code().code;
    let bad_code = if initial_code == "111111" {
        "222222"
    } else {
        "111111"
    };

    let form_body = serde_urlencoded::to_string([
        ("client_id", client_id),
        ("redirect_uri", "https://gemini.google.com/oauth/callback"),
        ("scope", "mcp:desktop"),
        ("state", "st1"),
        ("code_challenge", &challenge),
        ("code_challenge_method", "S256"),
        ("pairing_code", bad_code),
        ("decision", "approve"),
    ])
    .unwrap();

    // Attempt 1 with spoofed leading XFF but same last hop -> 400
    let r1 = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/oauth/authorize")
                .header("content-type", "application/x-www-form-urlencoded")
                .header("x-forwarded-for", "1.1.1.1, 198.51.100.77")
                .body(Body::from(form_body.clone()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(r1.status(), StatusCode::BAD_REQUEST);

    // Attempt 2 changing ONLY spoofed leading IP while last hop is identical -> 429 + Retry-After!
    let r2 = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/oauth/authorize")
                .header("content-type", "application/x-www-form-urlencoded")
                .header("x-forwarded-for", "2.2.2.2, 198.51.100.77")
                .body(Body::from(form_body.clone()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(r2.status(), StatusCode::TOO_MANY_REQUESTS);
    assert!(r2.headers().contains_key("retry-after"));

    // Attempt 3 with the SAME client_id from a DIFFERENT last-hop IP -> still 429 via `cid:` bucket!
    let r3_same_cid = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/oauth/authorize")
                .header("content-type", "application/x-www-form-urlencoded")
                .header("x-forwarded-for", "198.51.100.78")
                .body(Body::from(form_body.clone()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(r3_same_cid.status(), StatusCode::TOO_MANY_REQUESTS);
    assert!(r3_same_cid.headers().contains_key("retry-after"));

    // 4 more attempts from different last-hop IPs AND fresh client_ids reach 5 global failures and rotate pairing code
    for (idx, last_ip) in [
        "198.51.100.79",
        "198.51.100.80",
        "198.51.100.81",
        "198.51.100.82",
    ]
    .iter()
    .enumerate()
    {
        let fresh_reg = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/oauth/register")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({
                            "client_name": format!("BruteTest-{idx}"),
                            "redirect_uris": ["https://gemini.google.com/oauth/callback"],
                            "token_endpoint_auth_method": "none"
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(fresh_reg.status(), StatusCode::CREATED);
        let fresh_json: Value =
            serde_json::from_slice(&to_bytes(fresh_reg.into_body(), 65536).await.unwrap()).unwrap();
        let fresh_cid = fresh_json["client_id"].as_str().unwrap();
        let fresh_body = serde_urlencoded::to_string([
            ("client_id", fresh_cid),
            ("redirect_uri", "https://gemini.google.com/oauth/callback"),
            ("scope", "mcp:desktop"),
            ("state", "st1"),
            ("code_challenge", &challenge),
            ("code_challenge_method", "S256"),
            ("pairing_code", bad_code),
            ("decision", "approve"),
        ])
        .unwrap();
        let r = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/oauth/authorize")
                    .header("content-type", "application/x-www-form-urlencoded")
                    .header("x-forwarded-for", *last_ip)
                    .body(Body::from(fresh_body))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(r.status(), StatusCode::BAD_REQUEST);
    }
    assert!(!runtime.verify_pairing_code(&initial_code));

    let _ = std::fs::remove_dir_all(&tmp);
}
