//! The windows of the overlay: small, layered, click-through, never focused, and left out of
//! screen captures.

use std::cell::RefCell;
use std::collections::btree_map::{BTreeMap, Entry};

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HANDLE, HWND, LPARAM, LRESULT, POINT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GdiFlush, GetDC, ReleaseDC,
    SelectObject, AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION,
    DIB_RGB_COLORS, HBITMAP, HDC, HGDIOBJ,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Input::KeyboardAndMouse::{TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT};
use windows::Win32::UI::Input::{
    GetCurrentInputMessageSource, IMO_UNAVAILABLE, INPUT_MESSAGE_SOURCE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, FindWindowExW, GetWindowDisplayAffinity,
    IsWindowVisible, LoadCursorW, RegisterClassW, SetCursor, SetWindowDisplayAffinity,
    SetWindowPos, ShowWindow, UpdateLayeredWindow, HWND_TOPMOST, IDC_HAND, MA_NOACTIVATE,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOOWNERZORDER, SWP_NOSIZE, SW_HIDE, SW_SHOWNOACTIVATE,
    ULW_ALPHA, WDA_EXCLUDEFROMCAPTURE, WINDOW_EX_STYLE, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_SETCURSOR, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};
use winuse_common::Rect;

use super::canvas::Canvas;
use super::pill::Button;
use super::stage::{Part, Surfaces};

/// Class of the pictures. They have no title: nothing about them is a window to work with.
const CLASS: PCWSTR = w!("DeskUseLive");
/// The status pill has a class of its own, so that the pills of several servers on one
/// desktop find each other and line up.
const STATUS_CLASS: PCWSTR = w!("DeskUseLiveStatus");
const BUTTON_CLASS: PCWSTR = w!("DeskUseLiveButtons");
/// The only window that takes clicks. Its title starts like that of every control surface of
/// DeskUse, which no tool may operate (`is_protected_control_window_title`).
const BUTTON_TITLE: PCWSTR = w!("DeskUse \u{b7} Live control");

/// Pixels for a layered window. The bitmap only grows, so a pill that changes its width does
/// not allocate in every frame.
struct Pixels {
    dc: HDC,
    bitmap: HBITMAP,
    original: HGDIOBJ,
    bits: *mut u8,
    width: usize,
    height: usize,
}

impl Pixels {
    fn new() -> Self {
        Self {
            // SAFETY: a memory DC compatible with the screen; checked before every use.
            dc: unsafe { CreateCompatibleDC(HDC::default()) },
            bitmap: HBITMAP::default(),
            original: HGDIOBJ::default(),
            bits: std::ptr::null_mut(),
            width: 0,
            height: 0,
        }
    }

    /// Room for `width` x `height` pixels: the whole bitmap and its bytes per line.
    fn room(&mut self, width: usize, height: usize) -> Option<(&mut [u8], usize)> {
        if self.dc.is_invalid() || width == 0 || height == 0 {
            return None;
        }
        if width > self.width || height > self.height {
            let (width, height) = (width.max(self.width), height.max(self.height));
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: width as i32,
                    biHeight: -(height as i32),
                    biPlanes: 1,
                    biBitCount: 32,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits = std::ptr::null_mut();
            // SAFETY: `info` describes a top-down 32-bit bitmap of the size kept below; the
            // old bitmap is deselected by selecting the new one before it is deleted.
            unsafe {
                let screen = GetDC(HWND::default());
                let made = CreateDIBSection(
                    screen,
                    &info,
                    DIB_RGB_COLORS,
                    &mut bits,
                    HANDLE::default(),
                    0,
                );
                ReleaseDC(HWND::default(), screen);
                let bitmap = made.ok().filter(|_| !bits.is_null())?;
                let previous = SelectObject(self.dc, bitmap);
                if self.bitmap.is_invalid() {
                    self.original = previous;
                } else {
                    let _ = DeleteObject(self.bitmap);
                }
                self.bitmap = bitmap;
            }
            self.bits = bits.cast();
            self.width = width;
            self.height = height;
        }
        let stride = self.width * 4;
        // SAFETY: the bitmap is `width` x `height` pixels of four bytes, GDI has finished with
        // it, and the borrow of `self` keeps it alive and unshared.
        let bytes = unsafe {
            let _ = GdiFlush();
            std::slice::from_raw_parts_mut(self.bits, stride * self.height)
        };
        Some((bytes, stride))
    }
}

impl Drop for Pixels {
    fn drop(&mut self) {
        // SAFETY: the objects were created here; the bitmap is deselected first.
        unsafe {
            if !self.bitmap.is_invalid() {
                SelectObject(self.dc, self.original);
                let _ = DeleteObject(self.bitmap);
            }
            if !self.dc.is_invalid() {
                let _ = DeleteDC(self.dc);
            }
        }
    }
}

struct Layer {
    hwnd: HWND,
    pixels: Pixels,
    size: SIZE,
    at: POINT,
    alpha: u8,
    /// Meant to be visible (it can be hidden for a moment while a screenshot is taken).
    wanted: bool,
    shown: bool,
    /// Windows leaves this window out of screen captures.
    excluded: bool,
}

impl Layer {
    fn new(class: PCWSTR, title: PCWSTR, click_through: bool) -> Option<Self> {
        let mut style = WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        if click_through {
            // Together with WS_EX_LAYERED: the mouse goes to whatever is underneath.
            style |= WS_EX_TRANSPARENT;
        }
        let hwnd = create(style, class, title)?;
        Some(Self {
            hwnd,
            pixels: Pixels::new(),
            size: SIZE::default(),
            at: POINT::default(),
            alpha: 0,
            wanted: false,
            shown: false,
            excluded: false,
        })
    }

    fn update(&self) -> bool {
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: self.alpha,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        // SAFETY: the window and the memory DC belong to this thread, and the bitmap in the DC
        // is at least `size` large.
        unsafe {
            UpdateLayeredWindow(
                self.hwnd,
                HDC::default(),
                Some(&self.at),
                Some(&self.size),
                self.pixels.dc,
                Some(&POINT::default()),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            )
            .is_ok()
        }
    }

    /// Ask Windows to leave the window out of captures. It has to have its first picture
    /// before that: some versions refuse it otherwise.
    fn exclude(&mut self) {
        let mut now = 0u32;
        // SAFETY: plain calls on a window of this thread.
        unsafe {
            let _ = SetWindowDisplayAffinity(self.hwnd, WDA_EXCLUDEFROMCAPTURE);
            self.excluded = GetWindowDisplayAffinity(self.hwnd, &mut now).is_ok()
                && now == WDA_EXCLUDEFROMCAPTURE.0;
        }
    }

    fn set_visible(&mut self, visible: bool, below: Option<HWND>) {
        if self.shown == visible {
            return;
        }
        self.shown = visible;
        // SAFETY: plain calls on windows of this thread.
        unsafe {
            if visible {
                self.raise(below);
                let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
            } else {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            }
        }
    }

    /// Put the window on top of everything, or right under `below`.
    fn raise(&self, below: Option<HWND>) {
        // SAFETY: plain call on windows of this thread.
        unsafe {
            let _ = SetWindowPos(
                self.hwnd,
                below.unwrap_or(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
            );
        }
    }

    fn rect(&self) -> Rect {
        Rect::new(
            self.at.x,
            self.at.y,
            self.at.x + self.size.cx,
            self.at.y + self.size.cy,
        )
    }
}

impl Drop for Layer {
    fn drop(&mut self) {
        // SAFETY: the window belongs to this thread and is not used afterwards.
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

fn create(style: WINDOW_EX_STYLE, class: PCWSTR, title: PCWSTR) -> Option<HWND> {
    // SAFETY: the classes are registered by `register_classes` before any window is made.
    unsafe {
        let module = GetModuleHandleW(None).ok()?;
        CreateWindowExW(
            style,
            class,
            title,
            WS_POPUP,
            0,
            0,
            1,
            1,
            HWND::default(),
            None,
            module,
            None,
        )
        .ok()
    }
}

/// Register the window classes; harmless when they already exist.
pub(super) fn register_classes() {
    // SAFETY: the class structures live for the calls, and the procedures for the program.
    unsafe {
        let Ok(module) = GetModuleHandleW(None) else {
            return;
        };
        for (class, buttons) in [(CLASS, false), (STATUS_CLASS, false), (BUTTON_CLASS, true)] {
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(if buttons { button_proc } else { picture_proc }),
                hInstance: module.into(),
                lpszClassName: class,
                ..Default::default()
            });
        }
    }
}

unsafe extern "system" fn picture_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        // SAFETY: the parameters are those Windows passed in.
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

/// The buttons on the screen and what the mouse does with them. One overlay thread, one set
/// of buttons.
#[derive(Default)]
struct Clicks {
    areas: Vec<(Button, Rect)>,
    hot: Option<Button>,
    pressed: Option<Button>,
    clicked: Option<Button>,
}

impl Clicks {
    fn at(&self, x: i32, y: i32) -> Option<Button> {
        self.areas
            .iter()
            .find(|(_, r)| x >= r.left && x < r.right && y >= r.top && y < r.bottom)
            .map(|(b, _)| *b)
    }
}

thread_local! {
    static CLICKS: RefCell<Clicks> = RefCell::default();
}

/// A message that another program posted to the window instead of a mouse. Input from
/// `SendInput` is a different thing and is judged by the caller: remote-control software and
/// assistive tools use it for a person.
fn posted_message() -> bool {
    let mut source = INPUT_MESSAGE_SOURCE::default();
    // SAFETY: `source` is a valid structure for the call.
    let known = unsafe { GetCurrentInputMessageSource(&mut source) }.is_ok();
    known && source.originId == IMO_UNAVAILABLE
}

unsafe extern "system" fn button_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let point = || {
        let (x, y) = (lparam.0 as i16 as i32, (lparam.0 >> 16) as i16 as i32);
        let mut corner = POINT { x, y };
        // SAFETY: `corner` is a valid point, `hwnd` the window of this message.
        unsafe {
            let _ = windows::Win32::Graphics::Gdi::ClientToScreen(hwnd, &mut corner);
        }
        (corner.x, corner.y)
    };
    match msg {
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_SETCURSOR => {
            // SAFETY: a system cursor; it is shared and never destroyed.
            unsafe {
                if let Ok(hand) = LoadCursorW(None, IDC_HAND) {
                    SetCursor(hand);
                }
            }
            LRESULT(1)
        }
        WM_MOUSEMOVE => {
            let (x, y) = point();
            CLICKS.with_borrow_mut(|c| c.hot = c.at(x, y));
            let mut track = TRACKMOUSEEVENT {
                cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: hwnd,
                dwHoverTime: 0,
            };
            // SAFETY: `track` is filled in for this window.
            unsafe {
                let _ = TrackMouseEvent(&mut track);
            }
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            CLICKS.with_borrow_mut(|c| {
                c.hot = None;
                c.pressed = None;
            });
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let (x, y) = point();
            let posted = posted_message();
            CLICKS.with_borrow_mut(|c| c.pressed = c.at(x, y).filter(|_| !posted));
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let (x, y) = point();
            let posted = posted_message();
            CLICKS.with_borrow_mut(|c| {
                let released = c.at(x, y).filter(|_| !posted);
                if released.is_some() && released == c.pressed {
                    c.clicked = released;
                }
                c.pressed = None;
            });
            LRESULT(0)
        }
        // SAFETY: the parameters are those Windows passed in.
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

/// All windows of the overlay.
pub(super) struct Windows {
    layers: BTreeMap<Part, Layer>,
    buttons: Option<Layer>,
    /// Stay visible for screen recorders and screen sharing.
    recordable: bool,
    /// Hidden for a moment, because a screenshot is taken that would show them.
    held_back: bool,
}

impl Windows {
    pub fn new(recordable: bool) -> Self {
        Self {
            layers: BTreeMap::new(),
            buttons: None,
            recordable,
            held_back: false,
        }
    }

    /// True when the setting is new. The windows are gone then: the next pictures make new
    /// ones that follow it.
    pub fn set_recordable(&mut self, recordable: bool) -> bool {
        let new = self.recordable != recordable;
        if new {
            self.recordable = recordable;
            self.release();
        }
        new
    }

    /// Whether a screenshot taken now would show a part of the overlay.
    pub fn visible_to_capture(&self) -> bool {
        self.layers.values().any(|l| l.wanted && !l.excluded)
    }

    /// Hide everything for a screenshot, or bring it back.
    pub fn hold_back(&mut self, held_back: bool) {
        if self.held_back == held_back {
            return;
        }
        self.held_back = held_back;
        let parts: Vec<Part> = self.layers.keys().copied().collect();
        for part in parts {
            self.apply(part);
        }
    }

    pub fn held_back(&self) -> bool {
        self.held_back
    }

    /// Where the overlay is on the screen now.
    pub fn covered(&self) -> Vec<Rect> {
        self.layers
            .values()
            .filter(|l| l.shown)
            .map(Layer::rect)
            .collect()
    }

    /// Give up the windows and their memory; the next picture makes new ones.
    pub fn release(&mut self) {
        self.layers.clear();
        self.buttons = None;
    }

    /// Bring what is visible back on top: a program may have put a window over it.
    pub fn raise(&mut self) {
        let mut below = None;
        for layer in self.layers.values().rev().filter(|l| l.shown) {
            layer.raise(below);
            below = Some(layer.hwnd);
        }
    }

    /// How many status pills of other servers are on the screen now.
    pub fn other_pills(&self) -> u32 {
        let own = self.layers.get(&Part::Status).map(|l| l.hwnd);
        let mut count = 0;
        let mut last = HWND::default();
        // SAFETY: plain window enumeration; a window that goes away ends the loop early.
        unsafe {
            while let Ok(found) = FindWindowExW(HWND::default(), last, STATUS_CLASS, PCWSTR::null())
            {
                if Some(found) != own && IsWindowVisible(found).as_bool() {
                    count += 1;
                }
                last = found;
                if count >= 8 {
                    break;
                }
            }
        }
        count
    }

    /// Make the buttons of the pill clickable. A window of their own lies over them, all but
    /// invisible: the pill itself, with its wide soft shadow, stays click-through.
    pub fn set_buttons(&mut self, areas: &[(Button, Rect)]) {
        CLICKS.with_borrow_mut(|c| {
            if c.areas != areas {
                c.areas = areas.to_vec();
                if areas.is_empty() {
                    *c = Clicks::default();
                }
            }
        });
        let Some(first) = areas.first() else {
            if let Some(layer) = &mut self.buttons {
                layer.set_visible(false, None);
            }
            return;
        };
        let all = areas.iter().fold(first.1, |a, (_, r)| {
            Rect::new(
                a.left.min(r.left),
                a.top.min(r.top),
                a.right.max(r.right),
                a.bottom.max(r.bottom),
            )
        });
        if self.buttons.is_none() {
            self.buttons = Layer::new(BUTTON_CLASS, BUTTON_TITLE, false);
        }
        let Some(layer) = &mut self.buttons else {
            return;
        };
        if layer.shown && layer.rect() == all {
            return;
        }
        let (w, h) = (all.width() as usize, all.height() as usize);
        let Some((bytes, _)) = layer.pixels.room(w, h) else {
            return;
        };
        // The weakest alpha that still counts as "there" when Windows looks for the window
        // under the mouse.
        bytes.as_chunks_mut::<4>().0.fill([0, 0, 0, 1]);
        layer.size = SIZE {
            cx: w as i32,
            cy: h as i32,
        };
        layer.at = POINT {
            x: all.left,
            y: all.top,
        };
        layer.alpha = 255;
        if layer.update() {
            if !layer.excluded {
                layer.exclude();
            }
            layer.set_visible(true, None);
        }
    }

    /// The button under the mouse.
    pub fn hot_button(&self) -> Option<Button> {
        CLICKS.with_borrow(|c| c.hot)
    }

    /// The button that was clicked since the last call.
    pub fn take_click(&self) -> Option<Button> {
        CLICKS.with_borrow_mut(|c| c.clicked.take())
    }

    /// Bring a window into the state it should have.
    fn apply(&mut self, part: Part) {
        let below = self
            .layers
            .range(part..)
            .skip(1)
            .find(|(_, l)| l.shown)
            .map(|(_, l)| l.hwnd);
        let held_back = self.held_back;
        if let Some(layer) = self.layers.get_mut(&part) {
            let visible = layer.wanted && !(held_back && !layer.excluded);
            layer.set_visible(visible, below);
        }
    }
}

fn alpha_byte(alpha: f32) -> u8 {
    (alpha.clamp(0.0, 1.0) * 255.0).round() as u8
}

impl Surfaces for Windows {
    fn show(&mut self, part: Part, canvas: &Canvas, x: i32, y: i32, alpha: f32) {
        if canvas.width() == 0 || canvas.height() == 0 {
            self.hide(part);
            return;
        }
        let layer = match self.layers.entry(part) {
            Entry::Occupied(known) => known.into_mut(),
            Entry::Vacant(free) => {
                let class = if part == Part::Status {
                    STATUS_CLASS
                } else {
                    CLASS
                };
                let Some(layer) = Layer::new(class, PCWSTR::null(), true) else {
                    return;
                };
                free.insert(layer)
            }
        };
        let Some((bytes, stride)) = layer.pixels.room(canvas.width(), canvas.height()) else {
            return;
        };
        canvas.write_bgra(bytes, stride);
        layer.size = SIZE {
            cx: canvas.width() as i32,
            cy: canvas.height() as i32,
        };
        layer.at = POINT { x, y };
        layer.alpha = alpha_byte(alpha);
        if !layer.update() {
            return;
        }
        if !self.recordable && !layer.excluded {
            layer.exclude();
        }
        layer.wanted = true;
        self.apply(part);
    }

    fn place(&mut self, part: Part, x: i32, y: i32, alpha: f32) {
        if let Some(layer) = self.layers.get_mut(&part) {
            layer.at = POINT { x, y };
            layer.alpha = alpha_byte(alpha);
            layer.update();
        }
    }

    fn hide(&mut self, part: Part) {
        if let Some(layer) = self.layers.get_mut(&part) {
            layer.wanted = false;
        }
        self.apply(part);
    }
}
