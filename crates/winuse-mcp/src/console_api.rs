//! What the local console is made of on the server's side: the live event stream, the pictures
//! the AI saw, the action log, the steps it has kept, the settings, the grants of "allow
//! similar", and a report for when something does not work.
//!
//! Every handler here passes the gate of the console first (`ensure_local_console_access`):
//! nothing under `/api/local/` answers a tunnel, another PC, another website or a program
//! without the console's key.

use std::sync::Arc;

use axum::body::Body;
use axum::extract::{Path, Query, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::Response;
use axum::routing::{get, post, MethodRouter};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::sync::watch;
use winuse_common::{IsolationMode, ObservationResult, UtcTimestamp};

use crate::http_server::{
    ensure_local_console_access, refused_after_own_input, HttpAppState, LocalAccessLevel,
    OptionalPeer,
};

use crate::clients::{found, Client, NotMade, Places, Problem, Start};
use settings::{Answer, Changes, Refusal};

mod diagnostics;
mod events;
mod settings;
#[cfg(test)]
mod tests;

pub use settings::{LockedBy, SettingsStore};

/// Entries of the action log in one answer.
const ACTIONS_DEFAULT: usize = 50;
const ACTIONS_MAX: usize = 200;

/// What the console needs of the server besides the parts it shares with the MCP endpoint.
pub struct ConsoleContext {
    settings: Arc<SettingsStore>,
    /// See `with_clients`.
    clients: Option<(Places, Start)>,
    /// Held while one of them is changed.
    changing_client: tokio::sync::Mutex<()>,
    /// True once the server shuts down.
    closing: watch::Sender<bool>,
}

impl ConsoleContext {
    pub fn new(settings: impl Into<Arc<SettingsStore>>) -> Self {
        Self {
            settings: settings.into(),
            clients: None,
            changing_client: tokio::sync::Mutex::new(()),
            closing: watch::Sender::new(false),
        }
    }

    /// Where the AI clients of this PC keep their servers, and what they are to start. Without
    /// it the console offers none: no test and no demonstration changes the files of a person.
    pub fn with_clients(mut self, places: Places, start: Start) -> Self {
        self.clients = Some((places, start));
        self
    }

    pub fn settings(&self) -> &SettingsStore {
        &self.settings
    }

    /// End the open event streams, and every one that is opened from now on. A response that
    /// never ends would keep the server from shutting down.
    pub fn end_streams(&self) {
        self.closing.send_replace(true);
    }
}

/// The routes under `/api/local/`. They are added through this type and nowhere else, because it
/// remembers their paths: a test holds them against the rule that keeps the AI's shell commands
/// away from this API.
pub(crate) struct LocalRoutes {
    router: Router<Arc<HttpAppState>>,
    paths: Vec<&'static str>,
}

impl LocalRoutes {
    pub fn route(mut self, path: &'static str, handler: MethodRouter<Arc<HttpAppState>>) -> Self {
        self.paths.push(path);
        self.router = self.router.route(path, handler);
        self
    }

    pub fn into_router(self) -> Router<Arc<HttpAppState>> {
        self.router
    }

    #[cfg(test)]
    pub fn paths(&self) -> &[&'static str] {
        &self.paths
    }
}

pub(crate) fn routes() -> LocalRoutes {
    let none = LocalRoutes {
        router: Router::new(),
        paths: Vec::new(),
    };
    none.route("/api/local/events", get(h_events))
        .route("/api/local/frames/{observation_id}", get(h_frame))
        .route("/api/local/actions", get(h_actions))
        .route(
            "/api/local/settings",
            get(h_settings).post(h_change_settings),
        )
        .route("/api/local/diagnostics", get(h_diagnostics))
        .route("/api/local/grants", get(h_grants))
        .route("/api/local/grants/revoke", post(h_revoke_grants))
        .route("/api/local/clients", get(h_clients))
        .route("/api/local/clients/connect", post(h_connect_client))
        .route("/api/local/recipes", get(h_recipes))
        .route("/api/local/recipes/run", post(h_run_recipe))
        .route("/api/local/recipes/delete", post(h_delete_recipe))
}

/// A picture the AI saw, without the picture: what the live view needs to place things on it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct Frame {
    observation_id: String,
    /// Width and height in pixels.
    image_size: [u32; 2],
    /// The part of the desktop it shows: left, top, right, bottom in physical pixels.
    capture_rect: [i32; 4],
    elements: usize,
    total_ms: f64,
    mode: IsolationMode,
    at: UtcTimestamp,
}

impl From<&ObservationResult> for Frame {
    fn from(seen: &ObservationResult) -> Self {
        let r = seen.capture_rect;
        Self {
            observation_id: seen.observation_id.clone(),
            image_size: [seen.image_width, seen.image_height],
            capture_rect: [r.left, r.top, r.right, r.bottom],
            elements: seen.elements.len(),
            total_ms: seen.timing_ms.total_ms,
            mode: seen.mode,
            at: seen.timestamp,
        }
    }
}

async fn h_events(
    State(st): State<Arc<HttpAppState>>,
    OptionalPeer(peer): OptionalPeer,
    headers: HeaderMap,
) -> Result<Response, StatusCode> {
    ensure_local_console_access(&headers, peer, &st, LocalAccessLevel::AuthenticatedRead)?;
    Ok(events::respond(st, events::KEEP_ALIVE))
}

/// The masked image, exactly as the AI got it.
async fn h_frame(
    State(st): State<Arc<HttpAppState>>,
    OptionalPeer(peer): OptionalPeer,
    headers: HeaderMap,
    Path(observation_id): Path<String>,
) -> Result<Response, StatusCode> {
    ensure_local_console_access(&headers, peer, &st, LocalAccessLevel::AuthenticatedRead)?;
    match st.runtime.observation_by_id(&observation_id) {
        Some(seen) => image_response(&seen),
        None => Err(StatusCode::NOT_FOUND),
    }
}

pub(crate) fn image_response(seen: &ObservationResult) -> Result<Response, StatusCode> {
    Response::builder()
        .header(header::CONTENT_TYPE, seen.mime_type.as_str())
        .header(header::CACHE_CONTROL, "no-store")
        .body(Body::from(seen.image_bytes.clone()))
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
}

#[derive(Deserialize)]
struct ActionsQuery {
    before: Option<u64>,
    limit: Option<usize>,
}

async fn h_actions(
    State(st): State<Arc<HttpAppState>>,
    OptionalPeer(peer): OptionalPeer,
    headers: HeaderMap,
    Query(q): Query<ActionsQuery>,
) -> Result<Json<Value>, StatusCode> {
    ensure_local_console_access(&headers, peer, &st, LocalAccessLevel::AuthenticatedRead)?;
    let limit = q.limit.unwrap_or(ACTIONS_DEFAULT).clamp(1, ACTIONS_MAX);
    let (actions, more) = st.runtime.logged_actions(q.before, limit);
    Ok(Json(json!({ "actions": actions, "more": more })))
}

async fn h_settings(
    State(st): State<Arc<HttpAppState>>,
    OptionalPeer(peer): OptionalPeer,
    headers: HeaderMap,
) -> Result<Json<Value>, StatusCode> {
    ensure_local_console_access(&headers, peer, &st, LocalAccessLevel::AuthenticatedRead)?;
    Ok(Json(json!(st.console.settings.describe())))
}

#[derive(Deserialize)]
struct SettingsReq {
    changes: Changes,
}

/// Only a person may change a setting: some of them are what holds the AI back. The console's
/// window is already closed to the AI's clicks and keys. An answer that comes right after input
/// of this server is refused as well, like on the tray icon, unless it only holds the AI back.
async fn h_change_settings(
    State(st): State<Arc<HttpAppState>>,
    OptionalPeer(peer): OptionalPeer,
    headers: HeaderMap,
    Json(req): Json<SettingsReq>,
) -> Result<Json<Value>, StatusCode> {
    ensure_local_console_access(&headers, peer, &st, LocalAccessLevel::HumanControlOnly)?;
    let held_back = req.changes.only_hold_back();
    let result = if !held_back && refused_after_own_input(&st, "to change settings") {
        Err(req.changes.refuse(&Refusal::OwnInput))
    } else {
        st.console.settings.change(req.changes)
    };
    Ok(Json(json!(Answer::new(result, st.runtime.locale()))))
}

async fn h_diagnostics(
    State(st): State<Arc<HttpAppState>>,
    OptionalPeer(peer): OptionalPeer,
    headers: HeaderMap,
) -> Result<Json<Value>, StatusCode> {
    ensure_local_console_access(&headers, peer, &st, LocalAccessLevel::AuthenticatedRead)?;
    Ok(Json(diagnostics::report(&st)))
}

async fn h_grants(
    State(st): State<Arc<HttpAppState>>,
    OptionalPeer(peer): OptionalPeer,
    headers: HeaderMap,
) -> Result<Json<Value>, StatusCode> {
    ensure_local_console_access(&headers, peer, &st, LocalAccessLevel::AuthenticatedRead)?;
    Ok(Json(json!({ "grants": st.approvals.active_grants() })))
}

#[derive(Deserialize)]
struct RevokeReq {
    id: Option<String>,
    #[serde(default)]
    all: bool,
}

/// Takes permissions away and never gives one, so it does not need the level of a person.
async fn h_revoke_grants(
    State(st): State<Arc<HttpAppState>>,
    OptionalPeer(peer): OptionalPeer,
    headers: HeaderMap,
    Json(req): Json<RevokeReq>,
) -> Result<Json<Value>, StatusCode> {
    ensure_local_console_access(&headers, peer, &st, LocalAccessLevel::AuthenticatedWrite)?;
    let (ok, revoked) = match (req.all, req.id) {
        (true, None) => (true, st.approvals.revoke_all_grants()),
        (false, Some(id)) => {
            let found = st.approvals.revoke_grant(&id);
            (found, usize::from(found))
        }
        _ => return Err(StatusCode::BAD_REQUEST),
    };
    Ok(Json(json!({ "ok": ok, "revoked": revoked })))
}

/// The steps that the AI has kept under a name.
async fn h_recipes(
    State(st): State<Arc<HttpAppState>>,
    OptionalPeer(peer): OptionalPeer,
    headers: HeaderMap,
) -> Result<Json<Value>, StatusCode> {
    ensure_local_console_access(&headers, peer, &st, LocalAccessLevel::AuthenticatedRead)?;
    Ok(Json(
        json!({ "recipes": st.dispatcher.tools().recipes().kept() }),
    ))
}

#[derive(Deserialize)]
struct RunRecipeReq {
    name: String,
    /// The file as the person has read it.
    text: String,
    #[serde(default)]
    values: serde_json::Map<String, Value>,
}

/// Runs a recipe without an AI. It goes the way of any batch: the same checks, the same
/// questions, the same overlay, and the person can stop it. It has to be the one that the page
/// shows. The answer comes when it is ready to run; what becomes of it is in the log and in the
/// event stream.
async fn h_run_recipe(
    State(st): State<Arc<HttpAppState>>,
    OptionalPeer(peer): OptionalPeer,
    headers: HeaderMap,
    Json(req): Json<RunRecipeReq>,
) -> Result<Json<Value>, StatusCode> {
    ensure_local_console_access(&headers, peer, &st, LocalAccessLevel::HumanControlOnly)?;
    // First of all, so that whoever is told to press Run again has the right steps before them.
    let tools = Arc::clone(st.dispatcher.tools());
    let ready = match tools.ready_recipe(&req.name, &req.text, Value::Object(req.values)) {
        Ok(ready) => ready,
        Err(why) => return Ok(Json(json!({ "ok": false, "refused": why }))),
    };
    if refused_after_own_input(&st, "to run a recipe") {
        return Ok(Json(json!({ "ok": false, "refused": "own_input" })));
    }
    let may = st.runtime.ensure_can_act();
    if let Err(why) = may.and_then(|()| st.runtime.ensure_may_touch()) {
        return Ok(Json(json!({ "ok": false, "refused": why.code() })));
    }
    tokio::spawn(async move { tools.run_recipe(ready).await });
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
struct DeleteRecipeReq {
    name: String,
}

async fn h_delete_recipe(
    State(st): State<Arc<HttpAppState>>,
    OptionalPeer(peer): OptionalPeer,
    headers: HeaderMap,
    Json(req): Json<DeleteRecipeReq>,
) -> Result<Json<Value>, StatusCode> {
    ensure_local_console_access(&headers, peer, &st, LocalAccessLevel::HumanControlOnly)?;
    let ok = st.dispatcher.tools().recipes().delete(&req.name);
    Ok(Json(json!({ "ok": ok })))
}

/// The AI clients on this PC, whether they know DeskUse, and what goes into their files.
fn clients_of(context: &ConsoleContext) -> Value {
    match &context.clients {
        Some((places, start)) => json!({
            "command": start.command,
            "args": start.args,
            "temporary": start.temporary,
            "clients": found(places, start)
        }),
        None => json!({ "temporary": false, "clients": [] }),
    }
}

async fn h_clients(
    State(st): State<Arc<HttpAppState>>,
    OptionalPeer(peer): OptionalPeer,
    headers: HeaderMap,
) -> Result<Json<Value>, StatusCode> {
    ensure_local_console_access(&headers, peer, &st, LocalAccessLevel::AuthenticatedRead)?;
    let clients = tokio::task::spawn_blocking(move || clients_of(&st.console)).await;
    clients
        .map(Json)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
}

#[derive(Deserialize)]
struct ConnectReq {
    id: String,
    /// Take DeskUse out again.
    #[serde(default)]
    remove: bool,
}

/// Writes DeskUse into the configuration of an AI client, which starts programs with it. So
/// only a person can ask for it. The answer has the clients as they are after it, and the
/// `problem` when the change was not made.
async fn h_connect_client(
    State(st): State<Arc<HttpAppState>>,
    OptionalPeer(peer): OptionalPeer,
    headers: HeaderMap,
    Json(req): Json<ConnectReq>,
) -> Result<Json<Value>, StatusCode> {
    ensure_local_console_access(&headers, peer, &st, LocalAccessLevel::HumanControlOnly)?;
    if refused_after_own_input(&st, "to change an AI client") {
        return Ok(Json(json!({ "ok": false, "refused": "own_input" })));
    }
    let client = Client::by_id(&req.id).ok_or(StatusCode::NOT_FOUND)?;
    let answer = tokio::task::spawn_blocking(move || {
        let (places, start) = st.console.clients.as_ref()?;
        // Two at a time would undo each other: every one writes the whole file of its client.
        let done = match (st.console.changing_client.try_lock(), req.remove) {
            (Err(_), _) => Err(NotMade::new(Problem::Busy, "another change is running")),
            (Ok(_alone), true) => client.disconnect(places, start),
            (Ok(_alone), false) => client.connect(places, start),
        };
        let mut answer = clients_of(&st.console);
        answer["ok"] = json!(true);
        if let Err(why) = done {
            answer["problem"] = json!(why.problem);
            answer["detail"] = json!(why.detail);
        }
        Some(answer)
    });
    let answer = answer
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    answer.map(Json).ok_or(StatusCode::NOT_FOUND)
}
