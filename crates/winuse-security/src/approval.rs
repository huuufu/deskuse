use std::sync::Arc;
use std::time::{Duration, Instant};

use dashmap::DashMap;
use serde::Serialize;
use tokio::sync::{broadcast, oneshot};
use uuid::Uuid;
use winuse_common::{
    ApprovalDecisionKind, ApprovalResolution, ApprovalTicket, LocalizedText, RuntimeEvent,
    RuntimeState, UtcTimestamp, WinUseError, WinUseResult,
};

use crate::asking::{action_in_words, rule_in_words, visible};

struct PendingApproval {
    ticket: ApprovalTicket,
    tx: oneshot::Sender<ApprovalResolution>,
    /// `RuntimeState::stop_generation()` when the ticket was opened.
    stop_generation: u64,
}

/// Closes the ticket when the call that waits for the answer is over: answered, timed out, or
/// dropped because its client went away. Without it, a request that nobody waits for would
/// stay on the console, and "allow similar" on it would still allow the next actions.
struct OpenTicket<'a> {
    broker: &'a ApprovalBroker,
    ticket_id: String,
}

impl Drop for OpenTicket<'_> {
    fn drop(&mut self) {
        if self.broker.pending.remove(&self.ticket_id).is_some() {
            self.broker.close_unanswered(&self.ticket_id);
        }
    }
}

/// Reason reported to the caller (and so to the model) when a stop ended its request.
const DENIED_BY_STOP: &str = "The person stopped the AI (emergency stop or human takeover) while this action was waiting for approval, so it was not approved. Do not repeat it unless the person asks.";

pub type NativePromptHook = Arc<dyn Fn(ApprovalTicket) + Send + Sync>;

/// "Allow similar actions for N minutes", as it is stored.
#[derive(Debug, Clone)]
struct SessionGrant {
    /// Names this answer, so that the person can take back exactly the grant they see: a
    /// later answer for the same scope is another grant.
    id: String,
    /// The tool whose request was answered.
    tool: String,
    /// When the grant was given and when it ends, for people. `expires_at` decides.
    granted_at: UtcTimestamp,
    ends_at: UtcTimestamp,
    expires_at: Instant,
    /// `RuntimeState::stop_generation()` of the ticket whose answer created the grant. The
    /// grant is valid only while the runtime still has this number: an emergency stop or a
    /// human takeover changes it, and the grant is void from that moment on, whenever it
    /// was written into the table.
    stop_generation: u64,
}

impl SessionGrant {
    /// Whether the grant still allows anything, `current` being the runtime's stop generation.
    fn is_valid(&self, current: u64) -> bool {
        self.stop_generation == current && self.expires_at > Instant::now()
    }
}

/// A grant that is in force, as the console lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ActiveGrant {
    pub id: String,
    /// What it allows, for example `shell:mutating`.
    pub scope: String,
    pub tool: String,
    pub granted_at: UtcTimestamp,
    pub expires_at: UtcTimestamp,
}

/// What the person is asked about, as the action names it.
#[derive(Debug, Clone, Default)]
pub struct Request {
    pub tool_name: String,
    /// The action in the words of the log.
    pub summary: String,
    /// Why the model wants it, in its own words.
    pub reason: String,
    pub risk_rule: String,
    pub target_process: String,
    pub target_window_title: String,
    /// Where a command runs.
    pub folder: Option<String>,
    pub grant_scope_key: Option<String>,
    pub timeout_sec: u64,
    pub preview_image_b64: Option<String>,
}

/// Asynchronous multi-channel approval broker with session grants & fail-closed timeout.
pub struct ApprovalBroker {
    runtime: Arc<RuntimeState>,
    pending: DashMap<String, PendingApproval>,
    session_grants: DashMap<String, SessionGrant>,
    /// Optional native UI callback invoked when an approval ticket is opened.
    native_prompt_hook: parking_lot::RwLock<Option<NativePromptHook>>,
}

impl ApprovalBroker {
    pub fn new(runtime: Arc<RuntimeState>) -> Arc<Self> {
        Arc::new(Self {
            runtime,
            pending: DashMap::new(),
            session_grants: DashMap::new(),
            native_prompt_hook: parking_lot::RwLock::new(None),
        })
    }

    pub fn set_native_prompt_hook<F>(&self, hook: F)
    where
        F: Fn(ApprovalTicket) + Send + Sync + 'static,
    {
        *self.native_prompt_hook.write() = Some(Arc::new(hook));
    }

    /// Whether somebody still waits for the answer to this question.
    pub fn is_pending(&self, ticket_id: &str) -> bool {
        self.deny_tickets_opened_before_a_stop();
        self.pending.contains_key(ticket_id)
    }

    pub fn list_pending(&self) -> Vec<ApprovalTicket> {
        self.deny_tickets_opened_before_a_stop();
        self.pending
            .iter()
            .map(|entry| entry.value().ticket.clone())
            .collect()
    }

    /// A session grant says "actions like this are fine for the next minutes". An emergency
    /// stop or a human takeover says the opposite about everything the AI does, so every grant
    /// issued before it is void, also after the person resumes. The broker notices the stop
    /// through `RuntimeState::stop_generation`, whichever way it was triggered (hotkey, tray,
    /// console or the `request_human` tool).
    ///
    /// Each grant carries the stop generation of its own ticket and is compared with the
    /// current one when it is used (`has_active_session_grant`), so its validity does not
    /// depend on when it reached the table or on who looked at the table first. This sweep
    /// only removes what is void anyway.
    fn drop_grants_issued_before_a_stop(&self) {
        let current = self.runtime.stop_generation();
        self.session_grants
            .retain(|_, grant| grant.stop_generation == current);
    }

    /// Record "allow similar" for `scope_key`, on behalf of a ticket of `tool` that was opened under
    /// `ticket_stop_generation`. If a stop has happened since that ticket was opened, the
    /// grant is void from the start: it is not stored, and if it were, it would not be
    /// honored (see `has_active_session_grant`).
    fn store_session_grant(
        &self,
        scope_key: &str,
        tool: &str,
        ticket_stop_generation: u64,
        ttl_sec: u64,
    ) {
        if ticket_stop_generation != self.runtime.stop_generation() {
            return;
        }
        let granted_at = UtcTimestamp::now();
        self.session_grants.insert(
            scope_key.to_string(),
            SessionGrant {
                id: Uuid::new_v4().to_string(),
                tool: tool.to_string(),
                granted_at,
                ends_at: granted_at.plus_seconds(i64::try_from(ttl_sec).unwrap_or(i64::MAX)),
                expires_at: Instant::now() + Duration::from_secs(ttl_sec),
                stop_generation: ticket_stop_generation,
            },
        );
    }

    /// A pending ticket asks "may the AI do this?". An emergency stop or a human takeover
    /// answers that for everything the AI wanted at that moment: every ticket opened before it
    /// is denied, and stays denied after the person resumes. Without this, a ticket could be
    /// approved after "stop, then resume" (from a dialog still on screen, or a console card)
    /// and the action from before the stop would run. Same rule and same trigger as for
    /// session grants: `RuntimeState::stop_generation`.
    fn deny_tickets_opened_before_a_stop(&self) {
        let current = self.runtime.stop_generation();
        let stale: Vec<String> = self
            .pending
            .iter()
            .filter(|entry| entry.value().stop_generation != current)
            .map(|entry| entry.key().clone())
            .collect();
        for ticket_id in stale {
            if let Some((_, pending)) = self.pending.remove(&ticket_id) {
                self.deny_because_of_a_stop(pending);
            }
        }
    }

    fn deny_because_of_a_stop(&self, pending: PendingApproval) {
        let res = ApprovalResolution {
            ticket_id: pending.ticket.ticket_id.clone(),
            decision: ApprovalDecisionKind::Deny,
            user_feedback: Some(DENIED_BY_STOP.to_string()),
        };
        self.runtime
            .emit(RuntimeEvent::ApprovalResolved(res.clone()));
        let _ = pending.tx.send(res);
    }

    /// Tell everyone who shows the ticket that nobody answered it.
    fn close_unanswered(&self, ticket_id: &str) {
        self.runtime
            .emit(RuntimeEvent::ApprovalResolved(ApprovalResolution {
                ticket_id: ticket_id.to_string(),
                decision: ApprovalDecisionKind::Timeout,
                user_feedback: Some("Timed out waiting for user approval.".to_string()),
            }));
    }

    pub fn has_active_session_grant(&self, scope_key: &str) -> bool {
        self.drop_grants_issued_before_a_stop();
        // Read the generation again for the decision itself: a stop between the sweep and
        // this line must not let an old grant through.
        let current = self.runtime.stop_generation();
        let valid = self
            .session_grants
            .get(scope_key)
            .map(|grant| grant.is_valid(current));
        if valid == Some(false) {
            self.session_grants.remove(scope_key);
        }
        valid == Some(true)
    }

    /// The grants that are in force, oldest first.
    pub fn active_grants(&self) -> Vec<ActiveGrant> {
        let current = self.runtime.stop_generation();
        self.session_grants
            .retain(|_, grant| grant.is_valid(current));
        let mut grants: Vec<ActiveGrant> = self
            .session_grants
            .iter()
            .map(|entry| ActiveGrant {
                id: entry.id.clone(),
                scope: entry.key().clone(),
                tool: entry.tool.clone(),
                granted_at: entry.granted_at,
                expires_at: entry.ends_at,
            })
            .collect();
        grants.sort_by(|a, b| (a.granted_at, &a.id).cmp(&(b.granted_at, &b.id)));
        grants
    }

    /// End one grant: the next action of its kind asks again. False when there is no such
    /// grant (any more).
    pub fn revoke_grant(&self, id: &str) -> bool {
        let mut ended = false;
        self.session_grants.retain(|_, grant| {
            let this = grant.id == id;
            ended |= this;
            !this
        });
        ended
    }

    /// End every grant. Returns how many there were.
    pub fn revoke_all_grants(&self) -> usize {
        let ended = self.active_grants().len();
        self.session_grants.clear();
        ended
    }

    /// Resolve a pending approval ticket from UI, tray dialog, or local HTTP console. False
    /// when nothing waits for the answer (any more): it then has no effect at all.
    pub fn resolve(
        &self,
        ticket_id: &str,
        decision: ApprovalDecisionKind,
        user_feedback: Option<String>,
        session_ttl_sec: u64,
    ) -> bool {
        let Some((_, pending)) = self.pending.remove(ticket_id) else {
            return false;
        };
        // Whatever the answer is, it comes too late for a ticket from before a stop.
        if pending.stop_generation != self.runtime.stop_generation() {
            self.deny_because_of_a_stop(pending);
            return false;
        }
        // The call ended in this moment. An answer that no action gets must not leave a grant.
        if pending.tx.is_closed() {
            self.close_unanswered(ticket_id);
            return false;
        }

        if decision == ApprovalDecisionKind::ApproveSession {
            self.drop_grants_issued_before_a_stop();
            if let Some(ref key) = pending.ticket.grant_scope_key {
                // The grant belongs to the ticket's stop generation, not to "now": a stop
                // that arrives between the check above and this line voids it.
                self.store_session_grant(
                    key,
                    &pending.ticket.tool_name,
                    pending.stop_generation,
                    session_ttl_sec,
                );
            }
        }

        let res = ApprovalResolution {
            ticket_id: ticket_id.to_string(),
            decision,
            user_feedback,
        };
        self.runtime
            .emit(RuntimeEvent::ApprovalResolved(res.clone()));
        let _ = pending.tx.send(res);
        true
    }

    /// Request user approval for a high-risk action. Fails closed on timeout.
    #[allow(clippy::too_many_arguments)]
    pub async fn request_approval(
        &self,
        tool_name: impl Into<String>,
        summary: impl Into<String>,
        reason: impl Into<String>,
        risk_rule: impl Into<String>,
        target_process: impl Into<String>,
        target_window_title: impl Into<String>,
        grant_scope_key: Option<String>,
        timeout_sec: u64,
        preview_image_b64: Option<String>,
    ) -> WinUseResult<ApprovalResolution> {
        let request = Request {
            tool_name: tool_name.into(),
            summary: summary.into(),
            reason: reason.into(),
            risk_rule: risk_rule.into(),
            target_process: target_process.into(),
            target_window_title: target_window_title.into(),
            folder: None,
            grant_scope_key,
            timeout_sec,
            preview_image_b64,
        };
        self.ask(request).await
    }

    /// Ask the person and wait for the answer.
    pub async fn ask(&self, request: Request) -> WinUseResult<ApprovalResolution> {
        if let Some(ref key) = request.grant_scope_key {
            if self.has_active_session_grant(key) {
                return Ok(ApprovalResolution {
                    ticket_id: "session-grant".to_string(),
                    decision: ApprovalDecisionKind::ApproveSession,
                    user_feedback: None,
                });
            }
        }

        // Subscribed before the generation is read, so a stop after this line is always seen
        // while waiting below.
        let mut events = self.runtime.subscribe();
        let opened_generation = self.runtime.stop_generation();

        let ticket_id = Uuid::new_v4().to_string();
        let timeout_sec = request.timeout_sec;
        let mut ticket = ApprovalTicket {
            ticket_id: ticket_id.clone(),
            created_at: UtcTimestamp::now(),
            tool_name: request.tool_name,
            summary: visible(&request.summary),
            said: LocalizedText::default(),
            quote: String::new(),
            reason: visible(&request.reason),
            why: rule_in_words(&request.risk_rule),
            risk_rule: request.risk_rule,
            target_process: visible(&request.target_process),
            target_window_title: visible(&request.target_window_title),
            folder: request.folder.as_deref().map(visible),
            grant_scope_key: request.grant_scope_key,
            timeout_sec,
            preview_image_b64: request.preview_image_b64,
        };
        (ticket.said, ticket.quote) = action_in_words(&ticket);

        let (tx, mut rx) = oneshot::channel();
        self.pending.insert(
            ticket_id.clone(),
            PendingApproval {
                ticket: ticket.clone(),
                tx,
                stop_generation: opened_generation,
            },
        );
        let _open = OpenTicket {
            broker: self,
            ticket_id,
        };
        self.runtime
            .emit(RuntimeEvent::ApprovalRequested(ticket.clone()));

        if let Some(hook) = self.native_prompt_hook.read().clone() {
            let ticket_clone = ticket.clone();
            std::thread::spawn(move || hook(ticket_clone));
        }

        // Wait for the answer. A stop ends the wait at once: every runtime event is a reason to
        // look at the stop generation, and the denial then arrives through `rx` like an answer.
        let answer = async {
            loop {
                tokio::select! {
                    res = &mut rx => return res,
                    event = events.recv() => {
                        if matches!(event, Err(broadcast::error::RecvError::Closed)) {
                            return (&mut rx).await;
                        }
                        if self.runtime.stop_generation() != opened_generation {
                            self.deny_tickets_opened_before_a_stop();
                        }
                    }
                }
            }
        };
        match tokio::time::timeout(Duration::from_secs(timeout_sec.max(1)), answer).await {
            Ok(Ok(resolution)) => match resolution.decision {
                ApprovalDecisionKind::ApproveOnce | ApprovalDecisionKind::ApproveSession => {
                    Ok(resolution)
                }
                ApprovalDecisionKind::Deny => {
                    let msg = resolution
                        .user_feedback
                        .unwrap_or_else(|| "User explicitly denied the action.".to_string());
                    Err(WinUseError::ApprovalDenied(msg))
                }
                ApprovalDecisionKind::Timeout => Err(WinUseError::ApprovalTimeout { timeout_sec }),
            },
            Ok(Err(_)) | Err(_) => Err(WinUseError::ApprovalTimeout { timeout_sec }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use winuse_common::IsolationMode;

    #[tokio::test]
    async fn approval_resolves_and_caches_session_grant() {
        let rt = RuntimeState::new(IsolationMode::Host);
        let broker = ApprovalBroker::new(rt);

        let b2 = Arc::clone(&broker);
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(30)).await;
            let pending = b2.list_pending();
            assert_eq!(pending.len(), 1);
            b2.resolve(
                &pending[0].ticket_id,
                ApprovalDecisionKind::ApproveSession,
                None,
                300,
            );
        });

        let res = broker
            .request_approval(
                "desktop_click",
                "Click Send",
                "Send message",
                "messaging_send",
                "wechat.exe",
                "WeChat",
                Some("msg_send:wechat.exe".into()),
                5,
                None,
            )
            .await
            .unwrap();
        assert_eq!(res.decision, ApprovalDecisionKind::ApproveSession);

        // Second call with same scope resolves instantly via session grant
        let res2 = broker
            .request_approval(
                "desktop_click",
                "Click Send again",
                "Send message",
                "messaging_send",
                "wechat.exe",
                "WeChat",
                Some("msg_send:wechat.exe".into()),
                1,
                None,
            )
            .await
            .unwrap();
        assert_eq!(res2.ticket_id, "session-grant");
    }

    /// Request approval for `scope` and answer it with "allow similar for N minutes".
    async fn grant_session(broker: &Arc<ApprovalBroker>, scope: &str) {
        let b2 = Arc::clone(broker);
        let answer = tokio::spawn(async move {
            for _ in 0..200 {
                if let Some(ticket) = b2.list_pending().into_iter().next() {
                    b2.resolve(
                        &ticket.ticket_id,
                        ApprovalDecisionKind::ApproveSession,
                        None,
                        600,
                    );
                    return;
                }
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
            panic!("approval ticket never appeared");
        });
        let res = broker
            .request_approval(
                "shell_start",
                "run: Remove-Item x",
                "cleanup",
                "high_risk_shell_command",
                "system",
                "",
                Some(scope.to_string()),
                5,
                None,
            )
            .await
            .unwrap();
        assert_eq!(res.decision, ApprovalDecisionKind::ApproveSession);
        answer.await.unwrap();
        assert!(broker.has_active_session_grant(scope));
    }

    /// With a live grant this returns at once; without one it waits for an answer nobody
    /// gives and times out, which is what "asks again" looks like from here.
    async fn asks_again(broker: &Arc<ApprovalBroker>, scope: &str) -> bool {
        let res = broker
            .request_approval(
                "shell_start",
                "run: Remove-Item y",
                "cleanup",
                "high_risk_shell_command",
                "system",
                "",
                Some(scope.to_string()),
                1,
                None,
            )
            .await;
        match res {
            Ok(r) => {
                assert_eq!(r.ticket_id, "session-grant");
                false
            }
            Err(e) => {
                assert_eq!(e.code(), "APPROVAL_TIMEOUT");
                true
            }
        }
    }

    /// "Allow similar actions for 10 minutes" used to survive an emergency stop and a human
    /// takeover: after the person resumed, the AI could go on without being asked again.
    #[tokio::test]
    async fn session_grants_end_with_an_emergency_stop_or_a_human_takeover() {
        let scope = "shell:mutating";

        // Emergency stop (hotkey, tray or console all end in trigger_emergency_stop).
        let rt = RuntimeState::new(IsolationMode::Host);
        let broker = ApprovalBroker::new(Arc::clone(&rt));
        grant_session(&broker, scope).await;
        grant_session(&broker, "hotkey:alt+f4").await;
        assert!(
            !asks_again(&broker, scope).await,
            "grant works before the stop"
        );
        rt.trigger_emergency_stop("panic button");
        assert!(!broker.has_active_session_grant(scope));
        rt.reset_emergency_stop();
        assert!(
            !broker.has_active_session_grant(scope),
            "resume must not restore it"
        );
        assert!(!broker.has_active_session_grant("hotkey:alt+f4"));
        assert!(asks_again(&broker, scope).await);

        // A grant given after the stop is a new decision and works again.
        grant_session(&broker, scope).await;
        assert!(!asks_again(&broker, scope).await);

        // Human takeover (console, tray, or the AI calling request_human).
        rt.set_human_takeover(true);
        rt.set_human_takeover(false);
        assert!(!broker.has_active_session_grant(scope));
        assert!(asks_again(&broker, scope).await);

        // The stop can also happen before the grants are looked at for the first time.
        let rt2 = RuntimeState::new(IsolationMode::Host);
        rt2.trigger_emergency_stop("early");
        rt2.reset_emergency_stop();
        let broker2 = ApprovalBroker::new(Arc::clone(&rt2));
        grant_session(&broker2, scope).await;
        assert!(!asks_again(&broker2, scope).await);
        rt2.set_human_takeover(true);
        assert!(!broker2.has_active_session_grant(scope));
    }

    /// Open a ticket that nobody answers and hand back its id together with the waiting call.
    async fn open_ticket(
        broker: &Arc<ApprovalBroker>,
        scope: Option<&str>,
    ) -> (
        String,
        tokio::task::JoinHandle<WinUseResult<ApprovalResolution>>,
    ) {
        let b2 = Arc::clone(broker);
        let scope = scope.map(str::to_string);
        let call = tokio::spawn(async move {
            b2.request_approval(
                "shell_start",
                "run: Remove-Item z",
                "cleanup",
                "high_risk_shell_command",
                "system",
                "",
                scope,
                30,
                None,
            )
            .await
        });
        for _ in 0..400 {
            if let Some(ticket) = broker.list_pending().into_iter().next() {
                return (ticket.ticket_id, call);
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        panic!("approval ticket never appeared");
    }

    /// A ticket that was pending during an emergency stop or a human takeover stayed open
    /// until its timeout: after "stop, resume" it could still be approved, and the action from
    /// before the stop ran. A stop now denies it, at once and for good.
    #[tokio::test]
    async fn pending_tickets_are_denied_by_an_emergency_stop_or_a_human_takeover() {
        for takeover in [false, true] {
            let rt = RuntimeState::new(IsolationMode::Host);
            let broker = ApprovalBroker::new(Arc::clone(&rt));
            let mut events = rt.subscribe();
            let (ticket_id, call) = open_ticket(&broker, Some("shell:mutating")).await;

            if takeover {
                rt.set_human_takeover(true);
            } else {
                rt.trigger_emergency_stop("panic button");
            }

            // The waiting call ends right away (its own timeout is 30 s), as a denial.
            let err = tokio::time::timeout(Duration::from_secs(5), call)
                .await
                .expect("a stop must end the wait for approval")
                .unwrap()
                .unwrap_err();
            assert_eq!(err.code(), "APPROVAL_DENIED");
            assert!(err.to_string().contains("stopped the AI"), "{err}");
            assert!(broker.list_pending().is_empty());

            // The console and the tray learn it from the same event as any other answer.
            let mut resolved = None;
            while let Ok(event) = events.try_recv() {
                if let RuntimeEvent::ApprovalResolved(res) = event {
                    resolved = Some(res);
                }
            }
            let resolved = resolved.expect("ApprovalResolved must be emitted");
            assert_eq!(resolved.ticket_id, ticket_id);
            assert_eq!(resolved.decision, ApprovalDecisionKind::Deny);

            // Resuming does not bring the ticket back: a late "approve" (for example from a
            // native dialog that is still on screen) finds nothing and grants nothing.
            if takeover {
                rt.set_human_takeover(false);
            } else {
                rt.reset_emergency_stop();
            }
            assert!(!broker.resolve(&ticket_id, ApprovalDecisionKind::ApproveSession, None, 600));
            assert!(!broker.has_active_session_grant("shell:mutating"));

            // A request made after the stop is a new question and can be approved as before.
            let (new_id, call) = open_ticket(&broker, None).await;
            assert_ne!(new_id, ticket_id);
            assert!(broker.resolve(&new_id, ApprovalDecisionKind::ApproveOnce, None, 600));
            let res = call.await.unwrap().unwrap();
            assert_eq!(res.decision, ApprovalDecisionKind::ApproveOnce);
        }
    }

    /// The answer and the stop can cross: the ticket is still in the table when "approve"
    /// arrives, because the waiting call has not looked at the stop yet. The answer is refused
    /// on the ticket's own record, not on who noticed the stop first.
    #[tokio::test]
    async fn an_answer_to_a_ticket_from_before_a_stop_is_refused() {
        let rt = RuntimeState::new(IsolationMode::Host);
        let broker = ApprovalBroker::new(Arc::clone(&rt));
        let (tx, rx) = oneshot::channel();
        let ticket = ApprovalTicket {
            ticket_id: "t-before-stop".to_string(),
            created_at: UtcTimestamp::now(),
            tool_name: "shell_start".to_string(),
            summary: "run: Remove-Item z".to_string(),
            said: LocalizedText::default(),
            quote: String::new(),
            reason: "cleanup".to_string(),
            risk_rule: "high_risk_shell_command".to_string(),
            why: LocalizedText::default(),
            target_process: "system".to_string(),
            target_window_title: String::new(),
            folder: None,
            grant_scope_key: Some("shell:mutating".to_string()),
            timeout_sec: 60,
            preview_image_b64: None,
        };
        broker.pending.insert(
            ticket.ticket_id.clone(),
            PendingApproval {
                ticket,
                tx,
                stop_generation: rt.stop_generation(),
            },
        );

        rt.trigger_emergency_stop("panic button");
        rt.reset_emergency_stop();

        assert!(!broker.resolve(
            "t-before-stop",
            ApprovalDecisionKind::ApproveSession,
            None,
            600
        ));
        let res = rx.await.expect("the waiting call must get an answer");
        assert_eq!(res.decision, ApprovalDecisionKind::Deny);
        assert!(!broker.has_active_session_grant("shell:mutating"));
        assert!(broker.list_pending().is_empty());
    }

    /// Security review S-11: "allow similar" racing an emergency stop. The ticket's stop
    /// generation was checked first and the grant was stored afterwards under whatever
    /// generation was current then, so a stop between the two steps (or another thread
    /// settling the grant table first) left a grant that outlived the stop it raced with.
    /// Both interleavings, step by step:
    #[tokio::test]
    async fn a_grant_that_loses_the_race_with_a_stop_is_void() {
        let scope = "shell:mutating";
        for takeover in [false, true] {
            let stop = |rt: &Arc<RuntimeState>| {
                if takeover {
                    rt.set_human_takeover(true);
                } else {
                    rt.trigger_emergency_stop("panic button");
                }
            };
            let resume = |rt: &Arc<RuntimeState>| {
                if takeover {
                    rt.set_human_takeover(false);
                } else {
                    rt.reset_emergency_stop();
                }
            };

            // Interleaving 1: the answer passed its generation check, the stop happens, and
            // only then is the grant written.
            let rt = RuntimeState::new(IsolationMode::Host);
            let broker = ApprovalBroker::new(Arc::clone(&rt));
            let ticket_generation = rt.stop_generation(); // resolve(): ticket is current
            stop(&rt); //                                    the person stops the AI
            broker.store_session_grant(scope, "shell_start", ticket_generation, 600); // resolve(): too late
            assert!(!broker.has_active_session_grant(scope));
            resume(&rt);
            assert!(
                !broker.has_active_session_grant(scope),
                "the grant survived the stop it raced with"
            );
            assert!(asks_again(&broker, scope).await);

            // Interleaving 2: as above, but before the grant is written another call looks
            // at the grant table and settles it for the new generation.
            let rt = RuntimeState::new(IsolationMode::Host);
            let broker = ApprovalBroker::new(Arc::clone(&rt));
            grant_session(&broker, "hotkey:alt+f4").await;
            let ticket_generation = rt.stop_generation();
            stop(&rt);
            assert!(!broker.has_active_session_grant("hotkey:alt+f4")); // settles the table
            broker.store_session_grant(scope, "shell_start", ticket_generation, 600);
            resume(&rt);
            assert!(!broker.has_active_session_grant(scope));
            assert!(!broker.has_active_session_grant("hotkey:alt+f4"));

            // Even a grant that is already in the table under an old generation (however it
            // got there) is not honored: validity is decided when the grant is used.
            let rt = RuntimeState::new(IsolationMode::Host);
            let broker = ApprovalBroker::new(Arc::clone(&rt));
            let old_generation = rt.stop_generation();
            stop(&rt);
            resume(&rt);
            broker.session_grants.insert(
                scope.to_string(),
                SessionGrant {
                    id: "old".to_string(),
                    tool: "shell_start".to_string(),
                    granted_at: UtcTimestamp::now(),
                    ends_at: UtcTimestamp::now().plus_seconds(600),
                    expires_at: Instant::now() + Duration::from_secs(600),
                    stop_generation: old_generation,
                },
            );
            assert!(!broker.has_active_session_grant(scope));
            assert!(broker.session_grants.is_empty(), "void grants are removed");

            // A grant from an answer given after the stop works as before.
            grant_session(&broker, scope).await;
            assert!(!asks_again(&broker, scope).await);
        }
    }

    /// "Allow similar" could not be taken back without stopping the AI: the console now lists
    /// the grants and ends one of them or all. What was ended asks again, and only that.
    #[tokio::test]
    async fn a_grant_that_was_taken_back_asks_again() {
        let rt = RuntimeState::new(IsolationMode::Host);
        let broker = ApprovalBroker::new(Arc::clone(&rt));
        assert!(broker.active_grants().is_empty());
        grant_session(&broker, "shell:mutating").await;
        grant_session(&broker, "hotkey:alt+f4").await;

        let grants = broker.active_grants();
        let scopes: Vec<_> = grants.iter().map(|g| g.scope.as_str()).collect();
        assert_eq!(scopes, ["shell:mutating", "hotkey:alt+f4"]);
        assert_eq!(grants[0].tool, "shell_start");
        assert_eq!(
            grants[0].expires_at.seconds_since(grants[0].granted_at),
            600
        );

        assert!(!broker.revoke_grant("no such grant"));
        assert!(broker.revoke_grant(&grants[0].id));
        assert!(!broker.revoke_grant(&grants[0].id), "it is gone");
        assert!(asks_again(&broker, "shell:mutating").await);
        assert!(!asks_again(&broker, "hotkey:alt+f4").await);

        // A new answer for the same scope is another grant: the old id does not end it.
        grant_session(&broker, "shell:mutating").await;
        assert!(!broker.revoke_grant(&grants[0].id));
        assert!(!asks_again(&broker, "shell:mutating").await);

        assert_eq!(broker.revoke_all_grants(), 2);
        assert_eq!(broker.revoke_all_grants(), 0);
        assert!(broker.active_grants().is_empty());
        assert!(asks_again(&broker, "shell:mutating").await);
        assert!(asks_again(&broker, "hotkey:alt+f4").await);
    }

    /// Only what still allows something is listed.
    #[tokio::test]
    async fn expired_and_void_grants_are_not_listed() {
        let rt = RuntimeState::new(IsolationMode::Host);
        let broker = ApprovalBroker::new(Arc::clone(&rt));
        broker.store_session_grant("expired", "shell_start", rt.stop_generation(), 0);
        broker.store_session_grant("current", "shell_start", rt.stop_generation(), 600);
        let scopes = |broker: &ApprovalBroker| -> Vec<String> {
            let grants = broker.active_grants();
            grants.into_iter().map(|g| g.scope).collect()
        };
        assert_eq!(scopes(&broker), ["current"]);
        rt.trigger_emergency_stop("panic button");
        assert!(scopes(&broker).is_empty());
        rt.reset_emergency_stop();
        assert!(scopes(&broker).is_empty(), "resuming brings nothing back");
        assert_eq!(broker.revoke_all_grants(), 0);
    }

    /// The server drops a call when its client closes the connection. The request went on
    /// waiting on the console, for ever, and "allow similar" on it opened the scope for ten
    /// minutes although no action got the answer.
    #[tokio::test]
    async fn a_request_ends_with_the_call_that_waits_for_it() {
        let rt = RuntimeState::new(IsolationMode::Host);
        let broker = ApprovalBroker::new(Arc::clone(&rt));
        let mut events = rt.subscribe();
        let call = broker.request_approval(
            "shell_start",
            "run: Remove-Item x",
            "",
            "rule",
            "system",
            "",
            Some("shell:mutating".into()),
            30,
            None,
        );
        assert!(tokio::time::timeout(Duration::from_millis(20), call)
            .await
            .is_err());

        assert!(broker.list_pending().is_empty());
        let asked = match events.try_recv() {
            Ok(RuntimeEvent::ApprovalRequested(ticket)) => ticket.ticket_id,
            other => panic!("{other:?}"),
        };
        match events.try_recv() {
            Ok(RuntimeEvent::ApprovalResolved(res)) => {
                assert_eq!(res.ticket_id, asked, "the console is told");
                assert_eq!(res.decision, ApprovalDecisionKind::Timeout);
            }
            other => panic!("{other:?}"),
        }
        assert!(!broker.resolve(&asked, ApprovalDecisionKind::ApproveSession, None, 600));
        assert!(!broker.has_active_session_grant("shell:mutating"));
        assert!(events.try_recv().is_err(), "once");
    }

    /// The same when the answer comes in the moment in which the call ends.
    #[tokio::test]
    async fn an_answer_that_no_call_gets_grants_nothing() {
        let broker = ApprovalBroker::new(RuntimeState::new(IsolationMode::Host));
        let ticket_id = open_ticket(&broker, Some("shell:mutating")).await.0;
        let (_, mut pending) = broker.pending.remove(&ticket_id).unwrap();
        (pending.tx, _) = oneshot::channel();
        broker.pending.insert(ticket_id.clone(), pending);
        assert!(!broker.resolve(&ticket_id, ApprovalDecisionKind::ApproveSession, None, 600));
        assert!(!broker.has_active_session_grant("shell:mutating"));
        assert!(broker.list_pending().is_empty());
    }

    #[tokio::test]
    async fn approval_fails_closed_on_timeout() {
        let rt = RuntimeState::new(IsolationMode::Host);
        let broker = ApprovalBroker::new(rt);
        let err = broker
            .request_approval(
                "shell_start",
                "rm",
                "test",
                "rule",
                "pwsh",
                "ps",
                None,
                1,
                None,
            )
            .await
            .unwrap_err();
        assert_eq!(err.code(), "APPROVAL_TIMEOUT");
    }
}
