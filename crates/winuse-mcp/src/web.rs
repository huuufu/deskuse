//! Web surfaces (control console + lock screen, auth bridge, OAuth consent / error pages).
//!
//! Every page is ONE template for all locales, kept as a normal web file under
//! `crates/winuse-mcp/assets/` and embedded with `include_str!`. A page is always a single HTTP
//! response (CSS and JS are inlined), so no extra routes exist and the CSP header is the same
//! for every page. Every page, the consent and error pages included, runs inline script
//! (theme, language switcher), so `script-src 'unsafe-inline'` in that header is what makes
//! the pages work; the protection against injected markup is the escaping described below,
//! not the CSP. Hashes or a nonce per response would restore that second line of defense.
//!
//! Template syntax (HTML files only; included CSS / JS files are inserted verbatim):
//!
//! | Token                       | Output                                                       |
//! |-----------------------------|--------------------------------------------------------------|
//! | `{{include:file}}`          | an asset registered in `include_asset`, verbatim             |
//! | `{{t:key}}`                 | catalog text, HTML-escaped                                   |
//! | `{{rich:key}}`              | catalog text, HTML-escaped, then bare `<strong>` / `<code>`  |
//! | `{{name}}`                  | a value supplied by Rust, HTML-escaped                       |
//! | `{{&name}}`                 | a value supplied by Rust that is already safe for its context |
//! | `{{#flag}}` ... `{{/flag}}` | kept only when the flag is set                               |
//!
//! Markup sugar, expanded when a template is compiled (and re-applied in the browser by
//! `assets/i18n.js` when the visitor switches language):
//!
//! * `<tag data-i18n="key"></tag>`        -> element text
//! * `<tag data-i18n-html="key"></tag>`   -> element text with `<strong>` / `<code>`
//! * `data-i18n-placeholder|alt|title|aria-label="key"` -> that attribute
//!
//! Values every page gets: `lang`, `i18n_json` (raw, script-safe), `docs_base` / `docs_locales` /
//! `docs_url` (the documentation site and its address in the page language), `repo_url` and
//! `favicon_href` (raw, a `data:` URI built here).
//!
//! Look: the colours, type, spacing and radii of every page are the brand tokens in
//! `<repo>/assets/brand/tokens.css`, embedded as they are (`{{include:tokens.css}}`); the logo
//! and the favicon come from the same folder. Nothing is loaded from the network.
//!
//! Security: catalog text and request data are untrusted. Rendering is a single pass over the
//! compiled template; substituted values are never scanned for tokens again, every `{{t:..}}` /
//! `{{name}}` value is HTML-escaped, and the only raw values are JSON produced here with
//! [`script_safe_json`] and the favicon `data:` URI (base64 of a file in this repository).

use std::sync::OnceLock;

use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use regex::Regex;
use winuse_common::{web_catalogs_json, Locale, UiMessage};
use winuse_security::ConsentPageData;

const CONSOLE_HTML: &str = include_str!("../assets/console.html");
const CONSOLE_CSS: &str = include_str!("../assets/console.css");
const CONSOLE_JS: &str = include_str!("../assets/console.js");
const BASE_CSS: &str = include_str!("../assets/base.css");
const PAGE_CSS: &str = include_str!("../assets/page.css");
const ICONS_SVG: &str = include_str!("../assets/icons.svg");
const THEME_JS: &str = include_str!("../assets/theme.js");
const I18N_JS: &str = include_str!("../assets/i18n.js");
const AUTH_BRIDGE_HTML: &str = include_str!("../assets/auth_bridge.html");
const OAUTH_CONSENT_HTML: &str = include_str!("../assets/oauth_consent.html");
const OAUTH_ERROR_HTML: &str = include_str!("../assets/oauth_error.html");

// Brand files, embedded from the repository's brand folder so the app, the docs site and the
// README share one source (see assets/brand/README.md).
const BRAND_TOKENS_CSS: &str = include_str!("../../../assets/brand/tokens.css");
const BRAND_LOCKUP_SVG: &str = include_str!("../../../assets/brand/logo-wordmark-dark.svg");
const BRAND_FAVICON_SVG: &str = include_str!("../../../assets/brand/favicon.svg");

/// Public documentation site: `identity.origin` + `identity.base` + `/` of
/// `website/site.config.mjs` (a test keeps the two in sync). Pages link to it; they never load
/// anything from it.
const DOCS_BASE_URL: &str = "https://huuufu.github.io/deskuse/";
/// Language folders that exist on the docs site (the non-root keys of `locales` in
/// `website/site.config.mjs`). A UI locale without a folder links to the English pages.
const DOCS_SITE_LOCALES: &[&str] = &["zh-cn", "ja"];
/// Source repository (`identity.repo` of `website/site.config.mjs`).
const REPO_URL: &str = "https://github.com/huuufu/deskuse";

fn include_asset(name: &str) -> Option<&'static str> {
    match name {
        "tokens.css" => Some(BRAND_TOKENS_CSS),
        "base.css" => Some(BASE_CSS),
        "console.css" => Some(CONSOLE_CSS),
        "page.css" => Some(PAGE_CSS),
        "icons.svg" => Some(ICONS_SVG),
        "logo.svg" => Some(brand_logo()),
        "theme.js" => Some(THEME_JS),
        "console.js" => Some(CONSOLE_JS),
        "i18n.js" => Some(I18N_JS),
        _ => None,
    }
}

/// The brand lockup as inline SVG for both themes: the dark-background lockup with its comment
/// removed and its wordmark drawn in `currentColor` (the page sets the colour per theme).
fn inline_brand_logo(svg: &str) -> String {
    let mut out = String::with_capacity(svg.len());
    let mut rest = svg;
    while let Some(start) = rest.find("<!--") {
        out.push_str(&rest[..start]);
        rest = match rest[start..].find("-->") {
            Some(end) => &rest[start + end + 3..],
            None => "",
        };
    }
    out.push_str(rest);
    out.replace("<g fill=\"#f1f5f9\">", "<g fill=\"currentColor\">")
        .trim()
        .to_string()
}

fn brand_logo() -> &'static str {
    static SLOT: OnceLock<String> = OnceLock::new();
    SLOT.get_or_init(|| inline_brand_logo(BRAND_LOCKUP_SVG))
}

/// The brand favicon as a `data:` URI (the CSP allows `data:` images; no extra route needed).
fn favicon_href() -> &'static str {
    static SLOT: OnceLock<String> = OnceLock::new();
    SLOT.get_or_init(|| {
        format!(
            "data:image/svg+xml;base64,{}",
            B64.encode(BRAND_FAVICON_SVG.as_bytes())
        )
    })
}

/// Address of the docs site in the language of `locale` (English at the root).
fn docs_url(locale: Locale) -> String {
    let folder = locale.tag().to_ascii_lowercase();
    if DOCS_SITE_LOCALES.contains(&folder.as_str()) {
        format!("{DOCS_BASE_URL}{folder}/")
    } else {
        DOCS_BASE_URL.to_string()
    }
}

/// Escape text for HTML element content and quoted attribute values.
pub fn html_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 8);
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            other => out.push(other),
        }
    }
    out
}

/// Rich catalog text: escape everything, then re-enable only bare `<strong>` and `<code>` tags.
/// Must stay in sync with `rich()` in `assets/i18n.js`.
pub fn rich_text_html(text: &str) -> String {
    html_escape(text)
        .replace("&lt;strong&gt;", "<strong>")
        .replace("&lt;/strong&gt;", "</strong>")
        .replace("&lt;code&gt;", "<code>")
        .replace("&lt;/code&gt;", "</code>")
}

/// Make a JSON document safe to embed inside a `<script>` element: `<`, `>`, `&` and the
/// JavaScript line separators only occur inside JSON strings, so they become `\uXXXX` escapes.
/// The result is still the same JSON value and can never close the script element.
pub fn script_safe_json(json: &str) -> String {
    let mut out = String::with_capacity(json.len() + 16);
    for ch in json.chars() {
        match ch {
            '<' => out.push_str("\\u003c"),
            '>' => out.push_str("\\u003e"),
            '&' => out.push_str("\\u0026"),
            '\u{2028}' => out.push_str("\\u2028"),
            '\u{2029}' => out.push_str("\\u2029"),
            other => out.push(other),
        }
    }
    out
}

#[derive(Debug)]
enum Node {
    Text(String),
    Var { name: String, raw: bool },
    Translate(String),
    Rich(String),
    Section { name: String, body: Vec<Node> },
}

/// Values a page hands to its template.
#[derive(Default)]
struct RenderContext {
    vars: Vec<(&'static str, String)>,
    flags: Vec<&'static str>,
}

impl RenderContext {
    fn var(mut self, name: &'static str, value: impl Into<String>) -> Self {
        self.vars.push((name, value.into()));
        self
    }

    fn flag(mut self, name: &'static str, on: bool) -> Self {
        if on {
            self.flags.push(name);
        }
        self
    }

    fn get(&self, name: &str) -> &str {
        self.vars
            .iter()
            .find(|(var_name, _)| *var_name == name)
            .map(|(_, value)| value.as_str())
            .unwrap_or("")
    }
}

#[derive(Debug)]
struct Template {
    nodes: Vec<Node>,
}

fn is_ident(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

fn is_catalog_key(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'.')
}

/// Expand the `data-i18n*` markup sugar into `{{t:..}}` / `{{rich:..}}` tokens.
fn desugar_i18n_markup(source: &str) -> Result<String, String> {
    static TEXT: OnceLock<Regex> = OnceLock::new();
    static HTML: OnceLock<Regex> = OnceLock::new();
    static ATTR: OnceLock<Regex> = OnceLock::new();
    let text = TEXT.get_or_init(|| {
        Regex::new(r#"data-i18n="([a-z0-9_.]+)"([^<>]*)></"#).expect("static regex")
    });
    let html = HTML.get_or_init(|| {
        Regex::new(r#"data-i18n-html="([a-z0-9_.]+)"([^<>]*)></"#).expect("static regex")
    });
    let attr = ATTR.get_or_init(|| {
        Regex::new(r#"data-i18n-(placeholder|alt|title|aria-label)="([a-z0-9_.]+)""#)
            .expect("static regex")
    });

    let out = text.replace_all(source, r#"data-i18n="$1"$2>{{t:$1}}</"#);
    let out = html.replace_all(&out, r#"data-i18n-html="$1"$2>{{rich:$1}}</"#);
    let out = attr.replace_all(&out, r#"data-i18n-$1="$2" $1="{{t:$2}}""#);

    // An element that carries data-i18n / data-i18n-html must be written empty.
    let marked = out.matches("data-i18n=\"").count() + out.matches("data-i18n-html=\"").count();
    let filled = text.find_iter(source).count() + html.find_iter(source).count();
    if marked != filled {
        return Err(format!(
            "{} element(s) with data-i18n / data-i18n-html are not empty (write <tag data-i18n=\"key\"></tag>)",
            marked - filled
        ));
    }
    Ok(out.into_owned())
}

/// Open sections while compiling: (section name, nodes collected so far). The bottom entry is
/// the document itself and is never popped.
type SectionStack = Vec<(String, Vec<Node>)>;

fn push_node(stack: &mut SectionStack, node: Node) {
    if let Some((_, nodes)) = stack.last_mut() {
        nodes.push(node);
    }
}

impl Template {
    fn compile(source: &str) -> Result<Template, String> {
        let source = desugar_i18n_markup(source)?;
        let mut stack: SectionStack = vec![(String::new(), Vec::new())];
        let mut rest = source.as_str();
        while let Some(open) = rest.find("{{") {
            let (before, after_open) = rest.split_at(open);
            if !before.is_empty() {
                push_node(&mut stack, Node::Text(before.to_string()));
            }
            let after_open = &after_open[2..];
            let close = after_open
                .find("}}")
                .ok_or_else(|| "unterminated '{{' token".to_string())?;
            let token = &after_open[..close];
            rest = &after_open[close + 2..];
            if let Some(file) = token.strip_prefix("include:") {
                let content = include_asset(file).ok_or_else(|| {
                    format!("unknown include '{file}' (register it in include_asset)")
                })?;
                push_node(&mut stack, Node::Text(content.to_string()));
            } else if let Some(key) = token.strip_prefix("t:") {
                if !is_catalog_key(key) {
                    return Err(format!("bad catalog key in token '{token}'"));
                }
                push_node(&mut stack, Node::Translate(key.to_string()));
            } else if let Some(key) = token.strip_prefix("rich:") {
                if !is_catalog_key(key) {
                    return Err(format!("bad catalog key in token '{token}'"));
                }
                push_node(&mut stack, Node::Rich(key.to_string()));
            } else if let Some(name) = token.strip_prefix('#') {
                if !is_ident(name) {
                    return Err(format!("bad section name in token '{token}'"));
                }
                stack.push((name.to_string(), Vec::new()));
            } else if let Some(name) = token.strip_prefix('/') {
                let matches_open = stack.len() >= 2
                    && stack.last().is_some_and(|(open_name, _)| open_name == name);
                if !matches_open {
                    return Err(format!("unbalanced section close token '{token}'"));
                }
                if let Some((name, body)) = stack.pop() {
                    push_node(&mut stack, Node::Section { name, body });
                }
            } else if let Some(name) = token.strip_prefix('&') {
                if !is_ident(name) {
                    return Err(format!("bad variable name in token '{token}'"));
                }
                push_node(
                    &mut stack,
                    Node::Var {
                        name: name.to_string(),
                        raw: true,
                    },
                );
            } else if is_ident(token) {
                push_node(
                    &mut stack,
                    Node::Var {
                        name: token.to_string(),
                        raw: false,
                    },
                );
            } else {
                return Err(format!("unknown template token '{token}'"));
            }
        }
        if !rest.is_empty() {
            push_node(&mut stack, Node::Text(rest.to_string()));
        }
        if stack.len() != 1 {
            let open_name = stack.last().map(|(name, _)| name.as_str()).unwrap_or("");
            return Err(format!("section '{open_name}' is never closed"));
        }
        Ok(Template {
            nodes: stack.pop().map(|(_, nodes)| nodes).unwrap_or_default(),
        })
    }

    fn render(&self, locale: Locale, ctx: &RenderContext) -> String {
        let mut out = String::with_capacity(48 * 1024);
        render_nodes(&self.nodes, locale, ctx, &mut out);
        out
    }
}

fn render_nodes(nodes: &[Node], locale: Locale, ctx: &RenderContext, out: &mut String) {
    for node in nodes {
        match node {
            Node::Text(text) => out.push_str(text),
            Node::Var { name, raw: true } => out.push_str(ctx.get(name)),
            Node::Var { name, raw: false } => out.push_str(&html_escape(ctx.get(name))),
            Node::Translate(key) => out.push_str(&html_escape(translate(locale, key))),
            Node::Rich(key) => out.push_str(&rich_text_html(translate(locale, key))),
            Node::Section { name, body } => {
                if ctx.flags.iter().any(|flag| flag == name) {
                    render_nodes(body, locale, ctx, out);
                }
            }
        }
    }
}

/// Catalog text with the usual fallback chain (locale -> English -> the key itself).
fn translate(locale: Locale, key: &str) -> &str {
    locale
        .lookup(key)
        .or_else(|| Locale::EN.lookup(key))
        .unwrap_or(key)
}

fn compiled(
    slot: &'static OnceLock<Template>,
    source: &'static str,
    name: &str,
) -> &'static Template {
    slot.get_or_init(|| {
        Template::compile(source)
            .unwrap_or_else(|e| panic!("embedded web template {name} is invalid: {e}"))
    })
}

fn console_template() -> &'static Template {
    static SLOT: OnceLock<Template> = OnceLock::new();
    compiled(&SLOT, CONSOLE_HTML, "console.html")
}

fn auth_bridge_template() -> &'static Template {
    static SLOT: OnceLock<Template> = OnceLock::new();
    compiled(&SLOT, AUTH_BRIDGE_HTML, "auth_bridge.html")
}

fn oauth_consent_template() -> &'static Template {
    static SLOT: OnceLock<Template> = OnceLock::new();
    compiled(&SLOT, OAUTH_CONSENT_HTML, "oauth_consent.html")
}

fn oauth_error_template() -> &'static Template {
    static SLOT: OnceLock<Template> = OnceLock::new();
    compiled(&SLOT, OAUTH_ERROR_HTML, "oauth_error.html")
}

/// Context shared by every page: the page language, the catalogs for the language switcher,
/// the documentation and repository links and the favicon.
fn base_context(locale: Locale) -> RenderContext {
    RenderContext::default()
        .var("lang", locale.tag())
        .var("i18n_json", script_safe_json(web_catalogs_json()))
        .var("docs_base", DOCS_BASE_URL)
        .var("docs_locales", DOCS_SITE_LOCALES.join(" "))
        .var("docs_url", docs_url(locale))
        .var("repo_url", REPO_URL)
        .var("favicon_href", favicon_href())
}

/// `data-i18n-texts` payload: the message in every compiled locale (`{}` for English-only
/// diagnostics). Inserted through an escaped `{{name}}` token.
fn message_texts_json(message: &UiMessage) -> String {
    serde_json::to_string(&message.i18n).unwrap_or_else(|_| "{}".to_string())
}

/// The static, token-free control console (with its lock screen), pre-rendered in `locale`.
/// The console token is never part of this page; the script reads it from `sessionStorage`.
pub fn console_page(locale: Locale) -> &'static str {
    static PAGES: OnceLock<Vec<(Locale, String)>> = OnceLock::new();
    let pages = PAGES.get_or_init(|| {
        Locale::all()
            .map(|loc| (loc, console_template().render(loc, &base_context(loc))))
            .collect()
    });
    pages
        .iter()
        .find(|(loc, _)| *loc == locale)
        .or_else(|| pages.first())
        .map(|(_, html)| html.as_str())
        .unwrap_or("")
}

/// One-shot bootstrap page that stores the ephemeral console token in origin-isolated
/// `sessionStorage` and replaces itself with `/ui`. Never sets a cookie.
pub fn auth_bridge_page(locale: Locale, console_token: &str) -> String {
    let token_json = serde_json::to_string(console_token).unwrap_or_else(|_| "\"\"".to_string());
    let ctx = base_context(locale).var("token_json", script_safe_json(&token_json));
    auth_bridge_template().render(locale, &ctx)
}

/// Interactive OAuth consent page. `error` is shown above the form (pairing-code problems are
/// localized, protocol errors are English diagnostics).
pub fn oauth_consent_page(
    locale: Locale,
    data: &ConsentPageData,
    error: Option<&UiMessage>,
) -> String {
    let mut ctx = base_context(locale)
        .var("client_name", data.client_name.as_str())
        .var("client_id", data.client_id.as_str())
        .var("redirect_uri", data.redirect_uri.as_str())
        .var("redirect_host", data.redirect_host.as_str())
        .var("scope", data.scope.as_str())
        .var("state", data.state.as_str())
        .var("code_challenge", data.code_challenge.as_str())
        .var("code_challenge_method", data.code_challenge_method.as_str())
        .var("resource", data.resource.as_str())
        .flag("pairing", data.require_pairing_code)
        .flag("no_pairing", !data.require_pairing_code)
        .flag("error", error.is_some());
    if let Some(message) = error {
        ctx = ctx
            .var("error", message.text.as_str())
            .var("error_texts", message_texts_json(message));
    }
    oauth_consent_template().render(locale, &ctx)
}

/// Non-submittable OAuth error page for authorization requests whose parameters
/// (client_id, redirect_uri, PKCE, response_type) fail validation.
pub fn oauth_error_page(locale: Locale, error: &UiMessage) -> String {
    let ctx = base_context(locale)
        .var("error", error.text.as_str())
        .var("error_texts", message_texts_json(error));
    oauth_error_template().render(locale, &ctx)
}

#[cfg(test)]
mod tests {
    use super::*;
    use winuse_common::{
        is_protected_control_window_title, LocalizedText, PROTECTED_CONTROL_WINDOW_TITLES,
    };

    const HTML_ASSETS: [(&str, &str); 4] = [
        ("console.html", CONSOLE_HTML),
        ("auth_bridge.html", AUTH_BRIDGE_HTML),
        ("oauth_consent.html", OAUTH_CONSENT_HTML),
        ("oauth_error.html", OAUTH_ERROR_HTML),
    ];

    fn sample_consent(require_pairing_code: bool) -> ConsentPageData {
        ConsentPageData {
            client_name: "Gemini Test".into(),
            client_id: "winuse-abc123".into(),
            redirect_uri: "https://gemini.google.com/callback?x=1&y=2".into(),
            redirect_host: "https://gemini.google.com".into(),
            scope: "mcp:desktop mcp:system".into(),
            state: "st123".into(),
            code_challenge: "challenge".into(),
            code_challenge_method: "S256".into(),
            resource: String::new(),
            require_pairing_code,
        }
    }

    /// True when the element marked `data-i18n="key"` was pre-rendered with the text of `loc`.
    /// (Looking for the bare text is not enough: every page also carries all catalogs as JSON.)
    fn shows(html: &str, loc: Locale, key: &'static str) -> bool {
        html.contains(&format!(
            "data-i18n=\"{key}\">{}</",
            html_escape(loc.t(key))
        ))
    }

    fn collect_keys(nodes: &[Node], out: &mut Vec<String>) {
        for node in nodes {
            match node {
                Node::Translate(key) | Node::Rich(key) => out.push(key.clone()),
                Node::Section { body, .. } => collect_keys(body, out),
                _ => {}
            }
        }
    }

    /// Keys referenced from the web assets: template tokens, `data-title-key`, and every quoted
    /// `'web.…'` / `'title.…'` literal in the page script.
    fn referenced_keys() -> Vec<String> {
        let mut keys = Vec::new();
        let title_key = Regex::new(r#"data-title-key="([a-z0-9_.]+)""#).unwrap();
        for (name, source) in HTML_ASSETS {
            let template = Template::compile(source).unwrap_or_else(|e| panic!("{name}: {e}"));
            collect_keys(&template.nodes, &mut keys);
            for cap in title_key.captures_iter(source) {
                keys.push(cap[1].to_string());
            }
        }
        let js_key = Regex::new(r#"'((?:web|title)\.[a-z0-9_.]+)'"#).unwrap();
        for cap in js_key.captures_iter(CONSOLE_JS) {
            keys.push(cap[1].to_string());
        }
        keys
    }

    #[test]
    fn templates_compile_and_every_referenced_key_exists_in_english() {
        let keys = referenced_keys();
        assert!(keys.len() > 80, "expected many keys, found {}", keys.len());
        for key in &keys {
            assert!(
                Locale::EN.lookup(key).is_some(),
                "web asset references '{key}', which is missing from locales/en.json"
            );
        }
        // No dead web strings: every `web.*` key of the English catalog is used by an asset.
        for (key, _) in Locale::EN.entries() {
            if key.starts_with("web.") {
                assert!(
                    keys.iter().any(|k| k == key),
                    "locales/en.json key '{key}' is not used by any web asset"
                );
            }
        }
        // Malformed templates are rejected instead of rendered.
        for bad in [
            "<p data-i18n=\"web.lock.title\">not empty</p>",
            "{{unknown token}}",
            "{{#open}}never closed",
            "{{/stray}}",
            "{{include:nope.css}}",
            "{{t:Bad Key}}",
            "{{unterminated",
        ] {
            assert!(Template::compile(bad).is_err(), "must reject: {bad}");
        }
    }

    #[test]
    fn console_and_bridge_render_every_locale_with_protected_titles() {
        let unfilled = Regex::new(r#"data-i18n(-html)?="[a-z0-9_.]+"[^<>]*></"#).unwrap();
        for loc in Locale::all() {
            let console = console_page(loc);
            let bridge = auth_bridge_page(loc, "tok_ABC123");
            let consent = oauth_consent_page(loc, &sample_consent(true), None);
            for (page, html, title_key) in [
                ("console", console, "title.console"),
                ("auth bridge", bridge.as_str(), "title.auth_bridge"),
                ("consent", consent.as_str(), "title.oauth_consent"),
            ] {
                let title = loc.t(title_key);
                assert!(
                    html.contains(&format!("<html lang=\"{}\"", loc.tag())),
                    "{page} / {loc}: wrong <html lang>"
                );
                assert!(
                    html.contains(&format!("<title>{}</title>", html_escape(title))),
                    "{page} / {loc}: title must be '{title}'"
                );
                // The window title of every page in every locale is a protected title.
                assert!(
                    is_protected_control_window_title(&format!("{title} - Google Chrome")),
                    "{page} / {loc}: '{title}' is not protected"
                );
                // No unresolved template token and no element left without its text.
                for leftover in [
                    "{{t:",
                    "{{rich:",
                    "{{include:",
                    "{{&",
                    "{{#",
                    "{{/",
                    "{{lang",
                ] {
                    assert!(
                        !html.contains(leftover),
                        "{page} / {loc}: leftover {leftover}"
                    );
                }
                assert!(
                    !unfilled.is_match(html),
                    "{page} / {loc}: a data-i18n element was not pre-rendered"
                );
                // The switcher data lists exactly the compiled locales.
                let json_start =
                    html.find("id=\"winuse-i18n\">").unwrap() + "id=\"winuse-i18n\">".len();
                let json_end = json_start + html[json_start..].find("</script>").unwrap();
                let data: serde_json::Value = serde_json::from_str(&html[json_start..json_end])
                    .unwrap_or_else(|e| {
                        panic!("{page} / {loc}: embedded catalogs are not JSON: {e}")
                    });
                let tags: Vec<&str> = data["locales"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|l| l["tag"].as_str().unwrap())
                    .collect();
                assert_eq!(tags, Locale::all().map(|l| l.tag()).collect::<Vec<_>>());
                for other in Locale::all() {
                    // Every protected title the page can switch to is in the guard list.
                    let switched = data["catalogs"][other.tag()][title_key]
                        .as_str()
                        .unwrap_or_else(|| Locale::EN.t(title_key));
                    assert!(PROTECTED_CONTROL_WINDOW_TITLES.contains(&switched));
                }
            }

            // Localized body text is pre-rendered by the server (works without JavaScript).
            assert!(console.contains(&html_escape(loc.t("web.lock.title"))));
            assert!(console.contains(&html_escape(loc.t("web.connect.copy_url"))));
            assert!(console.contains(&rich_text_html(loc.t("web.guide.gemini.step2"))));
            assert!(console.contains(&format!(
                "placeholder=\"{}\"",
                html_escape(loc.t("web.lock.key_placeholder"))
            )));
            assert!(bridge.contains(&html_escape(loc.t("web.bridge.redirecting"))));
            assert!(consent.contains(&html_escape(loc.t("web.consent.approve"))));

            // The console page is static and never contains the console token machinery output.
            assert!(!console.contains("tok_ABC123"));
            assert!(
                bridge.contains("sessionStorage.setItem('winuse_console_token', \"tok_ABC123\")")
            );
            assert!(bridge.contains("location.replace('/ui')"));
        }
        // An unknown locale index can never happen, but the default page is always English.
        assert!(console_page(Locale::EN).contains("<html lang=\"en\""));
    }

    /// When the emergency-stop hotkey is not available the console shows a sentence where the
    /// key combination would be. As a flex container (`.control-hotkey`) that sentence was one
    /// unbreakable item: above 58rem the actions column took its whole width and the status
    /// text got none (seen in a browser; a layout cannot be measured here). The two sentence
    /// elements therefore carry a modifier class that makes them a wrapping block.
    #[test]
    fn hotkey_sentences_are_wrapping_blocks_not_flex_rows() {
        let page = console_page(Locale::EN);
        for id in ["hotkeyFailed", "hotkeyOff"] {
            let tag = page
                .split('<')
                .find(|t| t.contains(&format!("id=\"{id}\"")))
                .unwrap_or_else(|| panic!("console page has no #{id}"));
            assert!(
                tag.contains("class=\"control-hotkey control-hotkey--note small\""),
                "#{id} must carry control-hotkey--note: <{tag}"
            );
            assert!(tag.contains(" hidden"), "#{id} starts hidden: <{tag}");
        }
        // The hint with the key combination keeps the flex row.
        let on = page
            .split('<')
            .find(|t| t.contains("id=\"hotkeyOn\""))
            .unwrap();
        assert!(!on.contains("control-hotkey--note"));
        // The rule itself, after the base rule so that it wins, and its narrow-screen alignment.
        let base = page
            .find(".control-hotkey { display: flex;")
            .expect("base rule");
        let note = page
            .find(".control-hotkey--note { display: block; max-width: 26rem; text-align: right; }")
            .expect("block rule for the sentence variant");
        assert!(note > base);
        assert!(page.contains(".control-hotkey--note { text-align: left; }"));
        // `hidden` must still hide a `display: block` element.
        assert!(page.contains("[hidden] { display: none !important; }"));
    }

    /// Every page is one self-contained response: the brand tokens, logo and favicon are
    /// embedded, and nothing (style sheet, script, font, image) is loaded from the network.
    #[test]
    fn pages_embed_the_brand_assets_and_load_nothing_from_the_network() {
        // The embedded logo: one inline SVG for both themes, no comment, text in currentColor.
        let logo = brand_logo();
        assert!(logo.starts_with("<svg ") && logo.ends_with("</svg>"));
        assert!(logo.contains("fill=\"currentColor\"") && !logo.contains("#f1f5f9"));
        assert!(!logo.contains("<!--") && !logo.contains("<script"));
        assert!(favicon_href().starts_with("data:image/svg+xml;base64,"));

        let external = Regex::new(
            r#"(?i)(<script[^>]*\ssrc=|<link[^>]*rel="stylesheet"|@import|url\(\s*['"]?(https?:)?//|<(img|source|iframe|video|audio|object|embed)[^>]*\ssrc="?(https?:)?//)"#,
        )
        .unwrap();
        let link = Regex::new(r#"<link\s[^>]*>"#).unwrap();
        let off_site = Regex::new(r#"<a\s[^>]*href="https?://[^>]*>"#).unwrap();
        for loc in Locale::all() {
            let message = UiMessage::plain("invalid redirect_uri");
            let pages = [
                ("console", console_page(loc).to_string()),
                ("auth bridge", auth_bridge_page(loc, "tok_ABC123")),
                (
                    "consent",
                    oauth_consent_page(loc, &sample_consent(true), None),
                ),
                ("oauth error", oauth_error_page(loc, &message)),
            ];
            for (page, html) in &pages {
                assert!(
                    !external.is_match(html),
                    "{page} / {loc}: loads an external resource"
                );
                // The only <link> is the embedded favicon.
                let links: Vec<&str> = link.find_iter(html).map(|m| m.as_str()).collect();
                assert_eq!(links.len(), 1, "{page} / {loc}: {links:?}");
                assert!(links[0].contains("rel=\"icon\"") && links[0].contains("href=\"data:"));
                // One palette: the brand tokens file, embedded as it is.
                assert!(
                    html.contains(BRAND_TOKENS_CSS),
                    "{page} / {loc}: brand tokens"
                );
                // The theme script runs in <head>, before the first paint.
                let head_end = html.find("</head>").unwrap();
                assert!(html[..head_end].contains("winuse_theme"), "{page} / {loc}");
                // Logo once per page (its gradient ids must stay unique in the document).
                assert_eq!(html.matches("id=\"gwu-tile\"").count(), 1, "{page} / {loc}");
            }
            // Documentation links follow the page language; anchors off-site open safely.
            let console = &pages[0].1;
            assert!(console.contains(&format!("href=\"{}concepts/security-model/", docs_url(loc))));
            for (page, html) in &pages {
                for a in off_site.find_iter(html) {
                    assert!(
                        a.as_str().contains("rel=\"noopener noreferrer\""),
                        "{page} / {loc}: {}",
                        a.as_str()
                    );
                }
            }
        }
        assert_eq!(docs_url(Locale::EN), DOCS_BASE_URL);
    }

    /// The product was renamed from "Gemini WinUse RS" to "Gemini WinUse". A copy from before
    /// the rename may still be running (or its page may still be open in a tab), so its four
    /// protected titles stay protected in the three languages it shipped in. The non-English
    /// titles are written with escapes to keep this file ASCII.
    #[test]
    fn titles_used_before_the_rename_stay_protected() {
        for old in [
            "Gemini WinUse RS Control Center", // en, title.console
            "Gemini WinUse RS Signing in...", // en, title.auth_bridge
            "Gemini WinUse RS Authorization", // en, title.oauth_consent
            "Gemini WinUse RS Security Approval", // en, title.approval_dialog
            "Gemini WinUse RS \u{30b3}\u{30f3}\u{30c8}\u{30ed}\u{30fc}\u{30eb}\u{30bb}\u{30f3}\u{30bf}\u{30fc}", // ja, title.console
            "Gemini WinUse RS \u{8a8d}\u{8a3c}\u{4e2d}...", // ja, title.auth_bridge
            "Gemini WinUse RS \u{63a5}\u{7d9a}\u{8a8d}\u{8a3c}", // ja, title.oauth_consent
            "Gemini WinUse RS \u{30bb}\u{30ad}\u{30e5}\u{30ea}\u{30c6}\u{30a3}\u{627f}\u{8a8d}", // ja, title.approval_dialog
            "Gemini WinUse RS \u{63a7}\u{5236}\u{4e2d}\u{5fc3}", // zh-CN, title.console
            "Gemini WinUse RS \u{6b63}\u{5728}\u{9a8c}\u{8bc1}...", // zh-CN, title.auth_bridge
            "Gemini WinUse RS \u{5b89}\u{5168}\u{6388}\u{6743}", // zh-CN, title.oauth_consent
            "Gemini WinUse RS \u{5b89}\u{5168}\u{5ba1}\u{6279}", // zh-CN, title.approval_dialog
        ] {
            for decorated in [
                old.to_string(),
                format!("{old} - Microsoft Edge"),
                format!("(1) {old} - Google Chrome"),
            ] {
                assert!(
                    is_protected_control_window_title(&decorated),
                    "'{decorated}' lost its protection"
                );
            }
        }
        // The new titles are not so generic that a page which only mentions the product or
        // its console becomes untouchable for the AI.
        for free in [
            "DeskUse",
            "DeskUse - GitHub",
            "DeskUse console guide - Docs",
            "Start with Windows, the tray icon and the local console | DeskUse",
            "Gemini WinUse",
            "Gemini WinUse - GitHub",
            "Gemini WinUse console guide - Docs",
            "Start with Windows, the tray icon and the local console | Gemini WinUse",
        ] {
            assert!(
                !is_protected_control_window_title(free),
                "'{free}' must not be a protected title"
            );
        }
        // The tab title with the number of waiting approvals is still the protected title.
        for loc in Locale::all() {
            assert!(is_protected_control_window_title(&format!(
                "(2) {} - Microsoft Edge",
                loc.t("title.console")
            )));
        }
    }

    /// Security review S-12: when an answered approval card went away, the console moved the
    /// keyboard focus to the first button of the list, which is "Allow once" of the next
    /// request: a held Enter approved a request nobody had read, and the second click of a
    /// double click hit the card that moved up. (Reproduced and re-checked in a browser; this
    /// test keeps the pieces in place.) Focus now goes to the next request's text, and
    /// approving buttons do not react for a moment after the cards moved.
    #[test]
    fn answering_an_approval_never_puts_focus_or_a_pending_click_on_an_approving_button() {
        // The neutral focus target exists: the summary heading of every card is focusable
        // by script and is not a control.
        assert!(CONSOLE_HTML.contains("<h3 class=\"approval-summary\" tabindex=\"-1\"></h3>"));
        let template = CONSOLE_HTML
            .split("<template id=\"tplApproval\">")
            .nth(1)
            .and_then(|rest| rest.split("</template>").next())
            .expect("approval card template");
        // In the card, the heading comes before the buttons, and "Allow once" is the first
        // button: `querySelector('button')` on the list is exactly the wrong target.
        let heading_at = template.find("approval-summary").unwrap();
        let first_button = template.find("<button").unwrap();
        assert!(heading_at < first_button);
        assert!(template[first_button..]
            .split('>')
            .next()
            .unwrap()
            .contains("data-decision=\"approve_once\""));

        // No script focuses a button of the approval list.
        assert!(!CONSOLE_JS.contains("$('approvalList').querySelector('button')"));
        let focus_lines: Vec<&str> = CONSOLE_JS
            .lines()
            .filter(|line| line.contains(".focus("))
            .collect();
        assert!(!focus_lines.is_empty());
        for line in &focus_lines {
            for forbidden in ["data-decision", "approve", "a-session", "btn--primary"] {
                assert!(
                    !line.contains(forbidden),
                    "a focus() call mentions '{forbidden}': {line}"
                );
            }
        }
        // The one focus move of the approval list goes to the heading or to the page.
        let approvals_code = CONSOLE_JS
            .split("function renderApprovals(")
            .nth(1)
            .and_then(|rest| rest.split("\nfunction ").next())
            .expect("renderApprovals");
        assert!(approvals_code
            .contains("const next = $('approvalList').querySelector('.approval-summary');"));
        assert!(approvals_code.contains("(next || $('main')).focus({ preventScroll: true });"));
        assert_eq!(approvals_code.matches(".focus(").count(), 1);

        // Approving clicks are held back while the cards settle; denying never is.
        assert!(approvals_code.contains("if (removed || fresh.length) holdApprovals();"));
        let build_code = CONSOLE_JS
            .split("function buildApproval(")
            .nth(1)
            .and_then(|rest| rest.split("\nfunction ").next())
            .expect("buildApproval");
        assert!(build_code
            .contains("if (decision !== 'deny' && Date.now() < approveGuardUntil) return;"));
        assert!(CONSOLE_JS.contains("const APPROVE_SETTLE_MS = 800;"));
    }

    /// Security review S-03: the pages are recognized (masked in screenshots, refused as an
    /// input target) by their window title, and a browser that translates a page also
    /// translates its title. Every page therefore tells the browser not to translate it: the
    /// standard `translate="no"` on `<html>`, the `notranslate` class, and the `google`
    /// meta that Chromium-based browsers read for the whole page.
    #[test]
    fn every_page_asks_the_browser_not_to_translate_it() {
        let html_tag = Regex::new(r"(?s)<html\b[^>]*>").unwrap();
        let check = |what: &str, html: &str| {
            let tag = html_tag
                .find(html)
                .unwrap_or_else(|| panic!("{what}: no <html> tag"))
                .as_str();
            assert!(tag.contains(" translate=\"no\""), "{what}: {tag}");
            assert!(tag.contains(" class=\"notranslate\""), "{what}: {tag}");
            let head_end = html.find("</head>").expect("</head>");
            assert!(
                html[..head_end].contains("<meta name=\"google\" content=\"notranslate\" />"),
                "{what}: the notranslate meta is missing from <head>"
            );
        };
        for (name, source) in HTML_ASSETS {
            check(name, source);
        }
        // ...and it survives rendering, for every page in every locale.
        for loc in Locale::all() {
            check("console", console_page(loc));
            check("auth bridge", &auth_bridge_page(loc, "tok_ABC123"));
            check(
                "consent",
                &oauth_consent_page(loc, &sample_consent(true), None),
            );
            check(
                "error",
                &oauth_error_page(loc, &UiMessage::key(loc, "oauth.err.rate_limited")),
            );
        }
        // The page scripts add classes to <html>; none of them replaces the class list.
        for (name, script) in [
            ("theme.js", THEME_JS),
            ("i18n.js", I18N_JS),
            ("console.js", CONSOLE_JS),
        ] {
            for forbidden in [
                "root.className",
                "documentElement.className",
                "removeAttribute('translate')",
                "removeAttribute(\"translate\")",
            ] {
                assert!(!script.contains(forbidden), "{name}: {forbidden}");
            }
        }
    }

    /// The docs and repository addresses are the ones of the documentation site's own
    /// configuration, so moving the site cannot leave the app pointing at the old place.
    #[test]
    fn docs_links_match_the_documentation_site_configuration() {
        let config = include_str!("../../../website/site.config.mjs");
        let field = |name: &str| -> String {
            Regex::new(&format!(r#"(?m)^\s*{name}:\s*['"]([^'"]*)['"]"#))
                .unwrap()
                .captures(config)
                .unwrap_or_else(|| panic!("site.config.mjs: no '{name}'"))[1]
                .to_string()
        };
        assert_eq!(
            DOCS_BASE_URL,
            format!(
                "{}{}/",
                field("origin"),
                field("base").trim_end_matches('/')
            )
        );
        assert_eq!(REPO_URL, format!("https://github.com/{}", field("repo")));
        let site_locales: Vec<String> = Regex::new(r#"(?m)^\s*'?([A-Za-z-]+)'?:\s*\{\s*label:"#)
            .unwrap()
            .captures_iter(config)
            .map(|c| c[1].to_string())
            .filter(|key| key != "root")
            .collect();
        assert_eq!(site_locales, DOCS_SITE_LOCALES);
    }

    #[test]
    fn untrusted_values_and_catalog_text_are_escaped_everywhere() {
        // Catalog (community translation) text is escaped; only bare <strong>/<code> survive.
        assert_eq!(
            rich_text_html("<strong>a</strong> <code>b</code> <script>x</script> <strong onclick=\"y\">z</strong> <img src=x onerror=1>"),
            "<strong>a</strong> <code>b</code> &lt;script&gt;x&lt;/script&gt; &lt;strong onclick=&quot;y&quot;&gt;z</strong> &lt;img src=x onerror=1&gt;"
        );
        assert_eq!(
            html_escape("<a href=\"x\">'&'</a>"),
            "&lt;a href=&quot;x&quot;&gt;&#39;&amp;&#39;&lt;/a&gt;"
        );

        // JSON embedded in <script> can never terminate the element and stays the same value.
        let hostile =
            serde_json::json!({ "k": "</script><script>alert(1)</script><!-- & \u{2028}" })
                .to_string();
        let safe = script_safe_json(&hostile);
        assert!(!safe.contains('<') && !safe.contains('>') && !safe.contains('&'));
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&safe).unwrap(),
            serde_json::from_str::<serde_json::Value>(&hostile).unwrap()
        );
        let catalogs = script_safe_json(web_catalogs_json());
        assert!(!catalogs.contains("</") && !catalogs.contains('<'));

        // A hostile console token cannot break out of the bridge script.
        let bridge = auth_bridge_page(Locale::EN, "\"</script><script>alert(1)</script>");
        assert!(!bridge.contains("<script>alert(1)"));
        assert!(bridge.contains("\\u003c/script\\u003e"));

        // Hostile OAuth request values: escaped in text and attribute context, never expanded
        // as template tokens, never able to inject markup.
        let hostile_data = ConsentPageData {
            client_name: "<img src=x onerror=alert(1)>{{&token_json}}{{t:title.console}}".into(),
            client_id: "\"><script>alert(2)</script>".into(),
            redirect_uri: "https://evil.example/cb?\"onmouseover=\"alert(3)".into(),
            redirect_host: "https://evil.example".into(),
            scope: "'><svg onload=alert(4)>".into(),
            state: "</form><form action=https://evil.example>".into(),
            code_challenge: "{{include:console.js}}".into(),
            code_challenge_method: "S256".into(),
            resource: "\u{2028}<b>".into(),
            require_pairing_code: true,
        };
        let error = UiMessage::plain("<script>alert(5)</script>");
        let html = oauth_consent_page(Locale::EN, &hostile_data, Some(&error));
        for raw in [
            "<img src=x",
            "<script>alert(",
            "<svg onload",
            "</form><form",
            "\"onmouseover=\"",
            "<b>",
        ] {
            assert!(!html.contains(raw), "unescaped '{raw}' in consent page");
        }
        assert!(html
            .contains("&lt;img src=x onerror=alert(1)&gt;{{&amp;token_json}}{{t:title.console}}"));
        assert!(html.contains("value=\"{{include:console.js}}\""));
        assert!(html.contains("&lt;script&gt;alert(5)&lt;/script&gt;"));
        // Exactly the page's own script elements exist: the theme bootstrap in <head>, the
        // catalog data, the i18n runtime and the pairing-code field helper.
        assert_eq!(html.matches("<script").count(), 4);
        let err_page = oauth_error_page(Locale::EN, &error);
        assert!(!err_page.contains("<script>alert("));
        assert!(!err_page.contains("<form"));
    }

    #[test]
    fn consent_page_keeps_form_contract_and_localized_errors() {
        for loc in Locale::all() {
            let html = oauth_consent_page(loc, &sample_consent(true), None);
            // Approve MUST come first in DOM order so Enter after the pairing code approves.
            let approve = html
                .find("<button type=\"submit\" name=\"decision\" value=\"approve\"")
                .expect("approve button");
            let deny = html
                .find("<button type=\"submit\" name=\"decision\" value=\"deny\"")
                .expect("deny button");
            assert!(
                approve < deny,
                "approve button must appear before deny button"
            );
            assert!(html.contains("<form method=\"post\" action=\"/oauth/authorize\">"));
            for (name, value) in [
                ("client_id", "winuse-abc123"),
                (
                    "redirect_uri",
                    "https://gemini.google.com/callback?x=1&amp;y=2",
                ),
                ("scope", "mcp:desktop mcp:system"),
                ("state", "st123"),
                ("code_challenge", "challenge"),
                ("code_challenge_method", "S256"),
                ("resource", ""),
            ] {
                assert!(
                    html.contains(&format!(
                        "<input type=\"hidden\" name=\"{name}\" value=\"{value}\" />"
                    )),
                    "{loc}: hidden field {name}"
                );
            }
            assert!(html.contains("name=\"pairing_code\""));
            assert!(html.contains("autocomplete=\"one-time-code\""));
            assert!(shows(&html, loc, "web.consent.pairing_label"));
            // The code field refuses anything but six digits before it is sent, also without
            // JavaScript (a truncated paste would otherwise burn a rate-limited attempt).
            assert!(html.contains("pattern=\"[0-9]{6}\""));
            assert!(html.contains("inputmode=\"numeric\""));
            // Anti-phishing: the redirect target host is displayed, the full redirect_uri only
            // travels in its hidden field, and the client-chosen name is marked as unverified.
            assert!(
                html.contains("<strong class=\"who-host mono\">https://gemini.google.com</strong>")
            );
            assert!(shows(&html, loc, "web.consent.client_note"));
            assert!(shows(&html, loc, "web.consent.warning"));
            // What is granted is said in plain words, with the approvals default.
            assert!(html.contains(&format!(
                "data-i18n-html=\"web.consent.access_note\">{}</",
                rich_text_html(loc.t("web.consent.access_note"))
            )));
            assert!(!html.contains("class=\"err\""));
            // The language switcher is outside the form and is never submitted.
            let select = html.find("<select").unwrap();
            assert!(select < html.find("<form").unwrap());
            let select_tag_end = select + html[select..].find('>').unwrap();
            assert!(!html[select..select_tag_end].contains("name="));

            // Without the pairing requirement the code field is absent and the page says so.
            let no_pairing = oauth_consent_page(loc, &sample_consent(false), None);
            assert!(!no_pairing.contains("name=\"pairing_code\""));
            assert!(shows(&no_pairing, loc, "web.consent.no_pairing"));
            assert!(!html.contains("data-i18n=\"web.consent.no_pairing\""));

            // A localized server message is shown in the page locale and carries every locale.
            let message =
                UiMessage::localized(loc, |l| l.tf("oauth.err.rate_limited", &[("sec", &30)]));
            let with_error = oauth_consent_page(loc, &sample_consent(true), Some(&message));
            assert!(with_error.contains(&format!(
                ">{}</div>",
                html_escape(&loc.tf("oauth.err.rate_limited", &[("sec", &30)]))
            )));
            let texts_json = serde_json::to_string(&message.i18n).unwrap();
            assert!(
                with_error.contains(&format!("data-i18n-texts=\"{}\"", html_escape(&texts_json)))
            );
            assert_eq!(
                message.i18n,
                LocalizedText::render(|l| { l.tf("oauth.err.rate_limited", &[("sec", &30)]) })
            );
        }
        let err_page = oauth_error_page(Locale::EN, &UiMessage::plain("invalid redirect_uri"));
        assert!(err_page.contains(">invalid redirect_uri</div>"));
        assert!(err_page.contains(&format!(
            "<title>{}</title>",
            Locale::EN.t("title.oauth_error")
        )));
    }
}
