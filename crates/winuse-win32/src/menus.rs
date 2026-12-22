//! The menus that Windows draws for a program: what is in them, and choosing from them without
//! opening them.
//!
//! The program is told the same as when a person opens its menus: that one is about to be shown,
//! so that it can fill it in and gray out what is of no use now, then that it is gone, and then
//! what was chosen. Nothing of it needs the window to be in front.

use std::time::{Duration, Instant};

use windows::core::PWSTR;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{
    GetGUIThreadInfo, GetMenu, GetMenuBarInfo, GetMenuInfo, GetMenuItemCount, GetMenuItemInfoW,
    GetWindowThreadProcessId, PostMessageW, SendMessageTimeoutW, GUITHREADINFO, GUI_INMENUMODE,
    GUI_POPUPMENUMODE, GUI_SYSTEMMENUMODE, HMENU, MENUBARINFO, MENUINFO, MENUITEMINFOW,
    MENU_ITEM_TYPE, MFS_CHECKED, MFS_DISABLED, MFT_SEPARATOR, MIIM_FTYPE, MIIM_ID, MIIM_STATE,
    MIIM_STRING, MIIM_SUBMENU, MIM_STYLE, MNS_NOTIFYBYPOS, OBJID_MENU, SMTO_ABORTIFHUNG,
    WM_CANCELMODE, WM_COMMAND, WM_INITMENU, WM_INITMENUPOPUP, WM_MENUCOMMAND, WM_UNINITMENUPOPUP,
};
use winuse_common::{Rect, RuntimeState, WinUseError, WinUseResult};

use crate::behind::{has_classic_menu, is_held_by_a_dialog};

/// How long an open menu may take to close.
const CLOSES_WITHIN: Duration = Duration::from_millis(400);
/// How long a program may take to prepare one menu.
const ANSWER_LIMIT_MS: u32 = 1_000;
/// More entries, and more menus inside of each other, than anybody could use.
const LONGEST: i32 = 500;
const DEEPEST: usize = 8;

/// One entry of a menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuEntry {
    /// As the program has written it, for example `&Open...`, a tab, and `Ctrl+O`.
    pub text: String,
    /// It is not gray.
    pub enabled: bool,
    /// It has a mark in front of it.
    pub checked: bool,
    /// The menu it opens, or 0.
    opens: isize,
    /// Where it is.
    menu: isize,
    index: u32,
    id: u32,
}

impl MenuEntry {
    /// Whether it opens another menu instead of doing something.
    pub fn is_menu(&self) -> bool {
        self.opens != 0
    }
}

/// How far a way through the menus of a window leads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuWay {
    /// The entries that were found, one for each step.
    pub steps: Vec<MenuEntry>,
    /// What is in the menu in which the way ends. Empty when it ends at an entry that does
    /// something.
    pub entries: Vec<MenuEntry>,
}

fn window(hwnd: isize) -> HWND {
    HWND(hwnd as *mut std::ffi::c_void)
}

fn handle(menu: isize) -> HMENU {
    HMENU(menu as *mut std::ffi::c_void)
}

/// The menu bar of a window. A window inside of another one has a number there instead.
fn bar_of(hwnd: isize) -> Option<isize> {
    if !has_classic_menu(hwnd) {
        return None;
    }
    // SAFETY: a plain call; a window that is gone has no menu.
    let bar = unsafe { GetMenu(window(hwnd)) }.0 as isize;
    (bar != 0).then_some(bar)
}

/// The window whose menu is open in the program of `hwnd`, when Windows draws it. The menu that
/// a field shows after a right click belongs to the field.
fn owner_of_open_menu(hwnd: isize) -> Option<isize> {
    let mut info = GUITHREADINFO {
        cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: fills in the structure; a window that is gone has no thread.
    let known = unsafe {
        let thread = GetWindowThreadProcessId(window(hwnd), None);
        thread != 0 && GetGUIThreadInfo(thread, &mut info).is_ok()
    };
    let menu = GUI_INMENUMODE | GUI_POPUPMENUMODE | GUI_SYSTEMMENUMODE;
    if !known || info.flags.0 & menu.0 == 0 {
        return None;
    }
    match info.hwndMenuOwner.0 as isize {
        0 => Some(hwnd),
        owner => Some(owner),
    }
}

/// Whether the program of a window has a menu open that Windows draws, and waits for a choice.
pub fn is_menu_open(hwnd: isize) -> bool {
    owner_of_open_menu(hwnd).is_some()
}

/// Close the menu that a window has open. True when none is open any more.
pub fn close_open_menu(hwnd: isize) -> bool {
    let until = Instant::now() + CLOSES_WITHIN;
    while let Some(owner) = owner_of_open_menu(hwnd) {
        if Instant::now() >= until || tell(owner, WM_CANCELMODE, 0, 0).is_err() {
            return false;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    true
}

/// The entries of a menu as they are now, without the lines between them.
fn read(menu: isize) -> Vec<MenuEntry> {
    // SAFETY: a menu that is gone has no entries.
    let count = unsafe { GetMenuItemCount(handle(menu)) }.clamp(0, LONGEST);
    (0..count as u32)
        .filter_map(|index| {
            let mut info = MENUITEMINFOW {
                cbSize: std::mem::size_of::<MENUITEMINFOW>() as u32,
                fMask: MIIM_FTYPE | MIIM_ID | MIIM_STATE | MIIM_SUBMENU | MIIM_STRING,
                ..Default::default()
            };
            // SAFETY: fills in the structure. Without a place for the text it tells its length.
            unsafe { GetMenuItemInfoW(handle(menu), index, true, &mut info) }.ok()?;
            if info.fType & MFT_SEPARATOR != MENU_ITEM_TYPE(0) {
                return None;
            }
            let mut text = vec![0u16; info.cch as usize + 1];
            info.cch = text.len() as u32;
            info.dwTypeData = PWSTR(text.as_mut_ptr());
            // SAFETY: the place is as long as it says.
            unsafe { GetMenuItemInfoW(handle(menu), index, true, &mut info) }.ok()?;
            let written = text.iter().position(|c| *c == 0).unwrap_or(text.len());
            Some(MenuEntry {
                text: String::from_utf16_lossy(&text[..written]),
                // Two marks for gray and for disabled, and programs set either.
                enabled: info.fState.0 & MFS_DISABLED.0 == 0,
                checked: info.fState.0 & MFS_CHECKED.0 != 0,
                opens: info.hSubMenu.0 as isize,
                menu,
                index,
                id: info.wID,
            })
        })
        .collect()
}

/// The menus that a program believes to be open. They are gone when this is.
struct Open {
    hwnd: isize,
    menus: Vec<isize>,
}

impl Open {
    /// Tell the program that a menu is about to be shown, and wait until it is ready for that.
    fn show(&mut self, entry: &MenuEntry) -> WinUseResult<()> {
        tell(
            self.hwnd,
            WM_INITMENUPOPUP,
            entry.opens,
            entry.index as isize,
        )?;
        self.menus.push(entry.opens);
        Ok(())
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        while let Some(menu) = self.menus.pop() {
            let _ = tell(self.hwnd, WM_UNINITMENUPOPUP, menu, 0);
        }
    }
}

fn tell(hwnd: isize, message: u32, menu: isize, more: isize) -> WinUseResult<()> {
    // SAFETY: a message with plain numbers.
    let took = unsafe {
        SendMessageTimeoutW(
            window(hwnd),
            message,
            WPARAM(menu as usize),
            LPARAM(more),
            SMTO_ABORTIFHUNG,
            ANSWER_LIMIT_MS,
            None,
        )
    };
    match took.0 {
        0 => Err(WinUseError::Timeout(
            "The program did not answer when it was asked for its menu. Nothing was chosen.".into(),
        )),
        _ => Ok(()),
    }
}

/// Go through the menus of a window, `steps` deep. In each of them `pick` says which entry is
/// the way. `None` when Windows draws no menu for this window.
pub fn follow_menus(
    hwnd: isize,
    steps: usize,
    mut pick: impl FnMut(usize, &[MenuEntry]) -> Option<usize>,
) -> WinUseResult<Option<MenuWay>> {
    let Some(bar) = bar_of(hwnd) else {
        return Ok(None);
    };
    tell(hwnd, WM_INITMENU, bar, 0)?;
    let mut open = Open {
        hwnd,
        menus: Vec::new(),
    };
    let mut way = MenuWay {
        steps: Vec::new(),
        entries: read(bar),
    };
    while way.steps.len() < steps.min(DEEPEST) {
        let next = pick(way.steps.len(), &way.entries);
        let Some(next) = next.and_then(|n| way.entries.get(n)).cloned() else {
            break;
        };
        way.entries = Vec::new();
        if next.is_menu() {
            open.show(&next)?;
            way.entries = read(next.opens);
        }
        let ends = !next.is_menu();
        way.steps.push(next);
        if ends {
            break;
        }
    }
    Ok(Some(way))
}

/// Tell the program that this entry was chosen. It does it when it gets there. False when a
/// dialog of the window is open: a person could not use the menu then either.
pub fn choose_from_menu(
    runtime: &RuntimeState,
    hwnd: isize,
    entry: &MenuEntry,
) -> WinUseResult<bool> {
    runtime.ensure_may_go_on()?;
    if is_held_by_a_dialog(hwnd) {
        return Ok(false);
    }
    let mut info = MENUINFO {
        cbSize: std::mem::size_of::<MENUINFO>() as u32,
        fMask: MIM_STYLE,
        ..Default::default()
    };
    let bar = handle(bar_of(hwnd).unwrap_or(0));
    // SAFETY: fills in the structure.
    let known = unsafe { GetMenuInfo(bar, &mut info) }.is_ok();
    // A program can ask to be told the place of an entry instead of its number.
    let (message, which, menu) = match known && info.dwStyle.contains(MNS_NOTIFYBYPOS) {
        true => (WM_MENUCOMMAND, entry.index, entry.menu),
        // The whole number, as Windows sends it, although most programs look at half of it.
        false => (WM_COMMAND, entry.id, 0),
    };
    // SAFETY: a message with plain numbers.
    let sent = unsafe { PostMessageW(window(hwnd), message, WPARAM(which as usize), LPARAM(menu)) };
    sent.map(|()| true)
        .map_err(|e| WinUseError::InputBlocked(format!("The window did not take the choice: {e}")))
}

/// Where the first step of a way is on the screen: its entry in the menu bar.
pub fn place_in_menu_bar(hwnd: isize, entry: &MenuEntry) -> Option<Rect> {
    let mut info = MENUBARINFO {
        cbSize: std::mem::size_of::<MENUBARINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: fills in the structure. The entries count from 1.
    unsafe { GetMenuBarInfo(window(hwnd), OBJID_MENU, entry.index as i32 + 1, &mut info) }.ok()?;
    let at = info.rcBar;
    let rect = Rect::new(at.left, at.top, at.right, at.bottom);
    (rect.width() > 0 && rect.height() > 0).then_some(rect)
}

/// Every entry that does something, with the way to it, as the menus are now. The program is
/// not asked, so what it only fills in when a menu opens is missing.
pub fn entries_of_menus(hwnd: isize) -> Vec<Vec<String>> {
    fn below(menu: isize, way: &[String], all: &mut Vec<Vec<String>>) {
        // What the program draws itself has no name that could be told.
        for entry in read(menu).into_iter().filter(|e| !e.text.is_empty()) {
            let mut way = way.to_vec();
            way.push(entry.text.clone());
            match entry.is_menu() {
                true if way.len() < DEEPEST => below(entry.opens, &way, all),
                true => {}
                false => all.push(way),
            }
        }
    }
    let mut all = Vec::new();
    if let Some(bar) = bar_of(hwnd) {
        below(bar, &[], &mut all);
    }
    all
}
