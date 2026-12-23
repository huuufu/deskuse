use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{mpsc, Arc, OnceLock};
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use winuse_common::{spawn_vital, ElementNode, Rect};

#[cfg(windows)]
mod by_place;
#[cfg(windows)]
mod circle;
#[cfg(windows)]
mod collect;
#[cfg(windows)]
mod columns;
#[cfg(windows)]
mod cut_off;
#[cfg(windows)]
mod fields;
#[cfg(windows)]
mod lists;
#[cfg(windows)]
mod open_list;
#[cfg(windows)]
mod options;
#[cfg(windows)]
mod parts;
#[cfg(windows)]
mod told_anew;
#[cfg(windows)]
pub(crate) mod uncover;
#[cfg(windows)]
mod views;
pub use collect::{IS_CLOSED, IS_OPEN, OF_A_TABLE};
#[cfg(windows)]
pub(crate) use fields::entries_around;
pub use fields::{
    uia_ask_for_text, uia_cell_around, uia_chosen_instead_of, uia_control_under, uia_dialog_of,
    uia_dialogs_of, uia_field_around, uia_for_text, uia_give_focus, uia_is_shut_off,
    uia_is_written_in, uia_parts_now, uia_parts_of, uia_parts_to_fill_in, uia_selected_in,
    uia_takes_a_number, uia_value_of, FieldNow, ForText, NumberPart, PageDialog, PlaceOfPart,
    Typed, CELL_OF_WPF,
};
#[cfg(windows)]
pub use open_list::{FieldList, ListEntry, ListLook, ListPassed};
#[cfg(windows)]
pub use options::{
    may_be_an_option, uia_choose_option, uia_close_list_of, uia_options_out_of_sight, OUT_OF_SIGHT,
};
#[cfg(windows)]
pub use told_anew::{uia_told_anew, ToldAnew};

const UIA_STATE_PENDING: u8 = 0;
const UIA_STATE_STARTED: u8 = 1;
const UIA_STATE_CANCELLED: u8 = 2;
/// The program has begun with it, and has not come back in time.
const UIA_STATE_NOT_BACK: u8 = 3;

/// Structured UIA cursorless action failure indicating whether physical fallback is safe.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UiaActionError {
    /// Safe to fall back to physical SendInput (pattern unsupported, element lookup failed without
    /// side effects, or timeout occurred strictly BEFORE invoking the COM pattern method).
    FallbackAllowed(String),
    /// The same, because the program has not answered in time. It may well be able to do it.
    NoAnswer(String),
    /// The COM pattern call (`Invoke`/`Toggle`/`Select`/`SetValue`) ALREADY STARTED and may have
    /// opened a modal dialog or committed a side effect. Caller MUST NOT fall back to physical
    /// SendInput to prevent double-triggering.
    InFlightOrCommitted(String),
    /// Live UIA control identity changed compared to cached observation; refuse action.
    Stale(String),
    /// The text was to be added, and there is text in the field already. Setting the value
    /// would replace it; the text has to be typed.
    HasText,
}

impl UiaActionError {
    fn why(self) -> String {
        match self {
            Self::FallbackAllowed(why)
            | Self::NoAnswer(why)
            | Self::InFlightOrCommitted(why)
            | Self::Stale(why) => why,
            Self::HasText => "there is text in the field already".into(),
        }
    }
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
            // What .NET says when it refuses something before it is done.
            | 0x8007_0057 // ArgumentException
            | 0x8013_1502 // ArgumentOutOfRangeException
            | 0x8013_1509 // InvalidOperationException, for example for a read-only value
            | 0x8013_1537 // FormatException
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
    CUIAutomation, CUIAutomation8, ExpandCollapseState_Collapsed, ExpandCollapseState_Expanded,
    ExpandCollapseState_PartiallyExpanded, IUIAutomation, IUIAutomation2,
    IUIAutomationCacheRequest, IUIAutomationCondition, IUIAutomationElement,
    IUIAutomationElementArray, IUIAutomationExpandCollapsePattern, IUIAutomationInvokePattern,
    IUIAutomationLegacyIAccessiblePattern, IUIAutomationScrollPattern,
    IUIAutomationSelectionItemPattern, IUIAutomationTextPattern, IUIAutomationTogglePattern,
    IUIAutomationValuePattern, TreeScope_Children, TreeScope_Descendants, TreeScope_Subtree,
    UIA_BoundingRectanglePropertyId, UIA_ButtonControlTypeId, UIA_CheckBoxControlTypeId,
    UIA_ComboBoxControlTypeId, UIA_ControlTypePropertyId, UIA_DataItemControlTypeId,
    UIA_DocumentControlTypeId, UIA_EditControlTypeId, UIA_ExpandCollapsePatternId,
    UIA_InvokePatternId, UIA_IsOffscreenPropertyId, UIA_IsPasswordPropertyId,
    UIA_IsTextPatternAvailablePropertyId, UIA_LegacyIAccessiblePatternId,
    UIA_ListItemControlTypeId, UIA_MenuBarControlTypeId, UIA_MenuControlTypeId,
    UIA_MenuItemControlTypeId, UIA_RadioButtonControlTypeId, UIA_ScrollPatternId,
    UIA_ScrollPatternNoScroll, UIA_SelectionItemPatternId, UIA_SliderControlTypeId,
    UIA_TabItemControlTypeId, UIA_TextPatternId, UIA_TogglePatternId, UIA_ToolBarControlTypeId,
    UIA_TreeItemControlTypeId, UIA_ValuePatternId, UIA_ValueValuePropertyId, UIA_CONTROLTYPE_ID,
    UIA_E_NOTSUPPORTED, UIA_E_TIMEOUT, UIA_PATTERN_ID,
};
#[cfg(windows)]
use windows::Win32::UI::WindowsAndMessaging::GetDesktopWindow;

#[cfg(windows)]
use crate::hidden::has_stopped_drawing;
#[cfg(windows)]
use crate::page::{find_in_page, has_found_out, is_page, page_at, InPage};
#[cfg(windows)]
use crate::window_text::{document_of, main_control};

/// Which controls are asked for, when not all of them are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Only {
    /// Those whose name contains this, in capitals or not, or whose id it is.
    Named(String),
    /// The same, and for a mere text what it is a part of: a row of a list, a button.
    Around(String),
    /// The entries of menus.
    Entries,
}

#[derive(Debug, Clone)]
pub struct UiaCollectRequest {
    /// The window to look into; the foreground window when it is `None`.
    pub hwnd: Option<isize>,
    /// Windows that float above it and belong to it: an open menu, a list of suggestions.
    pub popups: Vec<isize>,
    pub capture_rect: Rect,
    pub max_elements: usize,
    pub max_depth: u32,
    pub timeout_ms: u64,
    /// A program that does not answer such a question in time gets the general one instead, so
    /// the answer may contain others too.
    pub only: Option<Only>,
}

#[derive(Debug, Clone)]
pub struct UiaCollectResponse {
    pub elements: Vec<ElementNode>,
    /// How much the program has told, texts that say the same as their button among it. Next to
    /// nothing means that the pixels have to be read.
    pub told: usize,
    pub password_rects: Vec<Rect>,
    /// Everything was looked at. When it is false there may be password fields that are not
    /// in `password_rects`.
    pub complete: bool,
    pub elapsed_ms: f64,
}

impl UiaCollectResponse {
    fn nothing(elapsed_ms: f64) -> Self {
        Self {
            elements: Vec::new(),
            told: 0,
            password_rects: Vec::new(),
            complete: false,
            elapsed_ms,
        }
    }
}

/// Why a probe has no answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProbeError {
    /// The program did not answer in time: it hangs, or is busy.
    TimedOut(String),
    /// UI Automation answered with an error.
    Failed(String),
}

impl std::fmt::Display for ProbeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::TimedOut(why) | Self::Failed(why) => f.write_str(why),
        }
    }
}

/// Where to look a control up again right before it is used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ControlAt {
    pub hwnd: isize,
    /// The window it belongs to, when `hwnd` is only what floats above that: an open list.
    home: isize,
    pub rect: Rect,
    /// A point on it that nothing covers. That is not always its middle. `None` when others may
    /// lie over its window: it is looked up inside of that then.
    pub at: Option<(i32, i32)>,
    /// Its control type, 0 when that is not known.
    kind: i32,
}

impl ControlAt {
    pub fn new(control: &ElementNode, at: Option<(i32, i32)>) -> Self {
        Self {
            at: at.or_else(|| Some(control.rect.center())),
            ..Self::behind(control)
        }
    }

    /// Whatever is at a point of a window that stays behind others.
    pub fn whole(hwnd: isize, (x, y): (i32, i32)) -> Self {
        Self {
            hwnd,
            home: hwnd,
            rect: Rect::new(x, y, x + 1, y + 1),
            at: None,
            kind: 0,
        }
    }

    /// The same in a window that stays behind others.
    pub fn behind(control: &ElementNode) -> Self {
        // An entry of an open menu is known to the window of the menu.
        let window = match control.told_by {
            0 => control.hwnd,
            told_by => told_by,
        };
        Self {
            hwnd: window,
            home: control.hwnd,
            rect: control.rect,
            at: None,
            #[cfg(windows)]
            kind: collect::type_to_ask(control),
            #[cfg(not(windows))]
            kind: 0,
        }
    }
}

/// The control at a point of the screen; `Ok(None)` when UI Automation says there is none.
pub type PointProbe = Result<Option<ElementNode>, ProbeError>;

/// A question for the thread of UI Automation, which sends its answer itself.
#[cfg(windows)]
type Question = Box<dyn FnOnce(&IUIAutomation, &collect::Questions) + Send>;

enum UiaCommand {
    #[cfg(windows)]
    Ask(Question),
    Collect {
        req: UiaCollectRequest,
        cancel: Arc<AtomicBool>,
        reply: mpsc::Sender<UiaCollectResponse>,
    },
    Invoke {
        control: ControlAt,
        name: String,
        /// Open it, as a double click would, instead of choosing it.
        open: bool,
        exec_state: Arc<AtomicU8>,
        reply: mpsc::Sender<Result<&'static str, UiaActionError>>,
    },
    SetValue {
        control: ControlAt,
        text: String,
        into: Fill,
        exec_state: Arc<AtomicU8>,
        reply: mpsc::Sender<Result<&'static str, UiaActionError>>,
    },
    Scroll {
        control: ControlAt,
        direction: String,
        amount: i32,
        cancel: Arc<AtomicBool>,
        reply: mpsc::Sender<Result<&'static str, String>>,
    },
    LookThrough {
        quest: Quest,
        pick: Pick,
        cancel: Arc<AtomicBool>,
        reply: mpsc::Sender<Result<Passage, String>>,
    },
    PageStandsAt {
        hwnd: isize,
        across: bool,
        reply: mpsc::Sender<Option<f64>>,
    },
    ElementAtPoint {
        x: i32,
        y: i32,
        cancel: Arc<AtomicBool>,
        reply: mpsc::Sender<PointProbe>,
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
        reply: mpsc::Sender<Option<PasswordFields>>,
    },
    FocusedElement {
        cancel: Arc<AtomicBool>,
        reply: mpsc::Sender<FocusProbe>,
    },
    ReadText {
        source: TextOf,
        max_chars: usize,
        cancel: Arc<AtomicBool>,
        reply: mpsc::Sender<TextAnswer>,
    },
    ReadWindow {
        hwnd: isize,
        max_chars: usize,
        cancel: Arc<AtomicBool>,
        reply: mpsc::Sender<Result<WindowText, String>>,
    },
    Reveal {
        hwnd: isize,
        text: String,
        rows: Vec<ElementNode>,
        pick: Pick,
        cancel: Arc<AtomicBool>,
        reply: mpsc::Sender<Result<collect::Revealed, String>>,
    },
}

/// Chooses one of several controls by its position in the list.
type Pick = Arc<dyn Fn(&[ElementNode]) -> Option<usize> + Send + Sync>;

/// What to look for in the parts of a window that scroll.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Quest {
    pub hwnd: isize,
    /// What it says. A program can be asked for it by name, and in a list that is in order it
    /// shows where it has to be.
    pub text: String,
    /// Only the view at this point of the screen.
    pub place: Option<(i32, i32)>,
    /// `up`, `down`, `left` or `right`.
    pub direction: String,
    /// Nobody has asked for this direction, so it can be the other one when that is known.
    pub either_way: bool,
    /// The page of a browser as a whole, too, and not only the parts of it that scroll.
    pub with_page: bool,
    pub limit: Duration,
}

#[cfg(windows)]
impl Quest {
    fn goes_across(&self) -> bool {
        matches!(self.direction.as_str(), "left" | "right")
    }

    fn goes_back(&self) -> bool {
        matches!(self.direction.as_str(), "up" | "left")
    }
}

/// How the search has ended.
#[derive(Debug, Clone, PartialEq)]
pub enum Passage {
    /// It can be seen now.
    Found(Box<ElementNode>),
    /// Everything on this way has been shown.
    End,
    /// The time was up, and there is more.
    NotYet,
    /// Nothing there scrolls when the program is asked to.
    NoView,
    /// The program has stopped answering, and nobody knows how it goes on.
    NoAnswer,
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

/// The password fields of a window.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PasswordFields {
    /// Screen rectangles of those that intersect the capture.
    pub rects: Vec<Rect>,
    /// Everything was looked at. When it is false, a part of the window has not told of all that
    /// is in it, and there may be more.
    pub complete: bool,
}

/// Answer of one finished password-field query.
#[derive(Debug, Clone, PartialEq)]
pub struct PasswordFieldAnswer {
    pub hwnd: isize,
    pub fields: PasswordFields,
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
        let spawned = spawn_vital(thread_name, move || {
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

/// A search for controls that is under way on the UI Automation thread.
#[must_use]
pub struct Collecting {
    cancel: Arc<AtomicBool>,
    reply: Option<mpsc::Receiver<UiaCollectResponse>>,
    until: Instant,
    started: Instant,
}

/// Start to look for the controls of a window. The caller can do something else in the
/// meantime and [`Collecting::wait`] for them later.
pub fn start_collecting(req: UiaCollectRequest) -> Collecting {
    let started = Instant::now();
    let until = started + Duration::from_millis(req.timeout_ms.max(400) + 250);
    let cancel = Arc::new(AtomicBool::new(false));
    let (reply_tx, reply_rx) = mpsc::channel();
    let sent = worker().tx.send(UiaCommand::Collect {
        req,
        cancel: Arc::clone(&cancel),
        reply: reply_tx,
    });
    Collecting {
        cancel,
        reply: sent.is_ok().then_some(reply_rx),
        until,
        started,
    }
}

impl Collecting {
    pub fn wait(self) -> UiaCollectResponse {
        let answer = self.reply.as_ref().and_then(|reply| {
            let left = self.until.saturating_duration_since(Instant::now());
            reply.recv_timeout(left).ok()
        });
        answer.unwrap_or_else(|| {
            self.cancel.store(true, Ordering::Release);
            UiaCollectResponse::nothing(self.started.elapsed().as_secs_f64() * 1000.0)
        })
    }
}

/// The controls of a window, on the UI Automation thread and with a time limit.
pub fn collect_uia_elements(req: UiaCollectRequest) -> UiaCollectResponse {
    start_collecting(req).wait()
}

/// The answer of the UI Automation thread. `None` when it does not come within `limit`, or
/// when `carry_on` says that nobody wants it any more.
fn answer_within<T>(
    reply: &mpsc::Receiver<T>,
    limit: Duration,
    carry_on: &dyn Fn() -> bool,
) -> Option<T> {
    let until = Instant::now() + limit;
    loop {
        let left = until.saturating_duration_since(Instant::now());
        match reply.recv_timeout(left.min(Duration::from_millis(15))) {
            Ok(answer) => return Some(answer),
            Err(mpsc::RecvTimeoutError::Timeout) if !left.is_zero() && carry_on() => {}
            Err(_) => return None,
        }
    }
}

/// What a new value of a field does to the text that is there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fill {
    /// It takes its place.
    Replace,
    /// It goes behind it. The program sees one new text, not somebody typing.
    Append,
    /// Nothing is done when there is any (`HasText`).
    OnlyIfEmpty,
}

/// Longest wait for an action.
const LONGEST_ACTION: Duration = Duration::from_secs(2);

/// Attempt cursorless UIA Invoke / Toggle / SelectionItem on the target element.
/// Uses an atomic Pending/Started/Cancelled state machine so:
/// - If timeout occurs BEFORE COM `Invoke()` starts, execution is cancelled atomically and
///   `FallbackAllowed` is returned (physical SendInput fallback is safe).
/// - If the program does not come back from it but answers its messages, it has opened a dialog
///   or a menu: that is done.
/// - If it answers nothing for two seconds, `InFlightOrCommitted` is returned so the caller
///   NEVER fires a duplicate physical click.
/// - When `carry_on` says no while it waits, nothing is started any more.
pub fn uia_invoke_element(
    control: ControlAt,
    name: &str,
    carry_on: &dyn Fn() -> bool,
) -> Result<&'static str, UiaActionError> {
    ask_to_act(control, name, false, carry_on)
}

/// The same for what a double click does: open an entry of a list.
pub fn uia_open_element(
    control: ControlAt,
    name: &str,
    carry_on: &dyn Fn() -> bool,
) -> Result<&'static str, UiaActionError> {
    ask_to_act(control, name, true, carry_on)
}

fn ask_to_act(
    control: ControlAt,
    name: &str,
    open: bool,
    carry_on: &dyn Fn() -> bool,
) -> Result<&'static str, UiaActionError> {
    let started = Instant::now();
    let still_busy = || {
        UiaActionError::InFlightOrCommitted(
            "UIA Invoke already started and the program has not answered for 2000ms; refusing physical click fallback to prevent double-triggering. Call observe to verify UI state.".to_string(),
        )
    };
    let exec_state = Arc::new(AtomicU8::new(UIA_STATE_PENDING));
    let (reply_tx, reply_rx) = mpsc::channel();
    worker()
        .tx
        .send(UiaCommand::Invoke {
            control,
            name: name.to_string(),
            open,
            exec_state: Arc::clone(&exec_state),
            reply: reply_tx,
        })
        .map_err(|_| UiaActionError::FallbackAllowed("UIA worker channel closed".to_string()))?;
    match answer_within(&reply_rx, LONGEST_ACTION, carry_on) {
        Some(Ok(method)) if exec_state.load(Ordering::Acquire) == UIA_STATE_NOT_BACK => {
            *LEFT_ALONE.lock() = crate::dpi::get_root_window_hwnd(control.hwnd);
            while !crate::dpi::is_window_answering(control.hwnd, Duration::from_millis(50)) {
                if started.elapsed() >= LONGEST_ACTION || !carry_on() {
                    return Err(still_busy());
                }
            }
            Ok(method)
        }
        Some(res) => res,
        None if try_cancel_before_start(&exec_state) => Err(UiaActionError::NoAnswer(
            "UIA invoke timed out before COM pattern started".to_string(),
        )),
        None => Err(still_busy()),
    }
}

/// Attempt cursorless UIA ValuePattern::SetValue on the target element.
/// Uses the same atomic Pending/Started/Cancelled state machine to prevent double typing when
/// `SetValue()` already started before timeout.
pub fn uia_set_value(
    control: ControlAt,
    text: &str,
    into: Fill,
    carry_on: &dyn Fn() -> bool,
) -> Result<&'static str, UiaActionError> {
    let exec_state = Arc::new(AtomicU8::new(UIA_STATE_PENDING));
    let (reply_tx, reply_rx) = mpsc::channel();
    worker()
        .tx
        .send(UiaCommand::SetValue {
            control,
            text: text.to_string(),
            into,
            exec_state: Arc::clone(&exec_state),
            reply: reply_tx,
        })
        .map_err(|_| UiaActionError::FallbackAllowed("UIA worker channel closed".to_string()))?;
    match answer_within(&reply_rx, LONGEST_ACTION, carry_on) {
        Some(res) => res,
        None => {
            if try_cancel_before_start(&exec_state) {
                Err(UiaActionError::NoAnswer(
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

/// Longest wait for a control to be scrolled into view.
const REVEAL_LIMIT: Duration = Duration::from_millis(1_500);

/// What looking for a control that is out of sight has brought.
#[derive(Debug, Clone, Default)]
pub struct Brought {
    /// The control as it was before it came into view. `None` when there is none, or its program
    /// cannot scroll to it.
    pub control: Option<ElementNode>,
    /// The places of the lists of which every row was asked.
    pub looked_through: Vec<Rect>,
}

/// Bring a control of window `hwnd` into view that is scrolled out of sight. `pick` chooses
/// one of those whose name contains `text`. The rows of lists are looked through for no longer
/// than `search`.
pub fn uia_scroll_into_view(
    hwnd: isize,
    text: &str,
    search: Duration,
    pick: impl Fn(&[ElementNode]) -> Option<usize> + Send + Sync + 'static,
) -> Result<Brought, String> {
    use collect::Revealed;
    let pick: Pick = Arc::new(pick);
    // The lists of Windows are asked in their own way, and scroll by themselves.
    let until = Instant::now() + search;
    let (mut found, mut looked_through) = (Vec::new(), Vec::new());
    for list in lists::List::all_that_hide_rows(hwnd) {
        let said = list.rows_that_say(text, until.saturating_duration_since(Instant::now()));
        found.extend(said.rows);
        let place = crate::dpi::get_window_info(list.hwnd).filter(|_| said.all);
        looked_through.extend(place.map(|list| list.rect));
    }
    let (which, rows): (Vec<_>, Vec<_>) = found.into_iter().unzip();
    let cancel = Arc::new(AtomicBool::new(false));
    let (reply_tx, reply_rx) = mpsc::channel();
    worker()
        .tx
        .send(UiaCommand::Reveal {
            hwnd,
            text: text.to_string(),
            rows: rows.clone(),
            pick: Arc::clone(&pick),
            cancel: Arc::clone(&cancel),
            reply: reply_tx,
        })
        .map_err(|_| "UIA worker channel closed".to_string())?;
    let revealed = reply_rx.recv_timeout(REVEAL_LIMIT).unwrap_or_else(|_| {
        cancel.store(true, Ordering::Release);
        Err("the program did not answer in time".to_string())
    });
    let row = match revealed {
        Ok(Revealed::This(control)) => {
            return Ok(Brought {
                control: Some(*control),
                looked_through,
            })
        }
        Ok(Revealed::Nothing) => None,
        Ok(Revealed::Row(row)) => Some(row),
        Err(why) => Some(pick(&rows).ok_or(why)?),
    };
    let shown = row.filter(|&row| which.get(row).is_some_and(|which| which.show()));
    Ok(Brought {
        control: shown.and_then(|row| rows.into_iter().nth(row)),
        looked_through,
    })
}

/// The text of a control: `Ok(None)` when it has none that UI Automation knows of.
pub type TextAnswer = Result<Option<String>, String>;

/// Whose text to read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextOf {
    /// The control at a point of the screen.
    Point(i32, i32),
    /// A control of a window that others may lie over.
    Control(ControlAt),
    /// What is selected in the control with the keyboard focus, which has to be in this window.
    Selection(isize),
}

/// The text of a field in a window, and where the field is.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FieldText {
    pub rect: Rect,
    pub text: String,
}

/// The text that a window has, as far as its program tells it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WindowText {
    /// The one that the window is there for: the page of a browser, the text in an editor.
    pub document: Option<String>,
    /// UI Automation knows nothing of this document; its control has told it to Windows.
    pub told_windows: bool,
    /// Without one: what is in the fields that do not say it as their value, the largest first.
    pub fields: Vec<FieldText>,
    /// This is a browser, and its page has not told a word.
    pub silent_page: bool,
}

/// Longest wait for the text of a control.
const READ_LIMIT: Duration = Duration::from_millis(2_500);

/// What a control or a selection contains, also what is scrolled out of sight. At most
/// `max_chars` characters. A password field is an error.
pub fn uia_read_text(source: TextOf, max_chars: usize) -> TextAnswer {
    ask_to_read(|cancel, reply| UiaCommand::ReadText {
        source,
        max_chars,
        cancel,
        reply,
    })
}

/// The document in window `hwnd`, else the texts of its fields, also what is scrolled out of
/// sight. At most `max_chars` characters of each.
pub fn uia_read_window(hwnd: isize, max_chars: usize) -> Result<WindowText, String> {
    ask_to_read(|cancel, reply| UiaCommand::ReadWindow {
        hwnd,
        max_chars,
        cancel,
        reply,
    })
}

fn ask_to_read<T>(
    question: impl FnOnce(Arc<AtomicBool>, mpsc::Sender<Result<T, String>>) -> UiaCommand,
) -> Result<T, String> {
    let cancel = Arc::new(AtomicBool::new(false));
    let (reply_tx, reply_rx) = mpsc::channel();
    worker()
        .tx
        .send(question(Arc::clone(&cancel), reply_tx))
        .map_err(|_| "UIA worker channel closed".to_string())?;
    reply_rx.recv_timeout(READ_LIMIT).unwrap_or_else(|_| {
        cancel.store(true, Ordering::Release);
        Err("the program did not answer in time".to_string())
    })
}

/// Look through the parts of a window that scroll until `pick` chooses one of the controls that
/// can be seen in them, or `quest.limit` is over.
pub fn uia_look_through(
    quest: Quest,
    pick: impl Fn(&[ElementNode]) -> Option<usize> + Send + Sync + 'static,
    carry_on: &dyn Fn() -> bool,
) -> Result<Passage, String> {
    let limit = quest.limit + Duration::from_secs(3);
    let cancel = Arc::new(AtomicBool::new(false));
    let (reply_tx, reply_rx) = mpsc::channel();
    worker()
        .tx
        .send(UiaCommand::LookThrough {
            quest,
            pick: Arc::new(pick),
            cancel: Arc::clone(&cancel),
            reply: reply_tx,
        })
        .map_err(|_| "UIA worker channel closed".to_string())?;
    answer_within(&reply_rx, limit, carry_on).unwrap_or_else(|| {
        cancel.store(true, Ordering::Release);
        Err("the program did not answer in time".to_string())
    })
}

/// Where the page in a window stands as a whole, in percent of the way it can go. `None` when it
/// does not scroll in this direction, or does not say.
pub fn uia_page_stands_at(hwnd: isize, across: bool) -> Option<f64> {
    let (reply, answer) = mpsc::channel();
    let question = UiaCommand::PageStandsAt {
        hwnd,
        across,
        reply,
    };
    worker().tx.send(question).ok()?;
    answer.recv_timeout(PROBE_LIMIT).ok().flatten()
}

/// Attempt cursorless UIA ScrollPattern::Scroll on the target element.
pub fn uia_scroll_element(
    control: ControlAt,
    direction: &str,
    amount: i32,
    carry_on: &dyn Fn() -> bool,
) -> Result<&'static str, String> {
    let cancel = Arc::new(AtomicBool::new(false));
    let (reply_tx, reply_rx) = mpsc::channel();
    worker()
        .tx
        .send(UiaCommand::Scroll {
            control,
            direction: direction.to_string(),
            amount,
            cancel: Arc::clone(&cancel),
            reply: reply_tx,
        })
        .map_err(|_| "UIA worker channel closed".to_string())?;
    answer_within(&reply_rx, Duration::from_millis(1200), carry_on).unwrap_or_else(|| {
        cancel.store(true, Ordering::Release);
        Err("UIA scroll timed out".to_string())
    })
}

/// Longest wait for the answer of a probe.
const PROBE_LIMIT: Duration = Duration::from_millis(400);

/// The control at `(x, y)` in screen pixels. The answer arrives in one piece and within
/// [`PROBE_LIMIT`], or it is an error: "unknown" is never reported as "nothing there".
pub fn uia_element_at_point_checked(x: i32, y: i32) -> PointProbe {
    let cancel = Arc::new(AtomicBool::new(false));
    let (reply_tx, reply_rx) = mpsc::channel();
    let sent = worker().tx.send(UiaCommand::ElementAtPoint {
        x,
        y,
        cancel: Arc::clone(&cancel),
        reply: reply_tx,
    });
    if sent.is_err() {
        return Err(ProbeError::Failed("UIA worker channel closed".into()));
    }
    reply_rx.recv_timeout(PROBE_LIMIT).unwrap_or_else(|_| {
        cancel.store(true, Ordering::Release);
        Err(ProbeError::TimedOut(
            "UIA point probe timed out after 400ms".into(),
        ))
    })
}

/// The control at `(x, y)`, or `None` when there is none or it is unknown. Checks that decide
/// something use [`uia_element_at_point_checked`].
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
    match reply_rx.recv_timeout(PROBE_LIMIT) {
        Ok(answer) => answer,
        Err(_) => {
            cancel.store(true, Ordering::Release);
            Err("UIA focus probe timed out after 400ms".to_string())
        }
    }
}

/// A question about the password fields of a window that is under way.
#[must_use]
pub struct PasswordQuery {
    asked: Instant,
    reply: PasswordReply,
}

enum PasswordReply {
    Coming(mpsc::Receiver<Option<PasswordFields>>),
    Known(Result<PasswordFields, String>),
}

impl PasswordQuery {
    /// Wait for the answer until `timeout_ms` after the question was asked (0: do not wait).
    /// `Err` means the answer is unknown: the query has not finished yet, an earlier one is
    /// still running, or UI Automation failed. Callers must not read that as "no password
    /// fields". A query that is not finished when its caller stops waiting runs on; its
    /// answer is kept and returned by [`uia_last_password_field_answer`].
    pub fn wait(self, timeout_ms: u64) -> Result<PasswordFields, String> {
        let reply = match self.reply {
            PasswordReply::Coming(reply) => reply,
            PasswordReply::Known(answer) => return answer,
        };
        let limit = Duration::from_millis(timeout_ms);
        match reply.recv_timeout(limit.saturating_sub(self.asked.elapsed())) {
            Ok(Some(fields)) => Ok(fields),
            Ok(None) => Err("UIA password-field query failed".to_string()),
            Err(_) => Err(format!(
                "UIA password-field query has not finished after {timeout_ms}ms"
            )),
        }
    }
}

/// Ask for the screen rectangles of the password fields inside window `hwnd` that intersect
/// `capture_rect`.
///
/// This is one `FindAll` query with an `IsPassword` condition, which UI Automation evaluates
/// on the provider side, so it is far cheaper than walking the tree. The fast post-action
/// screenshot uses it to mask password fields without a full observation. Only one query runs
/// at a time.
pub fn uia_ask_password_fields(hwnd: isize, capture_rect: Rect) -> PasswordQuery {
    ask_password_fields_on(password_worker(), &PASSWORD_QUERY, hwnd, capture_rect)
}

/// Ask and wait: see [`uia_ask_password_fields`] and [`PasswordQuery::wait`].
pub fn uia_password_field_rects(
    hwnd: isize,
    capture_rect: Rect,
    timeout_ms: u64,
) -> Result<PasswordFields, String> {
    uia_ask_password_fields(hwnd, capture_rect).wait(timeout_ms)
}

/// The answer of the last password-field query that finished, if it was about window `hwnd`.
/// A query that ran longer than its caller waited still ends up here.
pub fn uia_last_password_field_answer(hwnd: isize) -> Option<PasswordFieldAnswer> {
    last_password_field_answer_in(&PASSWORD_QUERY, hwnd)
}

fn ask_password_fields_on(
    worker: &PersistentUiaWorker,
    state: &'static Mutex<PasswordQueryState>,
    hwnd: isize,
    capture_rect: Rect,
) -> PasswordQuery {
    let asked = Instant::now();
    let known = |answer| PasswordQuery {
        asked,
        reply: PasswordReply::Known(answer),
    };
    if hwnd == 0 {
        return known(Ok(PasswordFields {
            complete: true,
            ..PasswordFields::default()
        }));
    }
    let id = {
        let mut state = state.lock();
        if let Some((_, since)) = state.running {
            if since.elapsed() < PASSWORD_QUERY_STUCK_AFTER {
                return known(Err(
                    "an earlier UIA password-field query is still running".to_string()
                ));
            }
        }
        state.next_id += 1;
        state.running = Some((state.next_id, Instant::now()));
        state.next_id
    };
    let (reply_tx, reply_rx) = mpsc::channel();
    let sent = worker.tx.send(UiaCommand::PasswordRects {
        id,
        state,
        hwnd,
        capture_rect,
        reply: reply_tx,
    });
    if sent.is_err() {
        finish_password_query(state, id, None);
        return known(Err("UIA worker channel closed".to_string()));
    }
    PasswordQuery {
        asked,
        reply: PasswordReply::Coming(reply_rx),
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
    ) -> Result<PasswordFields, String> {
        ask_password_fields_on(&self.worker, self.state, hwnd, capture_rect).wait(timeout_ms)
    }
}

/// Frameworks whose controls answer only when everything is over that their program does at a
/// click. When that is a dialog, it is over when the dialog is closed, and until then the
/// program answers UI Automation badly or not at all. The first ones are bridged from the older
/// interface and belong to none; menus that Windows draws are among them. A radio button of
/// Windows tells its program twice that it was chosen when it is asked.
#[cfg(windows)]
const ANSWERS_AFTERWARDS: [&str; 4] = ["", "Win32", "WinForm", "Qt"];

/// So long a program may take for what a control does before it is left alone with it.
#[cfg(windows)]
const EFFECT_LIMIT: Duration = Duration::from_millis(250);

/// The window whose program was left alone with an action last.
static LEFT_ALONE: Mutex<isize> = Mutex::new(0);

/// Whether the program of `window` is still in the middle of an action that UI Automation asked
/// for, because a dialog is open. It answers little then, and each question about it takes as
/// long as it may.
fn is_left_alone(window: isize) -> bool {
    let mut left = LEFT_ALONE.lock();
    if *left != 0 && !crate::behind::is_held_by_a_dialog(*left) {
        *left = 0;
    }
    *left != 0 && crate::dpi::pid_of(window) == crate::dpi::pid_of(*left)
}

/// Holds for the next call. The question after it sets a limit of its own.
#[cfg(windows)]
fn limit_the_effect(uia: &IUIAutomation) {
    if let Ok(limits) = uia.cast::<IUIAutomation2>() {
        // SAFETY: sets a number of an object of this thread.
        let _ = unsafe { limits.SetTransactionTimeout(EFFECT_LIMIT.as_millis() as u32) };
    }
}

/// When two threads of a program ask UI Automation their first question at the same moment, one
/// of them gets an error at once. The first picture of a new server had no controls then.
static FIRST_QUESTION: Mutex<()> = Mutex::new(());

#[cfg(windows)]
fn uia_sta_loop(rx: mpsc::Receiver<UiaCommand>) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let alone = FIRST_QUESTION.lock();
        // The newer object can limit how long an answer takes; Windows 7 has only the older.
        let automation: Option<IUIAutomation> =
            CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)
                .or_else(|_| CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER))
                .ok();
        if let Some(uia) = &automation {
            let _ = uia.ElementFromHandle(GetDesktopWindow());
        }
        drop(alone);
        let questions = automation
            .as_ref()
            .and_then(|uia| collect::Questions::new(uia).ok());
        let limit = |time| {
            if let Some(questions) = &questions {
                questions.limit(time);
            }
        };
        // How long a control may take, and whether its window may come to the front for it.
        let use_control = |control: &ControlAt| {
            limit(LONGEST_ACTION);
            if let Some(questions) = &questions {
                questions.focus_first(control.at.is_some());
            }
        };

        for cmd in rx {
            let Some(ref uia) = automation else {
                match cmd {
                    // Nobody answers, which the one who asks can see.
                    UiaCommand::Ask(_) => {}
                    UiaCommand::Collect { reply, .. } => {
                        let _ = reply.send(UiaCollectResponse::nothing(0.0));
                    }
                    UiaCommand::Invoke { reply, .. } | UiaCommand::SetValue { reply, .. } => {
                        let _ = reply.send(Err(UiaActionError::FallbackAllowed(
                            "IUIAutomation unavailable".into(),
                        )));
                    }
                    UiaCommand::Scroll { reply, .. } => {
                        let _ = reply.send(Err("IUIAutomation unavailable".into()));
                    }
                    UiaCommand::LookThrough { reply, .. } => {
                        let _ = reply.send(Err("IUIAutomation unavailable".into()));
                    }
                    UiaCommand::PageStandsAt { reply, .. } => {
                        let _ = reply.send(None);
                    }
                    UiaCommand::ElementAtPoint { reply, .. } => {
                        let _ = reply.send(Err(ProbeError::Failed(
                            "IUIAutomation unavailable".to_string(),
                        )));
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
                    UiaCommand::ReadText { reply, .. } => {
                        let _ = reply.send(Err("IUIAutomation unavailable".to_string()));
                    }
                    UiaCommand::ReadWindow { reply, .. } => {
                        let _ = reply.send(Err("IUIAutomation unavailable".to_string()));
                    }
                    UiaCommand::Reveal { reply, .. } => {
                        let _ = reply.send(Err("IUIAutomation unavailable".to_string()));
                    }
                }
                continue;
            };

            match cmd {
                UiaCommand::Ask(question) => {
                    limit(PROBE_LIMIT);
                    if let Some(questions) = &questions {
                        questions.focus_first(false);
                        question(uia, questions);
                    }
                }
                UiaCommand::Collect { req, cancel, reply } => {
                    if cancel.load(Ordering::Acquire) {
                        continue;
                    }
                    let res = collect::collect(uia, questions.as_ref(), &req, &cancel);
                    let _ = reply.send(res);
                }
                UiaCommand::Invoke {
                    control,
                    name,
                    open,
                    exec_state,
                    reply,
                } => {
                    if exec_state.load(Ordering::Acquire) == UIA_STATE_CANCELLED {
                        continue;
                    }
                    use_control(&control);
                    let _ = reply.send(invoke_impl(uia, control, &name, open, &exec_state));
                }
                UiaCommand::SetValue {
                    control,
                    text,
                    into,
                    exec_state,
                    reply,
                } => {
                    if exec_state.load(Ordering::Acquire) == UIA_STATE_CANCELLED {
                        continue;
                    }
                    use_control(&control);
                    let _ = reply.send(set_value_impl(uia, control, &text, into, &exec_state));
                }
                UiaCommand::Scroll {
                    control,
                    direction,
                    amount,
                    cancel,
                    reply,
                } => {
                    if cancel.load(Ordering::Acquire) {
                        continue;
                    }
                    use_control(&control);
                    let _ = reply.send(scroll_impl(uia, control, &direction, amount, &cancel));
                }
                UiaCommand::LookThrough {
                    quest,
                    pick,
                    cancel,
                    reply,
                } => {
                    if cancel.load(Ordering::Acquire) {
                        continue;
                    }
                    let ended = match questions.as_ref() {
                        Some(questions) => {
                            views::look_through(uia, questions, &quest, &*pick, &cancel)
                        }
                        None => Err("IUIAutomation unavailable".to_string()),
                    };
                    let _ = reply.send(ended);
                }
                UiaCommand::PageStandsAt {
                    hwnd,
                    across,
                    reply,
                } => {
                    limit(PROBE_LIMIT);
                    let _ = reply.send(views::page_stands_at(uia, hwnd, across));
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
                    limit(PROBE_LIMIT);
                    let _ = reply.send(element_at_point_impl(uia, questions.as_ref(), x, y));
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
                    let look = |patience| {
                        limit(PASSWORD_QUERY_STUCK_AFTER);
                        let questions = questions.as_ref()?;
                        password_fields_impl(uia, questions, hwnd, capture_rect, patience)
                    };
                    let answer = |fields: Option<PasswordFields>| {
                        fields.map(|fields| PasswordFieldAnswer {
                            hwnd,
                            fields,
                            finished_at: Instant::now(),
                            took: started.elapsed(),
                        })
                    };
                    let first = look(PATIENCE_AT_FIRST);
                    let goes_on = first.as_ref().is_some_and(|(_, goes_on)| *goes_on);
                    let fields = first.map(|(fields, _)| fields);
                    if goes_on {
                        // Whoever waits gets what is known by now, and the next picture the rest.
                        let _ = reply.send(fields);
                        let fields = look(PATIENCE).map(|(fields, _)| fields);
                        finish_password_query(state, id, answer(fields));
                    } else {
                        finish_password_query(state, id, answer(fields.clone()));
                        let _ = reply.send(fields);
                    }
                }
                UiaCommand::FocusedElement { cancel, reply } => {
                    if cancel.load(Ordering::Acquire) {
                        continue;
                    }
                    limit(PROBE_LIMIT);
                    let _ = reply.send(focused_element_impl(uia, questions.as_ref()));
                }
                UiaCommand::ReadText {
                    source,
                    max_chars,
                    cancel,
                    reply,
                } => {
                    if cancel.load(Ordering::Acquire) {
                        continue;
                    }
                    limit(READ_LIMIT);
                    let _ = reply.send(read_text_impl(uia, source, max_chars));
                }
                UiaCommand::ReadWindow {
                    hwnd,
                    max_chars,
                    cancel,
                    reply,
                } => {
                    if cancel.load(Ordering::Acquire) {
                        continue;
                    }
                    // A program in the middle of an action answers little, and late.
                    limit(match is_left_alone(hwnd) {
                        true => PROBE_LIMIT,
                        false => READ_LIMIT,
                    });
                    let _ = reply.send(read_window_impl(uia, hwnd, max_chars, &cancel));
                }
                UiaCommand::Reveal {
                    hwnd,
                    text,
                    rows,
                    pick,
                    cancel,
                    reply,
                } => {
                    if cancel.load(Ordering::Acquire) {
                        continue;
                    }
                    let revealed = match questions.as_ref() {
                        Some(questions) => {
                            collect::reveal(uia, questions, hwnd, &text, rows, &*pick)
                                .map_err(|e| format!("UI Automation failed (0x{:08X})", e.code().0))
                        }
                        None => Err("IUIAutomation unavailable".to_string()),
                    };
                    let _ = reply.send(revealed);
                }
            }
        }
    }
}

#[cfg(windows)]
unsafe fn find_control(
    uia: &IUIAutomation,
    control: ControlAt,
) -> Result<IUIAutomationElement, UiaActionError> {
    if let Some(point) = control.at {
        // What a page tells of a point can lie under the control.
        let is_in_a_page = control.kind != 0 && page_at(control.hwnd, point).is_some();
        if let Some(el) = is_in_a_page
            .then(|| find_in_window(uia, control).ok())
            .flatten()
            .flatten()
        {
            return Ok(el);
        }
        if let Ok(el) = control_at(uia, point) {
            return Ok(el);
        }
    }
    let found = find_in_window(uia, control).map_err(|e| {
        let code = e.code().0 as u32;
        let why = format!("UI Automation failed (0x{code:08X})");
        match code {
            UIA_E_TIMEOUT => UiaActionError::NoAnswer(why),
            _ => UiaActionError::FallbackAllowed(why),
        }
    })?;
    let gone = || UiaActionError::FallbackAllowed("UIA element could not be re-located".into());
    found.ok_or_else(gone)
}

/// What an open list shows at a point where it floats above its window. Chromium asks the page
/// what is there, and the page knows only what lies under the list.
#[cfg(windows)]
unsafe fn option_at(
    uia: &IUIAutomation,
    whole: &IUIAutomationElement,
    (x, y): (i32, i32),
) -> Option<IUIAutomationElement> {
    use crate::dpi::{foreground_window, pid_of, top_level_window_at};
    let (list, front) = (top_level_window_at((x, y)), foreground_window());
    if !is_page(front) || list == front || list == 0 || pid_of(list) != pid_of(front) {
        return None;
    }
    let walker = uia.ControlViewWalker().ok()?;
    let window_of = |el: &IUIAutomationElement| {
        let mut at = el.clone();
        for _ in 0..64 {
            let own = at.CurrentNativeWindowHandle().ok()?.0 as isize;
            if own != 0 {
                return Some(crate::dpi::get_root_window_hwnd(own));
            }
            at = walker.GetParentElement(&at).ok()?;
        }
        None
    };
    if window_of(whole) != Some(front) {
        return None;
    }
    let places = uia.CreateCacheRequest().ok()?;
    places.AddProperty(UIA_BoundingRectanglePropertyId).ok()?;
    let options = VARIANT::from(UIA_ListItemControlTypeId.0);
    let options = uia.CreatePropertyCondition(UIA_ControlTypePropertyId, &options);
    let main = uia.ElementFromHandle(HWND(front as *mut std::ffi::c_void));
    let all = main
        .ok()?
        .FindAllBuildCache(TreeScope_Subtree, &options.ok()?, &places);
    let all = all.ok()?;
    (0..all.Length().ok()?).find_map(|n| {
        let option = all.GetElement(n).ok()?;
        let at = option.CachedBoundingRectangle().ok()?;
        let is_there = Rect::new(at.left, at.top, at.right, at.bottom).contains(x, y);
        let field = is_there.then(|| walker.GetParentElement(&option).ok())??;
        let list =
            pattern::<IUIAutomationExpandCollapsePattern>(&field, UIA_ExpandCollapsePatternId);
        let state = list?.CurrentExpandCollapseState();
        (state == Ok(ExpandCollapseState_Expanded)).then_some(option)
    })
}

/// The control at a point of the screen. Windows Forms names a whole tool bar, menu bar or open
/// menu when it is asked for what is at a point of it, although it knows each of its parts.
#[cfg(windows)]
unsafe fn control_at(
    uia: &IUIAutomation,
    (x, y): (i32, i32),
) -> windows::core::Result<IUIAutomationElement> {
    lists::bring_back_for(crate::behind::window_at((x, y)), (x, y));
    let whole = uia.ElementFromPoint(POINT { x, y })?;
    if let Some(option) = option_at(uia, &whole, (x, y)) {
        return Ok(option);
    }
    let kind = whole.CurrentControlType()?;
    if !HAS_PARTS.contains(&kind) {
        return Ok(whole);
    }
    let places = uia.CreateCacheRequest()?;
    places.AddProperty(UIA_BoundingRectanglePropertyId)?;
    let there = |parts: Vec<IUIAutomationElement>, width: i32| {
        for part in parts {
            let at = part.CachedBoundingRectangle()?;
            let at = Rect::new(at.left, at.top, at.right, at.bottom);
            if at.contains(x, y) && at.width() >= width {
                return Ok(Some(part));
            }
        }
        windows::core::Result::Ok(None)
    };
    let parts =
        whole.FindAllBuildCache(TreeScope_Children, &uia.ControlViewCondition()?, &places)?;
    let parts = (0..parts.Length()?).map(|n| parts.GetElement(n));
    if let Some(part) = there(parts.collect::<windows::core::Result<_>>()?, 0)? {
        return Ok(part);
    }
    // Before .NET Framework 4.8 the window of an open menu says nothing of its entries. The main
    // window does, which is still in front. An entry is as wide as its menu.
    let front = crate::dpi::foreground_window();
    let menu = whole.CurrentNativeWindowHandle()?.0 as isize;
    if kind != UIA_MenuControlTypeId
        || menu == 0
        || crate::dpi::pid_of(menu) != crate::dpi::pid_of(front)
    {
        return Ok(whole);
    }
    let entries = VARIANT::from(UIA_MenuItemControlTypeId.0);
    let entries = uia.CreatePropertyCondition(UIA_ControlTypePropertyId, &entries)?;
    let at = whole.CurrentBoundingRectangle()?;
    let width = (at.right - at.left) * 3 / 4;
    let entries = parts::find_all(uia, front, &entries, &places)?;
    Ok(there(entries, width)?.unwrap_or(whole))
}

/// Controls of a page that never says when it finds the text inside of one, see `page`.
#[cfg(windows)]
const KEEPS_ITS_TEXT: [UIA_CONTROLTYPE_ID; 6] = [
    UIA_ButtonControlTypeId,
    UIA_CheckBoxControlTypeId,
    UIA_ListItemControlTypeId,
    UIA_MenuItemControlTypeId,
    UIA_RadioButtonControlTypeId,
    UIA_TabItemControlTypeId,
];

/// Controls that are asked for their parts, see [`control_at`].
#[cfg(windows)]
const HAS_PARTS: [UIA_CONTROLTYPE_ID; 3] = [
    UIA_MenuBarControlTypeId,
    UIA_MenuControlTypeId,
    UIA_ToolBarControlTypeId,
];

/// A control by its place in its own window, whatever lies over that. Of several that fill the
/// same place it is the innermost.
#[cfg(windows)]
unsafe fn find_in_window(
    uia: &IUIAutomation,
    ControlAt {
        hwnd, rect, kind, ..
    }: ControlAt,
) -> windows::core::Result<Option<IUIAutomationElement>> {
    /// Its window may have been moved by a pixel or two, and programs round differently.
    const NEAR: i32 = 4;
    if hwnd == 0 {
        return Ok(None);
    }
    let question = match kind {
        0 => uia.CreateTrueCondition()?,
        kind => uia.CreatePropertyCondition(UIA_ControlTypePropertyId, &VARIANT::from(kind))?,
    };
    let places = uia.CreateCacheRequest()?;
    places.AddProperty(UIA_BoundingRectanglePropertyId)?;
    if crate::behind::is_wpf(hwnd) {
        let root = uia.ElementFromHandle(HWND(hwnd as *mut std::ffi::c_void))?;
        places.AddProperty(UIA_ControlTypePropertyId)?;
        let control = by_place::go_down(uia, root, (rect, kind), NEAR, &places)?;
        if control.is_some() {
            return Ok(control);
        }
    }
    let best_of = |all: Vec<IUIAutomationElement>| {
        let mut best = None;
        for el in all {
            let off = by_place::distance(by_place::place_of(&el)?, rect);
            if off <= NEAR && best.as_ref().is_none_or(|(so_far, _)| off <= *so_far) {
                best = Some((off, el));
            }
        }
        windows::core::Result::Ok(best.map(|(_, el)| el))
    };
    let all_of = |found: IUIAutomationElementArray| {
        (0..found.Length()?)
            .map(|n| found.GetElement(n))
            .collect::<windows::core::Result<Vec<_>>>()
    };
    // Most controls of Windows are a window, or in a small one. Beside it can be a list, and UI
    // Automation would go through all of its rows.
    let inside = crate::behind::child_at(hwnd, rect.center());
    if inside != hwnd {
        let list = lists::List::all_in(inside)
            .into_iter()
            .find(|list| list.hwnd == inside);
        let found = match list {
            Some(table) => table.cells_at(uia, rect.center(), &question, &places),
            None => uia
                .ElementFromHandle(HWND(inside as *mut std::ffi::c_void))?
                .FindAllBuildCache(TreeScope_Subtree, &question, &places)
                .ok(),
        };
        if let Some(found) = found {
            if let Some(control) = best_of(all_of(found)?)? {
                return Ok(Some(control));
            }
        }
    }
    best_of(parts::find_all(uia, hwnd, &question, &places)?)
}

#[cfg(windows)]
unsafe fn invoke_impl(
    uia: &IUIAutomation,
    control: ControlAt,
    expected_name: &str,
    open: bool,
    exec_state: &AtomicU8,
) -> Result<&'static str, UiaActionError> {
    if exec_state.load(Ordering::Acquire) == UIA_STATE_CANCELLED {
        return Err(UiaActionError::FallbackAllowed(
            "UIA invoke cancelled before lookup".into(),
        ));
    }
    let el = find_control(uia, control)?;
    if exec_state.load(Ordering::Acquire) == UIA_STATE_CANCELLED {
        return Err(UiaActionError::FallbackAllowed(
            "UIA invoke cancelled after lookup".into(),
        ));
    }
    let framework = el.CurrentFrameworkId().unwrap_or_default().to_string();
    let kind = el.CurrentControlType().unwrap_or_default();
    let is_entry = [
        UIA_ListItemControlTypeId,
        UIA_DataItemControlTypeId,
        UIA_TreeItemControlTypeId,
    ]
    .contains(&kind);
    let exp = expected_name.trim().to_lowercase();
    if !exp.is_empty() {
        if let Ok(live_bstr) = el.CurrentName() {
            let live = live_bstr.to_string().trim().to_lowercase();
            // Beside "Extra small" there is "Small", and a list can have moved by one entry.
            let is_like_it = !is_entry && (live.contains(&exp) || exp.contains(&live));
            if !live.is_empty() && live != exp && !is_like_it {
                // The live name is text from the screen that no observation has shown to
                // the caller yet: it is compared, never quoted.
                return Err(UiaActionError::Stale(
                    "UIA element no longer has the name it was observed with; refusing stale invoke"
                        .to_string(),
                ));
            }
        }
    }
    // From here on it may happen, so nothing else may be tried after an error.
    let begin = |what: &str| match try_claim_uia_start(exec_state) {
        true => {
            limit_the_effect(uia);
            Ok(())
        }
        false => Err(UiaActionError::FallbackAllowed(format!(
            "UIA {what} cancelled before it began"
        ))),
    };
    let went = |what: &'static str, how: windows::core::Result<()>| match how {
        Err(e) if e.code().0 as u32 == UIA_E_TIMEOUT => {
            exec_state.store(UIA_STATE_NOT_BACK, Ordering::Release);
            Ok(())
        }
        how => how.map_err(|e| classify_uia_com_error(what, e.code().0, e)),
    };
    if is_entry && !open {
        // To be asked to do what it is for means for a file in a list: to open. A click chooses
        // it, and what else it does only the program knows, so in front it gets the mouse.
        if control.at.is_none() {
            if let Some((el, entry)) = entry_to_choose(uia, control, &el) {
                // One that is chosen already does not hear that it is chosen again.
                if framework != "Chrome" || !entry.CurrentIsSelected().is_ok_and(|is| is.as_bool())
                {
                    begin("select")?;
                    went("Select", entry.Select())?;
                    if framework == "WPF" {
                        close_list_of(uia, &el);
                    }
                    return Ok("uia_select");
                }
            }
        }
        if control.at.is_some() || framework != "Chrome" {
            return Err(UiaActionError::FallbackAllowed(
                "an entry of a list is clicked with the mouse".into(),
            ));
        }
    }
    // Qt gives a group with a box in its title the kind of a box. The mouse would have to find it.
    let is_group = framework == "Qt" && kind == UIA_CheckBoxControlTypeId && {
        const HIGHEST_BOX: i32 = 48;
        control.rect.height() > HIGHEST_BOX
    };
    if control.at.is_some() && !is_group && ANSWERS_AFTERWARDS.contains(&framework.as_str()) {
        return Err(UiaActionError::FallbackAllowed(
            "a control of this framework is clicked with the mouse".into(),
        ));
    }
    if kind == UIA_MenuItemControlTypeId {
        // UI Automation has no way of its own into a menu that Windows draws, which belongs to no
        // framework. It presses Alt and a letter, twice, or clicks, in whatever window is in
        // front; now and then the second time closes the menu.
        if framework.is_empty() || framework == "Win32" {
            return Err(UiaActionError::FallbackAllowed(
                "a menu that Windows draws is used with the mouse".into(),
            ));
        }
        // Invoke opens a menu, closes it and mostly opens it again. Sometimes it stays closed.
        let menu = pattern::<IUIAutomationExpandCollapsePattern>(&el, UIA_ExpandCollapsePatternId);
        let state = menu.as_ref().map(|m| m.CurrentExpandCollapseState());
        let is_closed = state.as_ref().is_some_and(|state| {
            *state == Ok(ExpandCollapseState_Collapsed)
                || *state == Ok(ExpandCollapseState_PartiallyExpanded)
        });
        // Asked to do what it is for, an entry of Qt leaves its menu on the screen, and when it
        // opens a dialog the program says nothing more until that is closed. Qt also takes no
        // click in a menu at the place where the last one was before the menu opened. So it gets
        // the clicks of a person, but for a menu in a menu, which opens for no click of a message.
        if framework == "Qt" && (!is_closed || is_in_menu_bar(uia, &el)) {
            return Err(UiaActionError::FallbackAllowed(
                "an entry of a Qt menu is clicked".into(),
            ));
        }
        if let Some(menu) = menu.as_ref().filter(|_| is_closed) {
            begin("expand")?;
            went("Expand", menu.Expand())?;
            return Ok("uia_expand");
        }
        // Any other state is that of an entry without a menu of its own.
        if let Some(menu) = menu.filter(|_| state == Some(Ok(ExpandCollapseState_Expanded))) {
            begin("collapse")?;
            went("Collapse", menu.Collapse())?;
            return Ok("uia_collapse");
        }
    }
    let toggles = pattern::<IUIAutomationTogglePattern>(&el, UIA_TogglePatternId);
    // Qt says of everything that it can be pressed, also of a group with a box in its title.
    let is_pressed = framework != "Qt" || toggles.is_none();
    let presses = pattern::<IUIAutomationInvokePattern>(&el, UIA_InvokePatternId);
    if let Some(p) = presses.filter(|_| is_pressed) {
        begin("invoke")?;
        went("Invoke", p.Invoke())?;
        return Ok("uia_invoke");
    }
    if !open {
        let cell = (framework == "WPF" && toggles.is_some()).then(|| cell_around(uia, &el));
        if let Some(cell) = cell.flatten() {
            begin("edit")?;
            return went("Edit", tick_in_cell(uia, &cell)).map(|()| "uia_toggle");
        }
        // To be asked only sets a box of WPF. The program waits for the click.
        if control.at.is_some()
            && framework == "WPF"
            && (toggles.is_some() || kind == UIA_RadioButtonControlTypeId)
        {
            return Err(UiaActionError::FallbackAllowed(
                "a box of WPF is clicked with the mouse".into(),
            ));
        }
        if let Some(p) = toggles {
            begin("toggle")?;
            went("Toggle", p.Toggle())?;
            return Ok("uia_toggle");
        }
        let entry = pattern::<IUIAutomationSelectionItemPattern>(&el, UIA_SelectionItemPatternId);
        if let Some(p) = entry {
            begin("select")?;
            went("Select", p.Select())?;
            return Ok("uia_select");
        }
    }
    if control.at.is_none() && framework == "Chrome" {
        // A page has no more to offer for what opens and closes something. The older way below
        // answers that all is well, and does nothing.
        let opens = pattern::<IUIAutomationExpandCollapsePattern>(&el, UIA_ExpandCollapsePatternId);
        if let Some(opens) = opens {
            if opens.CurrentExpandCollapseState() == Ok(ExpandCollapseState_Expanded) {
                begin("collapse")?;
                went("Collapse", opens.Collapse())?;
                return Ok("uia_collapse");
            }
            begin("expand")?;
            went("Expand", opens.Expand())?;
            return Ok("uia_expand");
        }
    }
    if control.at.is_none() {
        // No mouse comes after this, so the older way to ask a control is tried, too.
        let older =
            pattern::<IUIAutomationLegacyIAccessiblePattern>(&el, UIA_LegacyIAccessiblePatternId);
        if let Some(p) = older {
            if p.CurrentDefaultAction().is_ok_and(|does| !does.is_empty()) {
                begin("default action")?;
                went("DoDefaultAction", p.DoDefaultAction())?;
                return Ok("uia_default_action");
            }
        }
    }
    Err(UiaActionError::FallbackAllowed(
        "element does not expose Invoke/Toggle/SelectionItem pattern".into(),
    ))
}

/// The cell of a table of WPF that a box is in.
#[cfg(windows)]
unsafe fn cell_around(
    uia: &IUIAutomation,
    el: &IUIAutomationElement,
) -> Option<IUIAutomationElement> {
    let cell = uia.ControlViewWalker().ok()?.GetParentElement(el).ok()?;
    (cell.CurrentClassName().ok()? == *"DataGridCell").then_some(cell)
}

/// Tick the box in a cell. The one that is shown at first is only a picture of the value; the
/// box that changes it comes when the cell is edited.
#[cfg(windows)]
unsafe fn tick_in_cell(
    uia: &IUIAutomation,
    cell: &IUIAutomationElement,
) -> windows::core::Result<()> {
    const COMES_WITHIN: Duration = Duration::from_millis(300);
    let edits: IUIAutomationInvokePattern = cell.GetCurrentPattern(UIA_InvokePatternId)?.cast()?;
    edits.Invoke()?;
    let kind = VARIANT::from(UIA_CheckBoxControlTypeId.0);
    let kind = uia.CreatePropertyCondition(UIA_ControlTypePropertyId, &kind)?;
    let began = Instant::now();
    loop {
        std::thread::sleep(Duration::from_millis(30));
        let tick = || {
            let square = cell.FindFirst(TreeScope_Subtree, &kind)?;
            if !square.CurrentIsKeyboardFocusable()?.as_bool() {
                return Ok(false);
            }
            let toggles: IUIAutomationTogglePattern =
                square.GetCurrentPattern(UIA_TogglePatternId)?.cast()?;
            toggles.Toggle().map(|()| true)
        };
        match tick() {
            Ok(false) if began.elapsed() < COMES_WITHIN => {}
            Ok(true) => return Ok(()),
            Ok(false) => return Err(windows::core::HRESULT(UIA_E_NOTSUPPORTED as i32).into()),
            Err(why) => return Err(why),
        }
    }
}

/// An entry with the way to choose it. The open list of WPF is a window that offers none, and the
/// main window tells of the same entry once more, with it.
#[cfg(windows)]
unsafe fn entry_to_choose(
    uia: &IUIAutomation,
    control: ControlAt,
    el: &IUIAutomationElement,
) -> Option<(IUIAutomationElement, IUIAutomationSelectionItemPattern)> {
    let with_way = |el: IUIAutomationElement| {
        let way = pattern(&el, UIA_SelectionItemPatternId)?;
        Some((el, way))
    };
    with_way(el.clone()).or_else(|| {
        let at_home = ControlAt {
            hwnd: control.home,
            ..control
        };
        let elsewhere = control.home != control.hwnd;
        let same = elsewhere.then(|| find_in_window(uia, at_home).ok().flatten())??;
        with_way(same)
    })
}

/// Close the drop-down list that an entry was chosen in, as a click on the entry does.
#[cfg(windows)]
unsafe fn close_list_of(uia: &IUIAutomation, entry: &IUIAutomationElement) {
    let field = uia
        .ControlViewWalker()
        .and_then(|w| w.GetParentElement(entry));
    let list = field.ok().and_then(|field| {
        pattern::<IUIAutomationExpandCollapsePattern>(&field, UIA_ExpandCollapsePatternId)
    });
    if let Some(list) = list {
        if list.CurrentExpandCollapseState() == Ok(ExpandCollapseState_Expanded) {
            let _ = list.Collapse();
        }
    }
}

/// Whether an entry of a menu is in the bar of its window, and not in an open menu.
#[cfg(windows)]
unsafe fn is_in_menu_bar(uia: &IUIAutomation, el: &IUIAutomationElement) -> bool {
    let parent = uia.ControlViewWalker().and_then(|w| w.GetParentElement(el));
    parent.is_ok_and(|parent| parent.CurrentControlType() == Ok(UIA_MenuBarControlTypeId))
}

/// A control pattern, when the control has it.
#[cfg(windows)]
unsafe fn pattern<P: Interface>(el: &IUIAutomationElement, id: UIA_PATTERN_ID) -> Option<P> {
    el.GetCurrentPattern(id).ok()?.cast().ok()
}

#[cfg(windows)]
unsafe fn set_value_impl(
    uia: &IUIAutomation,
    control: ControlAt,
    text: &str,
    into: Fill,
    exec_state: &AtomicU8,
) -> Result<&'static str, UiaActionError> {
    if exec_state.load(Ordering::Acquire) == UIA_STATE_CANCELLED {
        return Err(UiaActionError::FallbackAllowed(
            "UIA set_value cancelled before lookup".into(),
        ));
    }
    let el = find_control(uia, control)?;
    if exec_state.load(Ordering::Acquire) == UIA_STATE_CANCELLED {
        return Err(UiaActionError::FallbackAllowed(
            "UIA set_value cancelled after lookup".into(),
        ));
    }
    if el.CurrentControlType() == Ok(UIA_SliderControlTypeId) {
        return set_slider_impl(&el, text, exec_state);
    }
    let unk = el.GetCurrentPattern(UIA_ValuePatternId).map_err(|_| {
        UiaActionError::FallbackAllowed("element does not expose ValuePattern".to_string())
    })?;
    let vp = unk
        .cast::<IUIAutomationValuePattern>()
        .map_err(|e| UiaActionError::FallbackAllowed(format!("cast ValuePattern failed: {e}")))?;
    let before = vp.CurrentValue().map(|there| there.to_string());
    let text = match (into, &before) {
        (Fill::Replace, _) => text.to_string(),
        (_, Ok(there)) if there.is_empty() => text.to_string(),
        (Fill::Append, Ok(there)) => format!("{there}{text}"),
        // Also when nobody can tell what is there.
        _ => return Err(UiaActionError::HasText),
    };
    if !try_claim_uia_start(exec_state) {
        return Err(UiaActionError::FallbackAllowed(
            "UIA set_value cancelled before COM SetValue()".into(),
        ));
    }
    vp.SetValue(&BSTR::from(text.as_str()))
        .map_err(|e| classify_uia_com_error("ValuePattern::SetValue", e.code().0, e))?;
    let same = |a: &str, b: &str| a.replace("\r\n", "\n") == b.replace("\r\n", "\n");
    let ignored = before.is_ok_and(|before| !same(&before, &text) && stays_at(&vp, &before));
    if ignored {
        return Err(UiaActionError::FallbackAllowed(
            "the control did not take the text".into(),
        ));
    }
    Ok("uia_value")
}

/// A slider has no text that could be added to: whatever is typed is its new value.
#[cfg(windows)]
unsafe fn set_slider_impl(
    slider: &IUIAutomationElement,
    text: &str,
    exec_state: &AtomicU8,
) -> Result<&'static str, UiaActionError> {
    let refused = |why: &str| Err(UiaActionError::FallbackAllowed(why.into()));
    let Ok(to) = text.trim().parse::<f64>() else {
        return refused("this is no number for a slider");
    };
    if !try_claim_uia_start(exec_state) {
        return refused("UIA set_value cancelled before COM SetValue()");
    }
    match fields::set_slider(slider, to) {
        Ok(true) => Ok("uia_value"),
        Ok(false) => refused("the slider did not take the number"),
        Err(e) => Err(classify_uia_com_error(
            "RangeValuePattern::SetValue",
            e.code().0,
            e,
        )),
    }
}

/// Whether a value is still what it was. Many controls answer that all is well when they are
/// given one, and ignore it.
#[cfg(windows)]
unsafe fn stays_at(value: &IUIAutomationValuePattern, before: &str) -> bool {
    /// Some take it a moment later.
    const TAKES_IT_WITHIN: Duration = Duration::from_millis(150);
    let since = Instant::now();
    loop {
        match value.CurrentValue() {
            Ok(now) if now == *before => {}
            // Also one that says nothing now.
            _ => return false,
        }
        if since.elapsed() >= TAKES_IT_WITHIN {
            return true;
        }
        std::thread::sleep(Duration::from_millis(15));
    }
}

/// Where a view stands after turning the wheel by `notches`, in percent of the way it can go.
/// It stands at `at` now, shows `view` percent of what it contains, and is `length` pixels
/// long. One notch moves by 100 pixels, as in a browser, but in a small list never by more
/// than a third of what it shows, so that nothing is skipped unseen.
fn scroll_position(at: f64, view: f64, length: i32, notches: i32, back: bool) -> f64 {
    let length = f64::from(length.max(1));
    let content = length * 100.0 / view.clamp(0.1, 100.0);
    let way = (content - length).max(1.0);
    let step = f64::from(notches.max(1)) * f64::min(100.0, length / 3.0);
    let moved = step / way * 100.0;
    let to = if back { at - moved } else { at + moved };
    to.clamp(0.0, 100.0)
}

/// The smallest view of a window that has the middle of a control in it and can scroll in this
/// direction; the largest one of the window when none has.
#[cfg(windows)]
unsafe fn view_around(
    uia: &IUIAutomation,
    control: ControlAt,
    across: bool,
) -> windows::core::Result<Option<(IUIAutomationElement, Rect)>> {
    let mut views = views::views_of(uia, control.hwnd, across)?;
    let (x, y) = control.rect.center();
    let around = views.iter().position(|view| view.rect.contains(x, y));
    let last = views.len().checked_sub(1);
    Ok(around.or(last).map(|n| {
        let view = views.swap_remove(n);
        (view.el, view.rect)
    }))
}

#[cfg(windows)]
unsafe fn scroll_impl(
    uia: &IUIAutomation,
    control: ControlAt,
    direction: &str,
    amount: i32,
    cancel: &AtomicBool,
) -> Result<&'static str, String> {
    if cancel.load(Ordering::Acquire) {
        return Err("UIA scroll cancelled after timeout".into());
    }
    let failed = |e: windows::core::Error| format!("Scroll failed: {e}");
    let across = matches!(direction, "left" | "right");
    // In front the mouse wheel finds the view around a control by itself. Behind other windows
    // it has to be looked for.
    let (el, rect) = match control.at {
        Some(_) => (
            find_control(uia, control).map_err(|e| e.why())?,
            control.rect,
        ),
        None => view_around(uia, control, across)
            .map_err(failed)?
            .ok_or("nothing there scrolls in this direction")?,
    };
    if cancel.load(Ordering::Acquire) {
        return Err("UIA scroll cancelled after timeout".into());
    }
    let sp = pattern::<IUIAutomationScrollPattern>(&el, UIA_ScrollPatternId)
        .ok_or("element does not expose ScrollPattern")?;
    let back = matches!(direction, "up" | "left");
    let (can, view, at, length) = if across {
        (
            sp.CurrentHorizontallyScrollable(),
            sp.CurrentHorizontalViewSize(),
            sp.CurrentHorizontalScrollPercent(),
            rect.width(),
        )
    } else {
        (
            sp.CurrentVerticallyScrollable(),
            sp.CurrentVerticalViewSize(),
            sp.CurrentVerticalScrollPercent(),
            rect.height(),
        )
    };
    if !can.map_err(failed)?.as_bool() {
        // The mouse wheel may still move something around it.
        return Err("the control does not scroll in this direction".into());
    }
    let (view, at) = (view.map_err(failed)?, at.map_err(failed)?);
    let to = scroll_position(at, view, length, amount, back);
    if cancel.load(Ordering::Acquire) {
        return Err("UIA scroll cancelled after timeout".into());
    }
    let (h, v) = if across {
        (to, UIA_ScrollPatternNoScroll)
    } else {
        (UIA_ScrollPatternNoScroll, to)
    };
    sp.SetScrollPercent(h, v).map_err(failed)?;
    Ok("uia_scroll")
}

#[cfg(windows)]
unsafe fn element_at_point_impl(
    uia: &IUIAutomation,
    questions: Option<&collect::Questions>,
    x: i32,
    y: i32,
) -> PointProbe {
    let Some(questions) = questions else {
        return Err(ProbeError::Failed("UI Automation is not ready".into()));
    };
    lists::bring_back_for(crate::behind::window_at((x, y)), (x, y));
    let (point, details) = (POINT { x, y }, &questions.details);
    let window = crate::dpi::top_level_window_at((x, y));
    let page = page_at(window, (x, y));
    if page.is_some() {
        let there = || uia.ElementFromPoint(point).ok();
        let is_same = |a: &Option<IUIAutomationElement>, b: &Option<IUIAutomationElement>| {
            let same = a.as_ref().zip(b.as_ref());
            same.is_some_and(|(a, b)| uia.CompareElements(a, b).is_ok_and(|same| same.as_bool()))
        };
        let asked = Instant::now();
        has_found_out(asked, &there(), there, is_same);
    }
    let mut found = uia.ElementFromPointBuildCache(point, details);
    let kind = found.as_ref().map(|el| el.CachedControlType());
    let is_floating = window != crate::dpi::foreground_window();
    if is_floating || kind.is_ok_and(|kind| kind.is_ok_and(|kind| HAS_PARTS.contains(&kind))) {
        let part = control_at(uia, (x, y));
        found = part
            .and_then(|part| part.BuildUpdatedCache(details))
            .or(found);
    }
    let over = page.and_then(|page| entry_over(uia, details, page, window, (x, y)));
    if let Some(over) = over {
        found = Ok(over);
    }
    match found {
        Ok(el) => match collect::describe(&el, None) {
            Some(node) => Ok(Some(ElementNode {
                source: "uia_point".to_string(),
                ..node
            })),
            None => Err(ProbeError::Failed(
                "the control at this point could not be described".into(),
            )),
        },
        // No error and no control: there is none.
        Err(e) if e.code().0 == 0 => Ok(None),
        Err(e) => Err(ProbeError::Failed(format!(
            "UI Automation could not name the control at this point (0x{:08X})",
            e.code().0 as u32
        ))),
    }
}

/// The entry of a menu, the tab or the box that a page has at a point, when it does not tell of
/// it itself.
#[cfg(windows)]
unsafe fn entry_over(
    uia: &IUIAutomation,
    details: &IUIAutomationCacheRequest,
    page: isize,
    window: isize,
    (x, y): (i32, i32),
) -> Option<IUIAutomationElement> {
    let mut which: Option<IUIAutomationCondition> = None;
    for kind in KEEPS_ITS_TEXT {
        let one = VARIANT::from(kind.0);
        let one = uia.CreatePropertyCondition(UIA_ControlTypePropertyId, &one);
        which = Some(match which {
            Some(others) => uia.CreateOrCondition(&others, &one.ok()?).ok()?,
            None => one.ok()?,
        });
    }
    let root = uia.ElementFromHandle(HWND(window as *mut std::ffi::c_void));
    let all = root
        .ok()?
        .FindAllBuildCache(TreeScope_Subtree, &which?, details);
    let all = all.ok()?;
    // Of several that lie over each other, the last one is on top.
    (0..all.Length().ok()?).rev().find_map(|n| {
        let entry = all.GetElement(n).ok()?;
        let node = collect::describe(&entry, None).filter(|node| node.rect.contains(x, y))?;
        let places = vec![(x, y), node.rect.center()];
        let is_there = matches!(find_in_page(page, &node, places), InPage::There { .. });
        is_there.then_some(entry)
    })
}

/// Whether a control takes a password, or does not say that it does not.
#[cfg(windows)]
unsafe fn is_secret(el: &IUIAutomationElement) -> bool {
    el.CurrentIsPassword().map_or(true, |b| b.as_bool())
}

#[cfg(windows)]
unsafe fn read_text_impl(uia: &IUIAutomation, source: TextOf, max_chars: usize) -> TextAnswer {
    let failed = |e: windows::core::Error| format!("UI Automation failed (0x{:08X})", e.code().0);
    let el = match source {
        TextOf::Point(x, y) => control_at(uia, (x, y)),
        TextOf::Selection(_) => uia.GetFocusedElement(),
        TextOf::Control(control) => {
            let control = find_control(uia, control).map_err(|e| e.why())?;
            return text_in(uia, &control, max_chars);
        }
    }
    .map_err(failed)?;
    if is_secret(&el) {
        return Err("this is a password field, or it cannot be told whether it is one".into());
    }
    if let TextOf::Selection(window) = source {
        let selected = selection_in(&el, max_chars);
        // The focus may have gone to another program since the window was checked.
        if crate::dpi::foreground_window() != window {
            return Err("the keyboard focus is in another window now".into());
        }
        return Ok(selected);
    }
    text_in(uia, &el, max_chars)
}

/// What a control contains, or the text inside of it that it is only a frame around.
#[cfg(windows)]
unsafe fn text_in(uia: &IUIAutomation, el: &IUIAutomationElement, max_chars: usize) -> TextAnswer {
    let failed = |e: windows::core::Error| format!("UI Automation failed (0x{:08X})", e.code().0);
    if is_secret(el) {
        return Err("this is a password field, or it cannot be told whether it is one".into());
    }
    if let Some(text) = text_of(el, max_chars) {
        return Ok(Some(text));
    }
    let at = el.CurrentBoundingRectangle().map_err(failed)?;
    let whole = Rect::new(at.left, at.top, at.right, at.bottom);
    let (parts, controls) = texts_in(uia, el, whole).map_err(failed)?;
    let main = documents(&parts, whole, false);
    Ok(first_text(&main, &controls, max_chars))
}

/// The texts in window `hwnd`: its document, or what is in its fields.
#[cfg(windows)]
unsafe fn read_window_impl(
    uia: &IUIAutomation,
    hwnd: isize,
    max_chars: usize,
    cancel: &AtomicBool,
) -> Result<WindowText, String> {
    let failed = |e: windows::core::Error| format!("UI Automation failed (0x{:08X})", e.code().0);
    let root = uia
        .ElementFromHandle(HWND(hwnd as *mut std::ffi::c_void))
        .map_err(failed)?;
    if is_secret(&root) {
        return Err("it cannot be told whether this is a password field".into());
    }
    let is_browser = is_page(hwnd);
    // One that nobody can see prepares nothing.
    let is_preparing =
        is_browser && collect::is_preparing_its_page(hwnd) && !has_stopped_drawing(hwnd);
    let mut tries = match is_preparing {
        true => collect::BROWSER_TRIES,
        false => 0,
    };
    let at = root.CurrentBoundingRectangle().map_err(failed)?;
    let whole = Rect::new(at.left, at.top, at.right, at.bottom);
    let (parts, controls) = loop {
        let (parts, controls) = texts_in(uia, &root, whole).map_err(failed)?;
        let main = documents(&parts, whole, is_browser);
        if let Some(text) = first_text(&main, &controls, max_chars) {
            collect::has_shown_its_page(hwnd);
            return Ok(WindowText {
                document: Some(text),
                ..WindowText::default()
            });
        }
        if tries == 0 || cancel.load(Ordering::Acquire) {
            break (parts, controls);
        }
        tries -= 1;
        std::thread::sleep(collect::BROWSER_NEEDS);
    };
    let mut fields = Vec::new();
    for (part, control) in parts.iter().zip(&controls) {
        if fields.len() >= FIELDS_READ || cancel.load(Ordering::Acquire) {
            break;
        }
        if part.says_more_than_its_value() {
            let at = control.CachedBoundingRectangle().map_err(failed)?;
            let rect = Rect::new(at.left, at.top, at.right, at.bottom);
            let text = text_of(control, max_chars);
            fields.extend(text.map(|text| FieldText { rect, text }));
        }
    }
    let mut found = WindowText {
        fields,
        silent_page: is_browser,
        ..WindowText::default()
    };
    // Many editors tell their text only to Windows.
    let unknown = |(_, place): &(isize, Rect)| {
        let (x, y) = place.center();
        !is_browser && !parts.iter().any(|part| part.rect.contains(x, y))
    };
    if let Some((control, rect)) = main_control(hwnd).filter(unknown) {
        let text = document_of(control, max_chars);
        if fills(rect, whole) && !is_in_a_form(&parts, rect) {
            found.told_windows = text.is_some();
            found.document = text;
        } else {
            found
                .fields
                .extend(text.map(|text| FieldText { rect, text }));
        }
    }
    Ok(found)
}

/// Whether a part is what a window, or a frame, is there for: at least half of it.
#[cfg(any(windows, test))]
fn fills(part: Rect, whole: Rect) -> bool {
    part.area() * 2 >= whole.area()
}

/// So many fields of one window are asked for their text.
#[cfg(windows)]
const FIELDS_READ: usize = 24;

/// A control that has a text of its own, or a place for one.
#[cfg(any(windows, test))]
#[derive(Debug, Clone, Default)]
struct TextPart {
    /// The part of it that is inside of what is read.
    rect: Rect,
    kind: PartKind,
    /// What it says as its value, when that is not too long to be shown with the control.
    value: String,
    is_password: bool,
}

#[cfg(any(windows, test))]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum PartKind {
    /// A place to write into.
    Field,
    /// A page, or a text with a layout.
    Document,
    /// A field with a list of entries for it.
    Choice,
    #[default]
    Other,
}

#[cfg(any(windows, test))]
impl TextPart {
    /// Whether the controls of a window leave out what is in it.
    fn says_more_than_its_value(&self) -> bool {
        let is_for_text = matches!(self.kind, PartKind::Field | PartKind::Document);
        is_for_text && self.value.is_empty() && !self.is_password
    }
}

/// The parts that a window, or a frame, is there for: those that fill at least half of it, and
/// the pages of a browser however small its window is. The most likely one comes first.
#[cfg(any(windows, test))]
fn documents(parts: &[TextPart], whole: Rect, is_browser: bool) -> Vec<usize> {
    let is_shown = |n: &usize| !parts[*n].is_password && parts[*n].kind != PartKind::Choice;
    let all = || (0..parts.len()).filter(is_shown);
    let pages = all().filter(|&n| is_browser && parts[n].kind == PartKind::Document);
    let mut found: Vec<usize> = pages.collect();
    for n in all() {
        let rect = parts[n].rect;
        if fills(rect, whole) && !found.contains(&n) && !is_in_a_form(parts, rect) {
            found.push(n);
        }
    }
    found
}

/// Whether a text is one of the fields of a form: large notes under a name and an address, or a
/// mail under its subject. One other field can be there to search with, and two to find and
/// replace. Those with a list are in the tool bar of every editor, for the font and its size.
#[cfg(any(windows, test))]
fn is_in_a_form(parts: &[TextPart], text: Rect) -> bool {
    let is_inside = |part: &TextPart, whole: Rect| {
        let (x, y) = part.rect.center();
        whole.contains(x, y)
    };
    let of_a_choice = |part: &TextPart| {
        let mut choices = parts.iter().filter(|other| other.kind == PartKind::Choice);
        choices.any(|choice| is_inside(part, choice.rect))
    };
    let others = parts.iter().filter(|part| {
        part.kind == PartKind::Field && !is_inside(part, text) && !of_a_choice(part)
    });
    let (mut all, mut filled_in) = (0, 0);
    for part in others {
        all += 1;
        filled_in += i32::from(!part.value.is_empty());
    }
    filled_in >= 2 || all >= 3
}

/// The text of the first of these controls that has one. The largest can be empty, a new page
/// for example; then the next one counts.
#[cfg(windows)]
unsafe fn first_text(
    which: &[usize],
    controls: &[IUIAutomationElement],
    max_chars: usize,
) -> Option<String> {
    let mut likely = which.iter().take(4);
    likely.find_map(|&n| text_of(&controls[n], max_chars))
}

/// The controls inside of another one that have a text of their own, or a place for one, and
/// can be seen, but not those in the rows of a list. The largest come first.
#[cfg(windows)]
unsafe fn texts_in(
    uia: &IUIAutomation,
    el: &IUIAutomationElement,
    whole: Rect,
) -> windows::core::Result<(Vec<TextPart>, Vec<IUIAutomationElement>)> {
    let has = |property, value: VARIANT| uia.CreatePropertyCondition(property, &value);
    let is = |kind: UIA_CONTROLTYPE_ID| has(UIA_ControlTypePropertyId, VARIANT::from(kind.0));
    let texts = uia.CreateOrConditionFromNativeArray(&[
        Some(has(
            UIA_IsTextPatternAvailablePropertyId,
            VARIANT::from(true),
        )?),
        Some(is(UIA_EditControlTypeId)?),
        Some(is(UIA_ComboBoxControlTypeId)?),
    ])?;
    let shown = has(UIA_IsOffscreenPropertyId, VARIANT::from(false))?;
    let question = uia.CreateAndCondition(&texts, &shown)?;
    let known = uia.CreateCacheRequest()?;
    for property in [
        UIA_BoundingRectanglePropertyId,
        UIA_ControlTypePropertyId,
        UIA_IsPasswordPropertyId,
        UIA_ValueValuePropertyId,
    ] {
        known.AddProperty(property)?;
    }
    let own = el.CurrentNativeWindowHandle().map_or(0, |h| h.0 as isize);
    let all = match own != 0 {
        true => parts::find_all(uia, own, &question, &known)?,
        false => {
            let all = el.FindAllBuildCache(TreeScope_Descendants, &question, &known)?;
            let all = (0..all.Length()?).map(|n| all.GetElement(n));
            all.collect::<windows::core::Result<_>>()?
        }
    };
    let mut found = Vec::new();
    for control in all {
        let at = control.CachedBoundingRectangle()?;
        let at = Rect::new(at.left, at.top, at.right, at.bottom);
        let Some(rect) = at.intersection(whole) else {
            continue;
        };
        let is_password = control.CachedIsPassword().map_or(true, |b| b.as_bool());
        let value = match is_password {
            true => None,
            false => collect::value_in(&control),
        };
        let kind = control.CachedControlType()?;
        let part = TextPart {
            rect,
            kind: match kind {
                kind if kind == UIA_EditControlTypeId => PartKind::Field,
                kind if kind == UIA_DocumentControlTypeId => PartKind::Document,
                kind if kind == UIA_ComboBoxControlTypeId => PartKind::Choice,
                _ => PartKind::Other,
            },
            value: value.unwrap_or_default(),
            is_password,
        };
        found.push((part, control));
    }
    found.sort_by_key(|(part, _)| std::cmp::Reverse(part.rect.area()));
    Ok(found.into_iter().unzip())
}

/// What is selected in a control.
#[cfg(windows)]
unsafe fn selection_in(el: &IUIAutomationElement, max_chars: usize) -> Option<String> {
    let ranges = el
        .GetCurrentPattern(UIA_TextPatternId)
        .and_then(|p| p.cast::<IUIAutomationTextPattern>())
        .and_then(|p| p.GetSelection())
        .ok()?;
    let mut parts = Vec::new();
    for n in 0..ranges.Length().ok()? {
        let most = max_chars.min(i32::MAX as usize) as i32;
        let text = ranges.GetElement(n).and_then(|r| r.GetText(most)).ok()?;
        parts.push(text.to_string());
    }
    let text: String = parts.join("\n").chars().take(max_chars).collect();
    (!text.trim().is_empty()).then_some(text)
}

/// What a control contains, by the pattern for documents or as its value.
#[cfg(windows)]
unsafe fn text_of(el: &IUIAutomationElement, max_chars: usize) -> Option<String> {
    let document = el
        .GetCurrentPattern(UIA_TextPatternId)
        .and_then(|p| p.cast::<IUIAutomationTextPattern>())
        .and_then(|p| p.DocumentRange())
        .and_then(|range| range.GetText(max_chars.min(i32::MAX as usize) as i32));
    let text = document.or_else(|_| {
        el.GetCurrentPattern(UIA_ValuePatternId)
            .and_then(|p| p.cast::<IUIAutomationValuePattern>())
            .and_then(|p| p.CurrentValue())
    });
    text.ok()
        .map(|t| t.to_string().chars().take(max_chars).collect::<String>())
        .filter(|text| has_words(text))
}

/// Whether a text says anything. A picture in it is one sign that stands for something else,
/// and a page that only draws consists of such.
#[cfg(any(windows, test))]
fn has_words(text: &str) -> bool {
    const A_THING: char = '\u{FFFC}';
    text.chars().any(|c| !c.is_whitespace() && c != A_THING)
}

#[cfg(windows)]
unsafe fn focused_element_impl(
    uia: &IUIAutomation,
    questions: Option<&collect::Questions>,
) -> FocusProbe {
    let Some(questions) = questions else {
        return Err("UI Automation is not ready".to_string());
    };
    if let Some(cell) = lists::cell_far_away_with_the_focus(PROBE_LIMIT) {
        return Ok(Some(cell));
    }
    let el = match uia.GetFocusedElementBuildCache(&questions.details) {
        Ok(el) => el,
        Err(e) => return focus_lookup_failure(e.code().0),
    };
    // The one property the caller needs this probe for, read on its own so that a failure
    // is seen.
    let is_password = el
        .CachedIsPassword()
        .map(|b| b.as_bool())
        .map_err(|e| e.code().0);
    let described = collect::describe(&el, None).map(|node| ElementNode {
        source: "uia_focus".to_string(),
        ..node
    });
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

/// Most password fields reported for one window; a login form has one or two.
#[cfg(windows)]
const MAX_PASSWORD_RECTS: usize = 64;

/// So long the slow parts of a window are looked through for password fields while a picture
/// waits for them. The fields of a form are among the first controls that a window tells of.
#[cfg(windows)]
const PATIENCE_AT_FIRST: Duration = Duration::from_millis(200);
/// The same when nobody waits any more.
#[cfg(windows)]
const PATIENCE: Duration = Duration::from_secs(5);

/// `None` when UI Automation could not answer (the window is gone, the provider failed):
/// that is "unknown", never "no password fields". The search itself cannot be interrupted, only
/// that in the slow parts of the window ends after `patience`. True when it would have gone on.
#[cfg(windows)]
unsafe fn password_fields_impl(
    uia: &IUIAutomation,
    questions: &collect::Questions,
    hwnd: isize,
    capture_rect: Rect,
    patience: Duration,
) -> Option<(PasswordFields, bool)> {
    let condition = uia
        .CreatePropertyCondition(UIA_IsPasswordPropertyId, &VARIANT::from(true))
        .ok()?;
    // Without the rows of long lists: going through them would hold up the program, and there
    // are no fields in them. One that is open for editing is a window of its own.
    let mut told = match password_fields_around_a_picker(uia, questions, hwnd) {
        Some(controls) => parts::Told {
            controls,
            ..parts::Told::default()
        },
        None => parts::ask_all(uia, hwnd, &condition, &questions.details).ok()?,
    };
    let (slow, is_all) = password_fields_step_by_step(uia, questions, &told.slow, patience);
    told.controls.extend(slow);
    let found = told.controls.iter().take(MAX_PASSWORD_RECTS);
    let rects = found.filter_map(|el| {
        let hidden = el.CachedIsOffscreen().is_ok_and(|off| off.as_bool());
        let at = el.CachedBoundingRectangle().ok()?;
        let rect = Rect::new(at.left, at.top, at.right, at.bottom);
        (!hidden && rect.is_valid() && rect.intersects(&capture_rect)).then_some(rect)
    });
    let fields = PasswordFields {
        rects: rects.collect(),
        complete: is_all && !told.has_silent,
    };
    Some((fields, !is_all))
}

/// The password fields in parts of a window that need too long for a question about everything.
/// Each control is only asked for what is right below it, so the program goes on in between.
/// False when not everything was told.
#[cfg(windows)]
unsafe fn password_fields_step_by_step(
    uia: &IUIAutomation,
    questions: &collect::Questions,
    slow: &[IUIAutomationElement],
    patience: Duration,
) -> (Vec<IUIAutomationElement>, bool) {
    if slow.is_empty() {
        return (Vec::new(), true);
    }
    // Names are what takes such a program long, and nobody needs them here.
    let details = || {
        let details = uia.CreateCacheRequest()?;
        for property in [
            UIA_IsPasswordPropertyId,
            UIA_IsOffscreenPropertyId,
            UIA_BoundingRectanglePropertyId,
        ] {
            details.AddProperty(property)?;
        }
        details.SetTreeFilter(&uia.ControlViewCondition()?)?;
        windows::core::Result::Ok(details)
    };
    let Ok(details) = details() else {
        return (Vec::new(), false);
    };
    questions.limit(LONGEST_ACTION);
    let started = Instant::now();
    let is_too_late = || started.elapsed() >= patience;
    let (mut fields, mut complete) = (Vec::new(), true);
    for part in slow {
        let told = circle::go_downwards(uia, part, &details, &is_too_late);
        complete &= told.complete;
        fields.extend(told.controls.into_iter().filter(|el| says_it_is_secret(el)));
    }
    (fields, complete)
}

/// Whether a control has told that it takes a password.
#[cfg(windows)]
unsafe fn says_it_is_secret(el: &IUIAutomationElement) -> bool {
    el.CachedIsPassword().is_ok_and(|is| is.as_bool())
}

/// The password fields of a browser with an open picker: the usual question does not find those
/// that stand behind it. `None` when there is no picker, or not everything was told.
#[cfg(windows)]
unsafe fn password_fields_around_a_picker(
    uia: &IUIAutomation,
    questions: &collect::Questions,
    hwnd: isize,
) -> Option<Vec<IUIAutomationElement>> {
    if !circle::has_open_picker(uia, questions, hwnd) {
        return None;
    }
    let started = Instant::now();
    let root = uia
        .ElementFromHandle(HWND(hwnd as *mut std::ffi::c_void))
        .ok()?;
    let is_too_late = || started.elapsed() >= circle::LONGEST;
    let mut told = circle::go_downwards(uia, &root, &questions.with_controls, &is_too_late);
    told.controls.retain(|el| says_it_is_secret(el));
    told.complete.then_some(told.controls)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The amount used to be ignored but for "small" and "large", so scrolling by 20 went no
    /// further than by 5.
    #[test]
    fn a_control_scrolls_as_far_as_it_is_asked_to() {
        let near = |a: f64, b: f64| (a - b).abs() < 0.01;
        // A page of 5,000 pixels in a view of 1,000: one notch is 100 of the 4,000 to go.
        let page = |at, notches, back| scroll_position(at, 20.0, 1_000, notches, back);
        assert!(near(page(0.0, 1, false), 2.5));
        assert!(near(page(0.0, 4, false), 10.0));
        assert!(near(page(50.0, 4, true), 40.0));
        // It ends where the page ends.
        assert!(near(page(99.0, 20, false), 100.0));
        assert!(near(page(3.0, 20, true), 0.0));
        // A list of 150 pixels moves by 50 at a time, not by 100.
        let list = scroll_position(0.0, 10.0, 150, 2, false);
        assert!(near(list, 100.0 / 1_350.0 * 100.0), "{list}");
        // Odd answers of a program do not lead to odd numbers.
        for (view, length) in [(0.0, 100), (100.0, 100), (150.0, 0)] {
            let to = scroll_position(0.0, view, length, 3, false);
            assert!((0.0..=100.0).contains(&to), "{view} {length}: {to}");
        }
    }

    fn part(kind: PartKind, value: &str, at: [i32; 4]) -> TextPart {
        TextPart {
            rect: Rect::new(at[0], at[1], at[2], at[3]),
            kind,
            value: value.into(),
            is_password: false,
        }
    }

    /// The largest text of a window was taken for its document, however small it was: the answer
    /// to `read` was one field of a form.
    #[test]
    fn a_document_is_what_a_window_is_there_for() {
        use PartKind::{Choice, Document, Field, Other};
        let window = Rect::new(0, 0, 1000, 700);
        let main = |parts: &[TextPart], is_browser| documents(parts, window, is_browser);
        // An editor with a side bar and tool bars, in which a font and its size are chosen.
        let editor = [
            part(Document, "", [220, 60, 1000, 670]),
            part(Choice, "Calibri", [300, 10, 420, 34]),
            part(Field, "Calibri", [302, 12, 400, 32]),
            part(Choice, "11", [430, 10, 480, 34]),
            part(Field, "11", [432, 12, 460, 32]),
            part(Field, "main", [10, 70, 200, 94]),
        ];
        assert_eq!(main(&editor, false), [0]);
        // A mail program with a list and a reading pane, and a chat.
        assert!(main(&[part(Document, "", [460, 100, 1000, 700])], false).is_empty());
        assert!(main(&[part(Field, "", [250, 560, 790, 690])], false).is_empty());
        // A form is one however large the notes in it are, once it is filled in.
        let notes = part(Field, "", [20, 200, 980, 680]);
        let name = part(Field, "Berger", [100, 20, 400, 46]);
        let city = part(Field, "Bonn", [100, 60, 400, 86]);
        assert_eq!(main(&[notes.clone(), name.clone()], false), [0]);
        assert!(main(&[notes.clone(), name.clone(), city.clone()], false).is_empty());
        // Nobody has filled it in yet.
        let empty = part(Field, "", [100, 60, 400, 86]);
        let two = [notes.clone(), empty.clone(), empty.clone()];
        assert_eq!(main(&two, false), [0]);
        assert!(main(&[&two[..], &[empty]].concat(), false).is_empty());
        // A browser is there for its page, in a small window as well, and with a form in it.
        let page = part(Document, "", [0, 500, 1000, 700]);
        let bar = part(Other, "", [0, 440, 1000, 480]);
        assert_eq!(main(&[page, bar, name, city], true), [0]);
        // What is typed into a password field is no document.
        let mut secret = part(Field, "", [0, 0, 1000, 700]);
        secret.is_password = true;
        assert!(main(&[secret.clone()], false).is_empty());
        assert!(!secret.says_more_than_its_value());
    }

    #[test]
    fn a_page_of_pictures_has_no_words() {
        assert!(has_words("\u{FFFC} Save"));
        assert!(!has_words(" \n\u{FFFC}\r\n\u{FFFC} "));
    }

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
            fields: PasswordFields {
                rects: vec![Rect::new(10, 10, 60, 30)],
                complete: true,
            },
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
