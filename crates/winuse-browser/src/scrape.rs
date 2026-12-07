use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use scraper::{Html, Selector};
use serde::{Deserialize, Serialize};
use tokio_tungstenite::tungstenite::http;
use winuse_common::{WinUseError, WinUseResult};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScrapeResult {
    pub url: String,
    pub status: u16,
    pub title: String,
    pub text: String,
    pub links: Vec<ScrapeLink>,
    pub truncated: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScrapeLink {
    pub text: String,
    pub href: String,
}

/// Fast, browserless HTTP web scraper extracting clean readable text and links (inspired by Windows-MCP Scrape).
pub async fn scrape_webpage(url: &str, max_chars: usize) -> WinUseResult<ScrapeResult> {
    let parsed = url::Url::parse(url)
        .map_err(|e| WinUseError::InvalidParams(format!("invalid URL '{url}': {e}")))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(WinUseError::InvalidParams(
            "only http:// and https:// URLs are supported".into(),
        ));
    }

    if crate::cdp::is_loopback_parsed_url(&parsed) {
        return Err(WinUseError::PolicyDenied(
            "Scraping local loopback addresses (including local CDP/control ports) is forbidden."
                .into(),
        ));
    }

    let redirect_policy = reqwest::redirect::Policy::custom(move |attempt| {
        if attempt.previous().len() >= 8 {
            return attempt.error("too many redirects");
        }
        let target = attempt.url();
        if !matches!(target.scheme(), "http" | "https") {
            return attempt.error("redirect to non-http(s) scheme blocked");
        }
        if crate::cdp::is_loopback_parsed_url(target) {
            return attempt.error("redirect to local loopback address blocked");
        }
        attempt.follow()
    });
    // The checks above read the text of the host. A DNS name that resolves to this PC is
    // caught where the connection is made: the resolver below is the one the client
    // connects with, for the first request and for every redirect, so there is no second
    // lookup that could answer differently.
    let refused_local = Arc::new(AtomicBool::new(false));
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .dns_resolver(Arc::new(NoLoopbackResolver {
            refused: Arc::clone(&refused_local),
        }))
        .redirect(redirect_policy)
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) DeskUse/2.0")
        .build()
        .map_err(|e| WinUseError::Internal(format!("HTTP client build failed: {e}")))?;

    let mut resp = client.get(parsed.clone()).send().await.map_err(|e| {
        if refused_local.load(Ordering::Acquire) {
            WinUseError::PolicyDenied(
                "Scraping local loopback addresses is forbidden (the host name resolves to this PC)."
                    .into(),
            )
        } else {
            WinUseError::Internal(format!("HTTP fetch failed: {e}"))
        }
    })?;
    let status = resp.status();
    let final_url = resp.url().to_string();

    // The server decides how much it sends, and within the timeout that can be gigabytes.
    // The body is read up to a fixed size and cut there; the page text is cut to
    // `max_chars` afterwards anyway.
    if resp
        .content_length()
        .is_some_and(|len| len > MAX_SCRAPE_BODY_BYTES as u64 * 8)
    {
        return Err(WinUseError::InvalidParams(format!(
            "the response announces a body far larger than the {MAX_SCRAPE_BODY_BYTES} bytes this tool reads"
        )));
    }
    let headers = resp.headers().clone();
    let mut body: Vec<u8> = Vec::new();
    let mut body_cut = false;
    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| WinUseError::Internal(format!("failed reading response body: {e}")))?
    {
        let room = MAX_SCRAPE_BODY_BYTES - body.len();
        if chunk.len() > room {
            body.extend_from_slice(&chunk[..room]);
            body_cut = true;
            break;
        }
        body.extend_from_slice(&chunk);
    }
    drop(resp);

    // Decode with the HTTP client's own rules (the charset of the Content-Type header).
    let mut rebuilt = http::Response::builder().status(status);
    for (name, value) in headers.iter() {
        rebuilt = rebuilt.header(name, value);
    }
    let rebuilt = rebuilt
        .body(body)
        .map_err(|e| WinUseError::Internal(format!("failed reading response body: {e}")))?;
    let text = reqwest::Response::from(rebuilt)
        .text()
        .await
        .map_err(|e| WinUseError::Internal(format!("failed reading response body: {e}")))?;

    let mut summary = extract_html_summary(&final_url, status.as_u16(), &text, max_chars);
    summary.truncated |= body_cut;
    Ok(summary)
}

/// DNS resolver of the scraper's HTTP client: a name with a loopback or unspecified address
/// among its answers does not resolve at all.
struct NoLoopbackResolver {
    refused: Arc<AtomicBool>,
}

impl reqwest::dns::Resolve for NoLoopbackResolver {
    fn resolve(&self, name: reqwest::dns::Name) -> reqwest::dns::Resolving {
        let refused = Arc::clone(&self.refused);
        Box::pin(async move {
            let host = name.as_str().to_string();
            let addrs: Vec<std::net::SocketAddr> =
                tokio::net::lookup_host((host.as_str(), 0)).await?.collect();
            public_addresses_only(&host, addrs, &refused)
        })
    }
}

/// The addresses a name may be connected to: all of them, unless one is this PC, in which
/// case none (a name is not trusted for its other answers either).
fn public_addresses_only(
    host: &str,
    addrs: Vec<std::net::SocketAddr>,
    refused: &AtomicBool,
) -> Result<reqwest::dns::Addrs, Box<dyn std::error::Error + Send + Sync>> {
    if addrs
        .iter()
        .any(|addr| crate::cdp::is_loopback_ip(addr.ip()))
    {
        refused.store(true, Ordering::Release);
        return Err(format!("'{host}' resolves to a loopback address of this PC").into());
    }
    Ok(Box::new(addrs.into_iter()))
}

/// Most bytes of a response body that `scrape_webpage` reads.
pub const MAX_SCRAPE_BODY_BYTES: usize = 8 * 1024 * 1024;

pub fn extract_html_summary(url: &str, status: u16, html: &str, max_chars: usize) -> ScrapeResult {
    let doc = Html::parse_document(html);
    let title_sel = Selector::parse("title").unwrap();
    let title = doc
        .select(&title_sel)
        .next()
        .map(|el| el.text().collect::<String>().trim().to_string())
        .unwrap_or_default();

    let text_sel = Selector::parse("h1,h2,h3,h4,p,li,td,th,pre,article").unwrap();
    let mut blocks: Vec<String> = Vec::new();
    for el in doc.select(&text_sel) {
        let t = el
            .text()
            .collect::<Vec<_>>()
            .join(" ")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        if t.len() >= 2 && blocks.last().is_none_or(|prev| prev != &t) {
            blocks.push(t);
        }
    }
    let full_text = blocks.join("\n");
    let cap = max_chars.clamp(512, 100_000);
    let truncated = full_text.chars().count() > cap;
    let text: String = full_text.chars().take(cap).collect();

    let link_sel = Selector::parse("a[href]").unwrap();
    let mut links = Vec::new();
    for el in doc.select(&link_sel) {
        if links.len() >= 60 {
            break;
        }
        let href = el.value().attr("href").unwrap_or("").trim();
        let ltxt = el
            .text()
            .collect::<Vec<_>>()
            .join(" ")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        if !href.is_empty() && !href.starts_with("javascript:") && !ltxt.is_empty() {
            links.push(ScrapeLink {
                text: ltxt.chars().take(100).collect(),
                href: href.to_string(),
            });
        }
    }

    ScrapeResult {
        url: url.to_string(),
        status,
        title,
        text,
        links,
        truncated,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_title_text_and_links_cleanly() {
        let html = r#"<html><head><title>WinUse Docs</title></head>
            <body><h1>Welcome</h1><p>Fast Rust MCP.</p><a href="https://example.com">Docs</a></body></html>"#;
        let out = extract_html_summary("https://example.com", 200, html, 4000);
        assert_eq!(out.title, "WinUse Docs");
        assert!(out.text.contains("Fast Rust MCP."));
        assert_eq!(out.links.len(), 1);
        assert_eq!(out.links[0].href, "https://example.com");
    }

    /// Security review S-10: the scraper judged "loopback" by the text of the host, so a DNS
    /// name that points at 127.0.0.1 was fetched. The client's resolver now refuses such a
    /// name at the moment of connecting.
    #[tokio::test]
    async fn names_that_resolve_to_this_pc_are_refused_when_connecting() {
        use reqwest::dns::Resolve;
        let addr = |s: &str| -> std::net::SocketAddr { s.parse().unwrap() };

        // The decision, for answers a resolver can give.
        for answers in [
            vec![addr("127.0.0.1:0")],
            vec![addr("127.8.9.10:0")],
            vec![addr("[::1]:0")],
            vec![addr("0.0.0.0:0")],
            vec![addr("[::ffff:127.0.0.1]:0")],
            // One public and one local answer: refused as a whole.
            vec![addr("93.184.216.34:0"), addr("127.0.0.1:0")],
        ] {
            let refused = AtomicBool::new(false);
            assert!(public_addresses_only("name.example", answers.clone(), &refused).is_err());
            assert!(refused.load(Ordering::Acquire), "{answers:?}");
        }
        let refused = AtomicBool::new(false);
        let ok = public_addresses_only(
            "name.example",
            vec![addr("93.184.216.34:0"), addr("[2606:2800:220:1::1]:0")],
            &refused,
        )
        .unwrap();
        assert_eq!(ok.count(), 2);
        assert!(!refused.load(Ordering::Acquire));

        // The resolver itself, with the one name that resolves without asking any DNS
        // server and that the textual check would have caught anyway.
        let refused = Arc::new(AtomicBool::new(false));
        let resolver = NoLoopbackResolver {
            refused: Arc::clone(&refused),
        };
        let name: reqwest::dns::Name = "localhost".parse().unwrap();
        let err = match resolver.resolve(name).await {
            Ok(_) => panic!("localhost must not resolve for the scraper"),
            Err(e) => e.to_string(),
        };
        assert!(err.contains("loopback address"), "{err}");
        assert!(refused.load(Ordering::Acquire));

        assert_eq!(
            crate::cdp::url_host_resolves_to_this_pc(
                "http://localhost:9222/json/list",
                Duration::from_secs(2)
            )
            .await,
            Some(true)
        );
        // An IP literal has no name to resolve: it is judged by its text elsewhere.
        assert_eq!(
            crate::cdp::url_host_resolves_to_this_pc(
                "http://127.0.0.1:9222/",
                Duration::from_secs(2)
            )
            .await,
            None
        );
        assert_eq!(
            crate::cdp::url_host_resolves_to_this_pc("not a url", Duration::from_secs(2)).await,
            None
        );
        // The three documentation names of RFC 2606 are never looked up.
        for url in [
            "https://example.com/",
            "https://app.example.com/x",
            "http://EXAMPLE.org./",
            "http://a.b.example.net:8080/",
        ] {
            assert_eq!(
                crate::cdp::url_host_resolves_to_this_pc(url, Duration::from_secs(2)).await,
                None,
                "{url}"
            );
        }
        // Names that only look like them, and the special-use names a local setup can map
        // to this PC (`.test`, `.example`), are not exempt.
        for name in [
            "notexample.com",
            "example.com.evil.test",
            "printer.test",
            "docs.example",
            "example.co",
        ] {
            assert!(!crate::cdp::is_reserved_example_domain(name), "{name}");
        }
        for name in [
            "example.com",
            "Example.COM.",
            "app.example.org",
            "x.y.example.net",
        ] {
            assert!(crate::cdp::is_reserved_example_domain(name), "{name}");
        }
    }

    #[tokio::test]
    async fn scrape_blocks_loopback_cdp_and_control_urls() {
        for blocked in [
            "http://127.0.0.1:9222/json/close/abc",
            "http://127.0.0.2:18765/health",
            "http://localhost.:9222/json/list",
            "http://[::1]:18765/ui",
            "http://[::ffff:7f00:1]:9222/json/list",
            "file:///C:/Windows/win.ini",
        ] {
            let err = scrape_webpage(blocked, 1024)
                .await
                .expect_err(&format!("expected scrape_webpage to reject {blocked}"));
            assert!(
                matches!(
                    err,
                    WinUseError::PolicyDenied(_) | WinUseError::InvalidParams(_)
                ),
                "unexpected error for {blocked}: {err:?}"
            );
        }
    }
}
