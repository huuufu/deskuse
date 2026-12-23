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
    GetAncestor, GetForegroundWindow, GetWindow, WindowFromPoint, GA_ROOT, GW_HWNDPREV,
};
use winuse_common::{Checked, ControlState, ElementNode, Rect};

use super::circle::{go_downwards, LONGEST};
use super::cut_off;
use super::lists::{List, Rows};
use super::parts::{find_all, remember_slow, Care, Part};
use super::{Only, UiaCollectRequest, UiaCollectResponse};
use crate::behind::{is_held_by_a_dialog, is_qt};
use crate::dpi::{has_title_bar, is_window_answering, read_window_class, read_window_rect};
use crate::hidden::has_stopped_drawing;
use crate::observe::is_of_the_frame;
use crate::page::is_page;

/// How long the big question may take before the walk takes over.
const BULK_LIMIT: Duration = Duration::from_millis(1_200);
/// The same for a page. Nothing in its window can be asked by itself, and one with some ten
/// thousand controls needs a second.
const PAGE_LIMIT: Duration = Duration::from_millis(2_500);
/// How long one part of a window that is taken apart may take.
const PART_LIMIT: Duration = Duration::from_millis(600);
/// The same for one that did not answer in time before: a few of its controls are better than
/// none.
const SLOW_LIMIT: Duration = Duration::from_millis(300);
/// The same for the rows of one list. A table needs 10 ms for each one that shows.
const LIST_LIMIT: Duration = Duration::from_millis(900);
/// Browsers and programs built on them prepare the tree of a page when somebody asks for the
/// first time. So often, and so long each time, they are asked again until the page is there.
pub(super) const BROWSER_TRIES: u32 = 12;
pub(super) const BROWSER_NEEDS: Duration = Duration::from_millis(90);
/// For so long after the first question the page may still come: a table with thousands of rows
/// takes some seconds. What has none until then has no page.
const PAGE_MAY_COME: Duration = Duration::from_secs(10);
/// UI Automation takes no shorter limit than this.
const SHORTEST_MS: u32 = 50;
/// Longest text of a control that is passed on. An answer shows much less, but secrets have to be
/// found in it before it is cut, and they can be long: a private key has three thousand letters.
const TEXT_MAX: usize = 8_000;
/// The address of a link is only told when it is short enough to be of use.
const ADDRESS_MAX: usize = 200;
/// Controls smaller than this cannot be hit.
pub(super) const SMALLEST: i32 = 6;

/// Control types a person can click, type into or choose, and their names for the model.
const INTERACTIVE: [(UIA_CONTROLTYPE_ID, &str); 17] = [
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
    (UIA_HeaderItemControlTypeId, HEAD),
    (UIA_HeaderControlTypeId, HEAD),
];

/// The head of a column. Some programs use the kind that is meant for all of them together.
pub(super) const HEAD: &str = "Header";
/// The class that a head or a cell in a table of Windows Forms gets here. It has none of its own.
pub const OF_A_TABLE: &str = "DataGridView";
/// What a cell in such a table says when there is nothing in it.
pub(super) const NOTHING: &str = "(null)";
/// The class that a field of a page gets here which UI Automation calls a group: an editor whose
/// page gives it no role, and a field for a time.
const FIELD_OF_A_PAGE: &str = "field of a page";
/// The date field of Windows, which UI Automation calls a surface.
const DATE: &str = "DatePicker";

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

/// The type that a control is looked up by when it is asked to act.
pub(super) fn type_to_ask(control: &ElementNode) -> i32 {
    /// Stands for no type, so that nothing is found, and the control is clicked instead.
    const NONE: i32 = -1;
    if control.class_name == FIELD_OF_A_PAGE {
        return UIA_GroupControlTypeId.0;
    }
    if control.control_type != HEAD {
        return control_type_id(&control.control_type);
    }
    match control.class_name.as_str() {
        OF_A_TABLE => UIA_HeaderControlTypeId.0,
        // The heads of a list of Windows, and those of Qt, say that they can act and do not.
        "" => NONE,
        _ => UIA_HeaderItemControlTypeId.0,
    }
}

/// The opposite of [`control_type_name`]; 0 for a name that stands for no type.
fn control_type_id(name: &str) -> i32 {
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
    pub wanted: IUIAutomationCondition,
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
            UIA_FrameworkIdPropertyId,
            UIA_NativeWindowHandlePropertyId,
            UIA_ValueValuePropertyId,
            UIA_ExpandCollapseExpandCollapseStatePropertyId,
            UIA_ToggleToggleStatePropertyId,
            UIA_SelectionItemIsSelectedPropertyId,
            UIA_HelpTextPropertyId,
            UIA_IsKeyboardFocusablePropertyId,
            UIA_IsTextPatternAvailablePropertyId,
        ]
        .into_iter()
        .chain(PATTERNS.map(|(id, _)| id))
        {
            details.AddProperty(property)?;
        }
        // Older versions of Windows do not know it.
        let _ = details.AddProperty(UIA_FullDescriptionPropertyId);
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
        // A field of a page that is called a group, see `describe`.
        let yes = |property| is(property, VARIANT::from(true));
        let group = VARIANT::from(UIA_GroupControlTypeId.0);
        kinds.push(Some(uia.CreateAndConditionFromNativeArray(&[
            Some(is(UIA_ControlTypePropertyId, group)?),
            Some(yes(UIA_IsKeyboardFocusablePropertyId)?),
            Some(uia.CreateOrCondition(
                &yes(UIA_IsTextPatternAvailablePropertyId)?,
                &yes(UIA_IsValuePatternAvailablePropertyId)?,
            )?),
        ])?));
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

    /// `question`, only for controls whose name or tool tip contains `text` or whose id is `text`.
    /// The program sorts out the others itself, which takes about half the time.
    pub unsafe fn only(
        uia: &IUIAutomation,
        question: &IUIAutomationCondition,
        text: &str,
    ) -> windows::core::Result<IUIAutomationCondition> {
        let part = PropertyConditionFlags(
            PropertyConditionFlags_IgnoreCase.0 | PropertyConditionFlags_MatchSubstring.0,
        );
        let text = VARIANT::from(text);
        let says = |property| uia.CreatePropertyConditionEx(property, &text, part);
        let id = PropertyConditionFlags_IgnoreCase;
        let id = uia.CreatePropertyConditionEx(UIA_AutomationIdPropertyId, &text, id)?;
        let mut ways = vec![
            Some(says(UIA_NamePropertyId)?),
            Some(id),
            Some(says(UIA_HelpTextPropertyId)?),
        ];
        ways.extend(says(UIA_FullDescriptionPropertyId).ok().map(Some));
        // First what rules out the most.
        uia.CreateAndCondition(&uia.CreateOrConditionFromNativeArray(&ways)?, question)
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
        /// What decides about an action waits longer for a program that is slow to begin.
        const PATIENT: Duration = Duration::from_secs(2);
        if let Some(limits) = &self.limits {
            let ms = time.as_millis() as u32;
            let begins = if time >= PATIENT { 1_500 } else { 500 };
            // SAFETY: sets two numbers of an object of this thread.
            unsafe {
                let _ = limits.SetConnectionTimeout(ms.min(begins));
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
    static BROWSERS: RefCell<Vec<Browser>> = const { RefCell::new(Vec::new()) };
}

struct Browser {
    hwnd: isize,
    since: Instant,
    has_shown_a_page: bool,
}

impl Browser {
    fn may_be_preparing(&self) -> bool {
        !self.has_shown_a_page && self.since.elapsed() < PAGE_MAY_COME
    }
}

/// Whether a window belongs to a browser that may still be preparing the tree of its page.
pub(super) fn is_preparing_its_page(hwnd: isize) -> bool {
    // SAFETY: reads the class name of a window that may be gone.
    let class = unsafe { read_window_class(HWND(hwnd as *mut std::ffi::c_void)) };
    class.starts_with("Chrome_WidgetWin")
        && BROWSERS.with_borrow_mut(|known| {
            if let Some(browser) = known.iter().find(|browser| browser.hwnd == hwnd) {
                return browser.may_be_preparing();
            }
            if known.len() >= 64 {
                known.remove(0);
            }
            known.push(Browser {
                hwnd,
                since: Instant::now(),
                has_shown_a_page: false,
            });
            true
        })
}

/// The tree of the page is there, and nothing in this window is waited for any more.
pub(super) fn has_shown_its_page(hwnd: isize) {
    BROWSERS.with_borrow_mut(|known| {
        let browser = known.iter_mut().find(|browser| browser.hwnd == hwnd);
        if let Some(browser) = browser {
            browser.has_shown_a_page = true;
        }
    });
}

/// When the page of a browser window has told all it knows. Until then it leaves out the parts
/// that scroll and have neither a role nor a name. `None` for other windows, and for one that was
/// not asked yet.
pub(super) fn tells_all_from(hwnd: isize) -> Option<Instant> {
    /// Chromium took 1.2 to 1.5 seconds from the first question on.
    const NEEDS: Duration = Duration::from_millis(1_600);
    BROWSERS.with_borrow(|known| {
        let browser = known.iter().find(|browser| browser.hwnd == hwnd);
        browser.map(|browser| browser.since + NEEDS)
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
            Some(Ok(look)) if found.picker.is_some() && is_page(hwnd) => {
                look.look_downwards(&root, &mut found) || {
                    found.elements.truncate(found.before);
                    look.look_into(&root, &mut found)
                }
            }
            Some(Ok(look)) => look.look_into(&root, &mut found),
            Some(Err(_)) => false,
            None => walk(uia, root.clone(), hwnd, req, deadline, cancel, &mut found),
        };
        complete &= told_all;
        if hwnd != 0 {
            gray_out_what_is_held(&mut found.elements[found.before..], hwnd, |window| {
                is_held_by_a_dialog(window)
            });
        }
        // In a page the words are the better target: they are clicked where they are, and a page
        // that names its rows after their class is a rare one.
        if hwnd == 0 || !is_page(hwnd) {
            name_by_words(&mut found.elements, found.before);
        }
        leave_out_heads_of_rows(&mut found.elements, found.before);
        let told_nothing = told_all && found.elements.len() == found.before;
        if hwnd != main && told_nothing && is_page(hwnd) {
            let place = read_window_rect(HWND(hwnd as *mut std::ffi::c_void));
            found.picker = Some((hwnd, place));
        }
        if hwnd != main && told_nothing && has_nothing_in_it(uia, &root, hwnd) {
            let place = read_window_rect(HWND(hwnd as *mut std::ffi::c_void));
            found.silent.push((hwnd, place));
        }
    }
    UiaCollectResponse {
        told: found.told,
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
    /// The one of those before it that belongs to a browser and tells nothing, with its place:
    /// the picker of a date or a colour.
    picker: Option<(isize, Rect)>,
    /// So many of the elements were told by the windows before this one.
    before: usize,
    /// So many times something is said about what is in the windows, also by controls that are
    /// left out later. Their frames do not count: Windows tells those of every program, also of
    /// one that is silent about the rest.
    told: usize,
}

impl Found {
    fn add_all(&mut self, nodes: impl IntoIterator<Item = ElementNode>, capture: Rect) {
        for node in nodes {
            self.add(node, capture);
        }
    }

    /// The controls from `begin` on are those of the picker, whose window tells nothing. What is
    /// sent to the page at their place does not reach them, and closes the picker.
    fn put_into_picker(&mut self, begin: usize) {
        let Some((picker, place)) = self.picker else {
            return;
        };
        for control in &mut self.elements[begin..] {
            let (x, y) = control.rect.center();
            if place.contains(x, y) {
                control.told_by = picker;
            }
        }
    }

    /// Add a date field behind the text in window `label`. In some programs it is that which
    /// says what the date is about, and the name of the field is only the date.
    fn add_date(&mut self, date: Option<ElementNode>, label: isize, capture: Rect) {
        let Some(mut date) = date else {
            return;
        };
        let is_label = |el: &ElementNode| label != 0 && el.native_hwnd == label;
        let label = self.elements.iter().rposition(is_label);
        if date.value.as_ref() == Some(&date.name) {
            date.words
                .extend(label.map(|n| self.elements[n].name.clone()));
        }
        let end = self.elements.len();
        self.add(date, capture);
        if let Some(label) = label.filter(|_| self.elements.len() > end) {
            self.elements[label + 1..].rotate_right(1);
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
        let said = !node.label().trim().is_empty();
        let useful = if node.control_type == HEAD {
            // A window around all heads is none itself.
            said && node.native_hwnd == 0
        } else if node.is_interactive {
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
            // The row of a list tells its other columns as well. A control with neither a name
            // nor a value is just a place.
            if !is_of_the_frame(&node) {
                let has_value = usize::from(node.value.is_some());
                self.told += usize::from(said) + has_value + node.cells.len();
            }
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

/// While a dialog is open, the window under it takes nothing. Its controls say all the same that
/// they are enabled. `asked` is the window that has told them; the dialog can be a part of it.
fn gray_out_what_is_held(
    controls: &mut [ElementNode],
    asked: isize,
    is_held: impl Fn(isize) -> bool,
) {
    let mut known: Vec<(isize, bool)> = Vec::new();
    for control in controls {
        let window = match control.native_hwnd {
            0 => asked,
            // Of a control with a window of its own it is known which one it belongs to.
            _ => control.hwnd,
        };
        let held = known.iter().find(|(known, _)| *known == window);
        let held = held.map(|(_, held)| *held).unwrap_or_else(|| {
            let held = is_held(window);
            known.push((window, held));
            held
        });
        control.is_enabled &= !held;
    }
}

/// The window before another one in the same surface. When it is a text, it says what that is.
unsafe fn label_of(hwnd: isize) -> isize {
    let before = GetWindow(HWND(hwnd as *mut std::ffi::c_void), GW_HWNDPREV);
    before.map_or(0, |before| before.0 as isize)
}

/// Most words that stand for a control.
const WORDS_MAX: usize = 8;

/// Give what is told of a window from `from` on the names that a person reads. The parts of a
/// control come right after it.
pub(super) fn name_by_words(elements: &mut Vec<ElementNode>, from: usize) {
    let mut around: Vec<usize> = Vec::new();
    // Each text with the control that it is a part of.
    let mut parts: Vec<(usize, usize)> = Vec::new();
    for n in from..elements.len() {
        let (x, y) = elements[n].rect.center();
        while around
            .last()
            .is_some_and(|&outer| !elements[outer].rect.contains(x, y))
        {
            around.pop();
        }
        if elements[n].is_interactive {
            if elements[n].control_type != "Document" {
                around.push(n);
            }
        } else if let Some(&outer) = around.last() {
            parts.push((outer, n));
        }
    }
    parts.sort_by_key(|&(outer, _)| outer);
    // A sign from a font of pictures is no word.
    let is_word = |text: &str| text.contains(char::is_alphanumeric);
    // How WPF writes the letter to press with Alt.
    let bare = |text: &str| text.replace('_', "").to_lowercase();
    let mut doubles = Vec::new();
    for parts in parts.chunk_by(|(a, _), (b, _)| a == b) {
        let outer = parts[0].0;
        let texts = parts.iter().map(|&(_, n)| elements[n].name.clone());
        let words: Vec<String> = texts.filter(|text| is_word(text)).collect();
        let el = &mut elements[outer];
        let holds_words = match el.control_type.as_str() {
            "ListItem" | "DataItem" | "TreeItem" | "TabItem" => true,
            "Button" | "SplitButton" | "CheckBox" | "RadioButton" | "MenuItem" | "Link" | HEAD => {
                el.name.is_empty()
            }
            _ => false,
        };
        if holds_words && !words.is_empty() {
            el.words = words.iter().take(WORDS_MAX).cloned().collect();
        }
        let label = bare(&el.label());
        let is_named_by_words = label != bare(&el.name);
        let says_all = !label.is_empty() && words.iter().all(|word| label.contains(&bare(word)));
        // The cells of a table are worth a line of their own: each of them can be edited.
        let is_row = el.class_name == "DataGridRow";
        if says_all && !is_row && (is_named_by_words || words.len() <= 1) {
            doubles.extend(parts.iter().map(|&(_, n)| n));
        }
    }
    doubles.sort_unstable();
    let mut n = 0;
    elements.retain(|_| {
        n += 1;
        doubles.binary_search(&(n - 1)).is_err()
    });
}

/// The head of a row only counts the rows, or says again what each cell of its row says.
fn leave_out_heads_of_rows(elements: &mut Vec<ElementNode>, from: usize) {
    /// Programs count the line between two rows to one of them or to the other.
    const SAME: i32 = 2;
    let is_head = |el: &ElementNode| el.control_type == HEAD;
    let heads_a_row = |n: usize| {
        let (head, next) = (&elements[n], elements.get(n + 1));
        is_head(head)
            && next.is_some_and(|next| {
                let (head, cell) = (head.rect, next.rect);
                // The first cell is on the left when the program is written from the right.
                let is_beside = (cell.left - head.right).abs() <= SAME
                    || (cell.right - head.left).abs() <= SAME;
                !is_head(next) && (cell.top - head.top).abs() <= SAME && is_beside
            })
    };
    let heads: Vec<usize> = (from..elements.len()).filter(|&n| heads_a_row(n)).collect();
    // The corner of a table stands right above the first of them.
    let stands_above = |n: usize| {
        let corner = &elements[n];
        is_head(corner)
            && heads.iter().any(|&head| {
                let head = elements[head].rect;
                (head.left - corner.rect.left).abs() <= SAME
                    && (head.right - corner.rect.right).abs() <= SAME
                    && (head.top - corner.rect.bottom).abs() <= SAME
            })
    };
    let heads: Vec<usize> = (from..elements.len())
        .filter(|&n| heads.binary_search(&n).is_ok() || stands_above(n))
        .collect();
    let mut n = 0;
    elements.retain(|_| {
        n += 1;
        heads.binary_search(&(n - 1)).is_err()
    });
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
    /// A browser has told what is around its page, and is still preparing the page itself.
    misses_the_page: Cell<bool>,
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
            Some(Only::Named(text) | Only::Around(text)) => Questions::only(uia, question, text)?,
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
            misses_the_page: Cell::new(false),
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

    /// The same for a browser with the picker of a date or a colour open. Nothing is found when it
    /// takes too long.
    unsafe fn look_downwards(&self, root: &IUIAutomationElement, found: &mut Found) -> bool {
        self.questions.limit_until(self.deadline, PART_LIMIT);
        let details = &self.questions.with_controls;
        let started = Instant::now();
        let is_too_late = || self.time_is_up() || started.elapsed() >= LONGEST;
        let told = go_downwards(self.uia, root, details, &is_too_late);
        if !told.complete {
            return false;
        }
        for (n, control) in told.controls.iter().enumerate() {
            let begin = found.elements.len();
            found.add_all(self.described(control), self.req.capture_rect);
            if told.is_in_a_picker(n) {
                found.put_into_picker(begin);
            }
        }
        told.complete
    }

    /// The same for each part of it. `None` when it was asked as a whole and did not answer.
    unsafe fn ask_parts(&self, root: &IUIAutomationElement, found: &mut Found) -> Option<bool> {
        self.questions.limit_until(self.deadline, BULK_LIMIT);
        let care = Care::about(self.hwnd);
        let Ok(parts) = care.parts(self.uia, &self.questions.with_controls, root, self.hwnd) else {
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
                        !self.misses_the_page.get()
                    }
                    None if window == self.hwnd => return None,
                    None => false,
                },
                Part::List(list) => self.ask_list(list, found),
                Part::Silent => false,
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
        if self.req.only != Some(Only::Entries) {
            for &hwnd in &care.dates {
                found.add_date(self.date_field(hwnd), label_of(hwnd), self.req.capture_rect);
            }
        }
        Some(all)
    }

    /// Whether a browser has a page with something in it by now.
    unsafe fn has_a_page(&self, browser: &IUIAutomationElement) -> bool {
        let is_page = VARIANT::from(UIA_DocumentControlTypeId.0);
        let first = self
            .uia
            .CreatePropertyCondition(UIA_ControlTypePropertyId, &is_page)
            .and_then(|is_page| browser.FindFirst(TreeScope_Descendants, &is_page))
            .and_then(|page| self.uia.ControlViewWalker()?.GetFirstChildElement(&page));
        first.is_ok()
    }

    /// A date field of Windows. UI Automation tells of it as a surface without a content.
    unsafe fn date_field(&self, hwnd: isize) -> Option<ElementNode> {
        let control = self
            .uia
            .ElementFromHandle(HWND(hwnd as *mut std::ffi::c_void));
        let control = control
            .ok()?
            .BuildUpdatedCache(&self.questions.with_controls)
            .ok()?;
        let node = self.seen(&control).filter(|node| !node.is_interactive)?;
        let value = control.GetCurrentPropertyValue(UIA_LegacyIAccessibleValuePropertyId);
        let value = value.ok().and_then(|v| BSTR::try_from(&v).ok());
        Some(ElementNode {
            control_type: DATE.to_string(),
            is_interactive: true,
            value: value.and_then(|v| kept(&v.to_string())),
            ..node
        })
    }

    /// The rows of a list, one by one.
    unsafe fn ask_list(&self, list: List, found: &mut Found) -> bool {
        if self.req.only == Some(Only::Entries) {
            return true;
        }
        let left = self.deadline.saturating_duration_since(Instant::now());
        let text = match &self.req.only {
            Some(Only::Named(text) | Only::Around(text)) => Some(text.as_str()),
            _ => None,
        };
        match list.rows_on_screen(text, self.req.max_elements, left.min(LIST_LIMIT)) {
            Rows::These { rows, all } => {
                found.add_all(rows, self.req.capture_rect);
                all
            }
            Rows::NotTold => false,
        }
    }

    /// What a text is a part of, a row or a button, with everything in it.
    unsafe fn around(&self, text: &IUIAutomationElement) -> Option<Vec<ElementNode>> {
        /// There can be a cell between a text and its row.
        const STEPS: usize = 3;
        let walker = self.uia.ControlViewWalker().ok()?;
        let details = &self.questions.with_controls;
        let mut at = text.clone();
        for _ in 0..STEPS {
            at = walker.GetParentElementBuildCache(&at, details).ok()?;
            let Some(outer) = self.seen(&at).filter(|outer| outer.is_interactive) else {
                continue;
            };
            if outer.control_type == "Document" {
                return None;
            }
            let wanted = &self.questions.wanted;
            let inside = at.FindAllBuildCache(TreeScope_Descendants, wanted, details);
            let inside = inside.ok()?;
            let inside = (0..inside.Length().ok()?).filter_map(|n| inside.GetElement(n).ok());
            let inside: Vec<_> = inside.filter_map(|part| self.seen(&part)).collect();
            return Some([outer].into_iter().chain(inside).collect());
        }
        None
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
        // One that nobody can see prepares nothing.
        let is_preparing = is_whole_window
            && is_main
            && is_preparing_its_page(window)
            && !has_stopped_drawing(window);
        let mut tries = match is_preparing {
            true => BROWSER_TRIES,
            false => 0,
        };
        loop {
            let left = self.deadline.saturating_duration_since(Instant::now());
            let most = match is_whole_window {
                // A page cannot be taken apart, so nothing better can be done with the time.
                true if is_page(window) => left,
                true => BULK_LIMIT,
                false => PART_LIMIT,
            };
            self.questions.limit_until(self.deadline, most);
            let looks_around = matches!(self.req.only, Some(Only::Around(_))) && !is_page(window);
            let details = match looks_around {
                true => &self.questions.with_controls,
                false => &self.questions.details,
            };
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
            let mut nodes: Vec<ElementNode> = Vec::new();
            for n in 0..count {
                let Ok(control) = all.GetElement(n) else {
                    continue;
                };
                let Some(node) = self.seen(&control) else {
                    continue;
                };
                let is_text = looks_around && node.control_type == "Text" && !self.time_is_up();
                match is_text.then(|| self.around(&control)).flatten() {
                    Some(whole) if !nodes.contains(&whole[0]) => nodes.extend(whole),
                    Some(_) => {}
                    None => nodes.push(node),
                }
            }
            if !nodes.is_empty() && is_qt(window) {
                cut_off::leave_out(self.uia, control, &self.question, &mut nodes);
            }
            // One control with the right name is an answer.
            let ready = match self.req.only {
                Some(_) => !nodes.is_empty() || (is_preparing && self.has_a_page(control)),
                None => shows_a_page(&nodes),
            };
            if !ready && tries > 0 && left > BROWSER_NEEDS * 4 {
                tries -= 1;
                std::thread::sleep(BROWSER_NEEDS);
                continue;
            }
            if ready && (self.req.only.is_none() || nodes.is_empty()) {
                has_shown_its_page(window);
            }
            self.misses_the_page.set(is_preparing && !ready);
            return Some(nodes);
        }
    }
}

/// How long the question about everything in a window may take.
fn bulk_limit(hwnd: isize) -> Duration {
    match is_page(hwnd) {
        true => PAGE_LIMIT,
        false => BULK_LIMIT,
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
    questions.limit(bulk_limit(hwnd));
    let question = Questions::only(uia, &questions.out_of_sight, text)?;
    // This time the controls themselves are needed, not only what is known about them.
    let details = &questions.with_controls;
    let mut nodes = rows;
    let rows = nodes.len();
    let mut controls = Vec::new();
    for control in find_all(uia, hwnd, &question, details)? {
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

/// What a control is and what can be done with it, without its name, its place and what it says.
pub(super) unsafe fn what_it_is(
    uia: &IUIAutomation,
    el: &IUIAutomationElement,
) -> Option<ElementNode> {
    let details = uia.CreateCacheRequest().ok()?;
    for property in [
        UIA_ControlTypePropertyId,
        UIA_IsEnabledPropertyId,
        UIA_ExpandCollapseExpandCollapseStatePropertyId,
    ]
    .into_iter()
    .chain(PATTERNS.map(|(id, _)| id))
    {
        details.AddProperty(property).ok()?;
    }
    let el = el.BuildUpdatedCache(&details).ok()?;
    let kind = el.CachedControlType().ok()?.0;
    let has = |id| {
        let told = el.GetCachedPropertyValue(id).ok();
        told.is_some_and(|told| bool::try_from(&told) == Ok(true))
    };
    let told = state_of(kind, "", |property| {
        el.GetCachedPropertyValueEx(property, true).ok()
    });
    let open = told.open.map(|open| if open { IS_OPEN } else { IS_CLOSED });
    let patterns = PATTERNS.iter().filter(|(id, _)| has(*id));
    Some(ElementNode {
        control_type: control_type_name(kind).to_string(),
        patterns: patterns
            .map(|(_, name)| *name)
            .chain(open)
            .map(str::to_string)
            .collect(),
        state: ControlState {
            open: told.open,
            ..ControlState::default()
        },
        is_interactive: is_interactive_control_type(kind),
        is_enabled: el.CachedIsEnabled().is_ok_and(|yes| yes.as_bool()),
        source: "uia".to_string(),
        ..ElementNode::default()
    })
}

/// A text as it is passed on, `None` when there is none.
pub(super) fn kept(text: &str) -> Option<String> {
    (!text.is_empty()).then(|| text.chars().take(TEXT_MAX).collect())
}

/// What is in a control of this type. Of a page with a hundred links that count their visitors,
/// the addresses would be most of an answer, and cut they are of no use.
fn value_of(kind: i32, value: &str) -> Option<String> {
    let is_link = kind == UIA_HyperlinkControlTypeId.0;
    let is_too_long = is_link && value.chars().nth(ADDRESS_MAX).is_some();
    kept(value).filter(|_| !is_too_long)
}

/// What a control of this type and id tells of its state.
fn state_of(
    kind: i32,
    id: &str,
    property: impl Fn(UIA_PROPERTY_ID) -> Option<VARIANT>,
) -> ControlState {
    let number = |id| property(id).and_then(|told| i32::try_from(&told).ok());
    let is = |state: Option<i32>, wanted: ExpandCollapseState| state == Some(wanted.0);
    let ticked = [
        (ToggleState_On, Checked::Yes),
        (ToggleState_Off, Checked::No),
        (ToggleState_Indeterminate, Checked::Partly),
    ];
    let toggled = number(UIA_ToggleToggleStatePropertyId);
    let checked = ticked
        .into_iter()
        .find(|(state, _)| toggled == Some(state.0));
    let checked = checked.map(|(_, checked)| checked);
    let selected = property(UIA_SelectionItemIsSelectedPropertyId);
    let selected = selected.and_then(|told| bool::try_from(&told).ok()) == Some(true);
    let branch = number(UIA_ExpandCollapseExpandCollapseStatePropertyId);
    let open = if is(branch, ExpandCollapseState_Expanded) {
        Some(true)
    } else if is(branch, ExpandCollapseState_Collapsed)
        || is(branch, ExpandCollapseState_PartiallyExpanded)
    {
        Some(false)
    } else {
        None
    };
    // The button at the head of a section, and the small one of a branch, in WPF.
    if kind == UIA_ButtonControlTypeId.0 && matches!(id, "HeaderSite" | "Expander") {
        return ControlState {
            open: checked.map(|checked| checked == Checked::Yes),
            ..ControlState::default()
        };
    }
    // Qt tells of a radio button and of a tab that it is ticked.
    let is_chosen = [UIA_RadioButtonControlTypeId.0, UIA_TabItemControlTypeId.0].contains(&kind);
    ControlState {
        checked: checked.filter(|_| !is_chosen),
        selected: selected || (is_chosen && checked == Some(Checked::Yes)),
        open,
    }
}

/// Whether the value of a box is only "True" or "False".
fn repeats_the_state(value: &str, state: ControlState) -> bool {
    let is_state = ["true", "false"].contains(&value.to_ascii_lowercase().as_str());
    state.checked.is_some() && is_state
}

/// The tool tip of a control that has no name, as its words.
fn tool_tip(tips: impl Iterator<Item = BSTR>) -> Vec<String> {
    let mut tips = tips.map(|tip| tip.to_string().trim().to_string());
    let tip = tips.find(|tip| !tip.is_empty());
    tip.and_then(|tip| kept(&tip)).into_iter().collect()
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
    // What can have the cursor and has a text or a value is a field, whatever its page says.
    // Qt says the same of every part that can be scrolled.
    let is_field_of_a_page = kind == UIA_GroupControlTypeId.0
        && text(el.CachedFrameworkId()) != "Qt"
        && has(UIA_IsKeyboardFocusablePropertyId)
        && (has(UIA_IsTextPatternAvailablePropertyId)
            || has(UIA_IsValuePatternAvailablePropertyId));
    let is_interactive = is_field_of_a_page || is_interactive_control_type(kind);
    let id = text(el.CachedAutomationId());
    // Without the default value, which would pass for the answer of one that has no such state.
    let state = state_of(kind, &id, |property| {
        el.GetCachedPropertyValueEx(property, true).ok()
    });
    let open = state
        .open
        .map(|open| if open { IS_OPEN } else { IS_CLOSED });
    let patterns: Vec<String> = PATTERNS
        .iter()
        .filter(|(id, _)| is_interactive && has(*id))
        .map(|(_, name)| *name)
        .chain(open)
        .map(str::to_string)
        .collect();
    let value = (is_interactive && !is_password)
        .then(|| value_in(el))
        .flatten();
    let name = text(el.CachedName());
    let property = |id| {
        let told = el.GetCachedPropertyValue(id).ok();
        told.and_then(|v| BSTR::try_from(&v).ok())
    };
    let tips = [UIA_HelpTextPropertyId, UIA_FullDescriptionPropertyId];
    let nameless = is_interactive && name.is_empty();
    Some(ElementNode {
        element_id: 0,
        words: tool_tip(tips.into_iter().filter(|_| nameless).filter_map(property)),
        name,
        control_type: match is_field_of_a_page {
            true => control_type_name(UIA_EditControlTypeId.0).to_string(),
            false => control_type_name(kind).to_string(),
        },
        automation_id: id,
        class_name: match text(el.CachedClassName()) {
            _ if is_field_of_a_page => FIELD_OF_A_PAGE.to_string(),
            class
                if class.is_empty()
                    && (kind == UIA_HeaderControlTypeId.0 || is_interactive)
                    && text(el.CachedFrameworkId()).is_empty() =>
            {
                OF_A_TABLE.to_string()
            }
            class => class,
        },
        value: value.filter(|value| {
            let framework = || text(el.CachedFrameworkId());
            !repeats_the_state(value, state) && !says_nothing(value, &framework(), native_hwnd)
        }),
        rect,
        image_rect: rect,
        is_enabled: el.CachedIsEnabled().map(|b| b.as_bool()).unwrap_or(true),
        is_password,
        is_interactive,
        state,
        source: "uia".to_string(),
        patterns,
        hwnd: window_of(native_hwnd, window, rect),
        native_hwnd,
        told_by: 0,
        cells: Vec::new(),
        runtime_id: Vec::new(),
    })
}

/// What is in a control, as far as it is passed on.
pub(super) unsafe fn value_in(el: &IUIAutomationElement) -> Option<String> {
    let value = el.GetCachedPropertyValue(UIA_ValueValuePropertyId).ok()?;
    let kind = el.CachedControlType().ok()?.0;
    value_of(kind, &BSTR::try_from(&value).ok()?.to_string())
}

/// Whether a control says no more than that there is nothing in it. A field that is a window of its
/// own can have just this text.
fn says_nothing(value: &str, framework: &str, native_hwnd: isize) -> bool {
    value == NOTHING && native_hwnd == 0 && matches!(framework, "" | "WinForm")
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
        .and_then(|v| value_of(kind, &v.to_string()));
    let id = text(el.CurrentAutomationId());
    let can_have_one = patterns.iter().any(|p| p == "Toggle" || p == "Select")
        || kind == UIA_TreeItemControlTypeId.0;
    let state = match can_have_one {
        true => state_of(kind, &id, |property| {
            el.GetCurrentPropertyValueEx(property, true).ok()
        }),
        false => ControlState::default(),
    };
    let name = text(el.CurrentName());
    let property = |id| {
        let told = el.GetCurrentPropertyValue(id).ok();
        told.and_then(|v| BSTR::try_from(&v).ok())
    };
    let tips = [UIA_HelpTextPropertyId, UIA_FullDescriptionPropertyId];
    let nameless = is_interactive && name.is_empty();
    Some(ElementNode {
        element_id: 0,
        words: tool_tip(tips.into_iter().filter(|_| nameless).filter_map(property)),
        name,
        control_type: control_type_name(kind).to_string(),
        automation_id: id,
        class_name: text(el.CurrentClassName()),
        value: value.filter(|value| {
            let framework = || text(el.CurrentFrameworkId());
            !repeats_the_state(value, state) && !says_nothing(value, &framework(), native_hwnd)
        }),
        rect,
        image_rect: rect,
        is_enabled: el.CurrentIsEnabled().map(|b| b.as_bool()).unwrap_or(true),
        is_password,
        is_interactive,
        state,
        source: "uia".to_string(),
        patterns,
        hwnd: window_of(native_hwnd, window, rect),
        native_hwnd,
        told_by: 0,
        cells: Vec::new(),
        runtime_id: Vec::new(),
    })
}

/// At most `most` controls, numbered from 1 in the order in which they were found. When
/// there are more, what can be used goes before plain text. The rows of lists and everything
/// else that can be used have half of the places each, and what the other one does not need: a
/// list of a thousand pictures must not hide the buttons behind it.
fn choose(all: Vec<ElementNode>, most: usize) -> Vec<ElementNode> {
    let is_row = |e: &ElementNode| {
        let kind = e.control_type.as_str();
        matches!(kind, "ListItem" | "TreeItem" | "DataItem")
    };
    let count = |is: &dyn Fn(&ElementNode) -> bool| all.iter().filter(|&e| is(e)).count();
    let rows = count(&is_row);
    let others = count(&|e| e.is_interactive && !is_row(e));
    let mut rows_left = rows.min((most / 2).max(most.saturating_sub(others)));
    let mut others_left = others.min(most - rows_left);
    let mut text_left = most - rows_left - others_left;
    let mut chosen: Vec<ElementNode> = Vec::with_capacity(all.len().min(most));
    for mut node in all {
        let left = if is_row(&node) {
            &mut rows_left
        } else if node.is_interactive {
            &mut others_left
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

    /// A window of Tk tells eight buttons, none of which says anything, and nobody read the words
    /// that it shows.
    #[test]
    fn an_empty_cell_of_windows_forms_says_nothing() {
        assert!(says_nothing("(null)", "WinForm", 0) && says_nothing("(null)", "", 0));
        // A field with just this text, and a page.
        assert!(!says_nothing("(null)", "WinForm", 7));
        assert!(!says_nothing("(null)", "Chrome", 0));
        assert!(!says_nothing("null", "WinForm", 0));
    }

    #[test]
    fn only_controls_that_say_something_tell_what_is_in_a_window() {
        let control = |kind: &str, name: &str, id: &str, value: Option<&str>| ElementNode {
            control_type: kind.into(),
            name: name.into(),
            automation_id: id.into(),
            value: value.map(String::from),
            is_interactive: true,
            rect: Rect::new(10, 10, 90, 30),
            ..Default::default()
        };
        let frame = [
            control("MenuItem", "System", "", None),
            control("Button", "Minimize", "Minimize-Restore", None),
            control("Button", "Close", "Close", None),
            control("MenuItem", "File", "", None),
            control("Button", "Line up", "UpButton", None),
            control("Button", "Page down", "DownPageButton", None),
        ];
        let nameless = vec![control("Button", " ", "send", None); 20];
        let told = |nodes: &[ElementNode]| {
            let mut found = Found::default();
            found.add_all(nodes.to_vec(), Rect::new(0, 0, 800, 600));
            found.told
        };
        assert_eq!(told(&[]), 0);
        assert_eq!(told(&frame), 0);
        assert_eq!(told(&nameless), 0);
        let all = |more: &[ElementNode]| [&frame[..], &nameless, more].concat();
        assert_eq!(told(&all(&[])), 0);
        // One button of the program says nothing about the rest, and the frame does not either.
        let save = control("Button", "Save", "", None);
        assert_eq!(told(&all(std::slice::from_ref(&save))), 1);
        let filled = control("Edit", "", "city", Some("Bonn"));
        assert_eq!(told(&all(&[save, filled])), 2);
        let empty = control("Edit", "", "city", None);
        assert_eq!(told(&all(&[empty])), 0);
        // A program can have a button of its own with such an id.
        let its_own = ElementNode {
            class_name: "Button".into(),
            ..control("Button", "Up", "UpButton", None)
        };
        assert_eq!(told(&all(&[its_own])), 1);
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

    fn labels(elements: &[ElementNode]) -> Vec<String> {
        let said = elements
            .iter()
            .map(|el| format!("{} {}", el.control_type, el.label()));
        said.collect()
    }

    /// A row was named after the class of what it stands for, and a click on its words did
    /// nothing. The words that a button shows were listed a second time.
    #[test]
    fn a_control_is_called_by_the_words_in_it() {
        let place = |left: i32, line: i32, width: i32| {
            Rect::new(left, line * 20, left + width, line * 20 + 18)
        };
        let row = |name: &str, line: i32| node(name, "DataItem", place(0, line, 300));
        let cell = |name: &str, line: i32, left: i32| node(name, "Text", place(left, line, 40));
        let mut all = vec![
            node("Before", "Text", place(0, 0, 50)),
            row("Shop.Plain", 1),
            cell("File 3", 1, 10),
            cell("9 KB", 1, 100),
            // Each cell can be edited, so it stays.
            row("ROW Nails", 2),
            cell("Nails", 2, 10),
            cell("4", 2, 100),
            // The cross belongs to its button, and not to the tab.
            node("TabItem Header: text", "TabItem", place(0, 3, 90)),
            cell("Report.txt", 3, 5),
            node("Close", "Button", place(50, 3, 30)),
            node("x", "Text", place(60, 3, 10)),
            node("", "Button", place(0, 4, 90)),
            node("\u{e74d}", "Text", place(2, 4, 12)),
            cell("Delete row", 4, 30),
            node("Save", "Button", place(100, 4, 50)),
            node("_Save", "Text", place(105, 4, 30)),
            node("After", "Text", place(0, 5, 50)),
        ];
        name_by_words(&mut all, 1);
        let told = [
            "Text Before",
            "DataItem File 3, 9 KB",
            "DataItem ROW Nails",
            "Text Nails",
            "Text 4",
            "TabItem Report.txt",
            "Button Close",
            "Text x",
            "Button Delete row",
            "Button Save",
            "Text After",
        ];
        assert_eq!(labels(&all), told);
        assert_eq!(all[2].words, ["Nails", "4"], "for whoever looks for them");
    }

    #[test]
    fn the_heads_of_columns_are_told_and_those_of_rows_are_not() {
        let head = |name: &str, left: i32, top: i32| {
            node(name, HEAD, Rect::new(left, top, left + 50, top + 20))
        };
        let cell = |name: &str, left: i32, top: i32| ElementNode {
            control_type: "DataItem".into(),
            ..head(name, left, top)
        };
        let mut table = vec![
            head("Corner", 0, 0),
            head("Name", 50, 0),
            head("Sum", 100, 0),
            head("1", 0, 20),
            cell("Bolts", 50, 21),
            cell("12", 100, 21),
            head("2", 0, 40),
            cell("Nails", 50, 41),
            // Another table, whose heads stand below those of the first.
            head("Name", 50, 90),
            head("Price", 100, 90),
            cell("Glue", 50, 110),
            // One with its head at the same height as the first row of the table next to it.
            head("Size", 0, 150),
            cell("Oil", 90, 151),
            // A row that is written from the right to the left.
            head("3", 150, 190),
            cell("Zinc", 100, 191),
        ];
        leave_out_heads_of_rows(&mut table, 0);
        let names: Vec<&str> = table.iter().map(|el| el.name.as_str()).collect();
        let told = [
            "Name", "Sum", "Bolts", "12", "Nails", "Name", "Price", "Glue", "Size", "Oil", "Zinc",
        ];
        assert_eq!(names, told);
    }

    /// In some programs only the text in front of a date field says what the date is about.
    #[test]
    fn a_date_field_is_called_by_the_text_in_front_of_it() {
        let screen = Rect::new(0, 0, 1920, 1080);
        let place = |line: i32| Rect::new(10, line * 30, 200, line * 30 + 20);
        let mut found = Found::default();
        let mut label = node("Due", "Text", place(1));
        label.native_hwnd = 7;
        found.add_all([label, node("Save", "Button", place(3))], screen);
        let mut date = node("2026/03/15", DATE, place(2));
        date.is_interactive = true;
        date.value = Some("2026/03/15".into());
        found.add_date(Some(date.clone()), 7, screen);
        // One that has a name keeps it, and one without a text in front comes last.
        date.name = "Until".into();
        found.add_date(Some(date), 8, screen);
        let told = [
            "Text Due",
            "DatePicker Due",
            "Button Save",
            "DatePicker Until",
        ];
        assert_eq!(labels(&found.elements), told);
    }

    #[test]
    fn only_of_a_link_a_long_text_is_left_out() {
        let (field, link) = (UIA_EditControlTypeId.0, UIA_HyperlinkControlTypeId.0);
        let long = "\u{6587}".repeat(ADDRESS_MAX);
        for kind in [field, link] {
            assert_eq!(value_of(kind, ""), None);
            assert_eq!(value_of(kind, &long), Some(long.clone()));
        }
        let longer = format!("{long}more");
        assert_eq!(value_of(field, &longer), Some(longer.clone()));
        assert_eq!(value_of(link, &longer), None);
        let much = "a".repeat(TEXT_MAX * 2);
        assert_eq!(
            value_of(field, &much).map(|text| text.len()),
            Some(TEXT_MAX)
        );
    }

    #[test]
    fn the_state_is_told_as_a_person_would_say_it() {
        let state = |kind: UIA_CONTROLTYPE_ID, id: &str, told: &[(UIA_PROPERTY_ID, VARIANT)]| {
            state_of(kind.0, id, |property| {
                let told = told.iter().find(|(known, _)| *known == property);
                told.map(|(_, value)| value.clone())
            })
        };
        let toggled =
            |state: ToggleState| (UIA_ToggleToggleStatePropertyId, VARIANT::from(state.0));
        let chosen = (UIA_SelectionItemIsSelectedPropertyId, VARIANT::from(true));
        let nothing = state(UIA_CheckBoxControlTypeId, "", &[]);
        assert_eq!(nothing, ControlState::default());
        let part = state(
            UIA_CheckBoxControlTypeId,
            "",
            &[toggled(ToggleState_Indeterminate)],
        );
        assert_eq!(part.checked, Some(Checked::Partly));
        // Qt tells of a radio button that it is ticked as well.
        let radio = [toggled(ToggleState_On), chosen];
        let radio = state(UIA_RadioButtonControlTypeId, "", &radio);
        assert_eq!((radio.selected, radio.checked), (true, None));
        let tab = state(UIA_TabItemControlTypeId, "", &[toggled(ToggleState_On)]);
        assert_eq!((tab.selected, tab.checked), (true, None));
        // A section of WPF is opened with a button that stays down.
        let section = [toggled(ToggleState_On)];
        let section = state(UIA_ButtonControlTypeId, "HeaderSite", &section);
        assert_eq!((section.open, section.checked), (Some(true), None));
        let closed = (
            UIA_ExpandCollapseExpandCollapseStatePropertyId,
            VARIANT::from(ExpandCollapseState_Collapsed.0),
        );
        let leaf = (
            UIA_ExpandCollapseExpandCollapseStatePropertyId,
            VARIANT::from(ExpandCollapseState_LeafNode.0),
        );
        assert_eq!(
            state(UIA_TreeItemControlTypeId, "", &[closed]).open,
            Some(false)
        );
        assert_eq!(state(UIA_TreeItemControlTypeId, "", &[leaf]).open, None);
        assert!(repeats_the_state("False", part) && !repeats_the_state("False", radio));
    }

    /// "Cancel" was in the question and in the window behind it, which was waiting for the answer.
    #[test]
    fn what_a_dialog_holds_is_not_enabled() {
        const MAIN: isize = 1;
        const DIALOG: isize = 2;
        let button = |hwnd: isize, native_hwnd: isize| ElementNode {
            hwnd,
            native_hwnd,
            is_enabled: true,
            ..node("Cancel", "Button", Rect::default())
        };
        // One of the window, one of the dialog that it tells of as well, and one without a
        // window of its own.
        let mut told = [button(MAIN, 11), button(DIALOG, 21), button(MAIN, 0)];
        gray_out_what_is_held(&mut told, MAIN, |window| window == MAIN);
        assert_eq!(told.map(|el| el.is_enabled), [false, true, false]);
        // What a dialog tells is known to belong to the main window, but it is not held.
        let mut told = [button(MAIN, 0)];
        gray_out_what_is_held(&mut told, DIALOG, |window| window == MAIN);
        assert!(told[0].is_enabled);
    }

    /// A page with 3000 rows needed two seconds for its tree. The first look was over after one,
    /// and all later ones took it for a browser without a page.
    #[test]
    fn a_page_may_come_some_seconds_after_the_first_question() {
        let browser = |asked: Duration, has_shown_a_page: bool| Browser {
            hwnd: 7,
            since: Instant::now() - asked,
            has_shown_a_page,
        };
        assert!(browser(Duration::from_secs(3), false).may_be_preparing());
        assert!(!browser(Duration::from_secs(3), true).may_be_preparing());
        assert!(!browser(PAGE_MAY_COME, false).may_be_preparing());
    }

    /// The channel of a colour was clicked in the page under the picker, which closed the picker.
    #[test]
    fn what_is_in_a_picker_is_reached_through_its_window() {
        const PAGE: isize = 1;
        const PICKER: isize = 2;
        let screen = Rect::new(0, 0, 1920, 1080);
        let field = |left: i32| node("Red", "Edit", Rect::new(left, 100, left + 40, 120));
        let mut found = Found {
            asked: PAGE,
            picker: Some((PICKER, Rect::new(300, 50, 500, 250))),
            ..Default::default()
        };
        // One of the page under the picker, one in the picker, and one that is told with it but
        // stands somewhere else.
        found.add_all([field(310)], screen);
        let begin = found.elements.len();
        found.add_all([field(400), field(700)], screen);
        found.put_into_picker(begin);
        let told_by: Vec<isize> = found.elements.iter().map(|el| el.told_by).collect();
        assert_eq!(told_by, [PAGE, PICKER, PAGE]);
    }

    #[test]
    fn a_head_is_only_asked_to_act_when_it_does() {
        let head = |class: &str| {
            type_to_ask(&ElementNode {
                class_name: class.into(),
                ..node("Sum", HEAD, Rect::default())
            })
        };
        assert_eq!(head("DataGridColumnHeader"), UIA_HeaderItemControlTypeId.0);
        assert_eq!(head(OF_A_TABLE), UIA_HeaderControlTypeId.0);
        assert_eq!(head(""), -1);
        let button = node("Sum", "Button", Rect::default());
        assert_eq!(type_to_ask(&button), UIA_ButtonControlTypeId.0);
        assert_eq!(type_to_ask(&node("", DATE, Rect::default())), 0, "any type");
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
    fn many_rows_do_not_hide_the_buttons_behind_them() {
        let place = Rect::new(0, 0, 50, 20);
        let kinds = |rows: usize, buttons: usize| {
            let rows = (0..rows).map(|_| node("a", "ListItem", place));
            let buttons = (0..buttons).map(|_| node("b", "Button", place));
            let texts = (0..5).map(|_| node("c", "Text", place));
            let chosen = choose(rows.chain(buttons).chain(texts).collect(), 20);
            let count = |kind: &str| chosen.iter().filter(|e| e.control_type == kind).count();
            [count("ListItem"), count("Button"), count("Text")]
        };
        assert_eq!(kinds(100, 3), [17, 3, 0]);
        assert_eq!(kinds(4, 100), [4, 16, 0]);
        assert_eq!(kinds(100, 100), [10, 10, 0]);
        assert_eq!(kinds(8, 8), [8, 8, 4]);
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
