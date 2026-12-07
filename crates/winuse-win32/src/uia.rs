use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{mpsc, Arc, OnceLock};
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use winuse_common::{ElementNode, Rect};

const UIA_STATE_PENDING: u8 = 0;
const UIA_STATE_STARTED: u8 = 1;
const UIA_STATE_CANCELLED: u8 = 2;

/// Structured UIA cursorless action failure indicating whether physical fallback is safe.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UiaActionError {
    /// Safe to fall back to physical SendInput (pattern unsupported, element lookup failed without
    /// side effects, or timeout occurred strictly BEFORE invoking the COM pattern method).
    FallbackAllowed(String),
    /// The COM pattern call (`Invoke`/`Toggle`/`Select`/`SetValue`) ALREADY STARTED and may have
    /// opened a modal dialog or committed a side effect. Caller MUST NOT fall back to physical
    /// SendInput to prevent double-triggering.
    InFlightOrCommitted(String),
    /// Live UIA control identity changed compared to cached observation; refuse action.
    Stale(String),
}

/// Returns true ONLY for COM HRESULTs guaranteed to fail BEFORE a UIA pattern invocation could
/// have been dispatched or committed (unsupported pattern/interface or disabled element).
/// Ambiguous errors such as `RPC_E_DISCONNECTED`, `UIA_E_ELEMENTNOTAVAILABLE`, or `E_FAIL` may
/// happen AFTER the control already processed the action (e.g. closed its window/dialog) and
/// MUST NOT fall back to a second physical `SendInput` click.
fn is_pre_commit_uia_hresult(code: i32) -> bool {
    matches!(
        code as u32,
        0x8000_4001 // E_NOTIMPL
            | 0x8000_4002 // E_NOINTERFACE
            | 0x8004_0204 // UIA_E_NOTSUPPORTED
            | 0x8004_0200 // UIA_E_ELEMENTNOTENABLED
            | 0x8002_0003 // DISP_E_MEMBERNOTFOUND
    )
}

fn classify_uia_com_error(
    op: &str,
    hresult: i32,
    detail: impl std::fmt::Display,
) -> UiaActionError {
    let msg = format!("{op} failed (hr=0x{:08X}): {detail}", hresult as u32);
    if is_pre_commit_uia_hresult(hresult) {
        UiaActionError::FallbackAllowed(msg)
    } else {
        UiaActionError::InFlightOrCommitted(msg)
    }
}

fn try_claim_uia_start(state: &AtomicU8) -> bool {
    state
        .compare_exchange(
            UIA_STATE_PENDING,
            UIA_STATE_STARTED,
            Ordering::AcqRel,
            Ordering::Acquire,
        )
        .is_ok()
}

fn try_cancel_before_start(state: &AtomicU8) -> bool {
    state
        .compare_exchange(
            UIA_STATE_PENDING,
            UIA_STATE_CANCELLED,
            Ordering::AcqRel,
            Ordering::Acquire,
        )
        .is_ok()
}

#[cfg(windows)]
use windows::core::{Interface, BSTR, VARIANT};
#[cfg(windows)]
use windows::Win32::Foundation::{HWND, POINT};
#[cfg(windows)]
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
};
#[cfg(windows)]
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomationElement, IUIAutomationInvokePattern,
    IUIAutomationScrollPattern, IUIAutomationSelectionItemPattern, IUIAutomationTogglePattern,
    IUIAutomationValuePattern, ScrollAmount_LargeDecrement, ScrollAmount_LargeIncrement,
    ScrollAmount_NoAmount, ScrollAmount_SmallDecrement, ScrollAmount_SmallIncrement,
    TreeScope_Subtree, UIA_ButtonControlTypeId, UIA_CheckBoxControlTypeId,
    UIA_ComboBoxControlTypeId, UIA_DataItemControlTypeId, UIA_DocumentControlTypeId,
    UIA_EditControlTypeId, UIA_HyperlinkControlTypeId, UIA_InvokePatternId,
    UIA_IsPasswordPropertyId, UIA_ListItemControlTypeId, UIA_MenuItemControlTypeId,
    UIA_RadioButtonControlTypeId, UIA_ScrollPatternId, UIA_SelectionItemPatternId,
    UIA_SliderControlTypeId, UIA_SplitButtonControlTypeId, UIA_TabItemControlTypeId,
    UIA_TextControlTypeId, UIA_TogglePatternId, UIA_TreeItemControlTypeId, UIA_ValuePatternId,
};
#[cfg(windows)]
use windows::Win32::UI::WindowsAndMessaging::{GetAncestor, WindowFromPoint, GA_ROOT};

#[derive(Debug, Clone)]
pub struct UiaCollectRequest {
    pub hwnd: Option<isize>,
    pub capture_rect: Rect,
    pub max_elements: usize,
    pub max_depth: u32,
    pub timeout_ms: u64,
}

#[derive(Debug, Clone)]
pub struct UiaCollectResponse {
    pub elements: Vec<ElementNode>,
    pub password_rects: Vec<Rect>,
    pub elapsed_ms: f64,
}

enum UiaCommand {
    Collect {
        req: UiaCollectRequest,
        cancel: Arc<AtomicBool>,
        reply: mpsc::Sender<UiaCollectResponse>,
    },
    Invoke {
        hwnd: isize,
        rect: Rect,
        name: String,
        exec_state: Arc<AtomicU8>,
        reply: mpsc::Sender<Result<&'static str, UiaActionError>>,
    },
    SetValue {
        hwnd: isize,
        rect: Rect,
        text: String,
        exec_state: Arc<AtomicU8>,
        reply: mpsc::Sender<Result<&'static str, UiaActionError>>,
    },
    Scroll {
        hwnd: isize,
        rect: Rect,
        direction: String,
        amount: i32,
        cancel: Arc<AtomicBool>,
        reply: mpsc::Sender<Result<&'static str, String>>,
    },
    ElementAtPoint {
        x: i32,
        y: i32,
        cancel: Arc<AtomicBool>,
        reply: mpsc::Sender<Option<ElementNode>>,
    },
    /// Keeps the thread busy; lets the tests stand in for a slow UI Automation call without
    /// depending on a real window.
    #[cfg(test)]
    Stall {
        duration: Duration,
        started: mpsc::Sender<()>,
    },
    PasswordRects {
        id: u64,
        state: &'static Mutex<PasswordQueryState>,
        hwnd: isize,
        capture_rect: Rect,
        reply: mpsc::Sender<Option<Vec<Rect>>>,
    },
    FocusedElement {
        cancel: Arc<AtomicBool>,
        reply: mpsc::Sender<FocusProbe>,
    },
}

/// Dedicated persistent STA COM thread keeping a warm `IUIAutomation` instance alive (eliminates COM init overhead).
struct PersistentUiaWorker {
    tx: mpsc::Sender<UiaCommand>,
    #[cfg(test)]
    thread_id: std::thread::ThreadId,
}

static UIA_WORKER: OnceLock<PersistentUiaWorker> = OnceLock::new();
static UIA_PASSWORD_WORKER: OnceLock<PersistentUiaWorker> = OnceLock::new();

fn worker() -> &'static PersistentUiaWorker {
    UIA_WORKER.get_or_init(|| PersistentUiaWorker::spawn("winuse-uia-sta"))
}

/// A second STA thread that serves only the password-field query of the post-action
/// screenshot. That query is one `FindAll` call: it cannot be interrupted once it has started
/// and takes as long as the window's accessibility tree is large (measured on the development
/// machine: 10-50 ms for terminal and browser windows, 65-215 ms for File Explorer, 420-630 ms
/// for a code editor; a window that does not answer UI Automation holds it for much longer).
/// On the main worker, a query that outlives its caller's wait would hold up the probes of the
/// next click or type call, which fail closed when they time out (5 of 8 probes sent right
/// behind such a query did). From a thread of its own it does not: the same probes answered
/// in 3 ms while a query on the same window was running.
fn password_worker() -> &'static PersistentUiaWorker {
    UIA_PASSWORD_WORKER.get_or_init(|| PersistentUiaWorker::spawn("winuse-uia-password"))
}

/// Answer of one finished password-field query.
#[derive(Debug, Clone, PartialEq)]
pub struct PasswordFieldAnswer {
    pub hwnd: isize,
    /// Screen rectangles of the password fields that intersected the capture.
    pub rects: Vec<Rect>,
    pub finished_at: Instant,
    /// How long UI Automation needed to answer.
    pub took: Duration,
}

struct PasswordQueryState {
    next_id: u64,
    /// Id and start time of the query that is running now.
    running: Option<(u64, Instant)>,
    /// Answer of the last query that finished without an error.
    last_answer: Option<PasswordFieldAnswer>,
}

impl PasswordQueryState {
    const fn new() -> Self {
        Self {
            next_id: 0,
            running: None,
            last_answer: None,
        }
    }
}

static PASSWORD_QUERY: Mutex<PasswordQueryState> = Mutex::new(PasswordQueryState::new());

/// A query that has been running for longer than this no longer keeps new ones from being
/// sent: its window never answers, or its thread is gone. Without this limit one lost query
/// would switch the masking off for the rest of the process.
const PASSWORD_QUERY_STUCK_AFTER: Duration = Duration::from_secs(30);

impl PersistentUiaWorker {
    fn spawn(thread_name: &str) -> Self {
        let (tx, rx) = mpsc::channel::<UiaCommand>();
        let spawned = std::thread::Builder::new()
            .name(thread_name.into())
            .spawn(move || {
                #[cfg(windows)]
                uia_sta_loop(rx);
                #[cfg(not(windows))]
                {
                    let _ = rx;
                }
            })
            .expect("spawn UIA STA worker thread");
        #[cfg(not(test))]
        drop(spawned);
        Self {
            tx,
            #[cfg(test)]
            thread_id: spawned.thread().id(),
        }
    }
}

/// Collect interactive UIA controls via the persistent STA COM worker with strict timeout.
pub fn collect_uia_elements(req: UiaCollectRequest) -> UiaCollectResponse {
    let timeout = Duration::from_millis(req.timeout_ms.max(400) + 250);
    let cancel = Arc::new(AtomicBool::new(false));
    let (reply_tx, reply_rx) = mpsc::channel();
    if worker()
        .tx
        .send(UiaCommand::Collect {
            req,
            cancel: Arc::clone(&cancel),
            reply: reply_tx,
        })
        .is_err()
    {
        return UiaCollectResponse {
            elements: Vec::new(),
            password_rects: Vec::new(),
            elapsed_ms: 0.0,
        };
    }
    match reply_rx.recv_timeout(timeout) {
        Ok(res) => res,
        Err(_) => {
            cancel.store(true, Ordering::Release);
            UiaCollectResponse {
                elements: Vec::new(),
                password_rects: Vec::new(),
                elapsed_ms: timeout.as_secs_f64() * 1000.0,
            }
        }
    }
}

/// Attempt cursorless UIA Invoke / Toggle / SelectionItem on the target element.
/// Uses an atomic Pending/Started/Cancelled state machine so:
/// - If timeout occurs BEFORE COM `Invoke()` starts, execution is cancelled atomically and
///   `FallbackAllowed` is returned (physical SendInput fallback is safe).
/// - If COM `Invoke()` ALREADY STARTED and blocks (e.g. opening a modal confirmation dialog),
///   `InFlightOrCommitted` is returned so the caller NEVER fires a duplicate physical click.
pub fn uia_invoke_element(
    hwnd: isize,
    rect: Rect,
    name: &str,
) -> Result<&'static str, UiaActionError> {
    let exec_state = Arc::new(AtomicU8::new(UIA_STATE_PENDING));
    let (reply_tx, reply_rx) = mpsc::channel();
    worker()
        .tx
        .send(UiaCommand::Invoke {
            hwnd,
            rect,
            name: name.to_string(),
            exec_state: Arc::clone(&exec_state),
            reply: reply_tx,
        })
        .map_err(|_| UiaActionError::FallbackAllowed("UIA worker channel closed".to_string()))?;
    match reply_rx.recv_timeout(Duration::from_millis(2000)) {
        Ok(res) => res,
        Err(_) => {
            if try_cancel_before_start(&exec_state) {
                Err(UiaActionError::FallbackAllowed(
                    "UIA invoke timed out before COM pattern started".to_string(),
                ))
            } else {
                Err(UiaActionError::InFlightOrCommitted(
                    "UIA Invoke already started and did not return within 2000ms (a modal dialog may have opened); refusing physical click fallback to prevent double-triggering. Call observe to verify UI state.".to_string(),
                ))
            }
        }
    }
}

/// Attempt cursorless UIA ValuePattern::SetValue on the target element.
/// Uses the same atomic Pending/Started/Cancelled state machine to prevent double typing when
/// `SetValue()` already started before timeout.
pub fn uia_set_value(hwnd: isize, rect: Rect, text: &str) -> Result<&'static str, UiaActionError> {
    let exec_state = Arc::new(AtomicU8::new(UIA_STATE_PENDING));
    let (reply_tx, reply_rx) = mpsc::channel();
    worker()
        .tx
        .send(UiaCommand::SetValue {
            hwnd,
            rect,
            text: text.to_string(),
            exec_state: Arc::clone(&exec_state),
            reply: reply_tx,
        })
        .map_err(|_| UiaActionError::FallbackAllowed("UIA worker channel closed".to_string()))?;
    match reply_rx.recv_timeout(Duration::from_millis(2000)) {
        Ok(res) => res,
        Err(_) => {
            if try_cancel_before_start(&exec_state) {
                Err(UiaActionError::FallbackAllowed(
                    "UIA set_value timed out before COM pattern started".to_string(),
                ))
            } else {
                Err(UiaActionError::InFlightOrCommitted(
                    "UIA SetValue already started and did not return within 2000ms; refusing physical typing fallback to prevent duplicate input. Call observe to verify UI state.".to_string(),
                ))
            }
        }
    }
}

/// Attempt cursorless UIA ScrollPattern::Scroll on the target element.
pub fn uia_scroll_element(
    hwnd: isize,
    rect: Rect,
    direction: &str,
    amount: i32,
) -> Result<&'static str, String> {
    let cancel = Arc::new(AtomicBool::new(false));
    let (reply_tx, reply_rx) = mpsc::channel();
    worker()
        .tx
        .send(UiaCommand::Scroll {
            hwnd,
            rect,
            direction: direction.to_string(),
            amount,
            cancel: Arc::clone(&cancel),
            reply: reply_tx,
        })
        .map_err(|_| "UIA worker channel closed".to_string())?;
    match reply_rx.recv_timeout(Duration::from_millis(1200)) {
        Ok(res) => res,
        Err(_) => {
            cancel.store(true, Ordering::Release);
            Err("UIA scroll timed out".to_string())
        }
    }
}

/// Inspect the UIA control located at physical screen coordinates `(x, y)` (400ms budget),
/// explicitly distinguishing "no UIA control at point" (`Ok(None)`) from STA timeout (`Err`).
pub fn uia_element_at_point_checked(x: i32, y: i32) -> Result<Option<ElementNode>, String> {
    let cancel = Arc::new(AtomicBool::new(false));
    let (reply_tx, reply_rx) = mpsc::channel();
    if worker()
        .tx
        .send(UiaCommand::ElementAtPoint {
            x,
            y,
            cancel: Arc::clone(&cancel),
            reply: reply_tx,
        })
        .is_err()
    {
        return Err("UIA worker channel closed".to_string());
    }
    match reply_rx.recv_timeout(Duration::from_millis(400)) {
        Ok(opt) => Ok(opt),
        Err(_) => {
            cancel.store(true, Ordering::Release);
            Err("UIA point probe timed out after 400ms".to_string())
        }
    }
}

/// Inspect the UIA control located at physical screen coordinates `(x, y)`.
/// Convenience wrapper returning `None` on timeout; security-sensitive freshness checks should use
/// `uia_element_at_point_checked` to fail-closed on timeout.
pub fn uia_element_at_point(x: i32, y: i32) -> Option<ElementNode> {
    uia_element_at_point_checked(x, y).ok().flatten()
}

/// Answer of the focus probe. See [`uia_focused_element_checked`].
pub type FocusProbe = Result<Option<ElementNode>, String>;

/// The UIA control that currently has the keyboard focus (400ms budget).
///
/// * `Ok(Some(control))`: UI Automation named the control and every property that the
///   password rule needs could be read.
/// * `Ok(None)`: UI Automation answered that no control has the keyboard focus. That is an
///   answer, not a failure.
/// * `Err(reason)`: unknown. The call did not return in time, UI Automation is not available,
///   it returned an error for the focused control, or a property of that control (most
///   importantly `IsPassword`) could not be read.
///
/// Typing without an explicit target goes to this control, so callers use the probe to apply
/// the password-field rule and must treat `Err` as "unknown", never as "not a password
/// field".
pub fn uia_focused_element_checked() -> FocusProbe {
    let cancel = Arc::new(AtomicBool::new(false));
    let (reply_tx, reply_rx) = mpsc::channel();
    if worker()
        .tx
        .send(UiaCommand::FocusedElement {
            cancel: Arc::clone(&cancel),
            reply: reply_tx,
        })
        .is_err()
    {
        return Err("UIA worker channel closed".to_string());
    }
    match reply_rx.recv_timeout(Duration::from_millis(400)) {
        Ok(answer) => answer,
        Err(_) => {
            cancel.store(true, Ordering::Release);
            Err("UIA focus probe timed out after 400ms".to_string())
        }
    }
}

/// Screen rectangles of the password fields inside window `hwnd` that intersect `capture_rect`.
///
/// This is one `FindAll` query with an `IsPassword` condition, which UI Automation evaluates
/// on the provider side, so it is far cheaper than walking the tree. The fast post-action
/// screenshot uses it to mask password fields without a full observation.
///
/// The caller waits at most `timeout_ms` (0 = do not wait at all). `Err` means the answer is
/// unknown: the query has not finished yet, an earlier one is still running, or UI Automation
/// failed. Callers must not read that as "no password fields". A query that is not finished
/// when its caller stops waiting runs on; its answer is kept and returned by
/// `uia_last_password_field_answer`. Only one query runs at a time.
pub fn uia_password_field_rects(
    hwnd: isize,
    capture_rect: Rect,
    timeout_ms: u64,
) -> Result<Vec<Rect>, String> {
    password_field_rects_on(
        password_worker(),
        &PASSWORD_QUERY,
        hwnd,
        capture_rect,
        timeout_ms,
    )
}

/// The answer of the last password-field query that finished, if it was about window `hwnd`.
/// A query that ran longer than its caller waited still ends up here.
pub fn uia_last_password_field_answer(hwnd: isize) -> Option<PasswordFieldAnswer> {
    last_password_field_answer_in(&PASSWORD_QUERY, hwnd)
}

fn password_field_rects_on(
    worker: &PersistentUiaWorker,
    state: &'static Mutex<PasswordQueryState>,
    hwnd: isize,
    capture_rect: Rect,
    timeout_ms: u64,
) -> Result<Vec<Rect>, String> {
    if hwnd == 0 {
        return Ok(Vec::new());
    }
    let id = {
        let mut state = state.lock();
        if let Some((_, since)) = state.running {
            if since.elapsed() < PASSWORD_QUERY_STUCK_AFTER {
                return Err("an earlier UIA password-field query is still running".to_string());
            }
        }
        state.next_id += 1;
        state.running = Some((state.next_id, Instant::now()));
        state.next_id
    };
    let (reply_tx, reply_rx) = mpsc::channel();
    if worker
        .tx
        .send(UiaCommand::PasswordRects {
            id,
            state,
            hwnd,
            capture_rect,
            reply: reply_tx,
        })
        .is_err()
    {
        finish_password_query(state, id, None);
        return Err("UIA worker channel closed".to_string());
    }
    match reply_rx.recv_timeout(Duration::from_millis(timeout_ms)) {
        Ok(Some(rects)) => Ok(rects),
        Ok(None) => Err("UIA password-field query failed".to_string()),
        Err(_) => Err(format!(
            "UIA password-field query has not finished after {timeout_ms}ms"
        )),
    }
}

fn last_password_field_answer_in(
    state: &Mutex<PasswordQueryState>,
    hwnd: isize,
) -> Option<PasswordFieldAnswer> {
    state
        .lock()
        .last_answer
        .clone()
        .filter(|answer| answer.hwnd == hwnd)
}

/// Called when query `id` ends. `answer` is `None` when UI Automation failed: that is
/// "unknown" and must not replace what an earlier query found.
fn finish_password_query(
    state: &Mutex<PasswordQueryState>,
    id: u64,
    answer: Option<PasswordFieldAnswer>,
) {
    let mut state = state.lock();
    if matches!(state.running, Some((running, _)) if running == id) {
        state.running = None;
    }
    if let Some(answer) = answer {
        state.last_answer = Some(answer);
    }
}

/// A password-field query with a thread and a memory of its own, for tests that ask a real
/// window: a window that does not answer UI Automation then holds up that one test only.
#[cfg(test)]
pub(crate) struct IsolatedPasswordQuery {
    worker: PersistentUiaWorker,
    state: &'static Mutex<PasswordQueryState>,
}

#[cfg(test)]
impl IsolatedPasswordQuery {
    pub(crate) fn new() -> Self {
        Self {
            worker: PersistentUiaWorker::spawn("winuse-uia-test"),
            state: Box::leak(Box::new(Mutex::new(PasswordQueryState::new()))),
        }
    }

    pub(crate) fn rects(
        &self,
        hwnd: isize,
        capture_rect: Rect,
        timeout_ms: u64,
    ) -> Result<Vec<Rect>, String> {
        password_field_rects_on(&self.worker, self.state, hwnd, capture_rect, timeout_ms)
    }
}

#[cfg(windows)]
fn uia_sta_loop(rx: mpsc::Receiver<UiaCommand>) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let automation: Option<IUIAutomation> =
            CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok();

        for cmd in rx {
            let Some(ref uia) = automation else {
                match cmd {
                    UiaCommand::Collect { reply, .. } => {
                        let _ = reply.send(UiaCollectResponse {
                            elements: Vec::new(),
                            password_rects: Vec::new(),
                            elapsed_ms: 0.0,
                        });
                    }
                    UiaCommand::Invoke { reply, .. } | UiaCommand::SetValue { reply, .. } => {
                        let _ = reply.send(Err(UiaActionError::FallbackAllowed(
                            "IUIAutomation unavailable".into(),
                        )));
                    }
                    UiaCommand::Scroll { reply, .. } => {
                        let _ = reply.send(Err("IUIAutomation unavailable".into()));
                    }
                    UiaCommand::ElementAtPoint { reply, .. } => {
                        let _ = reply.send(None);
                    }
                    #[cfg(test)]
                    UiaCommand::Stall { duration, started } => {
                        let _ = started.send(());
                        std::thread::sleep(duration);
                    }
                    UiaCommand::PasswordRects {
                        id, state, reply, ..
                    } => {
                        finish_password_query(state, id, None);
                        let _ = reply.send(None);
                    }
                    UiaCommand::FocusedElement { reply, .. } => {
                        // No UI Automation means no answer, not "nothing is focused".
                        let _ = reply.send(Err("IUIAutomation unavailable".to_string()));
                    }
                }
                continue;
            };

            match cmd {
                UiaCommand::Collect { req, cancel, reply } => {
                    if cancel.load(Ordering::Acquire) {
                        continue;
                    }
                    let res = collect_impl(uia, &req, &cancel);
                    let _ = reply.send(res);
                }
                UiaCommand::Invoke {
                    hwnd,
                    rect,
                    name,
                    exec_state,
                    reply,
                } => {
                    if exec_state.load(Ordering::Acquire) == UIA_STATE_CANCELLED {
                        continue;
                    }
                    let _ = reply.send(invoke_impl(uia, hwnd, rect, &name, &exec_state));
                }
                UiaCommand::SetValue {
                    hwnd,
                    rect,
                    text,
                    exec_state,
                    reply,
                } => {
                    if exec_state.load(Ordering::Acquire) == UIA_STATE_CANCELLED {
                        continue;
                    }
                    let _ = reply.send(set_value_impl(uia, hwnd, rect, &text, &exec_state));
                }
                UiaCommand::Scroll {
                    hwnd,
                    rect,
                    direction,
                    amount,
                    cancel,
                    reply,
                } => {
                    if cancel.load(Ordering::Acquire) {
                        continue;
                    }
                    let _ = reply.send(scroll_impl(uia, hwnd, rect, &direction, amount, &cancel));
                }
                UiaCommand::ElementAtPoint {
                    x,
                    y,
                    cancel,
                    reply,
                } => {
                    if cancel.load(Ordering::Acquire) {
                        continue;
                    }
                    let _ = reply.send(element_at_point_impl(uia, x, y));
                }
                #[cfg(test)]
                UiaCommand::Stall { duration, started } => {
                    let _ = started.send(());
                    std::thread::sleep(duration);
                }
                UiaCommand::PasswordRects {
                    id,
                    state,
                    hwnd,
                    capture_rect,
                    reply,
                } => {
                    let started = Instant::now();
                    let rects = password_rects_impl(uia, hwnd, capture_rect);
                    let answer = rects.clone().map(|rects| PasswordFieldAnswer {
                        hwnd,
                        rects,
                        finished_at: Instant::now(),
                        took: started.elapsed(),
                    });
                    finish_password_query(state, id, answer);
                    let _ = reply.send(rects);
                }
                UiaCommand::FocusedElement { cancel, reply } => {
                    if cancel.load(Ordering::Acquire) {
                        continue;
                    }
                    let _ = reply.send(focused_element_impl(uia));
                }
            }
        }
    }
}

#[cfg(windows)]
unsafe fn collect_impl(
    uia: &IUIAutomation,
    req: &UiaCollectRequest,
    cancel: &AtomicBool,
) -> UiaCollectResponse {
    let t0 = Instant::now();
    let deadline = t0 + Duration::from_millis(req.timeout_ms.max(300));
    let mut elements: Vec<ElementNode> = Vec::with_capacity(req.max_elements.min(128));
    let mut password_rects: Vec<Rect> = Vec::new();

    let root_elem: Option<IUIAutomationElement> = if let Some(hwnd_val) = req.hwnd {
        uia.ElementFromHandle(HWND(hwnd_val as *mut std::ffi::c_void))
            .ok()
    } else {
        let fg = windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow();
        if !fg.0.is_null() {
            uia.ElementFromHandle(fg)
                .ok()
                .or_else(|| uia.GetRootElement().ok())
        } else {
            uia.GetRootElement().ok()
        }
    };

    let Some(root) = root_elem else {
        return UiaCollectResponse {
            elements,
            password_rects,
            elapsed_ms: t0.elapsed().as_secs_f64() * 1000.0,
        };
    };

    let Ok(walker) = uia.ControlViewWalker() else {
        return UiaCollectResponse {
            elements,
            password_rects,
            elapsed_ms: t0.elapsed().as_secs_f64() * 1000.0,
        };
    };

    let mut visited = 0usize;
    let max_visit = 1400usize;
    let mut stack: Vec<(IUIAutomationElement, u32)> = Vec::with_capacity(64);
    stack.push((root, 0));

    while let Some((node, depth)) = stack.pop() {
        if cancel.load(Ordering::Acquire)
            || Instant::now() >= deadline
            || visited >= max_visit
            || elements.len() >= req.max_elements
        {
            break;
        }
        visited += 1;

        let is_offscreen = node
            .CurrentIsOffscreen()
            .map(|b| b.as_bool())
            .unwrap_or(false);
        if is_offscreen && depth > 0 {
            continue;
        }

        if let Ok(br) = node.CurrentBoundingRectangle() {
            let rect = Rect::new(br.left, br.top, br.right, br.bottom);
            if rect.is_valid() && rect.intersects(&req.capture_rect) {
                let is_password = node
                    .CurrentIsPassword()
                    .map(|b| b.as_bool())
                    .unwrap_or(false);
                if is_password {
                    password_rects.push(rect);
                }

                let ctrl_type_id = node.CurrentControlType().map(|c| c.0).unwrap_or(0);
                let name = node
                    .CurrentName()
                    .map(|b| b.to_string())
                    .unwrap_or_default();
                let is_enabled = node.CurrentIsEnabled().map(|b| b.as_bool()).unwrap_or(true);
                let is_interactive = is_interactive_control_type(ctrl_type_id);

                if (is_interactive
                    || (!name.trim().is_empty() && ctrl_type_id == UIA_TextControlTypeId.0))
                    && rect.width() >= 6
                    && rect.height() >= 6
                    && rect.area() < (req.capture_rect.area() * 9 / 10).max(1)
                {
                    let automation_id = node
                        .CurrentAutomationId()
                        .map(|b| b.to_string())
                        .unwrap_or_default();
                    let class_name = node
                        .CurrentClassName()
                        .map(|b| b.to_string())
                        .unwrap_or_default();
                    let native_hwnd = node
                        .CurrentNativeWindowHandle()
                        .map(|h| h.0 as isize)
                        .unwrap_or(0);
                    let hwnd = if native_hwnd != 0 {
                        let root = GetAncestor(HWND(native_hwnd as *mut std::ffi::c_void), GA_ROOT);
                        if !root.0.is_null() {
                            root.0 as isize
                        } else {
                            native_hwnd
                        }
                    } else if let Some(req_h) = req.hwnd.filter(|&h| h != 0) {
                        req_h
                    } else {
                        let (cx, cy) = rect.center();
                        let hit = WindowFromPoint(POINT { x: cx, y: cy });
                        if !hit.0.is_null() {
                            let root = GetAncestor(hit, GA_ROOT);
                            if !root.0.is_null() {
                                root.0 as isize
                            } else {
                                hit.0 as isize
                            }
                        } else {
                            0
                        }
                    };

                    let mut patterns = Vec::new();
                    let mut value = None;
                    if is_interactive {
                        if node.GetCurrentPattern(UIA_InvokePatternId).is_ok() {
                            patterns.push("Invoke".to_string());
                        }
                        if node.GetCurrentPattern(UIA_TogglePatternId).is_ok() {
                            patterns.push("Toggle".to_string());
                        }
                        if node.GetCurrentPattern(UIA_SelectionItemPatternId).is_ok() {
                            patterns.push("Select".to_string());
                        }
                        if let Ok(unk) = node.GetCurrentPattern(UIA_ValuePatternId) {
                            patterns.push("Value".to_string());
                            if !is_password {
                                if let Ok(vp) = unk.cast::<IUIAutomationValuePattern>() {
                                    if let Ok(v) = vp.CurrentValue() {
                                        let s = v.to_string();
                                        if !s.is_empty() && s.len() <= 200 {
                                            value = Some(s);
                                        }
                                    }
                                }
                            }
                        }
                        if node.GetCurrentPattern(UIA_ScrollPatternId).is_ok() {
                            patterns.push("Scroll".to_string());
                        }
                    }

                    if !name.trim().is_empty() || !automation_id.is_empty() || !patterns.is_empty()
                    {
                        elements.push(ElementNode {
                            element_id: (elements.len() + 1) as u32,
                            name: name.trim().to_string(),
                            control_type: control_type_name(ctrl_type_id).to_string(),
                            automation_id,
                            class_name,
                            value,
                            rect,
                            image_rect: rect,
                            is_enabled,
                            is_password,
                            is_interactive,
                            source: "uia".to_string(),
                            patterns,
                            hwnd,
                            native_hwnd,
                            runtime_id: Vec::new(),
                        });
                    }
                }
            }
        }

        if depth < req.max_depth {
            if let Ok(mut child) = walker.GetFirstChildElement(&node) {
                let mut children = Vec::new();
                loop {
                    children.push(child.clone());
                    match walker.GetNextSiblingElement(&child) {
                        Ok(next) => child = next,
                        Err(_) => break,
                    }
                    if children.len() >= 120 {
                        break;
                    }
                }
                for c in children.into_iter().rev() {
                    stack.push((c, depth + 1));
                }
            }
        }
    }

    UiaCollectResponse {
        elements,
        password_rects,
        elapsed_ms: t0.elapsed().as_secs_f64() * 1000.0,
    }
}

#[cfg(windows)]
unsafe fn find_element_at_rect(
    uia: &IUIAutomation,
    hwnd: isize,
    rect: Rect,
) -> Result<IUIAutomationElement, String> {
    let (cx, cy) = rect.center();
    if let Ok(el) = uia.ElementFromPoint(windows::Win32::Foundation::POINT { x: cx, y: cy }) {
        return Ok(el);
    }
    if hwnd != 0 {
        if let Ok(root) = uia.ElementFromHandle(HWND(hwnd as *mut std::ffi::c_void)) {
            if let Ok(cond) = uia.CreateTrueCondition() {
                if let Ok(arr) = root.FindAll(TreeScope_Subtree, &cond) {
                    if let Ok(len) = arr.Length() {
                        for i in 0..len.min(200) {
                            if let Ok(el) = arr.GetElement(i) {
                                if let Ok(br) = el.CurrentBoundingRectangle() {
                                    let r = Rect::new(br.left, br.top, br.right, br.bottom);
                                    if (r.left - rect.left).abs() <= 4
                                        && (r.top - rect.top).abs() <= 4
                                    {
                                        return Ok(el);
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    Err("UIA element could not be re-located".into())
}

#[cfg(windows)]
unsafe fn invoke_impl(
    uia: &IUIAutomation,
    hwnd: isize,
    rect: Rect,
    expected_name: &str,
    exec_state: &AtomicU8,
) -> Result<&'static str, UiaActionError> {
    if exec_state.load(Ordering::Acquire) == UIA_STATE_CANCELLED {
        return Err(UiaActionError::FallbackAllowed(
            "UIA invoke cancelled before lookup".into(),
        ));
    }
    let el = find_element_at_rect(uia, hwnd, rect).map_err(UiaActionError::FallbackAllowed)?;
    if exec_state.load(Ordering::Acquire) == UIA_STATE_CANCELLED {
        return Err(UiaActionError::FallbackAllowed(
            "UIA invoke cancelled after lookup".into(),
        ));
    }
    let exp = expected_name.trim().to_lowercase();
    if !exp.is_empty() {
        if let Ok(live_bstr) = el.CurrentName() {
            let live = live_bstr.to_string().trim().to_lowercase();
            if !live.is_empty() && live != exp && !live.contains(&exp) && !exp.contains(&live) {
                // The live name is text from the screen that no observation has shown to
                // the caller yet: it is compared, never quoted.
                return Err(UiaActionError::Stale(
                    "UIA element no longer has the name it was observed with; refusing stale invoke"
                        .to_string(),
                ));
            }
        }
    }
    if let Ok(unk) = el.GetCurrentPattern(UIA_InvokePatternId) {
        if let Ok(p) = unk.cast::<IUIAutomationInvokePattern>() {
            if !try_claim_uia_start(exec_state) {
                return Err(UiaActionError::FallbackAllowed(
                    "UIA invoke cancelled before COM Invoke()".into(),
                ));
            }
            p.Invoke()
                .map_err(|e| classify_uia_com_error("Invoke", e.code().0, e))?;
            return Ok("uia_invoke");
        }
    }
    if let Ok(unk) = el.GetCurrentPattern(UIA_TogglePatternId) {
        if let Ok(p) = unk.cast::<IUIAutomationTogglePattern>() {
            if !try_claim_uia_start(exec_state) {
                return Err(UiaActionError::FallbackAllowed(
                    "UIA toggle cancelled before COM Toggle()".into(),
                ));
            }
            p.Toggle()
                .map_err(|e| classify_uia_com_error("Toggle", e.code().0, e))?;
            return Ok("uia_toggle");
        }
    }
    if let Ok(unk) = el.GetCurrentPattern(UIA_SelectionItemPatternId) {
        if let Ok(p) = unk.cast::<IUIAutomationSelectionItemPattern>() {
            if !try_claim_uia_start(exec_state) {
                return Err(UiaActionError::FallbackAllowed(
                    "UIA select cancelled before COM Select()".into(),
                ));
            }
            p.Select()
                .map_err(|e| classify_uia_com_error("Select", e.code().0, e))?;
            return Ok("uia_select");
        }
    }
    Err(UiaActionError::FallbackAllowed(
        "element does not expose Invoke/Toggle/SelectionItem pattern".into(),
    ))
}

#[cfg(windows)]
unsafe fn set_value_impl(
    uia: &IUIAutomation,
    hwnd: isize,
    rect: Rect,
    text: &str,
    exec_state: &AtomicU8,
) -> Result<&'static str, UiaActionError> {
    if exec_state.load(Ordering::Acquire) == UIA_STATE_CANCELLED {
        return Err(UiaActionError::FallbackAllowed(
            "UIA set_value cancelled before lookup".into(),
        ));
    }
    let el = find_element_at_rect(uia, hwnd, rect).map_err(UiaActionError::FallbackAllowed)?;
    if exec_state.load(Ordering::Acquire) == UIA_STATE_CANCELLED {
        return Err(UiaActionError::FallbackAllowed(
            "UIA set_value cancelled after lookup".into(),
        ));
    }
    let unk = el.GetCurrentPattern(UIA_ValuePatternId).map_err(|_| {
        UiaActionError::FallbackAllowed("element does not expose ValuePattern".to_string())
    })?;
    let vp = unk
        .cast::<IUIAutomationValuePattern>()
        .map_err(|e| UiaActionError::FallbackAllowed(format!("cast ValuePattern failed: {e}")))?;
    if !try_claim_uia_start(exec_state) {
        return Err(UiaActionError::FallbackAllowed(
            "UIA set_value cancelled before COM SetValue()".into(),
        ));
    }
    vp.SetValue(&BSTR::from(text))
        .map_err(|e| classify_uia_com_error("ValuePattern::SetValue", e.code().0, e))?;
    Ok("uia_value")
}

#[cfg(windows)]
unsafe fn scroll_impl(
    uia: &IUIAutomation,
    hwnd: isize,
    rect: Rect,
    direction: &str,
    amount: i32,
    cancel: &AtomicBool,
) -> Result<&'static str, String> {
    if cancel.load(Ordering::Acquire) {
        return Err("UIA scroll cancelled after timeout".into());
    }
    let el = find_element_at_rect(uia, hwnd, rect)?;
    if cancel.load(Ordering::Acquire) {
        return Err("UIA scroll cancelled after timeout".into());
    }
    let unk = el
        .GetCurrentPattern(UIA_ScrollPatternId)
        .map_err(|_| "element does not expose ScrollPattern".to_string())?;
    let sp = unk
        .cast::<IUIAutomationScrollPattern>()
        .map_err(|e| format!("cast ScrollPattern failed: {e}"))?;
    let large = amount >= 5;
    let (h, v) = match direction {
        "up" => (
            ScrollAmount_NoAmount,
            if large {
                ScrollAmount_LargeDecrement
            } else {
                ScrollAmount_SmallDecrement
            },
        ),
        "down" => (
            ScrollAmount_NoAmount,
            if large {
                ScrollAmount_LargeIncrement
            } else {
                ScrollAmount_SmallIncrement
            },
        ),
        "left" => (
            if large {
                ScrollAmount_LargeDecrement
            } else {
                ScrollAmount_SmallDecrement
            },
            ScrollAmount_NoAmount,
        ),
        "right" => (
            if large {
                ScrollAmount_LargeIncrement
            } else {
                ScrollAmount_SmallIncrement
            },
            ScrollAmount_NoAmount,
        ),
        _ => (ScrollAmount_NoAmount, ScrollAmount_SmallIncrement),
    };
    if cancel.load(Ordering::Acquire) {
        return Err("UIA scroll cancelled after timeout".into());
    }
    sp.Scroll(h, v).map_err(|e| format!("Scroll failed: {e}"))?;
    Ok("uia_scroll")
}

#[cfg(windows)]
unsafe fn element_at_point_impl(uia: &IUIAutomation, x: i32, y: i32) -> Option<ElementNode> {
    let el = uia.ElementFromPoint(POINT { x, y }).ok()?;
    describe_element(&el, x, y, "uia_point")
}

#[cfg(windows)]
unsafe fn focused_element_impl(uia: &IUIAutomation) -> FocusProbe {
    let el = match uia.GetFocusedElement() {
        Ok(el) => el,
        Err(e) => return focus_lookup_failure(e.code().0),
    };
    // The one property the caller needs this probe for, read on its own so that a failure
    // is seen (the shared `describe_element` turns it into `false`).
    let is_password = el
        .CurrentIsPassword()
        .map(|b| b.as_bool())
        .map_err(|e| e.code().0);
    // Without a native window handle the owning window is looked up at the control's center.
    let described = match el.CurrentBoundingRectangle() {
        Ok(br) => {
            let (cx, cy) = Rect::new(br.left, br.top, br.right, br.bottom).center();
            describe_element(&el, cx, cy, "uia_focus")
        }
        Err(_) => None,
    };
    focus_probe_answer(is_password, described)
}

/// What a failed `GetFocusedElement` means. The call "succeeding" with no element (the
/// bindings report that as an error whose code is S_OK) is UI Automation saying that
/// nothing has the keyboard focus: `Ok(None)`. Every real failure code is "unknown": `Err`.
#[cfg(any(windows, test))]
fn focus_lookup_failure(hresult: i32) -> FocusProbe {
    if hresult == 0 {
        Ok(None)
    } else {
        Err(format!(
            "UI Automation could not name the focused control (0x{:08X})",
            hresult as u32
        ))
    }
}

/// The probe's answer once UI Automation has named a focused control. `is_password` is the
/// result of reading `IsPassword` (the HRESULT on failure); `described` is the control with
/// its other properties, or `None` if they could not be read. Anything that could not be
/// read makes the answer "unknown": `false` for an unreadable `IsPassword` would let text
/// into a field nobody could look at.
#[cfg(any(windows, test))]
fn focus_probe_answer(
    is_password: Result<bool, i32>,
    described: Option<ElementNode>,
) -> FocusProbe {
    let is_password = is_password.map_err(|hresult| {
        format!(
            "IsPassword of the focused control could not be read (0x{:08X})",
            hresult as u32
        )
    })?;
    let mut node =
        described.ok_or_else(|| "the focused control could not be described".to_string())?;
    node.is_password = is_password;
    Ok(Some(node))
}

/// Properties of one live UIA element as an `ElementNode`. `(x, y)` is the screen point used
/// to find the owning top-level window when the element has no native window handle.
#[cfg(windows)]
unsafe fn describe_element(
    el: &IUIAutomationElement,
    x: i32,
    y: i32,
    source: &str,
) -> Option<ElementNode> {
    let br = el.CurrentBoundingRectangle().ok()?;
    let rect = Rect::new(br.left, br.top, br.right, br.bottom);
    let ctrl_type_id = el.CurrentControlType().map(|c| c.0).unwrap_or(0);
    let name = el.CurrentName().map(|b| b.to_string()).unwrap_or_default();
    let automation_id = el
        .CurrentAutomationId()
        .map(|b| b.to_string())
        .unwrap_or_default();
    let class_name = el
        .CurrentClassName()
        .map(|b| b.to_string())
        .unwrap_or_default();
    let is_enabled = el.CurrentIsEnabled().map(|b| b.as_bool()).unwrap_or(true);
    let is_password = el.CurrentIsPassword().map(|b| b.as_bool()).unwrap_or(false);
    let native_hwnd = el
        .CurrentNativeWindowHandle()
        .map(|h| h.0 as isize)
        .unwrap_or(0);
    let hwnd = if native_hwnd != 0 {
        let root = GetAncestor(HWND(native_hwnd as *mut std::ffi::c_void), GA_ROOT);
        if !root.0.is_null() {
            root.0 as isize
        } else {
            native_hwnd
        }
    } else {
        let hit = WindowFromPoint(POINT { x, y });
        if !hit.0.is_null() {
            let root = GetAncestor(hit, GA_ROOT);
            if !root.0.is_null() {
                root.0 as isize
            } else {
                hit.0 as isize
            }
        } else {
            0
        }
    };
    Some(ElementNode {
        element_id: 0,
        name: name.trim().to_string(),
        control_type: control_type_name(ctrl_type_id).to_string(),
        automation_id,
        class_name,
        value: None,
        rect,
        image_rect: rect,
        is_enabled,
        is_password,
        is_interactive: is_interactive_control_type(ctrl_type_id),
        source: source.to_string(),
        patterns: Vec::new(),
        hwnd,
        native_hwnd,
        runtime_id: Vec::new(),
    })
}

/// Most password fields reported for one window; a login form has one or two.
#[cfg(windows)]
const MAX_PASSWORD_RECTS: i32 = 64;

/// `None` when UI Automation could not answer (the window is gone, the provider failed):
/// that is "unknown", never "no password fields". The search itself cannot be interrupted.
#[cfg(windows)]
unsafe fn password_rects_impl(
    uia: &IUIAutomation,
    hwnd: isize,
    capture_rect: Rect,
) -> Option<Vec<Rect>> {
    let root = uia
        .ElementFromHandle(HWND(hwnd as *mut std::ffi::c_void))
        .ok()?;
    let condition = uia
        .CreatePropertyCondition(UIA_IsPasswordPropertyId, &VARIANT::from(true))
        .ok()?;
    let found = root.FindAll(TreeScope_Subtree, &condition).ok()?;
    let count = found.Length().ok()?.min(MAX_PASSWORD_RECTS);
    let mut rects = Vec::new();
    for i in 0..count {
        let Ok(el) = found.GetElement(i) else {
            continue;
        };
        if el
            .CurrentIsOffscreen()
            .map(|b| b.as_bool())
            .unwrap_or(false)
        {
            continue;
        }
        if let Ok(br) = el.CurrentBoundingRectangle() {
            let rect = Rect::new(br.left, br.top, br.right, br.bottom);
            if rect.is_valid() && rect.intersects(&capture_rect) {
                rects.push(rect);
            }
        }
    }
    Some(rects)
}

#[cfg(windows)]
fn is_interactive_control_type(id: i32) -> bool {
    matches!(
        id,
        x if x == UIA_ButtonControlTypeId.0
            || x == UIA_CheckBoxControlTypeId.0
            || x == UIA_ComboBoxControlTypeId.0
            || x == UIA_EditControlTypeId.0
            || x == UIA_HyperlinkControlTypeId.0
            || x == UIA_ListItemControlTypeId.0
            || x == UIA_MenuItemControlTypeId.0
            || x == UIA_RadioButtonControlTypeId.0
            || x == UIA_SliderControlTypeId.0
            || x == UIA_SplitButtonControlTypeId.0
            || x == UIA_TabItemControlTypeId.0
            || x == UIA_TreeItemControlTypeId.0
            || x == UIA_DataItemControlTypeId.0
            || x == UIA_DocumentControlTypeId.0
    )
}

#[cfg(windows)]
fn control_type_name(id: i32) -> &'static str {
    if id == UIA_ButtonControlTypeId.0 {
        "Button"
    } else if id == UIA_EditControlTypeId.0 {
        "Edit"
    } else if id == UIA_HyperlinkControlTypeId.0 {
        "Link"
    } else if id == UIA_MenuItemControlTypeId.0 {
        "MenuItem"
    } else if id == UIA_TabItemControlTypeId.0 {
        "TabItem"
    } else if id == UIA_ListItemControlTypeId.0 {
        "ListItem"
    } else if id == UIA_TreeItemControlTypeId.0 {
        "TreeItem"
    } else if id == UIA_CheckBoxControlTypeId.0 {
        "CheckBox"
    } else if id == UIA_RadioButtonControlTypeId.0 {
        "RadioButton"
    } else if id == UIA_ComboBoxControlTypeId.0 {
        "ComboBox"
    } else if id == UIA_SliderControlTypeId.0 {
        "Slider"
    } else if id == UIA_SplitButtonControlTypeId.0 {
        "SplitButton"
    } else if id == UIA_DocumentControlTypeId.0 {
        "Document"
    } else if id == UIA_TextControlTypeId.0 {
        "Text"
    } else if id == UIA_DataItemControlTypeId.0 {
        "DataItem"
    } else {
        "Control"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uia_cas_state_prevents_fallback_once_invoke_started() {
        // Case 1: STA worker claims start first (e.g. Invoke() is now blocked on a modal dialog)
        // -> Caller timeout MUST see `try_cancel_before_start == false` and refuse physical fallback.
        let s1 = AtomicU8::new(UIA_STATE_PENDING);
        assert!(try_claim_uia_start(&s1));
        assert!(!try_cancel_before_start(&s1));
        assert_eq!(s1.load(Ordering::Acquire), UIA_STATE_STARTED);

        // Case 2: Caller times out BEFORE STA worker starts Invoke()
        // -> Caller cancels cleanly (`true`), and STA worker MUST see `try_claim_uia_start == false`
        //    so it never fires a late duplicate Invoke().
        let s2 = AtomicU8::new(UIA_STATE_PENDING);
        assert!(try_cancel_before_start(&s2));
        assert!(!try_claim_uia_start(&s2));
        assert_eq!(s2.load(Ordering::Acquire), UIA_STATE_CANCELLED);
    }

    /// Read-only smoke test against the live desktop: the focus probe answers within its
    /// budget, with a control, with "none", or with an explicit error. Nothing about the
    /// control is printed except whether it is a password field.
    #[test]
    fn focus_probe_returns_within_its_budget() {
        let started = Instant::now();
        let result = uia_focused_element_checked();
        let elapsed = started.elapsed();
        assert!(elapsed < Duration::from_millis(1500), "took {elapsed:?}");
        match result {
            Ok(Some(el)) => {
                assert_eq!(el.source, "uia_focus");
                println!(
                    "focused control: type={} password={} in {:.1} ms",
                    el.control_type,
                    el.is_password,
                    elapsed.as_secs_f64() * 1000.0
                );
            }
            Ok(None) => println!("no focused control reported"),
            // Unknown, with a reason: timeout, no UI Automation, or an error for the
            // focused control. Never a silent "nothing focused".
            Err(e) => {
                assert!(!e.trim().is_empty());
                println!("focus probe could not answer: {e}");
            }
        }
    }

    /// Security review S-08: the focus probe turned every UI Automation error into "no
    /// focused control" and an unreadable `IsPassword` into "not a password field", so an
    /// untargeted `type` was let through exactly when the check could not be made. An error
    /// is now "unknown" (the caller refuses to type); only UI Automation's own answer that
    /// nothing has the focus is "none".
    #[test]
    fn focus_probe_reports_errors_as_unknown_and_only_a_real_none_as_none() {
        // GetFocusedElement returned S_OK without an element: nothing has the focus.
        assert!(matches!(focus_lookup_failure(0), Ok(None)));
        // Real failures: access denied (a window of a more privileged process), timeout,
        // element gone, RPC failures of a hung provider, a generic failure.
        for hresult in [
            0x8007_0005u32, // E_ACCESSDENIED
            0x8013_1505,    // UIA_E_TIMEOUT
            0x8004_0201,    // UIA_E_ELEMENTNOTAVAILABLE
            0x8001_0105,    // RPC_E_SERVERFAULT
            0x8001_0108,    // RPC_E_DISCONNECTED
            0x8000_4005,    // E_FAIL
        ] {
            let err = focus_lookup_failure(hresult as i32).unwrap_err();
            assert!(err.contains(&format!("0x{hresult:08X}")), "{err}");
        }

        let control = |is_password: bool| ElementNode {
            name: "Password".to_string(),
            control_type: "Edit".to_string(),
            is_password,
            source: "uia_focus".to_string(),
            ..Default::default()
        };
        // Everything readable: the control, with the value that was read for IsPassword
        // (not the lenient one of the shared description).
        let ok = focus_probe_answer(Ok(true), Some(control(false)))
            .unwrap()
            .unwrap();
        assert!(ok.is_password);
        let ok = focus_probe_answer(Ok(false), Some(control(false)))
            .unwrap()
            .unwrap();
        assert!(!ok.is_password);
        // IsPassword could not be read: unknown, whatever the description says.
        let err = focus_probe_answer(Err(0x8000_4005u32 as i32), Some(control(false))).unwrap_err();
        assert!(err.contains("IsPassword"), "{err}");
        // The control could not be described: unknown, not "no focused control".
        let err = focus_probe_answer(Ok(false), None).unwrap_err();
        assert!(err.contains("could not be described"), "{err}");
        assert!(focus_probe_answer(Ok(true), None).is_err());
    }

    #[test]
    fn uia_com_error_classification_only_falls_back_on_pre_commit_hresults() {
        for pre_commit in [
            0x8000_4001u32 as i32, // E_NOTIMPL
            0x8000_4002u32 as i32, // E_NOINTERFACE
            0x8004_0204u32 as i32, // UIA_E_NOTSUPPORTED
            0x8004_0200u32 as i32, // UIA_E_ELEMENTNOTENABLED
            0x8002_0003u32 as i32, // DISP_E_MEMBERNOTFOUND
        ] {
            assert!(matches!(
                classify_uia_com_error("Invoke", pre_commit, "pre"),
                UiaActionError::FallbackAllowed(_)
            ));
        }

        for ambiguous in [
            0x8001_0108u32 as i32, // RPC_E_DISCONNECTED
            0x8004_0201u32 as i32, // UIA_E_ELEMENTNOTAVAILABLE
            0x8000_4005u32 as i32, // E_FAIL
            0x8007_0005u32 as i32, // E_ACCESSDENIED
        ] {
            assert!(matches!(
                classify_uia_com_error("Invoke", ambiguous, "post"),
                UiaActionError::InFlightOrCommitted(_)
            ));
        }
    }

    /// Keeps `worker` busy for `duration` and returns once that has started.
    fn stall(worker: &PersistentUiaWorker, duration: Duration) {
        let (started_tx, started_rx) = mpsc::channel();
        worker
            .tx
            .send(UiaCommand::Stall {
                duration,
                started: started_tx,
            })
            .unwrap();
        started_rx
            .recv_timeout(Duration::from_secs(30))
            .expect("the UI Automation thread must be running");
    }

    /// The password-field query of the post-action screenshot is one call that cannot be
    /// interrupted. The probes that guard the next click or type call fail closed on a timeout,
    /// so they must never be queued behind it: the query has a thread of its own.
    #[test]
    fn password_field_queries_have_a_thread_of_their_own() {
        assert_ne!(
            worker().thread_id,
            password_worker().thread_id,
            "the click/type probes must not share a thread with the password-field query"
        );
        // The query is served by that thread: it waits behind whatever the thread is doing.
        // (No other test sends a query to this thread, so nothing else can make it wait.)
        let no_window: isize = 0x7FFF_FFF0;
        stall(password_worker(), Duration::from_millis(1500));
        let queued = uia_password_field_rects(no_window, Rect::new(0, 0, 10, 10), 20);
        assert!(queued.unwrap_err().contains("has not finished"));
    }

    #[test]
    fn password_field_query_runs_one_at_a_time_and_keeps_only_real_answers() {
        // A thread and a memory of its own: no real window is asked, nothing is shared.
        let query = IsolatedPasswordQuery::new();
        let state = query.state;
        let no_window: isize = 0x7FFF_FFF0;
        let rect = Rect::new(0, 0, 100, 100);
        let wait_until_idle = || {
            let deadline = Instant::now() + Duration::from_secs(30);
            while state.lock().running.is_some() {
                assert!(
                    Instant::now() < deadline,
                    "the running marker was never cleared"
                );
                std::thread::sleep(Duration::from_millis(10));
            }
        };

        // A caller that stops waiting gets "unknown", and so does anyone who asks while that
        // query is still running: no second query is queued behind it.
        stall(&query.worker, Duration::from_millis(1500));
        let abandoned = query.rects(no_window, rect, 20);
        assert!(abandoned.unwrap_err().contains("has not finished"));
        let second = query.rects(no_window, rect, 20);
        assert!(second.unwrap_err().contains("still running"));
        // The marker is cleared when the query ends, on the failure path too (this window
        // handle does not exist), and a failed query is not stored as "no password fields".
        wait_until_idle();
        assert_eq!(last_password_field_answer_in(state, no_window), None);
        let failed = query.rects(no_window, rect, 30_000);
        assert!(failed.unwrap_err().contains("failed"));
        wait_until_idle();

        // The answer of a finished query is kept for its window, also when nobody waited for
        // it, and a later failure does not replace it.
        let answer = PasswordFieldAnswer {
            hwnd: no_window,
            rects: vec![Rect::new(10, 10, 60, 30)],
            finished_at: Instant::now(),
            took: Duration::from_millis(520),
        };
        finish_password_query(state, u64::MAX, Some(answer.clone()));
        finish_password_query(state, u64::MAX, None);
        assert_eq!(
            last_password_field_answer_in(state, no_window),
            Some(answer)
        );
        assert_eq!(last_password_field_answer_in(state, no_window + 1), None);

        // A query that never ends stops blocking new ones after a while.
        {
            let mut state = state.lock();
            state.next_id += 1;
            let lost = state.next_id;
            state.running = Some((
                lost,
                Instant::now() - PASSWORD_QUERY_STUCK_AFTER - Duration::from_secs(1),
            ));
        }
        let after_lost = query.rects(no_window, rect, 30_000);
        assert!(after_lost.unwrap_err().contains("failed"));
        wait_until_idle();
    }
}
