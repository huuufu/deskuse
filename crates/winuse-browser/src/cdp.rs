use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio_tungstenite::tungstenite::Message;
use winuse_common::{is_protected_control_window_title, WinUseError, WinUseResult};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChromeTab {
    pub id: String,
    pub title: String,
    pub url: String,
    #[serde(rename = "type")]
    pub target_type: String,
    /// DevTools WebSocket endpoint of the tab. Whoever holds this URL can drive the tab, so it
    /// is read from Chrome for internal use and never written out again: a serialized
    /// `ChromeTab` (tool results, logs) does not contain it.
    #[serde(rename = "webSocketDebuggerUrl", default, skip_serializing)]
    pub ws_url: Option<String>,
}

/// Returns true iff `parsed` targets a loopback or unspecified local address
/// (`127.0.0.0/8`, `0.0.0.0`, `localhost`, `localhost.`, `*.localhost`, `::1`, `::`, `::ffff:127.x.x.x`).
pub fn is_loopback_parsed_url(parsed: &url::Url) -> bool {
    match parsed.host() {
        Some(url::Host::Ipv4(ip)) => ip.is_loopback() || ip.is_unspecified(),
        Some(url::Host::Ipv6(ip)) => {
            ip.is_loopback()
                || ip.is_unspecified()
                || ip
                    .to_ipv4_mapped()
                    .is_some_and(|v4| v4.is_loopback() || v4.is_unspecified())
        }
        Some(url::Host::Domain(domain)) => {
            let norm = domain.trim_end_matches('.').to_ascii_lowercase();
            norm == "localhost" || norm.ends_with(".localhost")
        }
        None => false,
    }
}

/// True for an address of this PC itself: loopback (`127.0.0.0/8`, `::1`), unspecified
/// (`0.0.0.0`, `::`) and their IPv4-mapped IPv6 forms.
pub fn is_loopback_ip(ip: std::net::IpAddr) -> bool {
    match ip {
        std::net::IpAddr::V4(v4) => v4.is_loopback() || v4.is_unspecified(),
        std::net::IpAddr::V6(v6) => {
            v6.is_loopback()
                || v6.is_unspecified()
                || v6
                    .to_ipv4_mapped()
                    .is_some_and(|v4| v4.is_loopback() || v4.is_unspecified())
        }
    }
}

/// Does the host of an http(s) URL, when it is a DNS name, resolve to this PC?
///
/// `is_loopback_parsed_url` judges the text of the host, so a public name that points at
/// 127.0.0.1 passes it as an ordinary web address. This asks the system resolver, for at
/// most `timeout`. `Some(true)`: at least one of the name's addresses is a loopback or
/// unspecified address. `Some(false)`: it resolved and none is. `None`: the URL has no DNS
/// name (an IP literal is judged by its text), or the name did not resolve in time.
///
/// `example.com`, `example.net`, `example.org` and their subdomains are not looked up. IANA
/// holds these three names for documentation (RFC 2606), so nobody else can point them at
/// this PC in public DNS, and examples and tests that use them stay off the network. A hosts
/// file or a local resolver of this PC can still map them to a loopback address; such an
/// entry is then rated by the text of the host, as before. Other special-use names (`.test`,
/// `.example`, `.invalid`, `.localhost`) ARE looked up: local setups commonly map `.test`
/// names to 127.0.0.1.
pub async fn url_host_resolves_to_this_pc(raw: &str, timeout: Duration) -> Option<bool> {
    let parsed = url::Url::parse(raw.trim()).ok()?;
    let Some(url::Host::Domain(domain)) = parsed.host() else {
        return None;
    };
    if is_reserved_example_domain(domain) {
        return None;
    }
    let port = parsed.port_or_known_default().unwrap_or(80);
    let lookup = tokio::net::lookup_host((domain.to_string(), port));
    let addrs = tokio::time::timeout(timeout, lookup).await.ok()?.ok()?;
    Some(addrs.into_iter().any(|addr| is_loopback_ip(addr.ip())))
}

pub(crate) fn is_reserved_example_domain(domain: &str) -> bool {
    let name = domain.trim_end_matches('.').to_ascii_lowercase();
    ["example.com", "example.net", "example.org"]
        .iter()
        .any(|reserved| name == *reserved || name.ends_with(&format!(".{reserved}")))
}

/// Only `http://` and `https://` URLs are permitted for browser navigation / scraping.
/// Strictly blocks `javascript:`, `data:`, `file:`, `chrome:`, `chrome-extension:`, `about:`, etc.
pub fn is_allowed_browser_url(raw: &str) -> bool {
    let trimmed = raw.trim();
    let Ok(parsed) = url::Url::parse(trimmed) else {
        return false;
    };
    matches!(parsed.scheme(), "http" | "https")
}

/// Returns true if `raw` points to the local WinUse control console, local control API, or OAuth
/// endpoints (including any path on `protected_port` on any loopback variant).
pub fn is_protected_control_tab_url(raw: &str, protected_port: Option<u16>) -> bool {
    let trimmed = raw.trim();
    let lower = trimmed.to_ascii_lowercase();
    if lower.contains("/api/local/") {
        return true;
    }
    if let Ok(parsed) = url::Url::parse(trimmed) {
        if is_loopback_parsed_url(&parsed) {
            if let Some(port) = protected_port.filter(|&p| p > 0) {
                if parsed.port_or_known_default() == Some(port) {
                    return true;
                }
            }
            let path = parsed.path().to_ascii_lowercase();
            if path == "/ui"
                || path.starts_with("/ui/")
                || path == "/api/local"
                || path.starts_with("/api/local/")
                || path == "/oauth"
                || path.starts_with("/oauth/")
            {
                return true;
            }
        }
    }
    false
}

/// Returns true if a Chrome tab is displaying DeskUse's control center, auth bootstrap page,
/// local control API, or OAuth consent screen (by URL or localized title).
pub fn is_protected_chrome_tab(tab: &ChromeTab, protected_port: Option<u16>) -> bool {
    is_protected_control_tab_url(&tab.url, protected_port)
        || is_protected_control_window_title(&tab.title)
}

/// Signed-in Chrome collaboration client via standard Chrome DevTools Protocol (CDP).
pub struct ChromeCdpClient {
    base_url: String,
    protected_port: Option<u16>,
    http: reqwest::Client,
}

impl ChromeCdpClient {
    pub fn new(base_url: impl Into<String>) -> Self {
        Self::with_protected_port(base_url, 0)
    }

    pub fn with_protected_port(base_url: impl Into<String>, protected_port: u16) -> Self {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(10))
            .build()
            .unwrap_or_default();
        Self {
            base_url: base_url.into().trim_end_matches('/').to_string(),
            protected_port: (protected_port > 0).then_some(protected_port),
            http,
        }
    }

    async fn list_tabs_raw(&self) -> WinUseResult<Vec<ChromeTab>> {
        let url = format!("{}/json/list", self.base_url);
        let resp = self.http.get(&url).send().await.map_err(|e| {
            WinUseError::Internal(format!(
                "Chrome CDP unreachable at {} (launch Chrome with --remote-debugging-port=9222): {e}",
                self.base_url
            ))
        })?;
        let tabs: Vec<ChromeTab> = resp
            .json()
            .await
            .map_err(|e| WinUseError::Internal(format!("invalid CDP tab JSON: {e}")))?;
        Ok(tabs
            .into_iter()
            .filter(|t| t.target_type == "page")
            .collect())
    }

    /// List open page tabs from a running Chrome instance with `--remote-debugging-port`,
    /// excluding DeskUse's own control console and OAuth consent tabs.
    pub async fn list_tabs(&self) -> WinUseResult<Vec<ChromeTab>> {
        let tabs = self.list_tabs_raw().await?;
        Ok(tabs
            .into_iter()
            .filter(|t| !is_protected_chrome_tab(t, self.protected_port))
            .collect())
    }

    /// Open a new tab at `target_url` inside the user's running Chrome session.
    pub async fn open_tab(&self, target_url: &str) -> WinUseResult<ChromeTab> {
        let trimmed = target_url.trim();
        if !is_allowed_browser_url(trimmed) {
            return Err(WinUseError::PolicyDenied(
                "Only http:// and https:// URLs are allowed for Chrome navigation.".into(),
            ));
        }
        if is_protected_control_tab_url(trimmed, self.protected_port) {
            return Err(WinUseError::PolicyDenied(
                "Opening DeskUse local control console/API/OAuth URLs via Chrome CDP is forbidden."
                    .into(),
            ));
        }
        let encoded = url::form_urlencoded::byte_serialize(trimmed.as_bytes()).collect::<String>();
        let url = format!("{}/json/new?{encoded}", self.base_url);
        let resp = self.http.put(&url).send().await.map_err(|e| {
            WinUseError::Internal(format!("CDP open_tab failed at {}: {e}", self.base_url))
        })?;
        let tab: ChromeTab = resp
            .json()
            .await
            .map_err(|e| WinUseError::Internal(format!("invalid CDP new tab JSON: {e}")))?;
        Ok(tab)
    }

    /// Close a Chrome tab by target ID (fail-closed: refuses closing if tab list cannot be
    /// inspected or if the target tab is a protected control/OAuth surface).
    pub async fn close_tab(&self, tab_id: &str) -> WinUseResult<bool> {
        let tabs = self.list_tabs_raw().await?;
        if let Some(target) = tabs.iter().find(|t| t.id == tab_id) {
            if is_protected_chrome_tab(target, self.protected_port) {
                return Err(WinUseError::PolicyDenied(
                    "Closing protected DeskUse control console or OAuth tab via CDP is forbidden."
                        .into(),
                ));
            }
        }
        let url = format!("{}/json/close/{tab_id}", self.base_url);
        let resp = self
            .http
            .get(&url)
            .send()
            .await
            .map_err(|e| WinUseError::Internal(format!("CDP close_tab failed: {e}")))?;
        Ok(resp.status().is_success())
    }

    /// Send a single CDP command over WebSocket to the selected tab (or first non-protected tab).
    pub async fn cdp_command(
        &self,
        tab_id: Option<&str>,
        method: &str,
        params: Value,
    ) -> WinUseResult<Value> {
        let tabs = self.list_tabs_raw().await?;
        let tab = match tab_id {
            Some(id) => {
                let found = tabs.into_iter().find(|t| t.id == id).ok_or_else(|| {
                    WinUseError::InvalidParams(format!("Chrome tab '{id}' not found"))
                })?;
                if is_protected_chrome_tab(&found, self.protected_port) {
                    return Err(WinUseError::PolicyDenied(
                        "Automated CDP access to DeskUse control console or OAuth tabs is forbidden."
                            .into(),
                    ));
                }
                found
            }
            None => {
                let had_any = !tabs.is_empty();
                tabs.into_iter()
                    .find(|t| !is_protected_chrome_tab(t, self.protected_port))
                    .ok_or_else(|| {
                        if had_any {
                            WinUseError::PolicyDenied(
                                "Only protected DeskUse control/OAuth tabs are open; refusing CDP command."
                                    .into(),
                            )
                        } else {
                            WinUseError::Internal("no open Chrome page tabs found".into())
                        }
                    })?
            }
        };
        let ws_url = tab.ws_url.ok_or_else(|| {
            WinUseError::Internal("selected Chrome tab has no webSocketDebuggerUrl".into())
        })?;

        let (mut ws, _) = tokio_tungstenite::connect_async(&ws_url)
            .await
            .map_err(|e| WinUseError::Internal(format!("CDP WebSocket connect failed: {e}")))?;

        let payload = json!({
            "id": 1,
            "method": method,
            "params": params,
        });
        ws.send(Message::Text(payload.to_string().into()))
            .await
            .map_err(|e| WinUseError::Internal(format!("CDP WebSocket send failed: {e}")))?;

        let deadline = tokio::time::sleep(Duration::from_secs(10));
        tokio::pin!(deadline);

        loop {
            tokio::select! {
                _ = &mut deadline => {
                    return Err(WinUseError::Timeout(format!("CDP command '{method}' timed out")));
                }
                msg = ws.next() => {
                    match msg {
                        Some(Ok(Message::Text(text))) => {
                            if let Ok(val) = serde_json::from_str::<Value>(&text) {
                                if val.get("id").and_then(|v| v.as_u64()) == Some(1) {
                                    if let Some(err) = val.get("error") {
                                        return Err(WinUseError::Internal(format!("CDP error: {err}")));
                                    }
                                    return Ok(val.get("result").cloned().unwrap_or(Value::Null));
                                }
                            }
                        }
                        Some(Ok(_)) => continue,
                        Some(Err(e)) => return Err(WinUseError::Internal(format!("CDP WS read error: {e}"))),
                        None => return Err(WinUseError::Internal("CDP WebSocket closed unexpectedly".into())),
                    }
                }
            }
        }
    }

    pub async fn navigate(&self, tab_id: Option<&str>, url: &str) -> WinUseResult<Value> {
        let trimmed = url.trim();
        if !is_allowed_browser_url(trimmed) {
            return Err(WinUseError::PolicyDenied(
                "Only http:// and https:// URLs are allowed for Chrome navigation.".into(),
            ));
        }
        if is_protected_control_tab_url(trimmed, self.protected_port) {
            return Err(WinUseError::PolicyDenied(
                "Navigating Chrome to DeskUse local control console/API/OAuth URLs is forbidden."
                    .into(),
            ));
        }
        self.cdp_command(tab_id, "Page.navigate", json!({ "url": trimmed }))
            .await
    }

    pub async fn eval_js(&self, tab_id: Option<&str>, expression: &str) -> WinUseResult<Value> {
        let res = self
            .cdp_command(
                tab_id,
                "Runtime.evaluate",
                json!({
                    "expression": expression,
                    "returnByValue": true,
                    "awaitPromise": true
                }),
            )
            .await?;
        Ok(res.pointer("/result/value").cloned().unwrap_or(res))
    }

    /// Read structured DOM text + interactive links/buttons from a signed-in tab without pixels.
    pub async fn read_dom_snapshot(
        &self,
        tab_id: Option<&str>,
        max_chars: usize,
    ) -> WinUseResult<Value> {
        let js = format!(
            r#"(() => {{
                const title = document.title || '';
                const url = location.href;
                const text = (document.body ? document.body.innerText : '').slice(0, {max_chars});
                const interactive = Array.from(document.querySelectorAll('a,button,input,textarea,select,[role=button]'))
                    .slice(0, 80)
                    .map((el, i) => ({{
                        idx: i + 1,
                        tag: el.tagName.toLowerCase(),
                        text: (el.type === 'password'
                            ? '[PASSWORD]'
                            : (el.innerText || el.value || el.getAttribute('aria-label') || el.placeholder || ''))
                            .trim()
                            .slice(0, 80),
                        href: el.href || undefined
                    }}));
                return {{ title, url, text, interactive }};
            }})()"#
        );
        self.eval_js(tab_id, &js).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use winuse_common::{Locale, PROTECTED_TITLE_KEYS};

    #[test]
    fn rejects_non_http_schemes_and_detects_protected_control_tabs() {
        assert!(is_allowed_browser_url("https://example.com/path"));
        assert!(is_allowed_browser_url("  HTTP://example.com  "));
        for forbidden in [
            "javascript:alert(1)",
            "  JaVaScRiPt:fetch('/api/local/control/resume')",
            "data:text/html,<script>alert(1)</script>",
            "file:///C:/Windows/win.ini",
            "chrome://settings",
            "about:blank",
            "blob:http://127.0.0.1:18765/1234",
        ] {
            assert!(
                !is_allowed_browser_url(forbidden),
                "scheme should be blocked: {forbidden}"
            );
        }

        for protected_url in [
            "http://127.0.0.1:19888/",
            "http://127.0.0.2:19888/ui",
            "http://localhost.:19888/health",
            "http://[::1]:19888/",
            "http://[::ffff:7f00:1]:19888/",
            "http://[::ffff:127.0.0.1]:19888/ui",
            "http://0.0.0.0:19888/",
            "http://127.0.0.1:9999/ui",
            "http://127.0.0.1:9999/oauth/authorize",
            "https://my-pc.ts.net/api/local/status",
        ] {
            assert!(
                is_protected_control_tab_url(protected_url, Some(19888)),
                "expected protected control URL: {protected_url}"
            );
        }
        assert!(!is_protected_control_tab_url(
            "https://example.com/docs",
            Some(19888)
        ));
        assert!(!is_protected_control_tab_url(
            "http://127.0.0.1:3000/app",
            Some(19888)
        ));

        // The control console / OAuth / approval titles of EVERY compiled locale are protected at
        // once: the browser can show any of them, whatever the server's UI locale is.
        for loc in Locale::all() {
            let console_tab = ChromeTab {
                id: "tab_console".into(),
                title: format!("{} - Google Chrome", loc.t("title.console")),
                url: "http://127.0.0.1:19888/ui".into(),
                target_type: "page".into(),
                ws_url: Some("ws://127.0.0.1:9222/devtools/page/1".into()),
            };
            assert!(is_protected_chrome_tab(&console_tab, Some(19888)));

            // Even over a public Funnel domain (URL not protected by itself), every protected
            // title MUST be caught by the title match.
            for key in PROTECTED_TITLE_KEYS {
                let remote_tab = ChromeTab {
                    id: "tab_remote".into(),
                    title: loc.t(key).into(),
                    url: "https://my-host.tail-example.ts.net/oauth/authorize?client_id=abc".into(),
                    target_type: "page".into(),
                    ws_url: Some("ws://127.0.0.1:9222/devtools/page/2".into()),
                };
                assert!(
                    is_protected_chrome_tab(&remote_tab, Some(19888)),
                    "{loc}: tab titled '{}' must be protected",
                    remote_tab.title
                );
            }
        }
        let unrelated_tab = ChromeTab {
            id: "tab_other".into(),
            title: "Example Domain".into(),
            url: "https://my-host.tail-example.ts.net/".into(),
            target_type: "page".into(),
            ws_url: None,
        };
        assert!(!is_protected_chrome_tab(&unrelated_tab, Some(19888)));
    }

    #[test]
    fn serialized_tab_never_contains_the_devtools_websocket_url() {
        let from_chrome = r#"{
            "id": "A1B2",
            "title": "Example",
            "url": "https://example.com/",
            "type": "page",
            "devtoolsFrontendUrl": "/devtools/inspector.html?ws=127.0.0.1:9222/devtools/page/A1B2",
            "webSocketDebuggerUrl": "ws://127.0.0.1:9222/devtools/page/A1B2"
        }"#;
        let tab: ChromeTab = serde_json::from_str(from_chrome).unwrap();
        // Still read for the server's own CDP connection...
        assert_eq!(
            tab.ws_url.as_deref(),
            Some("ws://127.0.0.1:9222/devtools/page/A1B2")
        );
        // ...but never part of anything that is serialized for a client.
        let out = serde_json::to_string(&tab).unwrap();
        assert!(!out.contains("webSocketDebuggerUrl"), "{out}");
        assert!(!out.contains("ws://"), "{out}");
        assert!(!out.contains("devtools"), "{out}");
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&out).unwrap(),
            json!({ "id": "A1B2", "title": "Example", "url": "https://example.com/", "type": "page" })
        );
    }

    #[tokio::test]
    async fn navigate_and_open_tab_block_javascript_and_control_urls_before_cdp_connect() {
        let client = ChromeCdpClient::with_protected_port("http://127.0.0.1:1", 19888);
        let js_err = client
            .navigate(
                None,
                "javascript:fetch('/api/local/control/resume',{method:'POST'})",
            )
            .await
            .unwrap_err();
        assert_eq!(js_err.code(), "POLICY_DENIED");

        let open_err = client
            .open_tab("http://127.0.0.2:19888/ui")
            .await
            .unwrap_err();
        assert_eq!(open_err.code(), "POLICY_DENIED");
    }
}
