//! Finds the controls of a window.
//!
//! UI Automation is asked one question: all controls that are on the screen and can be used,
//! with everything that is needed about them. The answer is put together inside the program
//! and arrives in one piece. Walking the tree instead asks for every property of every
//! control on its own, which is thousands of calls from one process to another for one
//! window. The walk is still here for programs that do not answer the big question in time.

use std::cell::{Cell, RefCell};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use windows::core::{Interface, BSTR, VARIANT};
use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::WindowsAndMessaging::{
    GetAncestor, GetForegroundWindow, WindowFromPoint, GA_ROOT,
};
use winuse_common::{ElementNode, Rect};

use super::lists::{List, Rows};
use super::parts::{find_all, remember_slow, Care, Part};
use super::{Only, UiaCollectRequest, UiaCollectResponse};
use crate::dpi::{has_title_bar, is_window_answering, read_window_class, read_window_rect};

/// How long the big question may take before the walk takes over.
const BULK_LIMIT: Duration = Duration::from_millis(1_200);
/// How long one part of a window that is taken apart may take.
const PART_LIMIT: Duration = Duration::from_millis(600);
/// The same for one that did not answer in time before: a few of its controls are better than
/// none.
const SLOW_LIMIT: Duration = Duration::from_millis(300);
/// The same for the rows of one list. A table needs 10 ms for each one that shows.
const LIST_LIMIT: Duration = Duration::from_millis(900);
/// Browsers and programs built on them prepare the tree of a page when somebody asks for the
/// first time. So often, and so long each time, they are asked again until the page is there.
pub(super) const BROWSER_TRIES: u32 = 6;
pub(super) const BROWSER_NEEDS: Duration = Duration::from_millis(90);
/// UI Automation takes no shorter limit than this.
const SHORTEST_MS: u32 = 50;
/// Longest text of a control that is passed on.
const VALUE_MAX_CHARS: usize = 200;
/// Controls smaller than this cannot be hit.
pub(super) const SMALLEST: i32 = 6;

/// Control types a person can click, type into or choose, and their names for the model.
const INTERACTIVE: [(UIA_CONTROLTYPE_ID, &str); 15] = [
    (UIA_ButtonControlTypeId, "Button"),
    (UIA_CheckBoxControlTypeId, "CheckBox"),
    (UIA_ComboBoxControlTypeId, "ComboBox"),
    (UIA_EditControlTypeId, "Edit"),
    (UIA_HyperlinkControlTypeId, "Link"),
    (UIA_ListItemControlTypeId, "ListItem"),
    (UIA_MenuItemControlTypeId, "MenuItem"),
    (UIA_RadioButtonControlTypeId, "RadioButton"),
    (UIA_SliderControlTypeId, "Slider"),
    (UIA_SpinnerControlTypeId, "Spinner"),
    (UIA_SplitButtonControlTypeId, "SplitButton"),
    (UIA_TabItemControlTypeId, "TabItem"),
    (UIA_TreeItemControlTypeId, "TreeItem"),
    (UIA_DataItemControlTypeId, "DataItem"),
    (UIA_DocumentControlTypeId, "Document"),
];

pub(super) fn is_interactive_control_type(id: i32) -> bool {
    INTERACTIVE.iter().any(|(t, _)| t.0 == id)
}

pub(super) fn control_type_name(id: i32) -> &'static str {
    if id == UIA_TextControlTypeId.0 {
        return "Text";
    }
    INTERACTIVE
        .iter()
        .find(|(t, _)| t.0 == id)
        .map_or("Control", |(_, name)| name)
}

/// The opposite of [`control_type_name`]; 0 for a name that several types share.
pub(super) fn control_type_id(name: &str) -> i32 {
    if name == "Text" {
        return UIA_TextControlTypeId.0;
    }
    INTERACTIVE
        .iter()
        .find(|(_, known)| *known == name)
        .map_or(0, |(id, _)| id.0)
}

/// Said about a control with the things it can do: its menu, its list or its branch is open.
pub const IS_OPEN: &str = "Expanded";
/// It has one, and that is closed.
pub const IS_CLOSED: &str = "Collapsed";

const PATTERNS: [(UIA_PROPERTY_ID, &str); 5] = [
    (UIA_IsInvokePatternAvailablePropertyId, "Invoke"),
    (UIA_IsTogglePatternAvailablePropertyId, "Toggle"),
    (UIA_IsSelectionItemPatternAvailablePropertyId, "Select"),
    (UIA_IsValuePatternAvailablePropertyId, "Value"),
    (UIA_IsScrollPatternAvailablePropertyId, "Scroll"),
];

/// The questions, prepared once per thread.
pub(super) struct Questions {
    /// Limits how long an answer may take (Windows 8 and later).
    limits: Option<IUIAutomation2>,
    /// The program that is asked now is in the middle of something.
    busy: Cell<bool>,
    /// Everything that is needed about a control.
    pub details: IUIAutomationCacheRequest,
    /// The same, with the controls themselves.
    pub with_controls: IUIAutomationCacheRequest,
    /// On the screen, and either usable, a text, or a password field.
    wanted: IUIAutomationCondition,
    /// The entries of menus, whatever they say about being on the screen.
    entries: IUIAutomationCondition,
    /// All that is wanted, and these entries.
    wanted_in_menus: IUIAutomationCondition,
    /// The same outside of the visible part of a list or a page.
    out_of_sight: IUIAutomationCondition,
}

impl Questions {
    /// # Safety
    /// On the thread that made `uia`.
    pub unsafe fn new(uia: &IUIAutomation) -> windows::core::Result<Self> {
        let details = uia.CreateCacheRequest()?;
        for property in [
            UIA_NamePropertyId,
            UIA_ControlTypePropertyId,
            UIA_BoundingRectanglePropertyId,
            UIA_IsPasswordPropertyId,
            UIA_IsEnabledPropertyId,
            UIA_IsOffscreenPropertyId,
            UIA_AutomationIdPropertyId,
            UIA_ClassNamePropertyId,
            UIA_NativeWindowHandlePropertyId,
            UIA_ValueValuePropertyId,
            UIA_ExpandCollapseExpandCollapseStatePropertyId,
        ]
        .into_iter()
        .chain(PATTERNS.map(|(id, _)| id))
        {
            details.AddProperty(property)?;
        }
        // Only the answers, no connection to the control that would have to be kept.
        details.SetAutomationElementMode(AutomationElementMode_None)?;
        let control_view = uia.ControlViewCondition()?;
        details.SetTreeFilter(&control_view)?;
        let with_controls = details.Clone()?;
        with_controls.SetAutomationElementMode(AutomationElementMode_Full)?;

        let is = |property, value: VARIANT| uia.CreatePropertyCondition(property, &value);
        let mut kinds = vec![
            Some(is(UIA_IsPasswordPropertyId, VARIANT::from(true))?),
            Some(is(
                UIA_ControlTypePropertyId,
                VARIANT::from(UIA_TextControlTypeId.0),
            )?),
        ];
        for (kind, _) in INTERACTIVE {
            kinds.push(Some(is(UIA_ControlTypePropertyId, VARIANT::from(kind.0))?));
        }
        let kinds = uia.CreateOrConditionFromNativeArray(&kinds)?;
        let hidden_or_not = |hidden: bool| {
            uia.CreateAndConditionFromNativeArray(&[
                Some(control_view.clone()),
                Some(is(UIA_IsOffscreenPropertyId, VARIANT::from(hidden))?),
                Some(kinds.clone()),
            ])
        };
        let wanted = hidden_or_not(false)?;
        let entry = is(
            UIA_ControlTypePropertyId,
            VARIANT::from(UIA_MenuItemControlTypeId.0),
        )?;
        let entry = uia.CreateAndCondition(&control_view, &entry)?;
        Ok(Self {
            limits: uia.cast().ok(),
            busy: Cell::new(false),
            details,
            with_controls,
            wanted_in_menus: uia.CreateOrCondition(&wanted, &entry)?,
            entries: entry,
            wanted,
            out_of_sight: hidden_or_not(true)?,
        })
    }

    /// What can be seen, and used or read.
    pub fn wanted(&self) -> &IUIAutomationCondition {
        &self.wanted
    }

    /// The same outside of the visible part of a list or a page.
    pub fn out_of_sight(&self) -> &IUIAutomationCondition {
        &self.out_of_sight
    }

    /// `question`, only for controls whose name contains `text` or whose id is `text`. The
    /// program sorts out the others itself, which takes about half the time.
    pub unsafe fn only(
        uia: &IUIAutomation,
        question: &IUIAutomationCondition,
        text: &str,
    ) -> windows::core::Result<IUIAutomationCondition> {
        let part = PropertyConditionFlags(
            PropertyConditionFlags_IgnoreCase.0 | PropertyConditionFlags_MatchSubstring.0,
        );
        let text = VARIANT::from(text);
        let name = uia.CreatePropertyConditionEx(UIA_NamePropertyId, &text, part)?;
        let id = uia.CreatePropertyConditionEx(
            UIA_AutomationIdPropertyId,
            &text,
            PropertyConditionFlags_IgnoreCase,
        )?;
        // First what rules out the most.
        uia.CreateAndCondition(&uia.CreateOrCondition(&name, &id)?, question)
    }

    /// Whether a control gets the keyboard focus before it is asked to do something. That is how
    /// Windows does it unless it is told otherwise, and it brings the window to the front.
    pub fn focus_first(&self, yes: bool) {
        if let Some(limits) = &self.limits {
            // SAFETY: sets a switch of an object of this thread.
            let _ = unsafe { limits.SetAutoSetFocus(yes) };
        }
    }

    /// The next answers may take this long. A program that hangs would hold the thread for
    /// 20 seconds otherwise.
    pub fn limit(&self, time: Duration) {
        if let Some(limits) = &self.limits {
            let ms = time.as_millis() as u32;
            // SAFETY: sets two numbers of an object of this thread.
            unsafe {
                let _ = limits.SetConnectionTimeout(ms.min(500));
                let _ = limits.SetTransactionTimeout(ms);
            }
        }
    }

    /// The next answer may take what is left until `deadline`, and no more than one question
    /// may. Of a program that is busy with a dialog many windows do not answer, and each of
    /// them costs the shorter time.
    fn limit_until(&self, deadline: Instant, most: Duration) {
        if let Some(limits) = self.limits.as_ref().filter(|_| self.busy.get()) {
            // SAFETY: as above.
            unsafe {
                let _ = limits.SetConnectionTimeout(SHORTEST_MS);
                let _ = limits.SetTransactionTimeout(400);
            }
            return;
        }
        let left = deadline.saturating_duration_since(Instant::now());
        self.limit(left.min(most).max(Duration::from_millis(100)));
    }
}

thread_local! {
    /// Browser windows that were asked before.
    static ASKED: RefCell<Vec<isize>> = const { RefCell::new(Vec::new()) };
}

pub(super) fn is_new_browser_window(hwnd: isize) -> bool {
    // SAFETY: reads the class name of a window that may be gone.
    let class = unsafe { read_window_class(HWND(hwnd as *mut std::ffi::c_void)) };
    class.starts_with("Chrome_WidgetWin")
        && ASKED.with_borrow_mut(|asked| {
            let new = !asked.contains(&hwnd);
            if new {
                if asked.len() >= 64 {
                    asked.remove(0);
                }
                asked.push(hwnd);
            }
            new
        })
}

/// The controls of the requested windows.
///
/// # Safety
/// On the thread that made `uia`.
pub(super) unsafe fn collect(
    uia: &IUIAutomation,
    questions: Option<&Questions>,
    req: &UiaCollectRequest,
    cancel: &AtomicBool,
) -> UiaCollectResponse {
    let started = Instant::now();
    let deadline = started + Duration::from_millis(req.timeout_ms.max(300));
    let mut found = Found::default();
    let mut complete = true;
    let main = req.hwnd.unwrap_or(0);
    let main = if main != 0 {
        main
    } else {
        GetForegroundWindow().0 as isize
    };
    let busy = super::is_left_alone(main);
    if let Some(questions) = questions {
        questions.busy.set(busy);
    }
    // What floats above the window (an open menu, a list of suggestions) comes first: it is
    // what the next action is about.
    for hwnd in req.popups.iter().copied().chain([main]) {
        let left = deadline.saturating_duration_since(Instant::now());
        if cancel.load(Ordering::Acquire) || left.is_zero() {
            complete = false;
            break;
        }
        // A question to a program in the middle of something waits there, and is answered when
        // nobody wants to know any more.
        if hwnd != 0 && !is_window_answering(hwnd, left.min(BULK_LIMIT)) {
            complete = false;
            continue;
        }
        (found.asked, found.before) = (hwnd, found.elements.len());
        // Whatever ran before may have left a much longer limit behind.
        if let Some(questions) = questions {
            questions.limit_until(deadline, BULK_LIMIT);
        }
        let root = if hwnd == 0 {
            uia.GetRootElement()
        } else {
            uia.ElementFromHandle(HWND(hwnd as *mut std::ffi::c_void))
        };
        let Ok(root) = root else {
            complete = false;
            continue;
        };
        let look = questions.filter(|_| hwnd != 0);
        let look = look.map(|questions| Look::at(uia, questions, req, hwnd, deadline, cancel));
        let told_all = match look {
            Some(Ok(look)) => look.look_into(&root, &mut found),
            Some(Err(_)) => false,
            None => walk(uia, root.clone(), hwnd, req, deadline, cancel, &mut found),
        };
        complete &= told_all;
        let told_nothing = told_all && found.elements.len() == found.before;
        if hwnd != main && told_nothing && has_nothing_in_it(uia, &root, hwnd) {
            let place = read_window_rect(HWND(hwnd as *mut std::ffi::c_void));
            found.silent.push((hwnd, place));
        }
    }
    UiaCollectResponse {
        elements: choose(found.elements, req.max_elements),
        password_rects: found.password_rects,
        complete,
        elapsed_ms: started.elapsed().as_secs_f64() * 1000.0,
    }
}

/// Whether something that floats above a window says nothing at all about itself: the menus of
/// Windows Forms before .NET Framework 4.8. Their entries are told by the main window.
unsafe fn has_nothing_in_it(uia: &IUIAutomation, root: &IUIAutomationElement, hwnd: isize) -> bool {
    let first = uia
        .ControlViewWalker()
        .and_then(|walker| walker.GetFirstChildElement(root));
    first.is_err() && !has_title_bar(hwnd)
}

#[derive(Default)]
struct Found {
    elements: Vec<ElementNode>,
    password_rects: Vec<Rect>,
    /// The window that is asked now.
    asked: isize,
    /// Those before it that have nothing in them, with their places.
    silent: Vec<(isize, Rect)>,
    /// So many of the elements were told by the windows before this one.
    before: usize,
}

impl Found {
    fn add_all(&mut self, nodes: impl IntoIterator<Item = ElementNode>, capture: Rect) {
        for node in nodes {
            self.add(node, capture);
        }
    }

    /// Keep a control if it is worth showing.
    fn add(&mut self, node: ElementNode, capture: Rect) {
        let r = node.rect;
        if !r.is_valid() || !r.intersects(&capture) {
            return;
        }
        if node.is_password {
            self.password_rects.push(r);
        }
        let said = !node.name.is_empty();
        let useful = if node.is_interactive {
            said || !node.automation_id.is_empty() || !node.patterns.is_empty()
        } else {
            said && node.control_type == "Text"
        };
        // Something that fills the picture is a background, not a target.
        let background = r.area() >= (capture.area() * 9 / 10).max(1);
        // A window also tells about the dialog that floats above it.
        let told = self.elements[..self.before]
            .iter()
            .any(|e| e.rect == r && e.control_type == node.control_type && e.name == node.name);
        if useful && !background && !told && r.width() >= SMALLEST && r.height() >= SMALLEST {
            // An entry is as wide as its menu. A button of the tool bar under it is not.
            let (x, y) = r.center();
            let is_entry = node.control_type == "MenuItem";
            let menu = self.silent.iter().find(|(_, menu)| {
                is_entry && menu.contains(x, y) && r.width() * 4 >= menu.width() * 3
            });
            self.elements.push(ElementNode {
                told_by: menu.map_or(self.asked, |(menu, _)| *menu),
                ..node
            });
        }
    }
}

/// One look into one window.
struct Look<'a> {
    uia: &'a IUIAutomation,
    questions: &'a Questions,
    req: &'a UiaCollectRequest,
    hwnd: isize,
    question: IUIAutomationCondition,
    /// Where menus are open above it. Windows Forms puts their entries under the menu bar, and
    /// only the first of them says that it is on the screen. Where the menu is tells it better.
    menus: Vec<Rect>,
    deadline: Instant,
    cancel: &'a AtomicBool,
}

impl<'a> Look<'a> {
    unsafe fn at(
        uia: &'a IUIAutomation,
        questions: &'a Questions,
        req: &'a UiaCollectRequest,
        hwnd: isize,
        deadline: Instant,
        cancel: &'a AtomicBool,
    ) -> windows::core::Result<Self> {
        let menus: Vec<Rect> = req
            .popups
            .iter()
            .filter(|&&popup| popup != hwnd)
            .map(|&popup| read_window_rect(HWND(popup as *mut std::ffi::c_void)))
            .collect();
        let question = match menus.is_empty() {
            true => &questions.wanted,
            false => &questions.wanted_in_menus,
        };
        let question = match &req.only {
            None => question.clone(),
            Some(Only::Named(text)) => Questions::only(uia, question, text)?,
            Some(Only::Entries) => questions.entries.clone(),
        };
        Ok(Self {
            uia,
            questions,
            req,
            hwnd,
            question,
            menus,
            deadline,
            cancel,
        })
    }

    fn time_is_up(&self) -> bool {
        self.cancel.load(Ordering::Acquire) || Instant::now() >= self.deadline
    }

    /// Find what the window has in it. False when something may be missing.
    unsafe fn look_into(&self, root: &IUIAutomationElement, found: &mut Found) -> bool {
        // When it does not answer as a whole, its parts are asked. That tells which of them it
        // is that takes long, and the next look goes around that one at once.
        self.ask_parts(root, found)
            .or_else(|| self.ask_parts(root, found))
            .unwrap_or(false)
    }

    /// The same for each part of it. `None` when it was asked as a whole and did not answer.
    unsafe fn ask_parts(&self, root: &IUIAutomationElement, found: &mut Found) -> Option<bool> {
        self.questions.limit_until(self.deadline, BULK_LIMIT);
        let care = Care::about(self.hwnd);
        let Ok(parts) = care.parts(self.uia, self.questions, root, self.hwnd) else {
            return Some(false);
        };
        // What took too long before comes last, and gets little time when there is more to see.
        let (slow, others): (Vec<Part>, Vec<Part>) = parts
            .into_iter()
            .partition(|part| matches!(part, Part::Slow(_)));
        let little = match others.is_empty() {
            true => BULK_LIMIT * 4,
            false => SLOW_LIMIT,
        };
        let mut all = true;
        for part in others.into_iter().chain(slow) {
            if self.time_is_up() {
                return Some(false);
            }
            let told = match part {
                Part::Itself(control) => {
                    let node = self.described(&control);
                    found.add_all(node, self.req.capture_rect);
                    true
                }
                Part::Whole(control, window) => match self.ask(&control, window) {
                    Some(nodes) => {
                        found.add_all(nodes, self.req.capture_rect);
                        true
                    }
                    None if window == self.hwnd => return None,
                    None => false,
                },
                Part::List(list) => self.ask_list(list, found),
                Part::Slow(control) => {
                    !self.questions.busy.get() && {
                        let Self { req, hwnd, .. } = *self;
                        let deadline = self.deadline.min(Instant::now() + little);
                        self.questions.limit_until(deadline, BULK_LIMIT);
                        walk(self.uia, control, hwnd, req, deadline, self.cancel, found)
                    }
                }
            };
            all &= told;
            // While it is still occupied with one question it answers no other.
            if !told && !is_window_answering(self.hwnd, Duration::from_millis(50)) {
                return Some(false);
            }
        }
        Some(all)
    }

    /// The rows of a list, one by one.
    unsafe fn ask_list(&self, list: List, found: &mut Found) -> bool {
        if self.req.only == Some(Only::Entries) {
            return true;
        }
        let left = self.deadline.saturating_duration_since(Instant::now());
        match list.rows_on_screen(left.min(LIST_LIMIT)) {
            Rows::These { rows, all } => {
                found.add_all(rows, self.req.capture_rect);
                all
            }
            Rows::NotTold => false,
        }
    }

    /// A control as an answer describes it, when it can be seen.
    unsafe fn seen(&self, control: &IUIAutomationElement) -> Option<ElementNode> {
        let node = describe(control, self.req.hwnd)?;
        let (x, y) = node.rect.center();
        let is_seen = control.CachedIsOffscreen().is_ok_and(|off| !off.as_bool())
            || self.menus.iter().any(|menu| menu.contains(x, y));
        is_seen.then_some(node)
    }

    /// The same for one that was not asked with the question, but fits it.
    unsafe fn described(&self, control: &IUIAutomationElement) -> Option<ElementNode> {
        self.seen(control).filter(|node| match self.req.only {
            Some(Only::Entries) => node.control_type == "MenuItem",
            _ => node.is_interactive || node.is_password || node.control_type == "Text",
        })
    }

    /// Ask a control, whose window is `window`, for everything in it. `None` when there was no
    /// answer.
    unsafe fn ask(
        &self,
        control: &IUIAutomationElement,
        window: isize,
    ) -> Option<Vec<ElementNode>> {
        let is_whole_window = window == self.hwnd;
        // What floats above a window, the list of a field for example, comes from a browser that
        // has been asked before, or its window is asked next.
        let is_main = !self.req.popups.contains(&self.hwnd);
        let mut tries = match is_whole_window && is_main && is_new_browser_window(window) {
            true => BROWSER_TRIES,
            false => 0,
        };
        loop {
            let left = self.deadline.saturating_duration_since(Instant::now());
            let most = match is_whole_window {
                true => BULK_LIMIT,
                false => PART_LIMIT,
            };
            self.questions.limit_until(self.deadline, most);
            let details = &self.questions.details;
            let answer = control
                .FindAllBuildCache(TreeScope_Subtree, &self.question, details)
                .and_then(|all| all.Length().map(|n| (all, n)));
            let (all, count) = match answer {
                Ok(answer) => answer,
                Err(e) => {
                    tracing::debug!("a window has not told what is in it ({e})");
                    if !self.questions.busy.get() {
                        remember_slow(window);
                    }
                    return None;
                }
            };
            let nodes: Vec<ElementNode> = (0..count)
                .filter_map(|n| self.seen(&all.GetElement(n).ok()?))
                .collect();
            // One control with the right name is an answer.
            let ready = match self.req.only {
                Some(_) => !nodes.is_empty(),
                None => shows_a_page(&nodes),
            };
            if !ready && tries > 0 && left > BROWSER_NEEDS * 4 {
                tries -= 1;
                std::thread::sleep(BROWSER_NEEDS);
                continue;
            }
            return Some(nodes);
        }
    }
}

/// Whether an answer of a browser has the page in it, and not only the buttons around it.
fn shows_a_page(nodes: &[ElementNode]) -> bool {
    let page = |el: &&ElementNode| el.control_type == "Document";
    nodes.iter().filter(page).any(|page| {
        nodes.iter().any(|el| {
            let (x, y) = el.rect.center();
            el.control_type != "Document" && page.rect.contains(x, y)
        })
    })
}

/// What was brought into view.
#[derive(Debug, PartialEq)]
pub(super) enum Revealed {
    /// This control. It is described as it was before.
    This(Box<ElementNode>),
    /// It is one of the rows that were known already, and has yet to be shown.
    Row(usize),
    /// There is none, or it cannot be brought into view.
    Nothing,
}

/// Bring a control into view that is scrolled out of sight. `pick` chooses one of those whose
/// name contains `text`, or of `rows`.
///
/// # Safety
/// On the thread that made `uia`.
pub(super) unsafe fn reveal(
    uia: &IUIAutomation,
    questions: &Questions,
    hwnd: isize,
    text: &str,
    rows: Vec<ElementNode>,
    pick: &dyn Fn(&[ElementNode]) -> Option<usize>,
) -> windows::core::Result<Revealed> {
    questions.limit(BULK_LIMIT);
    let question = Questions::only(uia, &questions.out_of_sight, text)?;
    // This time the controls themselves are needed, not only what is known about them.
    let details = &questions.with_controls;
    let mut nodes = rows;
    let rows = nodes.len();
    let mut controls = Vec::new();
    for control in find_all(uia, questions, hwnd, &question, details)? {
        if let Some(node) = describe(&control, Some(hwnd)) {
            controls.push(control);
            nodes.push(node);
        }
    }
    let chosen = match pick(&nodes).filter(|&n| n < nodes.len()) {
        None => return Ok(Revealed::Nothing),
        Some(row) if row < rows => return Ok(Revealed::Row(row)),
        Some(chosen) => chosen,
    };
    let walker = uia.ControlViewWalker()?;
    let mut control = controls.swap_remove(chosen - rows);
    // A text inside of a list entry cannot be scrolled to, the entry can.
    for _ in 0..4 {
        let scrolled = control
            .GetCurrentPattern(UIA_ScrollItemPatternId)
            .and_then(|p| p.cast::<IUIAutomationScrollItemPattern>())
            .and_then(|p| p.ScrollIntoView());
        if scrolled.is_ok() {
            return Ok(Revealed::This(Box::new(nodes.swap_remove(chosen))));
        }
        match walker.GetParentElement(&control) {
            Ok(parent) => control = parent,
            Err(_) => break,
        }
    }
    Ok(Revealed::Nothing)
}

/// What is in a control, as an answer shows it.
pub(super) fn cut(value: &str) -> Option<String> {
    let fits = !value.is_empty() && value.chars().count() <= VALUE_MAX_CHARS;
    fits.then(|| value.to_string())
}

/// A control as an answer describes it. Nothing is asked again. `None` when the answer lacks
/// what matters most.
pub(super) unsafe fn describe(
    el: &IUIAutomationElement,
    window: Option<isize>,
) -> Option<ElementNode> {
    let at = el.CachedBoundingRectangle().ok()?;
    let rect = Rect::new(at.left, at.top, at.right, at.bottom);
    let kind = el.CachedControlType().map(|c| c.0).unwrap_or(0);
    let is_password = el.CachedIsPassword().ok()?.as_bool();
    let is_interactive = is_interactive_control_type(kind);
    let text = |answer: windows::core::Result<BSTR>| {
        answer
            .map(|b| b.to_string().trim().to_string())
            .unwrap_or_default()
    };
    let native_hwnd = el
        .CachedNativeWindowHandle()
        .map(|h| h.0 as isize)
        .unwrap_or(0);
    let has = |id| {
        el.GetCachedPropertyValue(id)
            .ok()
            .and_then(|v| bool::try_from(&v).ok())
            .unwrap_or(false)
    };
    // Without the default value, which would pass for the answer of one that has no such state.
    let state = el
        .GetCachedPropertyValueEx(UIA_ExpandCollapseExpandCollapseStatePropertyId, true)
        .ok()
        .and_then(|v| i32::try_from(&v).ok());
    let is = |wanted: ExpandCollapseState| state == Some(wanted.0);
    let state = if is(ExpandCollapseState_Expanded) {
        Some(IS_OPEN)
    } else if is(ExpandCollapseState_Collapsed) || is(ExpandCollapseState_PartiallyExpanded) {
        Some(IS_CLOSED)
    } else {
        None
    };
    let patterns: Vec<String> = PATTERNS
        .iter()
        .filter(|(id, _)| is_interactive && has(*id))
        .map(|(_, name)| *name)
        .chain(state)
        .map(str::to_string)
        .collect();
    let value = (is_interactive && !is_password)
        .then(|| value_of(el))
        .flatten();
    Some(ElementNode {
        element_id: 0,
        name: text(el.CachedName()),
        control_type: control_type_name(kind).to_string(),
        automation_id: text(el.CachedAutomationId()),
        class_name: text(el.CachedClassName()),
        value,
        rect,
        image_rect: rect,
        is_enabled: el.CachedIsEnabled().map(|b| b.as_bool()).unwrap_or(true),
        is_password,
        is_interactive,
        source: "uia".to_string(),
        patterns,
        hwnd: window_of(native_hwnd, window, rect),
        native_hwnd,
        told_by: 0,
        runtime_id: Vec::new(),
    })
}

/// What a control says as its value, as an answer shows it.
pub(super) unsafe fn value_of(el: &IUIAutomationElement) -> Option<String> {
    let value = el.GetCachedPropertyValue(UIA_ValueValuePropertyId).ok()?;
    cut(&BSTR::try_from(&value).ok()?.to_string())
}

/// The top-level window a control belongs to: by its own handle, by what the caller knows, or
/// by what is on the screen at its centre.
unsafe fn window_of(native: isize, known: Option<isize>, rect: Rect) -> isize {
    let root = |hwnd: HWND| {
        let root = GetAncestor(hwnd, GA_ROOT);
        if root.0.is_null() {
            hwnd.0 as isize
        } else {
            root.0 as isize
        }
    };
    if native != 0 {
        return root(HWND(native as *mut std::ffi::c_void));
    }
    if let Some(known) = known.filter(|&h| h != 0) {
        return known;
    }
    let (x, y) = rect.center();
    let hit = WindowFromPoint(POINT { x, y });
    if hit.0.is_null() {
        0
    } else {
        root(hit)
    }
}

/// Walk the tree from control to control, as long as the time lasts. True when it was walked
/// to the end.
unsafe fn walk(
    uia: &IUIAutomation,
    root: IUIAutomationElement,
    hwnd: isize,
    req: &UiaCollectRequest,
    deadline: Instant,
    cancel: &AtomicBool,
    found: &mut Found,
) -> bool {
    const MOST_VISITED: usize = 1_400;
    const MOST_CHILDREN: usize = 120;
    let Ok(walker) = uia.ControlViewWalker() else {
        return false;
    };
    let window = req.hwnd.or((hwnd != 0).then_some(hwnd));
    // Looked at between all questions: a program that hangs takes its time for every one.
    let time_is_up = || cancel.load(Ordering::Acquire) || Instant::now() >= deadline;
    let mut visited = 0;
    let mut stack = vec![(root, 0u32)];
    while let Some((node, depth)) = stack.pop() {
        if time_is_up() || visited >= MOST_VISITED || found.elements.len() >= req.max_elements * 2 {
            return false;
        }
        visited += 1;
        let hidden = node.CurrentIsOffscreen().is_ok_and(|b| b.as_bool());
        if hidden && depth > 0 {
            continue;
        }
        if time_is_up() {
            return false;
        }
        if let Some(described) = describe_live(&node, window) {
            found.add(described, req.capture_rect);
        }
        if depth < req.max_depth {
            let mut children = Vec::new();
            let mut next = walker.GetFirstChildElement(&node);
            while let Ok(child) = next {
                if time_is_up() {
                    return false;
                }
                next = walker.GetNextSiblingElement(&child);
                children.push((child, depth + 1));
                if children.len() >= MOST_CHILDREN {
                    break;
                }
            }
            stack.extend(children.into_iter().rev());
        }
    }
    true
}

/// A control, asked about property by property. `None` when it does not say where it is or
/// whether it is a password field.
pub(super) unsafe fn describe_live(
    el: &IUIAutomationElement,
    window: Option<isize>,
) -> Option<ElementNode> {
    let at = el.CurrentBoundingRectangle().ok()?;
    let rect = Rect::new(at.left, at.top, at.right, at.bottom);
    let kind = el.CurrentControlType().map(|c| c.0).unwrap_or(0);
    let is_password = el.CurrentIsPassword().map(|b| b.as_bool()).unwrap_or(false);
    let is_interactive = is_interactive_control_type(kind);
    let text = |answer: windows::core::Result<BSTR>| {
        answer
            .map(|b| b.to_string().trim().to_string())
            .unwrap_or_default()
    };
    let native_hwnd = el
        .CurrentNativeWindowHandle()
        .map(|h| h.0 as isize)
        .unwrap_or(0);
    let has = |id| {
        el.GetCurrentPropertyValue(id)
            .ok()
            .and_then(|v| bool::try_from(&v).ok())
            .unwrap_or(false)
    };
    let patterns: Vec<String> = PATTERNS
        .iter()
        .filter(|(id, _)| is_interactive && has(*id))
        .map(|(_, name)| (*name).to_string())
        .collect();
    let value = (!is_password && patterns.iter().any(|p| p == "Value"))
        .then(|| el.GetCurrentPropertyValue(UIA_ValueValuePropertyId).ok())
        .flatten()
        .and_then(|v| BSTR::try_from(&v).ok())
        .and_then(|v| cut(&v.to_string()));
    Some(ElementNode {
        element_id: 0,
        name: text(el.CurrentName()),
        control_type: control_type_name(kind).to_string(),
        automation_id: text(el.CurrentAutomationId()),
        class_name: text(el.CurrentClassName()),
        value,
        rect,
        image_rect: rect,
        is_enabled: el.CurrentIsEnabled().map(|b| b.as_bool()).unwrap_or(true),
        is_password,
        is_interactive,
        source: "uia".to_string(),
        patterns,
        hwnd: window_of(native_hwnd, window, rect),
        native_hwnd,
        told_by: 0,
        runtime_id: Vec::new(),
    })
}

/// At most `most` controls, numbered from 1 in the order in which they were found. When
/// there are more, what can be used goes before plain text.
fn choose(all: Vec<ElementNode>, most: usize) -> Vec<ElementNode> {
    let usable = all.iter().filter(|e| e.is_interactive).count();
    let (mut usable_left, mut text_left) = (most.min(usable), most.saturating_sub(usable));
    let mut chosen: Vec<ElementNode> = Vec::with_capacity(all.len().min(most));
    for mut node in all {
        let left = if node.is_interactive {
            &mut usable_left
        } else {
            &mut text_left
        };
        if *left == 0 {
            continue;
        }
        *left -= 1;
        node.element_id = chosen.len() as u32 + 1;
        chosen.push(node);
    }
    chosen
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(name: &str, kind: &str, rect: Rect) -> ElementNode {
        ElementNode {
            name: name.into(),
            control_type: kind.into(),
            is_interactive: !matches!(kind, "Text" | "Control"),
            rect,
            ..Default::default()
        }
    }

    #[test]
    fn a_dialog_that_two_windows_tell_about_is_there_once() {
        let screen = Rect::new(0, 0, 1920, 1080);
        let yes = node("Yes", "Button", Rect::new(500, 500, 580, 526));
        let mut found = Found::default();
        // Two that are alike in one window are two.
        found.add(yes.clone(), screen);
        found.add(yes.clone(), screen);
        (found.asked, found.before) = (7, found.elements.len());
        found.add(yes.clone(), screen);
        found.add(node("Yes", "Text", yes.rect), screen);
        found.add(node("Ask me", "Button", yes.rect), screen);
        let names: Vec<_> = found.elements.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["Yes", "Yes", "Yes", "Ask me"]);
        let told_by: Vec<_> = found.elements.iter().map(|e| e.told_by).collect();
        assert_eq!(told_by, [0, 0, 7, 7]);
        // An entry belongs to the menu that says nothing itself, and nothing else does.
        found.silent.push((9, Rect::new(498, 480, 584, 700)));
        let mode = Rect::new(500, 540, 530, 560);
        for (kind, at, by) in [
            ("MenuItem", yes.rect, 9),
            ("CheckBox", yes.rect, 7),
            ("MenuItem", mode, 7),
        ] {
            found.add(node("Later", kind, at), screen);
            assert_eq!(found.elements.last().unwrap().told_by, by, "{kind}");
        }
        found.add(node("Edit", "MenuItem", Rect::new(40, 20, 80, 40)), screen);
        assert_eq!(found.elements.last().unwrap().told_by, 7);
    }

    #[test]
    fn what_can_be_used_goes_before_text_when_there_is_too_much() {
        let place = Rect::new(0, 0, 50, 20);
        let all: Vec<_> = (0..30)
            .map(|n| {
                node(
                    &n.to_string(),
                    if n % 3 == 0 { "Button" } else { "Text" },
                    place,
                )
            })
            .collect();
        let names = |chosen: &[ElementNode]| -> Vec<String> {
            chosen.iter().map(|e| e.name.clone()).collect()
        };
        // Ten buttons and twenty texts: room for everything, for some texts, for no text.
        assert_eq!(choose(all.clone(), 100).len(), 30);
        let some = choose(all.clone(), 13);
        assert_eq!(some.len(), 13);
        assert_eq!(some.iter().filter(|e| e.is_interactive).count(), 10);
        assert_eq!(names(&some)[..5], ["0", "1", "2", "3", "4"]);
        let few = choose(all, 4);
        assert_eq!(names(&few), ["0", "3", "6", "9"]);
        // Numbered in their order, from 1.
        let ids: Vec<u32> = some.iter().map(|e| e.element_id).collect();
        assert_eq!(ids, (1..=13).collect::<Vec<u32>>());
    }

    #[test]
    fn only_controls_worth_showing_are_kept_but_every_password_field_is_noted() {
        let capture = Rect::new(0, 0, 1000, 800);
        let mut found = Found::default();
        let mut add = |n: ElementNode| found.add(n, capture);
        add(node("Save", "Button", Rect::new(10, 10, 90, 40)));
        add(node("", "Button", Rect::new(100, 10, 190, 40))); // says nothing about itself
        add(node("", "Text", Rect::new(200, 10, 290, 40)));
        add(node("Label", "Text", Rect::new(300, 10, 390, 40)));
        add(node("Group", "Control", Rect::new(300, 10, 390, 40)));
        add(node("Page", "Document", Rect::new(0, 0, 1000, 790))); // the background
        add(node("Tiny", "Button", Rect::new(0, 0, 5, 30)));
        add(node("Outside", "Button", Rect::new(1200, 10, 1290, 40)));
        let mut secret = node("", "Edit", Rect::new(10, 100, 200, 104));
        secret.is_password = true;
        add(secret);
        let names: Vec<_> = found.elements.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["Save", "Label"]);
        assert_eq!(found.password_rects, [Rect::new(10, 100, 200, 104)]);
    }

    #[test]
    fn every_interactive_type_has_a_name() {
        for (id, name) in INTERACTIVE {
            assert!(is_interactive_control_type(id.0));
            assert_eq!(control_type_name(id.0), name);
        }
        assert!(!is_interactive_control_type(UIA_TextControlTypeId.0));
        assert_eq!(control_type_name(UIA_PaneControlTypeId.0), "Control");
    }
}
