use std::collections::{HashMap, HashSet, VecDeque};
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use anyhow::Result;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use parking_lot::{Mutex, RwLock};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use winuse_common::{
    random_hex, random_token, ActionLogEntry, AuthConfig, RiskLevel, RuntimeState, UiMessage,
    UtcTimestamp,
};

use crate::policy::PolicyEngine;

const MAX_DCR_CLIENTS: usize = 256;
/// Lifetime of a one-time authorization code.
const AUTH_CODE_TTL_SEC: i64 = 300;
/// Replay grace window (seconds) after a refresh token is rotated, for a public client (one with
/// no client secret). If such a client times out before storing the rotated token pair and
/// retries with the previous refresh token within this window, the server idempotently returns
/// the already-issued successor token pair instead of failing with `invalid_grant`.
///
/// A client that authenticates with its secret on every refresh (Gemini does) gets no window of
/// this kind: its previous refresh token keeps returning the successor for as long as the
/// successor is the live token of the grant, that is until the successor is itself refreshed or
/// revoked, and the previous token has not reached its own expiry. A refresh by Gemini a quarter
/// of an hour after a rotation was once refused with `invalid_grant` (most likely it carried the
/// previous refresh token, past the 60-second window), and Gemini then dropped the connection
/// until the person connected it again.
const REFRESH_ROTATION_GRACE_SEC: i64 = 60;
const MAX_DCR_REGISTRATIONS_PER_MIN: usize = 20;
const MAX_DCR_REDIRECT_URIS: usize = 8;
const MAX_DCR_URI_LEN: usize = 512;
const MAX_DCR_CLIENT_NAME_LEN: usize = 128;

/// Name given to a client that registered without a `client_name` (or with a blank one). The
/// consent page shows the name as "who is asking", so the server must not put a product or
/// company name there that the client never stated. English in every locale, like the
/// client-chosen names it stands in for.
pub const UNNAMED_CLIENT_NAME: &str = "Unnamed MCP client";

/// What earlier versions stored for such a client. A store written by them still holds this
/// name, so it is shown as unnamed too.
const LEGACY_UNNAMED_CLIENT_NAME: &str = "Google Gemini Custom Connector";

/// The name to store for a newly registered client: what it stated, trimmed and capped, or
/// `UNNAMED_CLIENT_NAME` when it stated nothing.
fn registered_client_name(stated: Option<&str>) -> String {
    let name: String = stated
        .unwrap_or("")
        .trim()
        .chars()
        .take(MAX_DCR_CLIENT_NAME_LEN)
        .collect();
    if name.trim().is_empty() {
        UNNAMED_CLIENT_NAME.to_string()
    } else {
        name
    }
}

/// The name the consent page shows for a stored client.
fn displayed_client_name(stored: &str) -> String {
    let name = stored.trim();
    if name.is_empty() || name == LEGACY_UNNAMED_CLIENT_NAME {
        UNNAMED_CLIENT_NAME.to_string()
    } else {
        name.to_string()
    }
}
const MAX_PAIRING_FAILURES_BEFORE_ROTATE: u32 = 5;
const GLOBAL_PAIRING_ATTEMPTS_PER_MIN: usize = 5;
const GLOBAL_PAIRING_FAILURES_PER_HOUR: usize = 15;
const MAX_TRACKED_RATE_LIMIT_CLIENTS: usize = 512;

#[derive(Debug, Clone)]
pub enum RegisterError {
    BadRequest(String),
    RateLimited {
        retry_after_sec: u64,
        message: String,
    },
}

/// Consent-form failure. The message is shown to the human on the consent page: pairing-code
/// problems are localized (all compiled locales), protocol errors are English diagnostics.
#[derive(Debug, Clone)]
pub enum AuthorizeError {
    BadRequest(UiMessage),
    RateLimited {
        retry_after_sec: u64,
        message: UiMessage,
    },
}

impl AuthorizeError {
    pub fn message(&self) -> &str {
        match self {
            Self::BadRequest(m) | Self::RateLimited { message: m, .. } => &m.text,
        }
    }
}

/// Everything the interactive OAuth consent page displays or posts back. All fields are
/// untrusted request data (or client-registered names): the page renderer must escape them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConsentPageData {
    pub client_name: String,
    pub client_id: String,
    pub redirect_uri: String,
    /// `scheme://host[:port]` of the redirect target, shown for anti-phishing visibility.
    pub redirect_host: String,
    pub scope: String,
    pub state: String,
    pub code_challenge: String,
    pub code_challenge_method: String,
    pub resource: String,
    pub require_pairing_code: bool,
}

#[derive(Debug, Clone)]
struct ClientAttemptState {
    consecutive_failures: u32,
    locked_until: Option<Instant>,
    last_seen: Instant,
}

#[derive(Debug, Default)]
struct PairingRateLimiter {
    per_client: HashMap<String, ClientAttemptState>,
    global_minute_window: VecDeque<Instant>,
    global_hour_failures: VecDeque<Instant>,
    global_locked_until: Option<Instant>,
    rotation_strikes: u32,
    failures_on_current_code: u32,
}

impl PairingRateLimiter {
    fn check_allowed(
        &mut self,
        client_key: &str,
        oauth_client_id: &str,
        now: Instant,
    ) -> Result<(), u64> {
        if let Some(until) = self.global_locked_until {
            if until > now {
                return Err(until.saturating_duration_since(now).as_secs().max(1));
            }
            self.global_locked_until = None;
        }

        let hour_cutoff = now
            .checked_sub(std::time::Duration::from_secs(3600))
            .unwrap_or(now);
        while self
            .global_hour_failures
            .front()
            .is_some_and(|t| *t < hour_cutoff)
        {
            self.global_hour_failures.pop_front();
        }
        if self.global_hour_failures.len() >= GLOBAL_PAIRING_FAILURES_PER_HOUR {
            let retry = self
                .global_hour_failures
                .front()
                .map(|oldest| {
                    let elapsed = now.saturating_duration_since(*oldest).as_secs();
                    3600u64.saturating_sub(elapsed).max(60)
                })
                .unwrap_or(300);
            return Err(retry);
        }

        let min_cutoff = now
            .checked_sub(std::time::Duration::from_secs(60))
            .unwrap_or(now);
        while self
            .global_minute_window
            .front()
            .is_some_and(|t| *t < min_cutoff)
        {
            self.global_minute_window.pop_front();
        }
        if self.global_minute_window.len() >= GLOBAL_PAIRING_ATTEMPTS_PER_MIN {
            let retry = self
                .global_minute_window
                .front()
                .map(|oldest| {
                    let elapsed = now.saturating_duration_since(*oldest).as_secs();
                    60u64.saturating_sub(elapsed).max(1)
                })
                .unwrap_or(15);
            return Err(retry);
        }

        for key in [client_key, &format!("cid:{oauth_client_id}")] {
            if let Some(st) = self.per_client.get(key) {
                if let Some(until) = st.locked_until {
                    if until > now {
                        let wait = until.saturating_duration_since(now).as_secs().max(1);
                        return Err(wait);
                    }
                }
            }
        }
        self.global_minute_window.push_back(now);
        Ok(())
    }

    fn bump_bucket(&mut self, key: &str, now: Instant) -> u64 {
        if self.per_client.len() >= MAX_TRACKED_RATE_LIMIT_CLIENTS
            && !self.per_client.contains_key(key)
        {
            if let Some(oldest_key) = self
                .per_client
                .iter()
                .min_by_key(|(_, v)| v.last_seen)
                .map(|(k, _)| k.clone())
            {
                self.per_client.remove(&oldest_key);
            }
        }
        let entry = self
            .per_client
            .entry(key.to_string())
            .or_insert_with(|| ClientAttemptState {
                consecutive_failures: 0,
                locked_until: None,
                last_seen: now,
            });
        entry.consecutive_failures = entry.consecutive_failures.saturating_add(1);
        entry.last_seen = now;
        let exp = (entry.consecutive_failures.saturating_sub(1)).min(6);
        let backoff_sec = (1u64 << exp).min(60);
        entry.locked_until = Some(now + std::time::Duration::from_secs(backoff_sec));
        backoff_sec
    }

    /// Record a failed pairing attempt. Returns `(should_rotate_code, backoff_sec)`.
    fn record_failure(
        &mut self,
        client_key: &str,
        oauth_client_id: &str,
        now: Instant,
    ) -> (bool, u64) {
        let b1 = self.bump_bucket(client_key, now);
        let b2 = if !oauth_client_id.is_empty() {
            self.bump_bucket(&format!("cid:{oauth_client_id}"), now)
        } else {
            0
        };
        let mut backoff_sec = b1.max(b2);

        self.global_hour_failures.push_back(now);
        self.failures_on_current_code = self.failures_on_current_code.saturating_add(1);
        let should_rotate = self.failures_on_current_code >= MAX_PAIRING_FAILURES_BEFORE_ROTATE;
        if should_rotate {
            self.failures_on_current_code = 0;
            self.rotation_strikes = self.rotation_strikes.saturating_add(1);
            let global_cooldown = match self.rotation_strikes {
                1 => 60u64,
                2 => 180u64,
                _ => 600u64,
            };
            self.global_locked_until = Some(now + std::time::Duration::from_secs(global_cooldown));
            backoff_sec = backoff_sec.max(global_cooldown);
        }
        (should_rotate, backoff_sec)
    }

    fn record_success(&mut self, client_key: &str, oauth_client_id: &str) {
        self.per_client.remove(client_key);
        self.per_client.remove(&format!("cid:{oauth_client_id}"));
        self.global_hour_failures.clear();
        self.failures_on_current_code = 0;
        self.rotation_strikes = 0;
        self.global_locked_until = None;
    }

    fn reset_local_lock(&mut self) {
        self.global_locked_until = None;
        self.global_minute_window.clear();
        self.global_hour_failures.clear();
        self.failures_on_current_code = 0;
        self.rotation_strikes = 0;
        self.per_client.clear();
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OAuthClient {
    pub client_id: String,
    #[serde(default)]
    pub client_secret: Option<String>,
    #[serde(default)]
    pub client_name: String,
    #[serde(default)]
    pub redirect_uris: Vec<String>,
    #[serde(default)]
    pub token_endpoint_auth_method: String,
    #[serde(default)]
    pub created_at: i64,
    #[serde(default)]
    pub authorized: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuthCodeRecord {
    pub code: String,
    pub client_id: String,
    pub redirect_uri: String,
    pub scope: String,
    pub code_challenge: String,
    pub code_challenge_method: String,
    pub resource: Option<String>,
    pub expires_at: i64,
    pub used: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TokenRecord {
    pub access_token: String,
    pub refresh_token: String,
    pub client_id: String,
    pub scope: String,
    pub resource: Option<String>,
    pub access_expires_at: i64,
    pub refresh_expires_at: i64,
    pub revoked: bool,
    /// If non-zero and `>= now`, a recently rotated refresh token may be replayed idempotently
    /// until this Unix timestamp to recover from lost-response retries.
    #[serde(default)]
    pub rotated_grace_until: i64,
    /// Access-token key of the successor `TokenRecord` created when this record was rotated.
    #[serde(default)]
    pub replaced_by_access_token: Option<String>,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
struct PersistedStore {
    #[serde(default)]
    clients: HashMap<String, OAuthClient>,
    #[serde(default)]
    tokens: HashMap<String, TokenRecord>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ClientRegistrationRequest {
    #[serde(default)]
    pub client_name: Option<String>,
    #[serde(default)]
    pub redirect_uris: Vec<String>,
    #[serde(default)]
    pub token_endpoint_auth_method: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AuthorizeQuery {
    pub response_type: Option<String>,
    pub client_id: Option<String>,
    pub redirect_uri: Option<String>,
    pub scope: Option<String>,
    pub state: Option<String>,
    pub code_challenge: Option<String>,
    pub code_challenge_method: Option<String>,
    pub resource: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AuthorizeSubmit {
    pub client_id: String,
    pub redirect_uri: String,
    #[serde(default)]
    pub scope: String,
    #[serde(default)]
    pub state: String,
    #[serde(default)]
    pub code_challenge: String,
    #[serde(default)]
    pub code_challenge_method: String,
    #[serde(default)]
    pub resource: String,
    #[serde(default)]
    pub pairing_code: String,
    #[serde(default)]
    pub decision: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TokenRequest {
    pub grant_type: String,
    #[serde(default)]
    pub code: Option<String>,
    #[serde(default)]
    pub redirect_uri: Option<String>,
    #[serde(default)]
    pub client_id: Option<String>,
    #[serde(default)]
    pub client_secret: Option<String>,
    #[serde(default)]
    pub code_verifier: Option<String>,
    #[serde(default)]
    pub refresh_token: Option<String>,
    #[serde(default)]
    pub resource: Option<String>,
}

/// Full OAuth 2.1 Authorization Server (RFC 9728 / RFC 8414 / RFC 7591 DCR / PKCE S256 / Refresh rotation).
pub struct OAuthServer {
    auth_cfg: AuthConfig,
    store_path: PathBuf,
    runtime: Arc<RuntimeState>,
    policy: RwLock<Option<Arc<PolicyEngine>>>,
    clients: RwLock<HashMap<String, OAuthClient>>,
    codes: RwLock<HashMap<String, AuthCodeRecord>>,
    tokens: RwLock<HashMap<String, TokenRecord>>,
    pairing_limiter: Mutex<PairingRateLimiter>,
    dcr_window: Mutex<VecDeque<Instant>>,
}

impl OAuthServer {
    pub fn new(auth_cfg: AuthConfig, store_path: PathBuf, runtime: Arc<RuntimeState>) -> Arc<Self> {
        let mut persisted = if store_path.exists() {
            fs::read_to_string(&store_path)
                .ok()
                .and_then(|raw| serde_json::from_str::<PersistedStore>(&raw).ok())
                .unwrap_or_default()
        } else {
            PersistedStore::default()
        };

        // Mark previously authorized clients (those holding any token in legacy store) as authorized
        // so they can never be evicted by unauthenticated DCR floods.
        let token_client_ids: std::collections::HashSet<String> = persisted
            .tokens
            .values()
            .filter(|t| !t.revoked)
            .map(|t| t.client_id.clone())
            .collect();
        for (cid, client) in persisted.clients.iter_mut() {
            if token_client_ids.contains(cid) {
                client.authorized = true;
            }
        }

        // Ensure static client is always registered.
        if !auth_cfg.static_client_id.is_empty() {
            persisted
                .clients
                .entry(auth_cfg.static_client_id.clone())
                .or_insert_with(|| OAuthClient {
                    client_id: auth_cfg.static_client_id.clone(),
                    client_secret: Some(auth_cfg.static_client_secret.clone()),
                    client_name: "DeskUse Static Client".to_string(),
                    redirect_uris: vec![
                        "https://gemini.google.com".to_string(),
                        "http://127.0.0.1".to_string(),
                    ],
                    token_endpoint_auth_method: "client_secret_post".to_string(),
                    created_at: UtcTimestamp::now().unix_seconds(),
                    authorized: true,
                });
        }

        Arc::new(Self {
            auth_cfg,
            store_path,
            runtime,
            policy: RwLock::new(None),
            clients: RwLock::new(persisted.clients),
            codes: RwLock::new(HashMap::new()),
            tokens: RwLock::new(persisted.tokens),
            pairing_limiter: Mutex::new(PairingRateLimiter::default()),
            dcr_window: Mutex::new(VecDeque::new()),
        })
    }

    /// Attach a `PolicyEngine` so all loaded and subsequently issued OAuth access tokens, refresh
    /// tokens, and confidential client secrets are automatically scrubbed by `redact_text()`.
    pub fn attach_policy(&self, policy: Arc<PolicyEngine>) {
        if !self.auth_cfg.local_bearer_token.is_empty() {
            policy.register_pinned_runtime_secret(&self.auth_cfg.local_bearer_token);
        }
        if !self.auth_cfg.static_client_secret.is_empty() {
            policy.register_pinned_runtime_secret(&self.auth_cfg.static_client_secret);
        }
        for client in self.clients.read().values() {
            if let Some(ref secret) = client.client_secret {
                policy.register_runtime_secret(secret);
            }
        }
        for rec in self.tokens.read().values() {
            if !rec.revoked {
                policy.register_runtime_secret(&rec.access_token);
                policy.register_runtime_secret(&rec.refresh_token);
            } else if rec.replaced_by_access_token.is_some() {
                // A rotated refresh token that can still be replayed is still a secret.
                policy.register_runtime_secret(&rec.refresh_token);
            }
        }
        *self.policy.write() = Some(policy);
    }

    /// Called when the local operator manually rotates the pairing code from `/ui`,
    /// clearing any remote brute-force cooldown so legitimate local pairing proceeds smoothly.
    pub fn reset_pairing_lock(&self) {
        self.pairing_limiter.lock().reset_local_lock();
    }

    pub fn require_auth(&self) -> bool {
        self.auth_cfg.require_auth
    }

    pub fn require_pairing_code(&self) -> bool {
        self.auth_cfg.require_pairing_code
    }

    /// RFC 9728 Protected Resource Metadata.
    pub fn protected_resource_metadata(&self, origin: &str) -> Value {
        let origin = origin.trim_end_matches('/');
        json!({
            "resource": format!("{origin}/mcp"),
            "authorization_servers": [origin],
            "bearer_methods_supported": ["header"],
            "scopes_supported": ["mcp:desktop", "mcp:system", "mcp:tools"],
            "resource_name": "DeskUse"
        })
    }

    /// RFC 8414 Authorization Server Metadata.
    pub fn authorization_server_metadata(&self, origin: &str) -> Value {
        let origin = origin.trim_end_matches('/');
        json!({
            "issuer": origin,
            "authorization_endpoint": format!("{origin}/oauth/authorize"),
            "token_endpoint": format!("{origin}/oauth/token"),
            "registration_endpoint": format!("{origin}/oauth/register"),
            "revocation_endpoint": format!("{origin}/oauth/revoke"),
            "response_types_supported": ["code"],
            "grant_types_supported": ["authorization_code", "refresh_token"],
            "token_endpoint_auth_methods_supported": ["none", "client_secret_post", "client_secret_basic"],
            "code_challenge_methods_supported": ["S256"],
            "scopes_supported": ["mcp:desktop", "mcp:system", "mcp:tools"]
        })
    }

    /// RFC 7591 Dynamic Client Registration (DCR).
    /// Rate-limited and bounded: unauthenticated registrations stay in memory until authorized
    /// and can NEVER evict an already-authorized client (such as Gemini).
    pub fn register_client(&self, req: ClientRegistrationRequest) -> Result<Value, RegisterError> {
        let now_inst = Instant::now();
        {
            let mut win = self.dcr_window.lock();
            let cutoff = now_inst
                .checked_sub(std::time::Duration::from_secs(60))
                .unwrap_or(now_inst);
            while win.front().is_some_and(|t| *t < cutoff) {
                win.pop_front();
            }
            if win.len() >= MAX_DCR_REGISTRATIONS_PER_MIN {
                let retry = win
                    .front()
                    .map(|oldest| {
                        60u64
                            .saturating_sub(now_inst.saturating_duration_since(*oldest).as_secs())
                            .max(1)
                    })
                    .unwrap_or(15);
                return Err(RegisterError::RateLimited {
                    retry_after_sec: retry,
                    message: format!("too many client registrations; retry after {retry}s"),
                });
            }
            win.push_back(now_inst);
        }

        if req.redirect_uris.is_empty() {
            return Err(RegisterError::BadRequest(
                "redirect_uris is required".to_string(),
            ));
        }
        if req.redirect_uris.len() > MAX_DCR_REDIRECT_URIS {
            return Err(RegisterError::BadRequest(format!(
                "too many redirect_uris (max {MAX_DCR_REDIRECT_URIS})"
            )));
        }
        for uri in &req.redirect_uris {
            if uri.len() > MAX_DCR_URI_LEN {
                return Err(RegisterError::BadRequest(format!(
                    "redirect_uri exceeds max length ({MAX_DCR_URI_LEN} chars)"
                )));
            }
            validate_registered_redirect_uri(uri).map_err(RegisterError::BadRequest)?;
        }
        let client_id = format!("dcr_{}", random_hex(24));
        let auth_method = req
            .token_endpoint_auth_method
            .unwrap_or_else(|| "none".to_string());
        if !matches!(
            auth_method.as_str(),
            "none" | "client_secret_post" | "client_secret_basic"
        ) {
            return Err(RegisterError::BadRequest(format!(
                "unsupported token_endpoint_auth_method '{auth_method}'"
            )));
        }
        let client_secret = if auth_method == "none" {
            None
        } else {
            Some(random_token(32))
        };
        let now = UtcTimestamp::now().unix_seconds();
        let client_name = registered_client_name(req.client_name.as_deref());
        let client = OAuthClient {
            client_id: client_id.clone(),
            client_secret: client_secret.clone(),
            client_name: client_name.clone(),
            redirect_uris: req.redirect_uris.clone(),
            token_endpoint_auth_method: auth_method.clone(),
            created_at: now,
            authorized: false,
        };
        {
            let mut clients = self.clients.write();
            if clients.len() >= MAX_DCR_CLIENTS {
                // ONLY evict oldest UNAUTHORIZED DCR client; NEVER evict static or authorized clients.
                if let Some(oldest_id) = clients
                    .iter()
                    .filter(|(id, c)| {
                        !c.authorized && id.as_str() != self.auth_cfg.static_client_id
                    })
                    .min_by_key(|(_, c)| c.created_at)
                    .map(|(id, _)| id.clone())
                {
                    clients.remove(&oldest_id);
                } else {
                    return Err(RegisterError::RateLimited {
                        retry_after_sec: 60,
                        message: "registered client table is full of authorized clients"
                            .to_string(),
                    });
                }
            }
            clients.insert(client_id.clone(), client);
        }
        // NOTE: Unauthenticated DCR clients are kept in memory only and persisted once authorized,
        // preventing unauthenticated disk-write amplification.

        let mut resp = json!({
            "client_id": client_id,
            "client_id_issued_at": now,
            "client_name": client_name,
            "redirect_uris": req.redirect_uris,
            "grant_types": ["authorization_code", "refresh_token"],
            "response_types": ["code"],
            "token_endpoint_auth_method": auth_method,
        });
        if let Some(secret) = client_secret {
            if let Some(ref pol) = *self.policy.read() {
                pol.register_runtime_secret(&secret);
            }
            resp["client_secret"] = json!(secret);
            resp["client_secret_expires_at"] = json!(0);
        }
        Ok(resp)
    }

    /// Validate an authorization request's client_id, exact registered redirect_uri, and mandatory PKCE S256.
    pub fn validate_authorize_request(
        &self,
        client_id: &str,
        redirect_uri: &str,
        code_challenge: &str,
        code_challenge_method: &str,
    ) -> Result<OAuthClient, String> {
        if client_id.trim().is_empty() {
            return Err("missing client_id".to_string());
        }
        let client = self
            .clients
            .read()
            .get(client_id)
            .cloned()
            .ok_or_else(|| "unknown or unregistered client_id".to_string())?;
        if redirect_uri.trim().is_empty() {
            return Err("missing redirect_uri".to_string());
        }
        url::Url::parse(redirect_uri).map_err(|_| "invalid redirect_uri".to_string())?;
        if !client.redirect_uris.iter().any(|u| u == redirect_uri) {
            return Err(
                "redirect_uri does not exactly match any registered URI for this client"
                    .to_string(),
            );
        }
        validate_pkce_challenge(code_challenge, code_challenge_method)?;
        Ok(client)
    }

    /// Collect what the interactive OAuth consent page shows. The HTML itself is rendered from
    /// the web templates in `winuse-mcp` (`web::render_oauth_consent`), which escapes every value.
    pub fn consent_page_data(&self, q: &AuthorizeQuery) -> ConsentPageData {
        let client_id = q.client_id.as_deref().unwrap_or("");
        let client_name = self
            .clients
            .read()
            .get(client_id)
            .map(|c| displayed_client_name(&c.client_name))
            .unwrap_or_else(|| UNNAMED_CLIENT_NAME.to_string());
        let redirect_uri = q.redirect_uri.as_deref().unwrap_or("");
        let redirect_host = url::Url::parse(redirect_uri)
            .ok()
            .map(|u| match u.port() {
                Some(p) => format!("{}://{}:{}", u.scheme(), u.host_str().unwrap_or(""), p),
                None => format!("{}://{}", u.scheme(), u.host_str().unwrap_or("")),
            })
            .unwrap_or_else(|| redirect_uri.to_string());
        ConsentPageData {
            client_name,
            client_id: client_id.to_string(),
            redirect_uri: redirect_uri.to_string(),
            redirect_host,
            scope: q
                .scope
                .as_deref()
                .unwrap_or("mcp:desktop mcp:system")
                .to_string(),
            state: q.state.as_deref().unwrap_or("").to_string(),
            code_challenge: q.code_challenge.as_deref().unwrap_or("").to_string(),
            code_challenge_method: q
                .code_challenge_method
                .as_deref()
                .unwrap_or("S256")
                .to_string(),
            resource: q.resource.as_deref().unwrap_or("").to_string(),
            require_pairing_code: self.auth_cfg.require_pairing_code,
        }
    }

    /// Process consent form submission and return redirect URL (or structured validation/rate-limit error).
    pub fn handle_authorize_submit(
        &self,
        form: &AuthorizeSubmit,
        client_key: &str,
    ) -> Result<String, AuthorizeError> {
        // 1. Validate registered client_id, exact redirect_uri, and mandatory PKCE S256 BEFORE any redirect.
        let client = self
            .validate_authorize_request(
                &form.client_id,
                &form.redirect_uri,
                &form.code_challenge,
                &form.code_challenge_method,
            )
            .map_err(|e| AuthorizeError::BadRequest(UiMessage::plain(e)))?;

        let mut redirect = url::Url::parse(&form.redirect_uri)
            .map_err(|_| AuthorizeError::BadRequest(UiMessage::plain("Invalid redirect_uri")))?;

        if form.decision == "deny" {
            redirect
                .query_pairs_mut()
                .append_pair("error", "access_denied")
                .append_pair("error_description", "User denied authorization");
            if !form.state.is_empty() {
                redirect.query_pairs_mut().append_pair("state", &form.state);
            }
            return Ok(redirect.to_string());
        }

        if self.auth_cfg.require_pairing_code {
            let now = Instant::now();
            {
                let mut limiter = self.pairing_limiter.lock();
                if let Err(retry_after_sec) =
                    limiter.check_allowed(client_key, &form.client_id, now)
                {
                    return Err(AuthorizeError::RateLimited {
                        retry_after_sec,
                        message: UiMessage::localized(self.runtime.locale(), |loc| {
                            loc.tf("oauth.err.rate_limited", &[("sec", &retry_after_sec)])
                        }),
                    });
                }
            }

            // Atomic verify + rotate prevents two concurrent requests from both redeeming the same code.
            if !self
                .runtime
                .verify_and_rotate_pairing_code(&form.pairing_code)
            {
                let (rotated, backoff_sec) = {
                    let mut limiter = self.pairing_limiter.lock();
                    limiter.record_failure(client_key, &form.client_id, now)
                };
                if rotated {
                    self.runtime.rotate_pairing_code();
                    tracing::warn!(
                        "OAuth pairing code automatically rotated after {MAX_PAIRING_FAILURES_BEFORE_ROTATE} failed attempts (last client={client_key}, global cooldown={backoff_sec}s)"
                    );
                    return Err(AuthorizeError::BadRequest(UiMessage::localized(
                        self.runtime.locale(),
                        |loc| loc.tf("oauth.err.pairing_rotated", &[("sec", &backoff_sec)]),
                    )));
                }
                return Err(AuthorizeError::BadRequest(UiMessage::key(
                    self.runtime.locale(),
                    "oauth.err.pairing_invalid",
                )));
            }

            // Verification succeeded: reset failure counters.
            self.pairing_limiter
                .lock()
                .record_success(client_key, &form.client_id);
        }

        // Promote client to authorized & persist so it can never be evicted by unauthenticated DCR traffic.
        {
            if let Some(c) = self.clients.write().get_mut(&form.client_id) {
                c.authorized = true;
            }
        }
        self.persist();

        self.runtime.log_action(ActionLogEntry {
            detail: Some(format!("source={client_key}")),
            ..ActionLogEntry::event(
                "oauth_authorize",
                format!(
                    "Authorized OAuth client '{}' ({})",
                    client.client_name, client.client_id
                ),
                RiskLevel::L2Medium,
            )
        });

        let code = format!("ac_{}", random_token(36));
        let now_ts = UtcTimestamp::now().unix_seconds();
        let record = AuthCodeRecord {
            code: code.clone(),
            client_id: form.client_id.clone(),
            redirect_uri: form.redirect_uri.clone(),
            scope: if form.scope.is_empty() {
                "mcp:desktop mcp:system".to_string()
            } else {
                form.scope.clone()
            },
            code_challenge: form.code_challenge.clone(),
            code_challenge_method: "S256".to_string(),
            resource: if form.resource.is_empty() {
                None
            } else {
                Some(form.resource.clone())
            },
            expires_at: now_ts + AUTH_CODE_TTL_SEC,
            used: false,
        };
        {
            let mut codes = self.codes.write();
            codes.retain(|_, v| !v.used && v.expires_at >= now_ts);
            codes.insert(code.clone(), record);
        }

        redirect.query_pairs_mut().append_pair("code", &code);
        if !form.state.is_empty() {
            redirect.query_pairs_mut().append_pair("state", &form.state);
        }
        Ok(redirect.to_string())
    }

    fn verify_client_authentication(
        &self,
        expected_client_id: &str,
        req: &TokenRequest,
        basic_auth: Option<&(String, String)>,
        allow_omitted_public_client_id: bool,
    ) -> Result<(), (String, String)> {
        if let (Some(body_cid), Some((basic_cid, _))) = (req.client_id.as_deref(), basic_auth) {
            if body_cid != basic_cid {
                return Err((
                    "invalid_client".into(),
                    "conflicting client_id between Basic auth and request body".into(),
                ));
            }
        }
        let client = self
            .clients
            .read()
            .get(expected_client_id)
            .cloned()
            .ok_or_else(|| ("invalid_client".into(), "unknown client_id".into()))?;

        let provided_cid = req
            .client_id
            .as_deref()
            .or_else(|| basic_auth.map(|(id, _)| id.as_str()));
        match provided_cid {
            Some(cid) => {
                if cid != expected_client_id {
                    return Err(("invalid_client".into(), "client_id mismatch".into()));
                }
            }
            None => {
                if !(allow_omitted_public_client_id && client.token_endpoint_auth_method == "none")
                {
                    return Err(("invalid_client".into(), "missing client_id".into()));
                }
            }
        }

        if client.token_endpoint_auth_method != "none" {
            let expected_secret = client.client_secret.as_deref().ok_or_else(|| {
                (
                    "invalid_client".into(),
                    "client secret not configured".into(),
                )
            })?;
            let provided_secret = match client.token_endpoint_auth_method.as_str() {
                "client_secret_basic" => basic_auth.map(|(_, s)| s.as_str()),
                "client_secret_post" => req
                    .client_secret
                    .as_deref()
                    .or_else(|| basic_auth.map(|(_, s)| s.as_str())),
                _ => basic_auth
                    .map(|(_, s)| s.as_str())
                    .or(req.client_secret.as_deref()),
            };
            let Some(sec) = provided_secret else {
                return Err(("invalid_client".into(), "missing client_secret".into()));
            };
            if !constant_time_eq(expected_secret.as_bytes(), sec.as_bytes()) {
                return Err(("invalid_client".into(), "invalid client_secret".into()));
            }
        }
        Ok(())
    }

    /// Exchange authorization_code or refresh_token for access/refresh tokens.
    pub fn exchange_token(
        &self,
        req: &TokenRequest,
        basic_auth: Option<(String, String)>,
    ) -> Result<Value, (String, String)> {
        let now = UtcTimestamp::now().unix_seconds();

        match req.grant_type.as_str() {
            "authorization_code" => {
                let code = req
                    .code
                    .as_deref()
                    .ok_or_else(|| ("invalid_request".into(), "missing code".into()))?;

                // Step 1: Peek code record and verify client credentials before consuming the code.
                let snapshot = {
                    let codes = self.codes.read();
                    let Some(rec) = codes.get(code) else {
                        return Err(("invalid_grant".into(), "unknown authorization code".into()));
                    };
                    if rec.used || rec.expires_at < now {
                        return Err((
                            "invalid_grant".into(),
                            "authorization code expired or already used".into(),
                        ));
                    }
                    rec.clone()
                };

                self.verify_client_authentication(
                    &snapshot.client_id,
                    req,
                    basic_auth.as_ref(),
                    false,
                )?;

                let req_redirect = req
                    .redirect_uri
                    .as_deref()
                    .ok_or_else(|| ("invalid_request".into(), "missing redirect_uri".into()))?;
                if req_redirect != snapshot.redirect_uri {
                    return Err(("invalid_grant".into(), "redirect_uri mismatch".into()));
                }

                // Mandatory PKCE S256 check (cannot be bypassed by omitting code_challenge).
                if snapshot.code_challenge.is_empty() || snapshot.code_challenge_method != "S256" {
                    return Err(("invalid_grant".into(), "PKCE S256 is required".into()));
                }
                let verifier = req.code_verifier.as_deref().ok_or_else(|| {
                    (
                        "invalid_grant".into(),
                        "missing code_verifier for PKCE".into(),
                    )
                })?;
                if !verify_pkce_s256(verifier, &snapshot.code_challenge) {
                    // Burn the authorization code on PKCE mismatch to prevent verifier probing.
                    if let Some(rec) = self.codes.write().get_mut(code) {
                        rec.used = true;
                    }
                    return Err(("invalid_grant".into(), "PKCE verification failed".into()));
                }

                // Step 2: Atomically mark the authorization code as used.
                {
                    let mut codes = self.codes.write();
                    let Some(rec) = codes.get_mut(code) else {
                        return Err(("invalid_grant".into(), "unknown authorization code".into()));
                    };
                    if rec.used || rec.expires_at < now {
                        return Err((
                            "invalid_grant".into(),
                            "authorization code expired or already used".into(),
                        ));
                    }
                    rec.used = true;
                }

                let tok =
                    self.issue_tokens(&snapshot.client_id, &snapshot.scope, snapshot.resource);
                Ok(tok)
            }
            "refresh_token" => {
                let rt = req
                    .refresh_token
                    .as_deref()
                    .ok_or_else(|| ("invalid_request".into(), "missing refresh_token".into()))?;

                // Step 1: Locate either an active refresh token or a rotated one that still
                // points at its successor (explicit revocation clears the pointer), without
                // mutating yet. Whether a rotated one may be replayed is decided in step 3, once
                // the client is known.
                let (matched_key, old) = {
                    let tokens = self.tokens.read();
                    let found = tokens
                        .iter()
                        .find(|(_, v)| {
                            !v.revoked
                                && constant_time_eq(v.refresh_token.as_bytes(), rt.as_bytes())
                        })
                        .or_else(|| {
                            tokens.iter().find(|(_, v)| {
                                v.revoked
                                    && v.replaced_by_access_token.is_some()
                                    && constant_time_eq(v.refresh_token.as_bytes(), rt.as_bytes())
                            })
                        })
                        .map(|(k, v)| (k.clone(), v.clone()));
                    let Some((key, rec)) = found else {
                        return Err(("invalid_grant".into(), "invalid refresh_token".into()));
                    };
                    if rec.refresh_expires_at < now {
                        return Err(("invalid_grant".into(), "refresh_token expired".into()));
                    }
                    (key, rec)
                };

                // Step 2: Bind refresh token to its owning client & verify confidential client secret.
                // Per RFC 6749 §6, public clients (`none`) may omit `client_id` on refresh,
                // while any supplied `client_id` MUST match and confidential clients MUST authenticate.
                self.verify_client_authentication(&old.client_id, req, basic_auth.as_ref(), true)?;
                // Step 2 has just checked this client's secret, if it has one.
                let secret_client = self
                    .clients
                    .read()
                    .get(&old.client_id)
                    .is_some_and(|c| c.token_endpoint_auth_method != "none");

                // Step 3: Atomically either serve the already-issued successor pair to a replay
                // of a rotated refresh token, or rotate the active refresh token and record its
                // successor.
                let new_access_token = format!("wuat_{}", random_token(44));
                let new_refresh_token = format!("wurt_{}", random_token(48));
                let issued_response = {
                    let mut tokens = self.tokens.write();
                    let Some(rec) = tokens.get(&matched_key).cloned() else {
                        return Err(("invalid_grant".into(), "invalid refresh_token".into()));
                    };
                    if rec.refresh_expires_at < now {
                        return Err(("invalid_grant".into(), "refresh_token expired".into()));
                    }
                    // The record to rotate: the one presented, or the successor of a replayed one
                    // whose access token has run out.
                    let mut rotate_key = matched_key.clone();
                    if rec.revoked {
                        // A replay of a rotated refresh token is answered with its successor while
                        // the successor is still the live token of the grant (not refreshed in
                        // turn, not revoked): within REFRESH_ROTATION_GRACE_SEC for a public
                        // client, until the presented token's own expiry (checked above) for a
                        // client that proved its secret.
                        let successor = rec
                            .replaced_by_access_token
                            .as_ref()
                            .and_then(|k| tokens.get(k).map(|s| (k.clone(), s.clone())))
                            .filter(|(_, s)| !s.revoked && s.refresh_expires_at > now)
                            .filter(|_| secret_client || rec.rotated_grace_until >= now);
                        let Some((succ_key, succ)) = successor else {
                            return Err((
                                "invalid_grant".into(),
                                "refresh_token already rotated, or its grace window is over".into(),
                            ));
                        };
                        if succ.access_expires_at > now {
                            return Ok(json!({
                                "access_token": succ.access_token,
                                "token_type": "Bearer",
                                "expires_in": (succ.access_expires_at - now) as u64,
                                "refresh_token": succ.refresh_token,
                                "scope": succ.scope
                            }));
                        }
                        // The successor's access token has expired since: an access token that
                        // is already dead would only bounce, so refresh the successor for the
                        // client, as it would have done itself with the successor's refresh token.
                        rotate_key = succ_key;
                    }

                    let Some(cur) = tokens.get_mut(&rotate_key) else {
                        return Err(("invalid_grant".into(), "invalid refresh_token".into()));
                    };
                    cur.revoked = true;
                    cur.rotated_grace_until = now + REFRESH_ROTATION_GRACE_SEC;
                    cur.replaced_by_access_token = Some(new_access_token.clone());
                    let new_rec = TokenRecord {
                        access_token: new_access_token.clone(),
                        refresh_token: new_refresh_token.clone(),
                        client_id: cur.client_id.clone(),
                        scope: cur.scope.clone(),
                        resource: cur.resource.clone(),
                        access_expires_at: now + self.auth_cfg.access_token_ttl_sec as i64,
                        refresh_expires_at: now + self.auth_cfg.refresh_token_ttl_sec as i64,
                        revoked: false,
                        rotated_grace_until: 0,
                        replaced_by_access_token: None,
                    };
                    let scope = new_rec.scope.clone();
                    tokens.insert(new_access_token.clone(), new_rec);
                    prune_tokens(&mut tokens, now);
                    json!({
                        "access_token": new_access_token,
                        "token_type": "Bearer",
                        "expires_in": self.auth_cfg.access_token_ttl_sec,
                        "refresh_token": new_refresh_token,
                        "scope": scope
                    })
                };

                if let Some(ref pol) = *self.policy.read() {
                    pol.register_runtime_secret(&new_access_token);
                    pol.register_runtime_secret(&new_refresh_token);
                }
                self.persist();
                Ok(issued_response)
            }
            other => Err((
                "unsupported_grant_type".into(),
                format!("unsupported grant_type: {other}"),
            )),
        }
    }

    pub fn revoke_token(&self, token: &str) {
        let _ = self.revoke_token_checked(token, None, None, None);
    }

    /// RFC 7009 revocation with client binding / confidential-client authentication.
    pub fn revoke_token_checked(
        &self,
        token: &str,
        client_id: Option<&str>,
        client_secret: Option<&str>,
        basic_auth: Option<&(String, String)>,
    ) -> Result<(), (String, String)> {
        let owner_cid = {
            let tokens = self.tokens.read();
            tokens
                .values()
                .find(|rec| {
                    (!rec.revoked || rec.rotated_grace_until > 0)
                        && (constant_time_eq(rec.access_token.as_bytes(), token.as_bytes())
                            || constant_time_eq(rec.refresh_token.as_bytes(), token.as_bytes()))
                })
                .map(|rec| rec.client_id.clone())
        };
        let Some(owner_cid) = owner_cid else {
            // Per RFC 7009 §2.2, revoking an unknown/already-revoked token returns 200 OK.
            return Ok(());
        };
        let dummy_req = TokenRequest {
            grant_type: "revoke".to_string(),
            code: None,
            redirect_uri: None,
            client_id: client_id.map(|s| s.to_string()),
            client_secret: client_secret.map(|s| s.to_string()),
            code_verifier: None,
            refresh_token: None,
            resource: None,
        };
        self.verify_client_authentication(&owner_cid, &dummy_req, basic_auth, true)?;

        let mut changed = false;
        {
            let mut tokens = self.tokens.write();
            let mut revoked_keys: Vec<String> = Vec::new();
            for rec in tokens.values_mut() {
                if rec.client_id == owner_cid
                    && (constant_time_eq(rec.access_token.as_bytes(), token.as_bytes())
                        || constant_time_eq(rec.refresh_token.as_bytes(), token.as_bytes()))
                {
                    rec.revoked = true;
                    rec.rotated_grace_until = 0;
                    if let Some(succ) = rec.replaced_by_access_token.take() {
                        revoked_keys.push(succ);
                    }
                    revoked_keys.push(rec.access_token.clone());
                    changed = true;
                }
            }
            // Clear any predecessor grace pointers referencing the revoked token(s), and revoke
            // any immediate successor when a rotated token is explicitly revoked.
            if !revoked_keys.is_empty() {
                for rec in tokens.values_mut() {
                    if rec.client_id != owner_cid {
                        continue;
                    }
                    if revoked_keys.iter().any(|k| k == &rec.access_token) {
                        rec.revoked = true;
                        rec.rotated_grace_until = 0;
                        rec.replaced_by_access_token = None;
                    } else if rec
                        .replaced_by_access_token
                        .as_deref()
                        .is_some_and(|s| revoked_keys.iter().any(|k| k == s))
                    {
                        rec.rotated_grace_until = 0;
                        rec.replaced_by_access_token = None;
                    }
                }
            }
        }
        if changed {
            self.persist();
        }
        Ok(())
    }

    /// Constant-time validation of the disk-persisted `local_bearer_token` (ONLY for direct
    /// loopback requests, never for tunneled/proxied remote requests).
    pub fn validate_local_bearer(&self, token: &str) -> bool {
        !self.auth_cfg.local_bearer_token.is_empty()
            && constant_time_eq(
                token.as_bytes(),
                self.auth_cfg.local_bearer_token.as_bytes(),
            )
    }

    /// Validate an issued, non-revoked, unexpired OAuth 2.1 access token (accepted both locally
    /// and over remote tunnels).
    pub fn validate_oauth_access_token(&self, token: &str) -> bool {
        let now = UtcTimestamp::now().unix_seconds();
        let tokens = self.tokens.read();
        tokens
            .get(token)
            .is_some_and(|rec| !rec.revoked && rec.access_expires_at > now)
    }

    /// Validate Bearer token (either local static bearer or issued OAuth access token).
    pub fn validate_bearer(&self, token: &str) -> bool {
        if !self.auth_cfg.require_auth {
            return true;
        }
        self.validate_local_bearer(token) || self.validate_oauth_access_token(token)
    }

    fn issue_tokens(&self, client_id: &str, scope: &str, resource: Option<String>) -> Value {
        let now = UtcTimestamp::now().unix_seconds();
        let access_token = format!("wuat_{}", random_token(44));
        let refresh_token = format!("wurt_{}", random_token(48));
        let rec = TokenRecord {
            access_token: access_token.clone(),
            refresh_token: refresh_token.clone(),
            client_id: client_id.to_string(),
            scope: scope.to_string(),
            resource,
            access_expires_at: now + self.auth_cfg.access_token_ttl_sec as i64,
            refresh_expires_at: now + self.auth_cfg.refresh_token_ttl_sec as i64,
            revoked: false,
            rotated_grace_until: 0,
            replaced_by_access_token: None,
        };
        {
            let mut tokens = self.tokens.write();
            tokens.insert(access_token.clone(), rec);
            prune_tokens(&mut tokens, now);
        }
        if let Some(ref pol) = *self.policy.read() {
            pol.register_runtime_secret(&access_token);
            pol.register_runtime_secret(&refresh_token);
        }
        self.persist();

        json!({
            "access_token": access_token,
            "token_type": "Bearer",
            "expires_in": self.auth_cfg.access_token_ttl_sec,
            "refresh_token": refresh_token,
            "scope": scope
        })
    }

    fn persist(&self) {
        let persisted_clients: HashMap<String, OAuthClient> = self
            .clients
            .read()
            .iter()
            .filter(|(id, c)| c.authorized || id.as_str() == self.auth_cfg.static_client_id)
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        let snapshot = PersistedStore {
            clients: persisted_clients,
            tokens: self.tokens.read().clone(),
        };
        if let Some(parent) = self.store_path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(json_str) = serde_json::to_string_pretty(&snapshot) {
            let file_name = self
                .store_path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("oauth_store.json");
            let tmp = self
                .store_path
                .with_file_name(format!("{file_name}.{}.tmp", uuid::Uuid::new_v4()));
            if fs::write(&tmp, json_str).is_ok() && fs::rename(&tmp, &self.store_path).is_err() {
                let _ = fs::remove_file(&tmp);
            }
        }
    }
}

/// Drops the token records that can no longer be used: expired and revoked ones, except a
/// rotated record whose successor is still the live token of its grant. That one is kept so that
/// a client that missed the rotation can still be answered (see the `refresh_token` grant), and
/// so that revoking with it still reaches the successor. A grant thus holds at most its live
/// record and the one before it.
fn prune_tokens(tokens: &mut HashMap<String, TokenRecord>, now: i64) {
    let live: HashSet<String> = tokens
        .iter()
        .filter(|(_, v)| !v.revoked && v.refresh_expires_at > now)
        .map(|(k, _)| k.clone())
        .collect();
    tokens.retain(|key, v| {
        live.contains(key)
            || (v.revoked
                && v.refresh_expires_at > now
                && v.replaced_by_access_token
                    .as_ref()
                    .is_some_and(|succ| live.contains(succ)))
    });
}

pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff: u8 = 0;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn validate_registered_redirect_uri(uri: &str) -> Result<(), String> {
    let parsed = url::Url::parse(uri).map_err(|_| format!("invalid redirect_uri '{uri}'"))?;
    if parsed.fragment().is_some() {
        return Err("redirect_uri must not contain a fragment".to_string());
    }
    match parsed.scheme() {
        "https" => {
            if parsed.host_str().unwrap_or("").is_empty() {
                return Err("https redirect_uri must have a host".to_string());
            }
            Ok(())
        }
        "http" => {
            let host = parsed.host_str().unwrap_or("").to_ascii_lowercase();
            if matches!(host.as_str(), "127.0.0.1" | "localhost" | "[::1]" | "::1") {
                Ok(())
            } else {
                Err(
                    "plain http redirect_uri is only allowed for loopback hosts (127.0.0.1, localhost, ::1)"
                        .to_string(),
                )
            }
        }
        other => Err(format!(
            "unsupported redirect_uri scheme '{other}' (only https or loopback http allowed)"
        )),
    }
}

fn validate_pkce_challenge(challenge: &str, method: &str) -> Result<(), String> {
    if !method.eq_ignore_ascii_case("S256") {
        return Err("code_challenge_method must be 'S256'".to_string());
    }
    if !(43..=128).contains(&challenge.len()) {
        return Err(
            "missing or invalid code_challenge (PKCE S256 required, 43-128 chars)".to_string(),
        );
    }
    if !challenge
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return Err("code_challenge contains invalid base64url characters".to_string());
    }
    Ok(())
}

pub fn verify_pkce_s256(verifier: &str, expected_challenge: &str) -> bool {
    if !(43..=128).contains(&verifier.len()) {
        return false;
    }
    if !verifier
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~'))
    {
        return false;
    }
    let mut hasher = Sha256::new();
    hasher.update(verifier.as_bytes());
    let digest = hasher.finalize();
    let computed = URL_SAFE_NO_PAD.encode(digest);
    constant_time_eq(computed.as_bytes(), expected_challenge.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    use winuse_common::IsolationMode;

    fn make_pkce() -> (String, String) {
        let verifier = "test_pkce_verifier_string_0123456789abcdef_xyz".to_string();
        let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
        (verifier, challenge)
    }

    /// The consent page shows the client name as "who is asking". A client that registered
    /// without a name used to be stored, and shown, as "Google Gemini Custom Connector".
    #[test]
    fn a_client_that_states_no_name_is_shown_as_unnamed() {
        let tmp = std::env::temp_dir().join(format!("winuse_oauth_{}.json", uuid::Uuid::new_v4()));
        let rt = RuntimeState::new(IsolationMode::Host);
        let oauth = OAuthServer::new(AuthConfig::default(), tmp.clone(), Arc::clone(&rt));
        let consent_name = |client_id: &str| {
            oauth
                .consent_page_data(&AuthorizeQuery {
                    response_type: Some("code".into()),
                    client_id: Some(client_id.to_string()),
                    redirect_uri: Some("https://client.example/callback".into()),
                    scope: None,
                    state: None,
                    code_challenge: None,
                    code_challenge_method: None,
                    resource: None,
                })
                .client_name
        };

        for stated in [None, Some(""), Some("   \t ")] {
            let reg = oauth
                .register_client(ClientRegistrationRequest {
                    client_name: stated.map(str::to_string),
                    redirect_uris: vec!["https://client.example/callback".into()],
                    token_endpoint_auth_method: Some("none".into()),
                })
                .unwrap();
            assert_eq!(
                reg["client_name"], "Unnamed MCP client",
                "stated: {stated:?}"
            );
            assert_eq!(
                consent_name(reg["client_id"].as_str().unwrap()),
                UNNAMED_CLIENT_NAME
            );
        }

        // A stated name is kept as it is (trimmed).
        let named = oauth
            .register_client(ClientRegistrationRequest {
                client_name: Some("  Example Desktop App ".into()),
                redirect_uris: vec!["https://client.example/callback".into()],
                token_endpoint_auth_method: Some("none".into()),
            })
            .unwrap();
        assert_eq!(named["client_name"], "Example Desktop App");
        assert_eq!(
            consent_name(named["client_id"].as_str().unwrap()),
            "Example Desktop App"
        );

        // A client id the server does not know gets no invented name either.
        assert_eq!(consent_name("dcr_unknown"), UNNAMED_CLIENT_NAME);

        // A store written by an earlier version holds the old stand-in name for unnamed
        // clients; it is not presented as the client's own statement.
        assert_eq!(
            displayed_client_name("Google Gemini Custom Connector"),
            UNNAMED_CLIENT_NAME
        );
        assert_eq!(displayed_client_name("Gemini"), "Gemini");
        let _ = std::fs::remove_file(&tmp);
    }

    #[test]
    fn oauth_dcr_pkce_and_approve_button_first() {
        let tmp = std::env::temp_dir().join(format!("winuse_oauth_{}.json", uuid::Uuid::new_v4()));
        let rt = RuntimeState::new(IsolationMode::Host);
        let auth = AuthConfig::default();
        let oauth = OAuthServer::new(auth, tmp.clone(), Arc::clone(&rt));

        // 1. DCR registration
        let reg = oauth
            .register_client(ClientRegistrationRequest {
                client_name: Some("Gemini Test".into()),
                redirect_uris: vec!["https://gemini.google.com/callback".into()],
                token_endpoint_auth_method: Some("none".into()),
            })
            .unwrap();
        let client_id = reg["client_id"].as_str().unwrap().to_string();
        assert_eq!(reg["client_name"], "Gemini Test");

        // Reject unsafe javascript: / non-loopback http: redirect URIs during DCR
        assert!(oauth
            .register_client(ClientRegistrationRequest {
                client_name: Some("Evil".into()),
                redirect_uris: vec!["javascript:alert(1)".into()],
                token_endpoint_auth_method: Some("none".into()),
            })
            .is_err());
        assert!(oauth
            .register_client(ClientRegistrationRequest {
                client_name: Some("PlainHTTP".into()),
                redirect_uris: vec!["http://evil.example/cb".into()],
                token_endpoint_auth_method: Some("none".into()),
            })
            .is_err());

        // 2. Consent page data carries every form field through unchanged. (The page itself, with
        //    the approve button BEFORE the deny button in DOM order, is rendered and tested in
        //    winuse-mcp `web.rs`.)
        let (verifier, challenge) = make_pkce();
        let consent = oauth.consent_page_data(&AuthorizeQuery {
            response_type: Some("code".into()),
            client_id: Some(client_id.clone()),
            redirect_uri: Some("https://gemini.google.com/callback".into()),
            scope: Some("mcp:desktop".into()),
            state: Some("st123".into()),
            code_challenge: Some(challenge.clone()),
            code_challenge_method: Some("S256".into()),
            resource: None,
        });
        assert_eq!(consent.client_id, client_id);
        assert_eq!(consent.client_name, "Gemini Test");
        assert_eq!(consent.redirect_uri, "https://gemini.google.com/callback");
        assert_eq!(consent.redirect_host, "https://gemini.google.com");
        assert_eq!(consent.scope, "mcp:desktop");
        assert_eq!(consent.state, "st123");
        assert_eq!(consent.code_challenge, challenge);
        assert_eq!(consent.code_challenge_method, "S256");
        assert_eq!(consent.resource, "");
        assert!(consent.require_pairing_code);

        // 3. PKCE S256 full flow
        let code_val = rt.current_pairing_code().code;
        let redir = oauth
            .handle_authorize_submit(
                &AuthorizeSubmit {
                    client_id: client_id.clone(),
                    redirect_uri: "https://gemini.google.com/callback".into(),
                    scope: "mcp:desktop".into(),
                    state: "st123".into(),
                    code_challenge: challenge,
                    code_challenge_method: "S256".into(),
                    resource: String::new(),
                    pairing_code: code_val,
                    decision: "approve".into(),
                },
                "127.0.0.1",
            )
            .unwrap();
        let parsed = url::Url::parse(&redir).unwrap();
        let auth_code = parsed
            .query_pairs()
            .find(|(k, _)| k == "code")
            .unwrap()
            .1
            .into_owned();

        let tok = oauth
            .exchange_token(
                &TokenRequest {
                    grant_type: "authorization_code".into(),
                    code: Some(auth_code),
                    redirect_uri: Some("https://gemini.google.com/callback".into()),
                    client_id: Some(client_id),
                    client_secret: None,
                    code_verifier: Some(verifier),
                    refresh_token: None,
                    resource: None,
                },
                None,
            )
            .unwrap();
        let access = tok["access_token"].as_str().unwrap();
        assert!(oauth.validate_bearer(access));
        let _ = fs::remove_file(tmp);
    }

    #[test]
    fn oauth_enforces_registered_client_redirect_pkce_and_client_binding() {
        let tmp =
            std::env::temp_dir().join(format!("winuse_oauth_strict_{}.json", uuid::Uuid::new_v4()));
        let rt = RuntimeState::new(IsolationMode::Host);
        let oauth = OAuthServer::new(AuthConfig::default(), tmp.clone(), Arc::clone(&rt));

        let reg_conf = oauth
            .register_client(ClientRegistrationRequest {
                client_name: Some("Confidential Client".into()),
                redirect_uris: vec!["https://app.example.com/cb".into()],
                token_endpoint_auth_method: Some("client_secret_post".into()),
            })
            .unwrap();
        let cid = reg_conf["client_id"].as_str().unwrap().to_string();
        let csec = reg_conf["client_secret"].as_str().unwrap().to_string();

        let reg_other = oauth
            .register_client(ClientRegistrationRequest {
                client_name: Some("Other Client".into()),
                redirect_uris: vec!["https://other.example.com/cb".into()],
                token_endpoint_auth_method: Some("none".into()),
            })
            .unwrap();
        let other_cid = reg_other["client_id"].as_str().unwrap().to_string();

        let (verifier, challenge) = make_pkce();

        assert!(oauth
            .validate_authorize_request("unknown", "https://app.example.com/cb", &challenge, "S256")
            .is_err());
        assert!(oauth
            .validate_authorize_request(&cid, "https://app.example.com/cb2", &challenge, "S256")
            .is_err());
        assert!(oauth
            .validate_authorize_request(&cid, "https://app.example.com/cb", "", "S256")
            .is_err());
        assert!(oauth
            .validate_authorize_request(&cid, "https://app.example.com/cb", &challenge, "plain")
            .is_err());

        let pairing = rt.current_pairing_code().code;
        let redir = oauth
            .handle_authorize_submit(
                &AuthorizeSubmit {
                    client_id: cid.clone(),
                    redirect_uri: "https://app.example.com/cb".into(),
                    scope: "mcp:desktop".into(),
                    state: "s1".into(),
                    code_challenge: challenge,
                    code_challenge_method: "S256".into(),
                    resource: String::new(),
                    pairing_code: pairing,
                    decision: "approve".into(),
                },
                "203.0.113.10",
            )
            .unwrap();
        let auth_code = url::Url::parse(&redir)
            .unwrap()
            .query_pairs()
            .find(|(k, _)| k == "code")
            .unwrap()
            .1
            .into_owned();

        // Wrong client_secret fails WITHOUT burning the authorization code
        let wrong_secret = oauth.exchange_token(
            &TokenRequest {
                grant_type: "authorization_code".into(),
                code: Some(auth_code.clone()),
                redirect_uri: Some("https://app.example.com/cb".into()),
                client_id: Some(cid.clone()),
                client_secret: Some("wrong_secret".into()),
                code_verifier: Some(verifier.clone()),
                refresh_token: None,
                resource: None,
            },
            None,
        );
        assert!(wrong_secret.is_err());

        let tok = oauth
            .exchange_token(
                &TokenRequest {
                    grant_type: "authorization_code".into(),
                    code: Some(auth_code),
                    redirect_uri: Some("https://app.example.com/cb".into()),
                    client_id: Some(cid.clone()),
                    client_secret: Some(csec.clone()),
                    code_verifier: Some(verifier),
                    refresh_token: None,
                    resource: None,
                },
                None,
            )
            .unwrap();
        let rt_val = tok["refresh_token"].as_str().unwrap().to_string();

        // Another client cannot use this refresh_token
        let stolen_refresh = oauth.exchange_token(
            &TokenRequest {
                grant_type: "refresh_token".into(),
                code: None,
                redirect_uri: None,
                client_id: Some(other_cid),
                client_secret: None,
                code_verifier: None,
                refresh_token: Some(rt_val.clone()),
                resource: None,
            },
            None,
        );
        assert!(stolen_refresh.is_err());

        // Original client with valid secret CAN refresh
        let refreshed = oauth
            .exchange_token(
                &TokenRequest {
                    grant_type: "refresh_token".into(),
                    code: None,
                    redirect_uri: None,
                    client_id: Some(cid),
                    client_secret: Some(csec),
                    code_verifier: None,
                    refresh_token: Some(rt_val),
                    resource: None,
                },
                None,
            )
            .unwrap();
        assert!(oauth.validate_bearer(refreshed["access_token"].as_str().unwrap()));
        let _ = fs::remove_file(tmp);
    }

    #[test]
    fn oauth_pairing_rate_limit_and_auto_rotate_after_5_failures() {
        let tmp =
            std::env::temp_dir().join(format!("winuse_oauth_rl_{}.json", uuid::Uuid::new_v4()));
        let rt = RuntimeState::new(IsolationMode::Host);
        let oauth = OAuthServer::new(AuthConfig::default(), tmp.clone(), Arc::clone(&rt));

        let reg = oauth
            .register_client(ClientRegistrationRequest {
                client_name: Some("RL Client".into()),
                redirect_uris: vec!["https://gemini.google.com/cb".into()],
                token_endpoint_auth_method: Some("none".into()),
            })
            .unwrap();
        let cid = reg["client_id"].as_str().unwrap().to_string();
        let (_, challenge) = make_pkce();

        let initial_code = rt.current_pairing_code().code;
        let bad_code = if initial_code == "000000" {
            "999999"
        } else {
            "000000"
        };

        let mk_submit = || AuthorizeSubmit {
            client_id: cid.clone(),
            redirect_uri: "https://gemini.google.com/cb".into(),
            scope: "mcp:desktop".into(),
            state: "st".into(),
            code_challenge: challenge.clone(),
            code_challenge_method: "S256".into(),
            resource: String::new(),
            pairing_code: bad_code.into(),
            decision: "approve".into(),
        };

        // Same client immediately retrying after failure hits exponential backoff RateLimited
        let first = oauth.handle_authorize_submit(&mk_submit(), "198.51.100.1");
        assert!(matches!(first, Err(AuthorizeError::BadRequest(_))));
        let second_same_ip = oauth.handle_authorize_submit(&mk_submit(), "198.51.100.1");
        assert!(matches!(
            second_same_ip,
            Err(AuthorizeError::RateLimited { .. })
        ));

        // Same client_id rotating to a new IP still hits the `cid:` bucket RateLimited
        let second_new_ip_same_cid = oauth.handle_authorize_submit(&mk_submit(), "198.51.100.2");
        assert!(matches!(
            second_new_ip_same_cid,
            Err(AuthorizeError::RateLimited { .. })
        ));

        // Across 4 more distinct IPs + distinct client_ids (total 5 failures on current code), pairing code rotates!
        for (idx, ip) in [
            "198.51.100.3",
            "198.51.100.4",
            "198.51.100.5",
            "198.51.100.6",
        ]
        .iter()
        .enumerate()
        {
            let fresh_reg = oauth
                .register_client(ClientRegistrationRequest {
                    client_name: Some(format!("RL Client {idx}")),
                    redirect_uris: vec!["https://gemini.google.com/cb".into()],
                    token_endpoint_auth_method: Some("none".into()),
                })
                .unwrap();
            let fresh_cid = fresh_reg["client_id"].as_str().unwrap().to_string();
            let res = oauth.handle_authorize_submit(
                &AuthorizeSubmit {
                    client_id: fresh_cid,
                    ..mk_submit()
                },
                ip,
            );
            assert!(matches!(res, Err(AuthorizeError::BadRequest(_))));
        }
        assert!(!rt.verify_pairing_code(&initial_code));

        // P1-1: After rotation, a global cooldown blocks even a brand-new IP until local reset
        let blocked_global = oauth.handle_authorize_submit(&mk_submit(), "198.51.100.99");
        assert!(matches!(
            blocked_global,
            Err(AuthorizeError::RateLimited {
                retry_after_sec,
                ..
            }) if retry_after_sec >= 55
        ));
        oauth.reset_pairing_lock();
        let fresh_code = rt.current_pairing_code().code;
        let ok_after_reset = oauth.handle_authorize_submit(
            &AuthorizeSubmit {
                pairing_code: fresh_code,
                ..mk_submit()
            },
            "198.51.100.99",
        );
        assert!(ok_after_reset.is_ok());
        let _ = fs::remove_file(tmp);
    }

    #[test]
    fn oauth_dcr_rate_limit_and_authorized_client_protection_and_pkce_burn() {
        let tmp = std::env::temp_dir().join(format!(
            "winuse_oauth_dcr_guard_{}.json",
            uuid::Uuid::new_v4()
        ));
        let rt = RuntimeState::new(IsolationMode::Host);
        let oauth = OAuthServer::new(AuthConfig::default(), tmp.clone(), Arc::clone(&rt));

        // Register & authorize a legitimate public client (like Gemini)
        let reg = oauth
            .register_client(ClientRegistrationRequest {
                client_name: Some("Gemini Primary".into()),
                redirect_uris: vec!["https://gemini.google.com/oauth/callback".into()],
                token_endpoint_auth_method: Some("none".into()),
            })
            .unwrap();
        let cid = reg["client_id"].as_str().unwrap().to_string();
        let (verifier, challenge) = make_pkce();
        let code_val = rt.current_pairing_code().code;
        let redir = oauth
            .handle_authorize_submit(
                &AuthorizeSubmit {
                    client_id: cid.clone(),
                    redirect_uri: "https://gemini.google.com/oauth/callback".into(),
                    scope: "mcp:desktop".into(),
                    state: "s1".into(),
                    code_challenge: challenge.clone(),
                    code_challenge_method: "S256".into(),
                    resource: String::new(),
                    pairing_code: code_val,
                    decision: "approve".into(),
                },
                "127.0.0.1",
            )
            .unwrap();
        let auth_code = url::Url::parse(&redir)
            .unwrap()
            .query_pairs()
            .find(|(k, _)| k == "code")
            .unwrap()
            .1
            .into_owned();

        // Wrong PKCE code_verifier MUST immediately burn the authorization_code
        assert!(oauth
            .exchange_token(
                &TokenRequest {
                    grant_type: "authorization_code".into(),
                    code: Some(auth_code.clone()),
                    redirect_uri: Some("https://gemini.google.com/oauth/callback".into()),
                    client_id: Some(cid.clone()),
                    client_secret: None,
                    code_verifier: Some(
                        "wrong_verifier_0123456789abcdefghijklmnopqrstuvwxyz".into()
                    ),
                    refresh_token: None,
                    resource: None,
                },
                None,
            )
            .is_err());
        assert!(oauth
            .exchange_token(
                &TokenRequest {
                    grant_type: "authorization_code".into(),
                    code: Some(auth_code),
                    redirect_uri: Some("https://gemini.google.com/oauth/callback".into()),
                    client_id: Some(cid.clone()),
                    client_secret: None,
                    code_verifier: Some(verifier.clone()),
                    refresh_token: None,
                    resource: None,
                },
                None,
            )
            .is_err());

        // Re-authorize cleanly and verify public client refresh works even if client_id is omitted
        let code_val2 = rt.current_pairing_code().code;
        let redir2 = oauth
            .handle_authorize_submit(
                &AuthorizeSubmit {
                    client_id: cid.clone(),
                    redirect_uri: "https://gemini.google.com/oauth/callback".into(),
                    scope: "mcp:desktop".into(),
                    state: "s2".into(),
                    code_challenge: challenge,
                    code_challenge_method: "S256".into(),
                    resource: String::new(),
                    pairing_code: code_val2,
                    decision: "approve".into(),
                },
                "127.0.0.1",
            )
            .unwrap();
        let auth_code2 = url::Url::parse(&redir2)
            .unwrap()
            .query_pairs()
            .find(|(k, _)| k == "code")
            .unwrap()
            .1
            .into_owned();
        let tok = oauth
            .exchange_token(
                &TokenRequest {
                    grant_type: "authorization_code".into(),
                    code: Some(auth_code2),
                    redirect_uri: Some("https://gemini.google.com/oauth/callback".into()),
                    client_id: Some(cid.clone()),
                    client_secret: None,
                    code_verifier: Some(verifier),
                    refresh_token: None,
                    resource: None,
                },
                None,
            )
            .unwrap();
        let refresh = tok["refresh_token"].as_str().unwrap().to_string();
        let refreshed = oauth
            .exchange_token(
                &TokenRequest {
                    grant_type: "refresh_token".into(),
                    code: None,
                    redirect_uri: None,
                    client_id: None,
                    client_secret: None,
                    code_verifier: None,
                    refresh_token: Some(refresh),
                    resource: None,
                },
                None,
            )
            .unwrap();
        assert!(oauth.validate_bearer(refreshed["access_token"].as_str().unwrap()));

        // P1-2: Unauthenticated DCR flood hits rate limit (20/min) and NEVER evicts or overwrites authorized client on disk
        let mut hit_rate_limit = false;
        for i in 0..25 {
            match oauth.register_client(ClientRegistrationRequest {
                client_name: Some(format!("Spam {i}")),
                redirect_uris: vec![format!("https://spam{i}.example.com/cb")],
                token_endpoint_auth_method: Some("none".into()),
            }) {
                Ok(_) => {}
                Err(RegisterError::RateLimited { .. }) => {
                    hit_rate_limit = true;
                    break;
                }
                Err(RegisterError::BadRequest(e)) => panic!("unexpected bad request: {e}"),
            }
        }
        assert!(hit_rate_limit, "DCR flood must trigger 429 rate limiting");

        // Reloading from disk preserves authorized client and excludes unauthenticated spam clients
        let reloaded = OAuthServer::new(AuthConfig::default(), tmp.clone(), Arc::clone(&rt));
        assert!(reloaded
            .validate_authorize_request(
                &cid,
                "https://gemini.google.com/oauth/callback",
                &URL_SAFE_NO_PAD.encode(Sha256::digest(
                    b"reloaded_check_verifier_0123456789abcdef_012345"
                )),
                "S256"
            )
            .is_ok());

        // P1-1 regression test: 15 remote failures trigger the 1h global lockout, and local
        // pairing code rotation (`reset_pairing_lock`) MUST immediately clear the hourly counter
        // so an unauthenticated remote attacker can never DoS the local owner for an hour.
        {
            let mut lim = PairingRateLimiter::default();
            let t0 = Instant::now();
            for i in 0..GLOBAL_PAIRING_FAILURES_PER_HOUR {
                let (_, _) = lim.record_failure(&format!("attacker_{i}"), &format!("cid_{i}"), t0);
            }
            lim.global_locked_until = None;
            assert!(
                lim.check_allowed("owner_ip", "owner_cid", t0).is_err(),
                "15 hourly failures must trigger global lockout"
            );
            lim.reset_local_lock();
            assert!(
                lim.check_allowed("owner_ip", "owner_cid", t0).is_ok(),
                "local pairing code rotation must clear global_hour_failures too"
            );

            // Secondary cid bucket must also enforce backoff when attacker rotates spoofed IP headers
            let _ = lim.record_failure("spoof_ip_1", "same_attacker_cid", t0);
            assert!(
                lim.check_allowed("spoof_ip_2", "same_attacker_cid", t0)
                    .is_err(),
                "per-client_id backoff must block rotating spoofed source keys"
            );
            lim.record_success("spoof_ip_2", "same_attacker_cid");
            assert!(lim.global_hour_failures.is_empty());
        }

        // The consent page data exposes the target redirect host for anti-phishing visibility
        let consent = reloaded.consent_page_data(&AuthorizeQuery {
            response_type: Some("code".into()),
            client_id: Some(cid.clone()),
            redirect_uri: Some("https://gemini.google.com/oauth/callback".into()),
            scope: Some("mcp:desktop".into()),
            state: Some("st".into()),
            code_challenge: Some("c".into()),
            code_challenge_method: Some("S256".into()),
            resource: None,
        });
        assert_eq!(consent.redirect_host, "https://gemini.google.com");

        let _ = fs::remove_file(tmp);
    }

    #[test]
    fn oauth_gemini_compat_refresh_grace_window_long_state_and_six_redirects() {
        let tmp = std::env::temp_dir().join(format!(
            "winuse_oauth_gemini_compat_{}.json",
            uuid::Uuid::new_v4()
        ));
        let rt = RuntimeState::new(IsolationMode::Host);
        let oauth = OAuthServer::new(AuthConfig::default(), tmp.clone(), Arc::clone(&rt));

        // 1. Register with 6 Google redirect URIs (matching Gemini Custom Apps DCR).
        let six_redirects = vec![
            "https://oauth-redirect.googleusercontent.com/r/project-a".to_string(),
            "https://oauth-redirect.googleusercontent.com/a/project-a".to_string(),
            "https://oauth-redirect-sandbox.googleusercontent.com/r/project-a".to_string(),
            "https://oauth-redirect-sandbox.googleusercontent.com/a/project-a".to_string(),
            "https://oauth-redirect-test.googleusercontent.com/r/project-a".to_string(),
            "https://oauth-redirect-test.googleusercontent.com/a/project-a".to_string(),
        ];
        let reg = oauth
            .register_client(ClientRegistrationRequest {
                client_name: Some("Gemini".into()),
                redirect_uris: six_redirects.clone(),
                token_endpoint_auth_method: Some("client_secret_basic".into()),
            })
            .unwrap();
        let cid = reg["client_id"].as_str().unwrap().to_string();
        let csec = reg["client_secret"].as_str().unwrap().to_string();

        // 2. Round-trip a 2048-char `state` and `openid offline_access` scope.
        let long_state = "s".repeat(2048);
        let (verifier, challenge) = make_pkce();
        let pairing = rt.current_pairing_code().code;
        let redir = oauth
            .handle_authorize_submit(
                &AuthorizeSubmit {
                    client_id: cid.clone(),
                    redirect_uri: six_redirects[0].clone(),
                    scope: "openid offline_access".into(),
                    state: long_state.clone(),
                    code_challenge: challenge,
                    code_challenge_method: "S256".into(),
                    resource: "https://deskuse.example.ts.net/mcp".into(),
                    pairing_code: pairing,
                    decision: "approve".into(),
                },
                "127.0.0.1",
            )
            .unwrap();
        let parsed = url::Url::parse(&redir).unwrap();
        let auth_code = parsed
            .query_pairs()
            .find(|(k, _)| k == "code")
            .unwrap()
            .1
            .into_owned();
        let returned_state = parsed
            .query_pairs()
            .find(|(k, _)| k == "state")
            .unwrap()
            .1
            .into_owned();
        assert_eq!(returned_state, long_state);

        let tok1 = oauth
            .exchange_token(
                &TokenRequest {
                    grant_type: "authorization_code".into(),
                    code: Some(auth_code),
                    redirect_uri: Some(six_redirects[0].clone()),
                    client_id: None,
                    client_secret: None,
                    code_verifier: Some(verifier),
                    refresh_token: None,
                    resource: None,
                },
                Some((cid.clone(), csec.clone())),
            )
            .unwrap();
        let at1 = tok1["access_token"].as_str().unwrap().to_string();
        let rt1 = tok1["refresh_token"].as_str().unwrap().to_string();
        assert_eq!(tok1["scope"], "openid offline_access");

        // 3. First refresh rotates token pair; old access_token is immediately invalidated.
        let tok2 = oauth
            .exchange_token(
                &TokenRequest {
                    grant_type: "refresh_token".into(),
                    code: None,
                    redirect_uri: None,
                    client_id: None,
                    client_secret: None,
                    code_verifier: None,
                    refresh_token: Some(rt1.clone()),
                    resource: None,
                },
                Some((cid.clone(), csec.clone())),
            )
            .unwrap();
        let at2 = tok2["access_token"].as_str().unwrap().to_string();
        let rt2 = tok2["refresh_token"].as_str().unwrap().to_string();
        assert_ne!(at1, at2);
        assert_ne!(rt1, rt2);
        assert!(!oauth.validate_oauth_access_token(&at1));
        assert!(oauth.validate_oauth_access_token(&at2));

        // 4. Replaying rt1 within the 60s grace window idempotently returns (at2, rt2).
        let tok2_retry = oauth
            .exchange_token(
                &TokenRequest {
                    grant_type: "refresh_token".into(),
                    code: None,
                    redirect_uri: None,
                    client_id: None,
                    client_secret: None,
                    code_verifier: None,
                    refresh_token: Some(rt1.clone()),
                    resource: None,
                },
                Some((cid.clone(), csec.clone())),
            )
            .unwrap();
        assert_eq!(tok2_retry["access_token"], at2);
        assert_eq!(tok2_retry["refresh_token"], rt2);

        // 5. After the 60s window, this client (it proves its secret) still gets (at2, rt2) for
        //    rt1, because at2 is still the live token of the grant.
        {
            let mut tokens = oauth.tokens.write();
            if let Some(old_rec) = tokens.get_mut(&at1) {
                old_rec.rotated_grace_until = UtcTimestamp::now().unix_seconds() - 5;
            }
        }
        let late_replay = oauth
            .exchange_token(
                &TokenRequest {
                    grant_type: "refresh_token".into(),
                    code: None,
                    redirect_uri: None,
                    client_id: None,
                    client_secret: None,
                    code_verifier: None,
                    refresh_token: Some(rt1.clone()),
                    resource: None,
                },
                Some((cid.clone(), csec.clone())),
            )
            .unwrap();
        assert_eq!(late_replay["access_token"], at2);
        assert_eq!(late_replay["refresh_token"], rt2);

        // 6. Explicit /oauth/revoke on the current refresh token kills both access & grace replay.
        let tok3 = oauth
            .exchange_token(
                &TokenRequest {
                    grant_type: "refresh_token".into(),
                    code: None,
                    redirect_uri: None,
                    client_id: None,
                    client_secret: None,
                    code_verifier: None,
                    refresh_token: Some(rt2.clone()),
                    resource: None,
                },
                Some((cid.clone(), csec.clone())),
            )
            .unwrap();
        let at3 = tok3["access_token"].as_str().unwrap().to_string();
        let rt3 = tok3["refresh_token"].as_str().unwrap().to_string();
        // at2 has been refreshed in turn, so rt1 is dead for good, secret or not.
        assert!(oauth
            .exchange_token(
                &TokenRequest {
                    grant_type: "refresh_token".into(),
                    code: None,
                    redirect_uri: None,
                    client_id: None,
                    client_secret: None,
                    code_verifier: None,
                    refresh_token: Some(rt1.clone()),
                    resource: None,
                },
                Some((cid.clone(), csec.clone())),
            )
            .is_err());
        oauth
            .revoke_token_checked(&rt3, None, None, Some(&(cid.clone(), csec.clone())))
            .unwrap();
        assert!(!oauth.validate_oauth_access_token(&at3));
        // Even rt2 (whose grace pointed to at3) must now fail immediately.
        assert!(oauth
            .exchange_token(
                &TokenRequest {
                    grant_type: "refresh_token".into(),
                    code: None,
                    redirect_uri: None,
                    client_id: None,
                    client_secret: None,
                    code_verifier: None,
                    refresh_token: Some(rt2),
                    resource: None,
                },
                Some((cid, csec)),
            )
            .is_err());

        let _ = fs::remove_file(tmp);
    }

    fn refresh_with(
        server: &OAuthServer,
        client_id: &str,
        secret: Option<&str>,
        refresh_token: &str,
    ) -> Result<Value, (String, String)> {
        server.exchange_token(
            &TokenRequest {
                grant_type: "refresh_token".into(),
                code: None,
                redirect_uri: None,
                client_id: Some(client_id.to_string()),
                client_secret: secret.map(str::to_string),
                code_verifier: None,
                refresh_token: Some(refresh_token.to_string()),
                resource: None,
            },
            None,
        )
    }

    fn pair(tok: &Value) -> (String, String) {
        (
            tok["access_token"].as_str().unwrap().to_string(),
            tok["refresh_token"].as_str().unwrap().to_string(),
        )
    }

    /// A refresh by Gemini a quarter of an hour after a rotation was refused, most likely a
    /// replay of the previous refresh token past the 60-second window, and Gemini dropped the
    /// connection. A client that
    /// proves its secret gets the successor for as long as the successor is the live token,
    /// also after a restart; a public client keeps the 60-second window.
    #[test]
    fn a_late_replay_of_a_rotated_refresh_token_is_answered_for_secret_clients() {
        let tmp = std::env::temp_dir().join(format!(
            "winuse_oauth_late_replay_{}.json",
            uuid::Uuid::new_v4()
        ));
        let rt = RuntimeState::new(IsolationMode::Host);
        let oauth = OAuthServer::new(AuthConfig::default(), tmp.clone(), Arc::clone(&rt));
        fn register(server: &OAuthServer, method: &str) -> (String, Option<String>) {
            let reg = server
                .register_client(ClientRegistrationRequest {
                    client_name: Some(format!("test {method}")),
                    redirect_uris: vec!["https://client.example/callback".into()],
                    token_endpoint_auth_method: Some(method.into()),
                })
                .unwrap();
            let cid = reg["client_id"].as_str().unwrap().to_string();
            server.clients.write().get_mut(&cid).unwrap().authorized = true;
            (cid, reg["client_secret"].as_str().map(str::to_string))
        }
        let set_grace_past = |server: &OAuthServer, access_token: &str| {
            let now = UtcTimestamp::now().unix_seconds();
            server
                .tokens
                .write()
                .get_mut(access_token)
                .unwrap()
                .rotated_grace_until = now - 16 * 60;
            server.persist();
        };

        // A client that proves its secret, like Gemini.
        let (cid, secret) = register(&oauth, "client_secret_post");
        let secret = secret.unwrap();
        let (at1, rt1) = pair(&oauth.issue_tokens(&cid, "mcp:tools", None));
        let (at2, rt2) = pair(&refresh_with(&oauth, &cid, Some(&secret), &rt1).unwrap());
        assert_ne!(rt1, rt2);
        set_grace_past(&oauth, &at1);
        let late = refresh_with(&oauth, &cid, Some(&secret), &rt1).unwrap();
        assert_eq!(pair(&late), (at2.clone(), rt2.clone()));
        assert!(late["expires_in"].as_u64().unwrap() > 0);
        // The old access token stays dead, and a wrong secret gets nothing.
        assert!(!oauth.validate_oauth_access_token(&at1));
        assert!(refresh_with(&oauth, &cid, Some("wrong"), &rt1).is_err());

        // The same after a restart, from the store on disk; rt1 can still be replayed, so it is
        // still scrubbed from tool output.
        let oauth = OAuthServer::new(AuthConfig::default(), tmp.clone(), Arc::clone(&rt));
        let policy = Arc::new(PolicyEngine::from_default());
        oauth.attach_policy(Arc::clone(&policy));
        assert!(!policy
            .redact_text(&format!("token {rt1} here"))
            .contains(&rt1));
        let late = refresh_with(&oauth, &cid, Some(&secret), &rt1).unwrap();
        assert_eq!(pair(&late), (at2.clone(), rt2.clone()));

        // When the successor's access token has run out by then, the replay refreshes the
        // successor instead of handing out a dead access token.
        oauth
            .tokens
            .write()
            .get_mut(&at2)
            .unwrap()
            .access_expires_at = UtcTimestamp::now().unix_seconds() - 1;
        let (at3, rt3) = pair(&refresh_with(&oauth, &cid, Some(&secret), &rt1).unwrap());
        assert_ne!(at3, at2);
        assert_ne!(rt3, rt2);
        assert!(oauth.validate_oauth_access_token(&at3));
        // at2 has now been rotated, so rt1 is dead; rt2 still answers with at3.
        assert!(refresh_with(&oauth, &cid, Some(&secret), &rt1).is_err());
        let again = refresh_with(&oauth, &cid, Some(&secret), &rt2).unwrap();
        assert_eq!(pair(&again), (at3.clone(), rt3.clone()));
        // The grant holds only its live record and the one before it.
        let mut held: Vec<String> = oauth
            .tokens
            .read()
            .values()
            .filter(|r| r.client_id == cid)
            .map(|r| r.access_token.clone())
            .collect();
        held.sort();
        let mut expected = vec![at2.clone(), at3.clone()];
        expected.sort();
        assert_eq!(held, expected);

        // A public client keeps the 60-second window.
        let (pub_cid, pub_secret) = register(&oauth, "none");
        assert!(pub_secret.is_none());
        let (p_at1, p_rt1) = pair(&oauth.issue_tokens(&pub_cid, "mcp:tools", None));
        let (p_at2, p_rt2) = pair(&refresh_with(&oauth, &pub_cid, None, &p_rt1).unwrap());
        let quick = refresh_with(&oauth, &pub_cid, None, &p_rt1).unwrap();
        assert_eq!(pair(&quick), (p_at2.clone(), p_rt2.clone()));
        set_grace_past(&oauth, &p_at1);
        assert!(refresh_with(&oauth, &pub_cid, None, &p_rt1).is_err());
        assert!(oauth.validate_oauth_access_token(&p_at2));

        let _ = fs::remove_file(tmp);
    }
}
