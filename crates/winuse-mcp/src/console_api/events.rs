//! `GET /api/local/events`: what happens in this server, sent to the console as it happens.
//!
//! The stream is server-sent events, read by the page with `fetch()`: `EventSource` cannot
//! send the console's key in a header, and the key must not be in an address.
//!
//! Three rules keep a stream harmless for the rest of the server:
//!
//! * A reader takes from two bounded channels at its own pace. Nothing waits for it and
//!   nothing piles up for it. When it was too slow and events were dropped, it starts over
//!   with a snapshot instead of a gap.
//! * Every event is translated into a message of its own. The runtime's events are for the
//!   inside of the server, and one of them carries the pairing code.
//! * It ends when the server shuts down. Otherwise an open page would hold up the exit.

use std::convert::Infallible;
use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::response::sse::{Event, Sse};
use axum::response::{IntoResponse, Response};
use futures_util::stream;
use serde::Serialize;
use serde_json::Value;
use tokio::sync::broadcast::{error::RecvError, Receiver};
use tokio::sync::watch;
use tokio::time::{interval_at, Interval, MissedTickBehavior};
use winuse_common::{
    ActionLogEntry, ApprovalDecisionKind, ApprovalTicket, EngineState, LiveCue, RuntimeEvent,
};

use super::Frame;
use crate::http_server::{local_status, HttpAppState};

/// How often a comment line goes out, so that a stream on which nothing happens is not taken
/// for a dead one.
pub(super) const KEEP_ALIVE: Duration = Duration::from_secs(15);

/// While the person's input has paused the AI, the seconds until it goes on start again with
/// every movement of the mouse. That is not an event, so the stream looks this often, and
/// tells the reader when the end has moved by more than `PAUSE_MOVED`.
const PAUSE_CHECK: Duration = Duration::from_millis(500);
const PAUSE_MOVED: Duration = Duration::from_millis(400);

/// The stream as a response.
pub(super) fn respond(st: Arc<HttpAppState>, keep_alive: Duration) -> Response {
    let reader = Reader::new(st, keep_alive);
    let messages = stream::unfold(reader, |mut reader| async move {
        let event = reader.next().await?;
        Some((Ok::<_, Infallible>(event), reader))
    });
    Sse::new(messages).into_response()
}

/// The data of a message, as the page gets it.
#[derive(Serialize)]
#[serde(untagged)]
enum Message {
    Snapshot {
        status: Value,
    },
    Cue(LiveCue),
    Started {
        id: u64,
        #[serde(skip_serializing_if = "Option::is_none")]
        batch: Option<u64>,
        action: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        target: Option<String>,
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        by_person: bool,
    },
    Action(ActionLogEntry),
    Frame(Frame),
    State {
        state: EngineState,
        reason: String,
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        look_only: bool,
        /// What the AI needs the person to do, while they are in control because of it.
        #[serde(skip_serializing_if = "Option::is_none")]
        asked_for: Option<String>,
        /// The time until control returns to the AI by itself, and the whole wait.
        #[serde(skip_serializing_if = "Option::is_none")]
        resumes_in_ms: Option<u64>,
        #[serde(skip_serializing_if = "Option::is_none")]
        resumes_after_ms: Option<u64>,
    },
    ApprovalAsked {
        ticket: ApprovalTicket,
    },
    ApprovalAnswered {
        ticket_id: String,
        decision: ApprovalDecisionKind,
    },
    Tunnel {},
    Pairing {},
}

impl Message {
    fn name(&self) -> &'static str {
        match self {
            Self::Snapshot { .. } => "snapshot",
            Self::Cue(_) => "cue",
            Self::Started { .. } => "started",
            Self::Action(_) => "action",
            Self::Frame(_) => "frame",
            Self::State { .. } => "state",
            Self::ApprovalAsked { .. } | Self::ApprovalAnswered { .. } => "approval",
            Self::Tunnel {} => "tunnel",
            Self::Pairing {} => "pairing",
        }
    }
}

/// The person's input has paused the AI, as the reader was told last.
struct Pause {
    reason: String,
    ends: Option<Instant>,
}

/// One open stream.
struct Reader {
    st: Arc<HttpAppState>,
    events: Receiver<RuntimeEvent>,
    cues: Receiver<LiveCue>,
    closing: watch::Receiver<bool>,
    keep_alive: Interval,
    /// The next message is a snapshot: the reader is new, or events were dropped.
    start_over: bool,
    pause: Option<Pause>,
    seq: u64,
}

impl Reader {
    fn new(st: Arc<HttpAppState>, period: Duration) -> Self {
        let mut keep_alive = interval_at(tokio::time::Instant::now() + period, period);
        keep_alive.set_missed_tick_behavior(MissedTickBehavior::Delay);
        Self {
            events: st.runtime.subscribe(),
            cues: st.runtime.subscribe_live(),
            closing: st.console.closing.subscribe(),
            st,
            keep_alive,
            start_over: true,
            pause: None,
            seq: 0,
        }
    }

    /// The next thing to send, or `None` when the stream is over.
    async fn next(&mut self) -> Option<Event> {
        loop {
            if *self.closing.borrow() {
                return None;
            }
            if std::mem::take(&mut self.start_over) {
                let snapshot = self.snapshot();
                return self.numbered(snapshot);
            }
            let message = tokio::select! {
                // In this order: when an action and its cues wait together, the page first
                // learns that the action has begun.
                biased;
                _ = self.closing.changed() => return None,
                _ = self.keep_alive.tick() => {
                    // Replaces a pairing code that is about to expire, as reading the status
                    // does: a page that only listens never shows a dead one.
                    self.st.runtime.current_pairing_code();
                    return Some(Event::default().comment("keep-alive"));
                }
                event = self.events.recv() => match event {
                    Ok(event) => self.translate(event),
                    Err(RecvError::Lagged(_)) => self.catch_up(),
                    Err(RecvError::Closed) => return None,
                },
                cue = self.cues.recv() => match cue {
                    Ok(cue) => Some(Message::Cue(cue)),
                    Err(RecvError::Lagged(_)) => self.catch_up(),
                    Err(RecvError::Closed) => return None,
                },
                _ = tokio::time::sleep(PAUSE_CHECK), if self.pause.is_some() => self.moved_pause(),
            };
            if let Some(message) = message {
                return self.numbered(message);
            }
        }
    }

    fn numbered(&mut self, message: Message) -> Option<Event> {
        self.seq += 1;
        Event::default()
            .id(self.seq.to_string())
            .event(message.name())
            .json_data(&message)
            .inspect_err(|e| tracing::warn!("event stream of the console: {e}"))
            .ok()
    }

    /// Events were dropped. What is still waiting is old news as well: go on with what
    /// happens from now on, after a snapshot of how things are. The snapshot is made last, so
    /// nothing is missing in between; an action that ends in that moment is in the snapshot
    /// and comes again as an event, with the same id.
    fn catch_up(&mut self) -> Option<Message> {
        self.events = self.events.resubscribe();
        self.cues = self.cues.resubscribe();
        self.start_over = true;
        None
    }

    fn snapshot(&mut self) -> Message {
        let status = local_status(&self.st);
        let reason = status["runtime"]["user_yield_reason"].as_str();
        self.set_pause(
            self.st.runtime.state(),
            reason.unwrap_or_default().to_string(),
        );
        Message::Snapshot { status }
    }

    fn translate(&mut self, event: RuntimeEvent) -> Option<Message> {
        Some(match event {
            RuntimeEvent::StateChanged { state, reason } => self.state(state, reason),
            RuntimeEvent::ActionStarted {
                id,
                batch,
                action,
                target,
                by_person,
            } => Message::Started {
                id,
                batch,
                action,
                target,
                by_person,
            },
            RuntimeEvent::ActionLogged(entry) => Message::Action(entry),
            RuntimeEvent::ObservationUpdated { observation_id, .. } => {
                // Gone already: there is no picture to show either.
                let seen = self.st.runtime.observation_by_id(&observation_id)?;
                Message::Frame(Frame::from(&*seen))
            }
            RuntimeEvent::ApprovalRequested(ticket) => Message::ApprovalAsked {
                ticket: ApprovalTicket {
                    preview_image_b64: None,
                    ..ticket
                },
            },
            RuntimeEvent::ApprovalResolved(answer) => Message::ApprovalAnswered {
                ticket_id: answer.ticket_id,
                decision: answer.decision,
            },
            // The page reads the status again. It gets the code there, and only there.
            RuntimeEvent::TunnelUpdated { .. } => Message::Tunnel {},
            RuntimeEvent::PairingCodeRotated { .. } => Message::Pairing {},
        })
    }

    fn state(&mut self, state: EngineState, reason: String) -> Message {
        let resumes = self.set_pause(state, reason.clone());
        Message::State {
            state,
            reason,
            look_only: self.st.runtime.is_look_only(),
            asked_for: self.st.runtime.asked_for(),
            resumes_in_ms: resumes.map(|(left, _)| left.as_millis() as u64),
            resumes_after_ms: resumes.map(|(_, whole)| whole.as_millis() as u64),
        }
    }

    /// Remember what the reader is being told about a pause.
    fn set_pause(&mut self, state: EngineState, reason: String) -> Option<(Duration, Duration)> {
        if state != EngineState::UserYielded {
            self.pause = None;
            return None;
        }
        let resumes = self.st.runtime.resumes_in();
        self.pause = Some(Pause {
            reason,
            ends: resumes.map(|(left, _)| Instant::now() + left),
        });
        resumes
    }

    /// The pause again, if it now ends at another time than the reader was told.
    fn moved_pause(&mut self) -> Option<Message> {
        let told = self.pause.as_ref()?;
        if self.st.runtime.state() != EngineState::UserYielded {
            // It is over, and the event that says so is on its way.
            return None;
        }
        let ends = match self.st.runtime.resumes_in() {
            Some((left, _)) if left.is_zero() => return None,
            resumes => resumes.map(|(left, _)| Instant::now() + left),
        };
        let moved = match (told.ends, ends) {
            (Some(a), Some(b)) => a.max(b) - a.min(b) > PAUSE_MOVED,
            (a, b) => a.is_some() != b.is_some(),
        };
        let reason = moved.then(|| told.reason.clone())?;
        Some(self.state(EngineState::UserYielded, reason))
    }
}
