//! Web surfaces (control console + lock screen, auth bridge, OAuth consent / error pages).
//!
//! Every page is ONE template for all locales, kept as a normal web file under
//! `crates/winuse-mcp/assets/` (the console: `assets/console/`, one style sheet and one script
//! per topic) and embedded with `include_str!`. A page is always a single HTTP
//! response (CSS and JS are inlined), so no extra routes exist and the CSP header is the same
//! for every page. Every page, the consent and error pages included, runs inline script
//! (theme, language switcher), so `script-src 'unsafe-inline'` in that header is what makes
//! the pages work; the protection against injected markup is the escaping described below,
//! not the CSP. Hashes or a nonce per response would restore that second line of defense.
//!
//! Template syntax (HTML files only; tokens inside included CSS / JS files are not expanded):
//!
//! | Token                       | Output                                                       |
//! |-----------------------------|--------------------------------------------------------------|
//! | `{{include:file}}`          | an asset known to `include_asset`, without its comments      |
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
//! Values every page gets: `lang`, `i18n_json` (raw, script-safe: the texts its scripts use), `docs_base` / `docs_locales` /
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

use std::collections::BTreeSet;
use std::sync::OnceLock;

use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use regex::Regex;
use winuse_common::{web_catalogs_json, Locale, UiMessage};
use winuse_security::ConsentPageData;

const CONSOLE_HTML: &str = include_str!("../assets/console/console.html");
const CONSOLE_ICONS_SVG: &str = include_str!("../assets/console/icons.svg");
/// Style sheets of the console, by topic. `console.html` includes each of them.
const CONSOLE_CSS: &[(&str, &str)] = &[
    ("shell.css", include_str!("../assets/console/shell.css")),
    ("scene.css", include_str!("../assets/console/scene.css")),
    ("live.css", include_str!("../assets/console/live.css")),
    (
        "activity.css",
        include_str!("../assets/console/activity.css"),
    ),
    (
        "approvals.css",
        include_str!("../assets/console/approvals.css"),
    ),
    ("recipes.css", include_str!("../assets/console/recipes.css")),
    ("connect.css", include_str!("../assets/console/connect.css")),
    (
        "settings.css",
        include_str!("../assets/console/settings.css"),
    ),
    (
        "diagnostics.css",
        include_str!("../assets/console/diagnostics.css"),
    ),
    ("palette.css", include_str!("../assets/console/palette.css")),
];
/// Scripts of the console, in the order of `console.html`. They share one scope.
const CONSOLE_JS: &[(&str, &str)] = &[
    ("core.js", include_str!("../assets/console/core.js")),
    ("api.js", include_str!("../assets/console/api.js")),
    ("actions.js", include_str!("../assets/console/actions.js")),
    ("shell.js", include_str!("../assets/console/shell.js")),
    ("scene.js", include_str!("../assets/console/scene.js")),
    ("live.js", include_str!("../assets/console/live.js")),
    ("activity.js", include_str!("../assets/console/activity.js")),
    (
        "approvals.js",
        include_str!("../assets/console/approvals.js"),
    ),
    ("recipes.js", include_str!("../assets/console/recipes.js")),
    ("connect.js", include_str!("../assets/console/connect.js")),
    ("settings.js", include_str!("../assets/console/settings.js")),
    (
        "diagnostics.js",
        include_str!("../assets/console/diagnostics.js"),
    ),
    ("palette.js", include_str!("../assets/console/palette.js")),
    ("main.js", include_str!("../assets/console/main.js")),
];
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

fn include_asset(name: &str) -> Option<String> {
    let source = match name {
        "tokens.css" => BRAND_TOKENS_CSS,
        "base.css" => BASE_CSS,
        "page.css" => PAGE_CSS,
        "icons.svg" => ICONS_SVG,
        "console-icons.svg" => CONSOLE_ICONS_SVG,
        "logo.svg" => brand_logo(),
        "theme.js" => THEME_JS,
        "i18n.js" => I18N_JS,
        _ => CONSOLE_CSS
            .iter()
            .chain(CONSOLE_JS)
            .find(|(file, _)| *file == name)
            .map(|(_, source)| *source)?,
    };
    Some(without_comments(name, source))
}

/// The assets carry their explanations with them, and the page does not need to: comments and
/// indentation are a seventh of the console. In a style sheet the spaces at semicolons, commas,
/// colons and braces go too. (Tests keep text over several lines and ` // ` out of the strings
/// of the scripts, and comment marks and those signs out of the strings of the style sheets.)
fn without_comments(name: &str, source: &str) -> String {
    let is_script = name.ends_with(".js");
    let source = match name.rsplit('.').next() {
        Some("css") => without_blocks(source, "/*", "*/")
            .replace("; }", "}")
            .replace("; ", ";")
            .replace(", ", ",")
            .replace(": ", ":")
            .replace(" {", "{")
            .replace("{ ", "{"),
        Some("svg" | "html") => without_blocks(source, "<!--", "-->"),
        _ => source.to_string(),
    };
    let mut out = String::with_capacity(source.len());
    // The spaces at the beginning of a line mean something in a <pre>.
    let mut in_pre = false;
    for line in source.lines() {
        let mut text = if in_pre { line.trim_end() } else { line.trim() };
        if is_script {
            text = text.split(" // ").next().unwrap_or(text).trim_end();
        }
        if !text.is_empty() && !(is_script && text.starts_with("//")) {
            out.push_str(text);
            out.push('\n');
        }
        in_pre = (in_pre || line.contains("<pre")) && !line.contains("</pre>");
    }
    out
}

/// `source` without everything from an `open` to the next `close`.
fn without_blocks(source: &str, open: &str, close: &str) -> String {
    let mut out = String::with_capacity(source.len());
    let mut rest = source;
    while let Some(start) = rest.find(open) {
        out.push_str(&rest[..start]);
        rest = match rest[start..].find(close) {
            Some(end) => &rest[start + end + close.len()..],
            None => "",
        };
    }
    out.push_str(rest);
    out
}

/// The brand lockup as inline SVG for both themes: the dark-background lockup with its comment
/// removed and its wordmark drawn in `currentColor` (the page sets the colour per theme).
fn inline_brand_logo(svg: &str) -> String {
    without_blocks(svg, "<!--", "-->")
        .replace("<g fill=\"#f1f5f9\">", "<g fill=\"currentColor\">")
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
                push_node(&mut stack, Node::Text(content));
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

fn compiled(slot: &'static OnceLock<Template>, source: &str, name: &str) -> &'static Template {
    slot.get_or_init(|| {
        Template::compile(source)
            .unwrap_or_else(|e| panic!("embedded web template {name} is invalid: {e}"))
    })
}

fn console_template() -> &'static Template {
    static SLOT: OnceLock<Template> = OnceLock::new();
    let source = without_comments("console.html", CONSOLE_HTML);
    compiled(&SLOT, &source, "console.html")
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

/// Catalog keys a page can show: those in its template, and every quoted `'web.…'`, `'title.…'`
/// or `'overlay.…'` literal in its scripts (the console says what happens in the same words as
/// the overlay on the desktop).
fn page_keys(html: &str, template: &Template, scripts: &[(&str, &str)]) -> BTreeSet<String> {
    let title = Regex::new(r#"data-title-key="([a-z0-9_.]+)""#).expect("static regex");
    let quoted = Regex::new(r#"'((?:web|title|overlay)\.[a-z0-9_.]+)'"#).expect("static regex");
    let mut keys = BTreeSet::new();
    collect_keys(&template.nodes, &mut keys);
    keys.extend(title.captures_iter(html).map(|c| c[1].to_string()));
    for (_, script) in scripts {
        keys.extend(quoted.captures_iter(script).map(|c| c[1].to_string()));
    }
    keys
}

fn collect_keys(nodes: &[Node], out: &mut BTreeSet<String>) {
    for node in nodes {
        match node {
            Node::Translate(key) | Node::Rich(key) => {
                out.insert(key.clone());
            }
            Node::Section { body, .. } => collect_keys(body, out),
            _ => {}
        }
    }
}

/// The texts of the small pages: few enough to carry every language, so that the switcher
/// works on a page that was opened with a one-time address and cannot be asked for again.
fn small_page_texts() -> &'static str {
    static SLOT: OnceLock<String> = OnceLock::new();
    SLOT.get_or_init(|| {
        let mut keys = BTreeSet::new();
        for (html, template) in [
            (AUTH_BRIDGE_HTML, auth_bridge_template()),
            (OAUTH_CONSENT_HTML, oauth_consent_template()),
            (OAUTH_ERROR_HTML, oauth_error_template()),
        ] {
            keys.extend(page_keys(html, template, &[]));
        }
        let locales: Vec<Locale> = Locale::all().collect();
        script_safe_json(&web_catalogs_json(&locales, |key| keys.contains(key)))
    })
}

/// Context shared by every page: the page language, the texts for the scripts and the language
/// switcher, the documentation and repository links and the favicon.
fn base_context(locale: Locale, texts: &str) -> RenderContext {
    RenderContext::default()
        .var("lang", locale.tag())
        .var("i18n_json", texts)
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
///
/// It carries the texts of its own language only. The language switcher gets the others from
/// the same page in the other language (`/ui?lang=<tag>`, see `assets/i18n.js`).
pub fn console_page(locale: Locale) -> &'static str {
    static PAGES: OnceLock<Vec<(Locale, String)>> = OnceLock::new();
    let pages = PAGES.get_or_init(|| {
        let keys = page_keys(CONSOLE_HTML, console_template(), CONSOLE_JS);
        Locale::all()
            .map(|loc| {
                let texts = web_catalogs_json(&[loc], |key| keys.contains(key));
                let ctx = base_context(loc, &script_safe_json(&texts));
                (loc, console_template().render(loc, &ctx))
            })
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
    let ctx =
        base_context(locale, small_page_texts()).var("token_json", script_safe_json(&token_json));
    auth_bridge_template().render(locale, &ctx)
}

/// Interactive OAuth consent page. `error` is shown above the form (pairing-code problems are
/// localized, protocol errors are English diagnostics).
pub fn oauth_consent_page(
    locale: Locale,
    data: &ConsentPageData,
    error: Option<&UiMessage>,
) -> String {
    let mut ctx = base_context(locale, small_page_texts())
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
    let ctx = base_context(locale, small_page_texts())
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

    /// The console is one response with everything in it, for one language. This is the most it
    /// may weigh; what is added has to fit in or push something out. (Loopback only, so the
    /// number is about the time the browser needs to read it, not about the network.)
    const CONSOLE_PAGE_BUDGET: usize = 352 * 1024;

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

    /// The source of one script of the console.
    fn console_js(name: &str) -> &'static str {
        let (_, source) = CONSOLE_JS
            .iter()
            .find(|(file, _)| *file == name)
            .unwrap_or_else(|| panic!("no {name}"));
        source
    }

    /// Keys referenced from the web assets, as the pages collect them for their texts.
    fn referenced_keys() -> BTreeSet<String> {
        let mut keys = BTreeSet::new();
        for (name, source) in HTML_ASSETS {
            let template = Template::compile(source).unwrap_or_else(|e| panic!("{name}: {e}"));
            let scripts = if name == "console.html" {
                CONSOLE_JS
            } else {
                &[]
            };
            keys.extend(page_keys(source, &template, scripts));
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
                    keys.contains(key),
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
                // The texts of the page's own language are always there. The small pages have
                // every language; the console gets another one from the page in that language.
                let catalogs = data["catalogs"].as_object().unwrap();
                let embedded = if page == "console" { 1 } else { tags.len() };
                assert_eq!(catalogs.len(), embedded, "{page} / {loc}");
                assert!(catalogs.contains_key(loc.tag()), "{page} / {loc}");
                for (tag, texts) in catalogs {
                    // Every protected title the page can switch to is in the guard list.
                    let switched = texts[title_key].as_str().unwrap();
                    assert_eq!(switched, Locale::from_tag(tag).unwrap().t(title_key));
                    assert!(PROTECTED_CONTROL_WINDOW_TITLES.contains(&switched));
                }
            }

            // Localized body text is pre-rendered by the server (works without JavaScript).
            assert!(console.contains(&html_escape(loc.t("web.lock.title"))));
            assert!(console.contains(&html_escape(loc.t("web.connect.title"))));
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
    /// key combination would be. As a bare flex item that sentence was one unbreakable line: it
    /// took the whole width and the status text got none (seen in a browser; a layout cannot be
    /// measured here). The two sentences are therefore notices of their own, whose text is a
    /// block that may shrink and wrap, and the pill only ever holds the key combination.
    #[test]
    fn hotkey_sentences_are_wrapping_blocks_not_flex_rows() {
        let page = console_page(Locale::EN);
        // There are two reasons for the first one, so a script fills it.
        for (id, sentence) in [
            ("hotkeyFailed", "id=\"hotkeyFailedText\""),
            ("hotkeyOff", "data-i18n=\"web.control.hotkey_off\""),
        ] {
            let at = page
                .find(&format!("<div id=\"{id}\""))
                .unwrap_or_else(|| panic!("console page has no #{id}"));
            let tag = &page[at..at + page[at..].find('>').unwrap()];
            assert!(
                tag.contains("class=\"notice notice--warn\""),
                "#{id}: {tag}"
            );
            assert!(tag.ends_with(" hidden"), "#{id} starts hidden: {tag}");
            let notice = &page[at..at + page[at..].find("</div>").unwrap()];
            assert!(
                notice.contains(&format!("<p class=\"notice-text\" {sentence}>")),
                "#{id} must keep its sentence in a .notice-text: {notice}"
            );
        }
        // The hint with the key combination is in the pill, hidden until the server says that
        // the hotkey is registered.
        assert!(page.contains("<p class=\"control-hotkey\" id=\"hotkeyOn\" hidden>"));
        assert!(page.contains(".notice-text{flex:1 1 0;min-width:0;"));
        // `hidden` must still hide a `display: flex` element.
        assert!(page.contains("[hidden]{display:none !important}"));
    }

    /// The control pill with its buttons is above the views and not inside of one, so it is on
    /// every view and cannot scroll away. The buttons are never disabled by a script: a stop
    /// control must not refuse a click, also while the server does not answer.
    #[test]
    fn pause_and_stop_are_outside_of_every_view() {
        let main = CONSOLE_HTML.find("<main id=\"main\"").unwrap();
        for id in ["control", "btnResume", "btnPause", "btnStop"] {
            let at = CONSOLE_HTML.find(&format!("id=\"{id}\"")).unwrap();
            assert!(at < main, "#{id} is inside of a view");
        }
        for (name, script) in CONSOLE_JS {
            for id in ["btnResume", "btnPause", "btnStop"] {
                assert!(
                    !script.contains(&format!("$('{id}').disabled")),
                    "{name} disables #{id}"
                );
            }
        }
    }

    /// No key press gives the AI more room: the key handler and the command palette know how to
    /// pause and stop, and nothing in them approves a request, resumes the AI or saves a setting.
    /// (An AI that gets its key presses into this page must not gain anything by it.)
    #[test]
    fn shortcuts_and_the_palette_never_loosen_anything() {
        let palette = console_js("palette.js");
        assert!(palette.contains("pauseAi") && palette.contains("stopAi"));
        for forbidden in [
            "control/resume",
            "btnResume",
            "resolveApproval",
            "approve_",
            "/api/local/settings",
            "save(",
            "change(",
        ] {
            assert!(!palette.contains(forbidden), "palette.js: {forbidden}");
        }
        let resumes: Vec<&str> = CONSOLE_JS
            .iter()
            .flat_map(|(_, script)| script.lines())
            .filter(|line| line.contains("control/resume"))
            .collect();
        assert_eq!(resumes.len(), 1, "{resumes:?}");
        assert!(resumes[0].contains("$('btnResume').addEventListener('click'"));
        // Focus never moves to the button that undoes a pause.
        for (name, script) in CONSOLE_JS {
            assert!(!script.contains("$('btnResume').focus"), "{name}");
        }
    }

    /// What the server sends holds window titles, file names and commands, which programs, web
    /// pages and the AI have chosen. It becomes text on the page and never markup. The one place
    /// that writes markup takes catalog texts, and the runtime escapes them first.
    #[test]
    fn the_console_writes_nothing_from_the_server_as_markup() {
        let mut writes = Vec::new();
        for (name, script) in CONSOLE_JS.iter().chain(&[("i18n.js", I18N_JS)]) {
            for line in without_comments(name, script).lines() {
                if line.contains("innerHTML") {
                    writes.push((*name, line.to_string()));
                }
                for other in [
                    "outerHTML",
                    "insertAdjacentHTML",
                    "document.write",
                    "createContextualFragment",
                    "DOMParser",
                    "setHTMLUnsafe",
                    "srcdoc",
                    "eval(",
                    "new Function",
                ] {
                    // The language switcher reads the texts out of the page in the other language.
                    let parsed = *name == "i18n.js" && other == "DOMParser";
                    assert!(parsed || !line.contains(other), "{name}: {line}");
                }
            }
        }
        let (own, runtime): (Vec<_>, Vec<_>) =
            writes.iter().partition(|(name, _)| *name != "i18n.js");
        assert_eq!(own.len(), 1, "{own:?}");
        assert_eq!(own[0].1, "node.innerHTML = I18N.rich(t(key));");
        for (_, line) in runtime {
            assert!(line.contains("rich("), "{line}");
        }
        assert!(
            console_js("core.js").contains("if (text != null) node.textContent = String(text);")
        );
    }

    /// The question before a change that gives the AI more room is asked by the page alone, so
    /// every way to save a setting has to pass it.
    #[test]
    fn a_change_that_loosens_a_rule_is_asked_about_first() {
        let settings = console_js("settings.js");
        let change = settings
            .split("function change(")
            .nth(1)
            .and_then(|rest| rest.split("\n}\n").next())
            .expect("change");
        let question = change
            .find("if (loosens(f, value)) {")
            .expect("the question");
        let (asked, unasked) = change[question..].split_once("} else {").unwrap();
        assert!(asked.contains("confirmLoosening(f, words, () => save("));
        assert_eq!(asked.matches("save(").count(), 1);
        assert_eq!(unasked.matches("save(").count(), 1);
        assert!(!change[..question].contains("save("));
        let calls: usize = CONSOLE_JS
            .iter()
            .map(|(_, script)| Regex::new(r"\bsave\(").unwrap().find_iter(script).count())
            .sum();
        assert_eq!(calls, 3, "its definition and the two calls in change()");
        // Every rule the server marks a setting with is one the page knows.
        for rule in ["'any'", "'on'", "'off'", "'lower_or_from_zero'", "'lower'"] {
            assert!(settings.contains(rule), "{rule}");
        }
    }

    /// Nothing of the last session is left on the page behind the lock screen.
    #[test]
    fn signing_out_forgets_what_the_server_said() {
        let lock = console_js("shell.js")
            .split("function showLock(")
            .nth(1)
            .and_then(|rest| rest.split("\n}\n").next())
            .expect("showLock");
        assert!(lock.contains("disconnect();"));
        assert!(lock.contains("\n  forgetServer();\n"));
        let forget = console_js("actions.js")
            .split("function forgetServer(")
            .nth(1)
            .and_then(|rest| rest.split("\n}\n").next())
            .expect("forgetServer");
        for part in [
            "forgetLog();",
            "forgetPictures();",
            "S.status = null;",
            "S.approvals = [];",
            "S.approvalMarks.clear();",
            "S.running.clear();",
            "grants = [];",
            "diag = null;",
            "openEntry = null;",
            "forgetSettings();",
            "renderPairCode('');",
        ] {
            assert!(forget.contains(part), "{part}");
        }
    }

    /// A browser opens six connections to one server for all its tabs together. Six tabs with a
    /// stream each held them all, and a click on Stop waited for ever without a word.
    #[test]
    fn open_tabs_leave_a_connection_for_stop() {
        let api = console_js("api.js");
        let streams = Regex::new(r"const STREAMS = (\d+);").unwrap();
        let streams: u32 = streams.captures(api).unwrap()[1].parse().unwrap();
        assert!(streams <= 4, "{streams}");
        let connect = function_of(api, "connect");
        let place = connect.find("await takePlace(stop.signal)").unwrap();
        let no_place = connect.find("if (!place)").unwrap();
        assert!(place < no_place && no_place < connect.find("fetch('/api/local/events'").unwrap());
        assert!(function_of(api, "post").contains("AbortSignal.timeout(ANSWER_MS)"));
        assert!(function_of(api, "getJson").contains("AbortSignal.timeout(ANSWER_MS)"));
    }

    /// The answer to a click often comes before the second half of a double click, and that half
    /// met what was in the place of the button by then: "Add" added DeskUse to a client and took
    /// it out again, and two clicks on Pause let the AI go on.
    #[test]
    fn one_press_has_one_effect() {
        let core = console_js("core.js");
        let guard = core
            .split("document.addEventListener('click', (e) => {")
            .nth(1)
            .expect("the guard");
        // It hears of a click before anything else does.
        let end = guard.split("\n}").nth(1).unwrap();
        assert!(end.starts_with(", true);"), "{end}");
        let taken = guard.find("press = {").unwrap();
        let stops =
            "if ((waits || (again && Date.now() < press.until)) && !node.matches(HOLDS_BACK))";
        assert!(
            guard.find(stops).unwrap() < taken,
            "a press that waits stays the last one"
        );
        // What holds the AI back always works at once.
        for button in ["#btnPause", "#btnStop", "[data-decision=\"deny\"]"] {
            let line = core.lines().find(|l| l.starts_with("const HOLDS_BACK = "));
            assert!(line.unwrap().contains(button), "{button}");
        }
        let post = function_of(console_js("api.js"), "post");
        let busy = "getAttribute('aria-busy') === 'true' && !busyBtn.matches(HOLDS_BACK)";
        assert!(post.find(busy).unwrap() < post.find("await fetch(").unwrap());
        assert_eq!(post.matches("settle(own);").count(), 2);
        // The page is up to date before the button works again.
        let over = post.find("removeAttribute('aria-busy')").unwrap();
        assert!(post.find("await refreshStatus();").unwrap() < over);
        // Nor does it reach another view, or what was under a dialog.
        assert!(
            function_of(console_js("shell.js"), "applyRoute").contains("settle(press, press.at);")
        );
        assert!(function_of(console_js("main.js"), "wire")
            .contains("'close', () => settle(press, press.at)"));
        // Whatever changes something goes that way. The other one is the sign-in.
        let requests = CONSOLE_JS
            .iter()
            .map(|(_, s)| s.matches("method: 'POST'").count());
        assert_eq!(requests.sum::<usize>(), 2);
        // A command that is chosen with Enter closes the list, and what had the focus before
        // must not get a second Enter.
        let palette = function_of(console_js("palette.js"), "runPalette");
        assert!(palette.find("close();").unwrap() < palette.find("settle(press);").unwrap());
        // The focus does not go to the button that undoes it either.
        assert!(function_of(console_js("connect.js"), "clientRow").contains("dataset.focus"));
        assert!(function_of(console_js("live.js"), "syncList").contains("[data-focus]"));
    }

    /// What the server says about a client has words on the page. A folder that Windows empties
    /// gets into no client from here.
    #[test]
    fn every_state_of_a_client_has_words() {
        let connect = console_js("connect.js");
        let row = function_of(connect, "clientRow");
        for state in ["not_added", "added", "moved", "other", "unreadable"] {
            assert!(row.contains(&format!("{state}: t(")), "{state}");
        }
        for problem in ["by_hand", "client_refused", "busy"] {
            let words = format!("{problem}: 'web.clients.err_");
            assert!(connect.contains(&words), "{problem}");
        }
        let (stays, goes) = row.split_once("if (temporary) return li;").unwrap();
        assert!(stays.contains("t('web.clients.remove'), true"));
        for adds in ["add", "use_this", "replace"] {
            assert!(goes.contains(&format!("t('web.clients.{adds}'), false")));
        }
        assert!(!stays.contains(", false, true)"));
        // The command of a client can take a minute, and the page does not give up on it.
        let api = console_js("api.js");
        assert!(api.contains("const TAKES_LONG = /\\/(tunnel|clients)\\//;"));
        assert!(function_of(api, "post").contains("TAKES_LONG.test(path) ? null : "));
        assert!(
            function_of(connect, "connectClient").contains("if (!d) { loadClients(); return; }")
        );
    }

    /// The person runs the steps that they have read, and a refusal says what to do about it.
    #[test]
    fn run_sends_what_the_page_shows() {
        let run = function_of(console_js("recipes.js"), "runRecipe");
        assert!(run.contains("text: r.text"));
        // Only opening the view, or being told that it has changed, takes in other steps than
        // those that they have read.
        assert!(run.contains("if (why === 'RECIPE_CHANGED') changed = r.name;"));
        assert!(run.contains("else loadRecipes(false, changed);"));
        let fresh = CONSOLE_JS
            .iter()
            .map(|(_, js)| js.matches("loadRecipes(true)").count());
        assert_eq!(fresh.sum::<usize>(), 1);
        // An argument that a click has must not stand for the name of another action.
        let step = function_of(console_js("recipes.js"), "recipeStep");
        assert!(step.contains("step.action === 'click' ? take('button', BUTTON)"));
        let api = console_js("api.js");
        for refused in [
            "own_input",
            "RECIPE_CHANGED",
            "USER_CONTROL",
            "HUMAN_TAKEOVER",
            "EMERGENCY_STOPPED",
        ] {
            assert!(api.contains(&format!("{refused}: 'web.")), "{refused}");
        }
    }

    /// What nobody can see in a name or a command is marked in the console as it is in a request
    /// for approval (`visible` in asking.rs).
    #[test]
    fn unseen_characters_are_marked_as_in_an_approval() {
        let between = |text: &'static str, from: &str, to: &str| {
            let rest = text.split(from).nth(1).expect(from);
            rest.split(to).next().unwrap()
        };
        let class = between(console_js("live.js"), "const UNSEEN = /", "/gu;");
        let class = Regex::new(class).unwrap();
        let asking = include_str!("../../winuse-security/src/asking.rs");
        let list = between(asking, "out.push('\\u{2421}'),", "=> out.push_str");
        let listed = Regex::new(r"'\\u\{([0-9a-f]+)\}'(?:\.\.='\\u\{([0-9a-f]+)\}')?").unwrap();
        let code = |hex: &str| u32::from_str_radix(hex, 16).unwrap();
        let listed: Vec<(u32, u32)> = listed
            .captures_iter(list)
            .map(|m| {
                (
                    code(&m[1]),
                    code(m.get(2).unwrap_or(m.get(1).unwrap()).as_str()),
                )
            })
            .collect();
        assert!(listed.len() > 10, "{listed:?}");
        for n in (0..0x3000).chain(0xfe00..0x10000).chain(0xdff80..0xe0100) {
            let Some(c) = char::from_u32(n) else { continue };
            let control = c.is_ascii_control() && !matches!(c, '\n' | '\t');
            let unseen = control || listed.iter().any(|(from, to)| (*from..=*to).contains(&n));
            assert_eq!(class.is_match(c.encode_utf8(&mut [0; 4])), unseen, "{n:x}");
        }
    }

    /// Only a value that has to be filled in is drawn as one, and a step tells what it presses.
    #[test]
    fn a_step_of_a_recipe_is_told_whole() {
        let recipes = console_js("recipes.js");
        assert!(function_of(recipes, "withGaps").contains("values.includes(gap)"));
        let step = function_of(recipes, "recipeStep");
        for name in ["press_enter", "clear_first", "button", "clicks"] {
            assert!(step.contains(&format!("take('{name}', ")), "{name}");
        }
        // Whatever has no words is there by its name.
        assert!(step.contains("Object.entries(more)"));
    }

    /// A batch that ended before its first step has no step that says why.
    #[test]
    fn a_batch_that_failed_as_a_whole_says_why() {
        let live = console_js("live.js");
        assert!(function_of(live, "batchBlock").contains("(batchFailed(g) ? 'error' : 'ok')"));
        let summary = function_of(live, "batchSummary");
        assert!(summary.contains("!failed && batchFailed(g) ? errorText(g.whole)"));
    }

    /// The page goes on waiting for a client when the person has run a recipe.
    #[test]
    fn what_the_person_runs_is_no_client() {
        let actions = console_js("actions.js");
        let begun = "if (!data.by_person) { S.askedAt = at; S.clientSeen = true; }";
        assert!(function_of(actions, "receive").contains(begun));
        let status = function_of(actions, "takeStatus");
        assert!(status.contains("!e.by_person && actionName(e) !== 'signin'"));
        assert_eq!(actions.matches("S.clientSeen = true").count(), 3);
    }

    /// An agent on this PC has a DeskUse of its own, and what it keeps makes no event here.
    #[test]
    fn an_open_list_of_recipes_is_read_again() {
        let main = console_js("main.js");
        let again = function_of(main, "lookAgain");
        assert!(again.contains("if (view === 'recipes') loadRecipes();"));
        assert!(main.contains("addEventListener('focus', lookAgain);"));
        assert!(main.contains("beat(); lookAgain(); }"));
        let beat = function_of(console_js("shell.js"), "beat");
        assert!(beat.contains("recipesAt >= RECIPES_EVERY_MS) loadRecipes();"));
        // The age is written again, and the card with what is typed into it stays.
        let render = function_of(console_js("recipes.js"), "renderRecipes");
        assert!(render.contains("(r) => r.text, recipeCard);"));
        assert!(render.contains("agoText(r.age_sec)"));
    }

    /// What a view asks for without a key it asks for again when there is one.
    #[test]
    fn an_unlocked_view_is_loaded_again() {
        let get = function_of(console_js("api.js"), "getJson");
        let no_key = get.find("if (!getToken()) return null;").unwrap();
        assert!(no_key < get.find("await fetch(").unwrap());
        assert!(function_of(console_js("shell.js"), "showLock").contains("viewIsEmpty = true;"));
        let loads = "if (viewIsEmpty) { viewIsEmpty = false; onView(true); }";
        assert!(function_of(console_js("main.js"), "renderAll").contains(loads));
    }

    /// A card is found by its id, its buttons say which recipe they are about, and the keyboard
    /// goes on where a deleted one was.
    #[test]
    fn the_cards_of_the_recipes_can_be_told_apart() {
        let recipes = console_js("recipes.js");
        let card = function_of(recipes, "recipeCard");
        assert!(card.contains("const id = 'recipe-' + recipeCards++;"));
        for label in ["(start, 'web.recipes.run')", "(drop, 'web.recipes.delete')"] {
            assert!(card.contains(&format!("labelled{label}")), "{label}");
        }
        let render = function_of(recipes, "renderRecipes");
        assert!(render.contains("|| $('main')).focus("));
    }

    /// The body of a function at the top level of a script.
    fn function_of<'a>(script: &'a str, name: &str) -> &'a str {
        script
            .split(&format!("function {name}("))
            .nth(1)
            .and_then(|rest| rest.split("\n}\n").next())
            .unwrap_or_else(|| panic!("{name}"))
    }

    /// An address that somebody typed or cut off must not stop the page while it starts.
    #[test]
    fn a_broken_address_opens_the_view_without_its_ending() {
        let route = function_of(console_js("shell.js"), "readRoute");
        assert!(route.contains("try { detail = decodeURIComponent("));
        assert_eq!(route.matches("decodeURIComponent").count(), 1);
    }

    /// The signs are judged again when a picture arrives: a pointer that was outside the last
    /// one belongs on the next one when that shows the place.
    #[test]
    fn a_new_picture_shows_the_action_that_is_inside_it() {
        let scene = console_js("scene.js");
        let set_view = scene
            .split("setView: (rect) => {")
            .nth(1)
            .and_then(|rest| rest.split("\n    },").next())
            .unwrap();
        assert!(set_view.contains("if (!goal || !active) return;"));
        assert!(set_view.contains("showPointer(inside(goal));"));
        assert!(set_view.contains("frameTarget();"));
    }

    /// The list of keys names what works at that moment, not what could.
    #[test]
    fn the_list_of_keys_names_only_keys_that_work() {
        let palette = console_js("palette.js");
        let open = function_of(palette, "openKeys");
        let works = "d.guards_enabled === true && \
            (d.hotkey_registered === true || d.hotkey_at_work === true)";
        assert!(open.contains(works));
        assert!(open.contains("(!k.single || singleKeys()) && (!k.stop || stop)"));
        for script in CONSOLE_JS.iter().map(|(_, script)| script) {
            assert!(script.matches("$('keysDlg').showModal()").count() <= 1);
        }
        for single in ["'1', '–', '7'", "'/'", "'P'", "'L'", "'F'", "'?'"] {
            let row = palette
                .lines()
                .find(|line| line.contains(&format!("keys: [{single}]")))
                .expect(single);
            assert!(row.contains("single: true"), "{row}");
        }
    }

    /// High contrast colours of Windows take away backgrounds. What is drawn with one needs a
    /// colour of the system there, or it is gone.
    #[test]
    fn charts_are_drawn_in_high_contrast_colours() {
        let sheet = |name: &str| {
            let (_, css) = CONSOLE_CSS.iter().find(|(file, _)| *file == name).unwrap();
            css.split("@media (forced-colors: active) {")
                .nth(1)
                .and_then(|rest| rest.split("\n}").next())
                .unwrap_or_else(|| panic!("{name}"))
        };
        assert!(sheet("activity.css").contains(".col b { background: CanvasText; }"));
        assert!(sheet("diagnostics.css").contains(".lat-line, .k50 { background: CanvasText; }"));
        assert!(sheet("diagnostics.css").contains(".k95 { border: 2px solid CanvasText;"));
        assert!(sheet("live.css").contains("i[data-phase] { forced-color-adjust: none; }"));
    }

    /// An icon that nothing shows is weight only.
    #[test]
    fn every_icon_of_the_console_is_used() {
        let scripts: String = CONSOLE_JS.iter().map(|(_, script)| *script).collect();
        let id = Regex::new("<symbol[^>]* id=\"([^\"]+)\"").unwrap();
        let mut seen = 0;
        for icon in id.captures_iter(&format!("{ICONS_SVG}{CONSOLE_ICONS_SVG}")) {
            let name = &icon[1];
            let shown = CONSOLE_HTML.contains(&format!("#{name}\""))
                || scripts.contains(&format!("#{name}'"))
                || scripts.contains(&format!("'{name}'"));
            assert!(shown, "{name}");
            seen += 1;
        }
        assert!(seen > 30, "{seen}");
    }

    /// One response per language, within the budget that is stated above.
    #[test]
    fn the_console_stays_within_its_page_budget() {
        for loc in Locale::all() {
            let size = console_page(loc).len();
            assert!(
                size <= CONSOLE_PAGE_BUDGET,
                "the console in {loc} has {size} bytes, more than {CONSOLE_PAGE_BUDGET}"
            );
        }
        // Text that only the server uses is not in it.
        assert!(!console_page(Locale::EN).contains("tray.menu.exit"));
        assert!(!console_page(Locale::EN).contains("web.consent."));
    }

    /// Every file of the console is on the page once, and what is left out on the way there is
    /// comments and indentation only.
    #[test]
    fn assets_lose_their_comments_and_nothing_else() {
        for (name, _) in CONSOLE_CSS.iter().chain(CONSOLE_JS) {
            let token = format!("{{{{include:{name}}}}}");
            assert_eq!(CONSOLE_HTML.matches(&token).count(), 1, "{name}");
        }
        let css = "/* one */\na { b: c; } /* gone */\n/* two\n   lines */ d { e: f; }\n\n  /* x */ /* y */ g {}\n";
        assert_eq!(without_comments("x.css", css), "a{b:c}\nd{e:f}\ng{}\n");
        let js = "// one\n  let a = 'http://x'; // gone\n\n    // two\n/* kept */ b();\n";
        assert_eq!(
            without_comments("x.js", js),
            "let a = 'http://x';\n/* kept */ b();\n"
        );
        assert_eq!(
            without_comments("x.svg", "<!-- a\n b -->\n<svg/>\n"),
            "<svg/>\n"
        );
        assert_eq!(
            without_comments(
                "x.html",
                "  <p>\n    a\n  <pre>{\n    b\n  }</pre>\n    c\n"
            ),
            "<p>\na\n<pre>{\n    b\n  }</pre>\nc\n"
        );
        for (name, sheet) in CONSOLE_CSS.iter().chain(&[
            ("tokens.css", BRAND_TOKENS_CSS),
            ("base.css", BASE_CSS),
            ("page.css", PAGE_CSS),
        ]) {
            let left = without_comments(name, sheet);
            assert!(!left.contains("/*") && !left.contains("*/"), "{name}");
            for quoted in left.split('"').skip(1).step_by(2) {
                assert!(
                    quoted.len() < 80,
                    "{name}: a string over a comment: {quoted}"
                );
            }
            // One of these signs in a string would lose its space.
            for quote in ['"', '\''] {
                for quoted in left.split(quote).skip(1).step_by(2) {
                    assert!(!quoted.contains([';', ',', ':', '{']), "{name}: {quoted}");
                }
            }
        }
        for (name, script) in CONSOLE_JS
            .iter()
            .copied()
            .chain([("theme.js", THEME_JS), ("i18n.js", I18N_JS)])
        {
            // A line would end in the middle of a string that has ` // ` in it.
            for line in script.lines().filter(|line| !line.trim().starts_with("//")) {
                if let Some((code, _)) = line.split_once(" // ") {
                    for quote in ['\'', '"', '`'] {
                        assert!(code.matches(quote).count() % 2 == 0, "{name}: {line}");
                    }
                }
            }
            // Text over several lines would lose its indentation.
            for line in without_comments(name, script).lines() {
                assert!(line.matches('`').count() % 2 == 0, "{name}: {line}");
            }
            // The files are in every build, also in one without the Chinese catalog.
            assert!(
                !script
                    .chars()
                    .any(|c| ('\u{3040}'..='\u{9fff}').contains(&c)),
                "{name}: texts belong in the catalogs"
            );
        }
    }

    /// `tokens.css` has the light theme twice: for a system that asks for it and for a visitor
    /// who chose it. The console and the documentation site use both.
    #[test]
    fn both_copies_of_the_light_theme_are_the_same() {
        let values = |start: &str| -> Vec<String> {
            let block = &BRAND_TOKENS_CSS[BRAND_TOKENS_CSS.find(start).unwrap() + start.len()..];
            let block = &block[..block.find('}').unwrap()];
            Regex::new(r"(--gwu-[a-z0-9-]+): ([^;]+);")
                .unwrap()
                .captures_iter(block)
                .map(|c| format!("{}: {}", &c[1], &c[2]))
                .collect()
        };
        let system = values(":root:not([data-theme]) {");
        assert!(system.len() > 30);
        assert_eq!(system, values("\n[data-theme=\"light\"] {"));
        let names = |list: &[String]| -> BTreeSet<String> {
            list.iter()
                .map(|v| v.split(':').next().unwrap().to_string())
                .collect()
        };
        let dark = values(":root, [data-theme=\"dark\"] {");
        assert_eq!(names(&dark), names(&system), "a token is in one theme only");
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
                // One palette: the brand tokens file.
                assert!(
                    html.contains(&include_asset("tokens.css").unwrap()),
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
        let approvals = console_js("approvals.js");
        let focus_lines: Vec<&str> = CONSOLE_JS
            .iter()
            .flat_map(|(_, script)| script.lines())
            .filter(|line| line.contains(".focus("))
            .collect();
        for (name, script) in CONSOLE_JS {
            assert!(
                !script.contains("$('approvalList').querySelector('button')"),
                "{name}"
            );
        }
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
        let approvals_code = approvals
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
        // Bringing another request into focus moves the cards, too.
        let pick_code = approvals
            .split("function pickApproval(")
            .nth(1)
            .and_then(|rest| rest.split("\nfunction ").next())
            .expect("pickApproval");
        assert!(pick_code.contains("holdApprovals();"));
        let build_code = approvals
            .split("function buildApproval(")
            .nth(1)
            .and_then(|rest| rest.split("\nfunction ").next())
            .expect("buildApproval");
        assert!(build_code
            .contains("if (decision !== 'deny' && Date.now() < approveGuardUntil) return;"));
        assert!(approvals.contains("const APPROVE_SETTLE_MS = 800;"));
    }

    /// Every rule that makes DeskUse ask says why in words. The rules are listed by the name the
    /// policy gives them; the line of the server stays readable under the details.
    #[test]
    fn every_rule_that_asks_is_explained() {
        let approvals = console_js("approvals.js");
        let rule = Regex::new(r#"PolicyDecision::approve\(\s*"([a-z_]+)""#).unwrap();
        let mut rules = BTreeSet::new();
        for source in [
            include_str!("../../winuse-security/src/policy.rs"),
            include_str!("tools.rs"),
            include_str!("tools/chrome_ext.rs"),
        ] {
            let code = source.split("\nmod tests {").next().unwrap();
            rules.extend(rule.captures_iter(code).map(|c| c[1].to_string()));
        }
        assert!(rules.len() > 15, "{rules:?}");
        for rule in rules {
            let why = winuse_security::rule_in_words(&rule);
            assert!(!why.is_empty(), "{rule}");
        }
        assert!(approvals.contains("setText(q('.a-rule'), I18N.pick(a.why, "));
        assert!(approvals.contains("'\\n' + String(a.summary || ''));"));
        assert!(CONSOLE_HTML.contains("<p class=\"mono a-raw\"></p>"));
    }

    /// Security review S-04: the person who approves sees the whole command. The summary is
    /// written as it came, wrapped and never shortened, and the page says so when a long one
    /// has to be scrolled. Only the word that the log puts before a command is left out.
    #[test]
    fn an_approval_shows_the_whole_command() {
        let approvals = console_js("approvals.js");
        assert!(approvals.contains("setText(q('.approval-summary'), requestText(a));"));
        // The sentence comes from the server, which tests that it holds all of the command.
        assert!(approvals
            .contains("const requestText = (a) => I18N.pick(a.said, String(a.summary || ''));"));
        assert!(CONSOLE_HTML.contains("data-i18n=\"web.approval.more\""));
        assert!(approvals.contains("setText(q('.approval-quote'), String(a.quote || ''));"));
        let page = console_page(Locale::EN);
        for class in [".approval-summary", ".approval-quote"] {
            let rule = page
                .split(&format!("\n{class}{{"))
                .nth(1)
                .and_then(|rest| rest.split('}').next())
                .expect(class);
            for part in [
                "overflow:auto;",
                "overflow-wrap:anywhere;",
                "white-space:pre-wrap;",
            ] {
                assert!(rule.contains(part), "{class}: {part}");
            }
            assert!(!rule.contains("text-overflow") && !rule.contains("line-clamp"));
        }
    }

    /// An action, a part of one, or an error that the page has no words for is shown by the name
    /// it has in the program.
    #[test]
    fn the_page_has_words_for_every_action_part_and_error() {
        let actions = console_js("actions.js");
        let mut everything = winuse_common::AppConfig::default();
        everything.system_tools.enable_chrome_extension = true;
        everything.system_tools.chrome_allow_javascript = true;
        for action in crate::tools::allowed_actions(&everything) {
            let named = [format!("\n  {action}: {{ icon: "), format!(" {action}: '")];
            assert!(named.iter().any(|n| actions.contains(n)), "{action}");
        }
        let part = Regex::new(r#"\bphase\("([a-z]+)"\)"#).unwrap();
        let known = actions.split("const PHASE_OF = {").nth(1).unwrap();
        let known = known.split('}').next().unwrap();
        for source in [
            include_str!("tools.rs"),
            include_str!("tools/aim.rs"),
            include_str!("tools/desktop.rs"),
            include_str!("tools/find.rs"),
            include_str!("tools/people.rs"),
            include_str!("tools/programs.rs"),
            include_str!("tools/read.rs"),
            include_str!("tools/wait.rs"),
        ] {
            let code = source.split("\nmod tests {").next().unwrap();
            for name in part.captures_iter(code).map(|c| c[1].to_string()) {
                // Checks are "the rest".
                let rest = name == "check";
                assert_eq!(known.contains(&format!(" {name}: ")), !rest, "{name}");
            }
        }
        let code = Regex::new(r#"=> "([A-Z_]+)","#).unwrap();
        let errors = include_str!("../../winuse-common/src/error.rs");
        let errors = errors.split("pub fn code(").nth(1).unwrap();
        let errors = errors.split("\n    }\n").next().unwrap();
        assert!(code.captures_iter(errors).count() > 20);
        for name in code.captures_iter(errors).map(|c| c[1].to_string()) {
            assert!(actions.contains(&format!(" {name}: 'web.err.")), "{name}");
        }
    }

    /// A command that waits for an answer while another client clicks: the control under the
    /// pointer has nothing to do with it and must not be drawn as what the AI wants to use.
    #[test]
    fn an_approval_is_drawn_with_the_mark_of_its_own_action_only() {
        let actions = console_js("actions.js");
        assert_eq!(actions.matches("S.approvalMarks.set(").count(), 1);
        assert!(actions.contains(
            "if (run && run.action === actionName(data.ticket) && S.aim.at >= run.at) S.approvalMarks.set("
        ));
    }

    /// The live view can open while an action runs: at the first start it does, and after a look
    /// at an earlier picture. The aim of that action has come before and does not come again.
    #[test]
    fn the_live_view_opens_with_the_action_that_runs() {
        let live = console_js("live.js");
        assert!(live.contains("if (first && mode === 'live') drawRunning();"));
        assert!(live.contains("renderPicture().then(drawRunning);"));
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
        for (name, script) in CONSOLE_JS
            .iter()
            .copied()
            .chain([("theme.js", THEME_JS), ("i18n.js", I18N_JS)])
        {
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
        let everywhere: Vec<Locale> = Locale::all().collect();
        let catalogs = script_safe_json(&web_catalogs_json(&everywhere, |_| true));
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
            code_challenge: "{{include:core.js}}".into(),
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
        assert!(html.contains("value=\"{{include:core.js}}\""));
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
