use std::time::{Duration, Instant};

use parking_lot::Mutex;

use uuid::Uuid;
use winuse_common::{
    CaptureConfig, CaptureTimingMs, ElementNode, IsolationMode, ObservationResult, Rect,
    UtcTimestamp, WinUseError, WinUseResult, WindowInfo,
};
use winuse_security::{redact_image_regions, PolicyEngine};

use image::RgbImage;

use crate::capture::{
    capture_behind, capture_place, capture_screen_or_window, encode_image, enlarge, shrink,
    RawCapture,
};
use crate::dpi::{floating_popups, get_foreground_window_info, get_window_info, window_from_point};
use crate::hidden::Hidden;
use crate::ocr::{letters_of, read_text, run_winrt_ocr_bgra, OcrOutcome, TextLine};
use crate::som::draw_som_overlay;
use crate::uia::{
    start_collecting, uia_ask_password_fields, uia_last_password_field_answer, PasswordFieldAnswer,
    PasswordFields, PasswordQuery, UiaCollectRequest,
};

/// Longest wait for the password-field query that precedes a post-action screenshot.
const FAST_VISUAL_PASSWORD_QUERY_MS: u64 = 400;
/// How long the password-field rectangles of an earlier query stay usable when a later query
/// of the same window fails.
const PASSWORD_RECT_MEMO_TTL: Duration = Duration::from_secs(60);

/// Password-field rectangles (screen coordinates) last seen in one top-level window.
struct PasswordRectMemo {
    hwnd: isize,
    seen_at: Instant,
    rects: Vec<Rect>,
}

/// The latest windows, the newest last.
static LAST_PASSWORD_RECTS: Mutex<Vec<PasswordRectMemo>> = Mutex::new(Vec::new());
const WINDOWS_REMEMBERED: usize = 4;

fn remember_password_rects(memo: &Mutex<Vec<PasswordRectMemo>>, hwnd: isize, rects: &[Rect]) {
    if hwnd != 0 {
        let seen = PasswordRectMemo {
            hwnd,
            seen_at: Instant::now(),
            rects: rects.to_vec(),
        };
        remember(memo, seen);
    }
}

fn remember(memo: &Mutex<Vec<PasswordRectMemo>>, seen: PasswordRectMemo) {
    let mut windows = memo.lock();
    windows.retain(|m| m.hwnd != seen.hwnd);
    if windows.len() >= WINDOWS_REMEMBERED {
        windows.remove(0);
    }
    windows.push(seen);
}

/// The password fields of a window as far as they are known now: those that it has told of and,
/// when that was not everything, those that were known before. A field that is not told of may be
/// in the part of the window that has not answered.
fn with_those_known_before(
    memo: &Mutex<Vec<PasswordRectMemo>>,
    hwnd: isize,
    told: PasswordFields,
) -> Vec<Rect> {
    let mut rects = told.rects;
    if !told.complete {
        let memo = memo.lock();
        let before = memo.iter().find(|m| hwnd != 0 && m.hwnd == hwnd);
        for rect in before.iter().flat_map(|m| &m.rects) {
            if !rects.contains(rect) {
                rects.push(*rect);
            }
        }
    }
    rects
}

/// How long a post-action screenshot waits for the live password-field query of a window.
///
/// Normally the whole budget. When the last query of the same window used up the budget or
/// came close to it (a large accessibility tree), waiting again would probably cost the action
/// the whole budget and still end without a live answer. Such a window is not waited for: its
/// new query runs on in the background, and the screenshot masks what the last finished query
/// found. "Close" is three quarters of the budget, so that a window whose queries take about
/// as long as the budget does not alternate between the two cases.
fn password_query_wait_ms(last_answer: Option<&PasswordFieldAnswer>) -> u64 {
    let slow = Duration::from_millis(FAST_VISUAL_PASSWORD_QUERY_MS * 3 / 4);
    match last_answer {
        Some(answer)
            if answer.took > slow && answer.finished_at.elapsed() <= PASSWORD_RECT_MEMO_TTL =>
        {
            0
        }
        _ => FAST_VISUAL_PASSWORD_QUERY_MS,
    }
}

/// Password fields to mask in a post-action screenshot of window `hwnd`.
///
/// `query` is the result of the live UI Automation query. When it succeeded, its answer is
/// used and remembered, and with it what was known before when a part of the window has not told
/// of everything. When the answer is unknown (not finished in time, an earlier query
/// still running, UI Automation failed), the rectangles last seen in the same window are
/// masked instead, if they are at most `PASSWORD_RECT_MEMO_TTL` old: a field that was known a
/// moment ago must not show up unmasked because one query was slow. They come from a full
/// observation, from an earlier screenshot, or from `late_answer`: the last query that
/// finished after its screenshot had stopped waiting for it. With nothing usable the result is
/// empty, which is also what a full observation gets when UI Automation does not answer in time.
fn password_rects_for_fast_visual(
    memo: &Mutex<Vec<PasswordRectMemo>>,
    hwnd: isize,
    query: Result<PasswordFields, String>,
    late_answer: Option<PasswordFieldAnswer>,
) -> Vec<Rect> {
    match query {
        Ok(fields) => {
            let rects = with_those_known_before(memo, hwnd, fields);
            remember_password_rects(memo, hwnd, &rects);
            rects
        }
        Err(reason) => {
            if let Some(answer) = late_answer.filter(|a| hwnd != 0 && a.hwnd == hwnd) {
                let known = memo
                    .lock()
                    .iter()
                    .find(|m| m.hwnd == hwnd)
                    .map(|m| m.seen_at);
                if known.is_none_or(|seen_at| answer.finished_at > seen_at) {
                    let rects = with_those_known_before(memo, hwnd, answer.fields);
                    remember(
                        memo,
                        PasswordRectMemo {
                            hwnd,
                            seen_at: answer.finished_at,
                            rects,
                        },
                    );
                }
            }
            let remembered = memo
                .lock()
                .iter()
                .find(|m| {
                    hwnd != 0 && m.hwnd == hwnd && m.seen_at.elapsed() <= PASSWORD_RECT_MEMO_TTL
                })
                .map(|m| m.rects.clone())
                .unwrap_or_default();
            tracing::debug!(
                "no live password-field answer for the post-action screenshot ({reason}); masking {} remembered field(s)",
                remembered.len()
            );
            remembered
        }
    }
}

/// `rects` (screen coordinates) relative to the origin of a capture.
fn relative_to_capture(rects: &[Rect], capture_rect: Rect) -> Vec<Rect> {
    rects
        .iter()
        .map(|r| {
            Rect::new(
                r.left - capture_rect.left,
                r.top - capture_rect.top,
                r.right - capture_rect.left,
                r.bottom - capture_rect.top,
            )
        })
        .collect()
}

#[derive(Debug, Clone)]
pub struct ObserveParams {
    pub hwnd: Option<isize>,
    /// Look at this window itself and not at the screen: others may lie over it.
    pub behind: bool,
    pub monitor_index: i32,
    pub include_som: bool,
    pub include_ocr: Option<bool>,
    pub draw_grid: bool,
    pub mode: IsolationMode,
}

impl Default for ObserveParams {
    fn default() -> Self {
        Self {
            hwnd: None,
            behind: false,
            monitor_index: 0,
            include_som: true,
            include_ocr: None,
            draw_grid: false,
            mode: IsolationMode::Host,
        }
    }
}

/// Whether an observation runs offline OCR. An explicit `include_ocr` always wins. When the
/// caller leaves it out, OCR runs only as a fallback: the fallback must be enabled and UI
/// Automation must have found fewer than `ocr_min_uia_elements` elements that tell something
/// (`told` in [`UiaCollectResponse`]). The tool schema describes exactly this rule to the model.
pub fn should_run_ocr(include_ocr: Option<bool>, cfg: &CaptureConfig, told: usize) -> bool {
    match include_ocr {
        Some(flag) => flag,
        None => cfg.enable_ocr_fallback && told < cfg.ocr_min_uia_elements,
    }
}

/// Whether a control belongs to the frame of a window: its title bar, its menus and its scroll
/// bars. Windows tells those of every program, also of one that says nothing about what is in
/// the window.
pub fn is_of_the_frame(control: &ElementNode) -> bool {
    control.control_type == "MenuItem"
        || is_in_the_title_bar(control)
        || is_of_a_scroll_bar(control)
}

/// The buttons that Windows draws into a title bar.
pub fn is_in_the_title_bar(control: &ElementNode) -> bool {
    const IDS: [&str; 3] = ["Minimize-Restore", "Maximize-Restore", "Close"];
    control.control_type == "Button" && IDS.contains(&control.automation_id.as_str())
}

/// The parts of a scroll bar of Windows. They have names, "Line up" and "Page down", and no
/// class, which a button of the program has.
pub fn is_of_a_scroll_bar(control: &ElementNode) -> bool {
    const IDS: [&str; 4] = ["UpButton", "DownButton", "UpPageButton", "DownPageButton"];
    control.control_type == "Button"
        && control.class_name.is_empty()
        && IDS.contains(&control.automation_id.as_str())
}

/// Whether a text that was read is known without that: the control it stands in says it, or it is
/// the title of the window in its title bar.
fn is_known(read: &ElementNode, controls: &[ElementNode], title: &str) -> bool {
    let letters = |text: &str| letters_of(text, true).into_iter().collect::<String>();
    let (text, (x, y)) = (letters(&read.name), read.rect.center());
    let says = |said: &str| letters(said).contains(&text);
    let has_text = |said: &str| !said.trim().is_empty();
    // One with room for a line or two has nothing in it but what it says. What was read there is
    // the same with other letters.
    let is_small = |el: &ElementNode| {
        let kind = el.control_type.as_str();
        !matches!(kind, "Document" | "ListItem" | "DataItem" | "TreeItem")
            && el.rect.height() < 4 * read.rect.height()
    };
    let mut there = controls.iter().filter(|el| el.rect.contains(x, y));
    let is_in_the_title = || {
        let mut buttons = controls.iter().filter(|el| is_in_the_title_bar(el));
        buttons.any(|button| (button.rect.top..button.rect.bottom).contains(&y))
    };
    there.any(|el| {
        let columns = el.cells.iter().map(|cell| &cell.text);
        let mut told = [&el.name].into_iter().chain(&el.value).chain(columns);
        told.clone().any(|text| says(text)) || (is_small(el) && told.any(|text| has_text(text)))
    }) || (says(title) && is_in_the_title())
}

/// Programs whose windows told UI Automation next to nothing the last time, so that text
/// recognition had to help. For them it starts at once instead of after the search for controls.
static NEEDS_OCR: Mutex<Vec<u32>> = Mutex::new(Vec::new());

fn needed_ocr_before(pid: u32) -> bool {
    NEEDS_OCR.lock().contains(&pid)
}

fn remember_ocr_need(pid: u32, needed: bool) {
    const MOST: usize = 16;
    let mut known = NEEDS_OCR.lock();
    known.retain(|p| *p != pid);
    if needed && pid != 0 {
        if known.len() >= MOST {
            known.remove(0);
        }
        known.push(pid);
    }
}

/// The part of a picture in which text is read. When the caller asked for it: everything.
/// When it is only the fallback for a program that UI Automation cannot see into: the window
/// of that program with what floats above it.
fn ocr_area(asked_for: bool, capture_rect: Rect, window: Option<Rect>, popups: &[Rect]) -> Rect {
    let Some(window) = window.filter(|w| !asked_for && w.intersects(&capture_rect)) else {
        return capture_rect;
    };
    popups.iter().fold(window, |all, p| all.union(*p))
}

/// A captured picture that is made ready for the model: scaled down, with a black box over
/// everything that must not be seen.
struct Picture {
    image: RgbImage,
    scale_x: f64,
    scale_y: f64,
    capture_rect: Rect,
}

impl Picture {
    fn of(raw: &RawCapture, max_edge: u32) -> Self {
        Self::from(raw, shrink(&raw.bgra, raw.width, raw.height, max_edge))
    }

    /// A small part of the screen, enlarged.
    fn large(raw: &RawCapture, max_edge: u32) -> Self {
        Self::from(raw, enlarge(&raw.bgra, raw.width, raw.height, max_edge))
    }

    fn from(raw: &RawCapture, (image, scale_x, scale_y): (RgbImage, f64, f64)) -> Self {
        Self {
            image,
            scale_x,
            scale_y,
            capture_rect: raw.capture_rect,
        }
    }

    /// Black out `rects` (screen coordinates); the number of boxes. A pixel of the scaled
    /// picture mixes the pixels around it, so every box is two pixels wider on each side than
    /// the place itself: nothing of it shines through at the border.
    fn black_out(&mut self, rects: &[Rect]) -> usize {
        let boxes: Vec<Rect> = rects
            .iter()
            .filter(|r| r.intersects(&self.capture_rect))
            .map(|r| {
                let x = |v: i32| f64::from(v - self.capture_rect.left) / self.scale_x;
                let y = |v: i32| f64::from(v - self.capture_rect.top) / self.scale_y;
                Rect::new(
                    x(r.left).floor() as i32 - 2,
                    y(r.top).floor() as i32 - 2,
                    x(r.right).ceil() as i32 + 2,
                    y(r.bottom).ceil() as i32 + 2,
                )
            })
            .collect();
        redact_image_regions(&mut self.image, &boxes)
    }

    /// Where a place on the screen is in the scaled picture.
    fn place(&self, r: Rect) -> Rect {
        let x = |v: i32| (f64::from(v - self.capture_rect.left) / self.scale_x).round() as i32;
        let y = |v: i32| (f64::from(v - self.capture_rect.top) / self.scale_y).round() as i32;
        Rect::new(x(r.left), y(r.top), x(r.right), y(r.bottom))
    }
}

/// The password fields of window `hwnd` that have to be masked, from a query that was asked
/// right after the picture was taken.
fn password_rects_for(hwnd: isize, query: PasswordQuery) -> Vec<Rect> {
    let wait_ms = password_query_wait_ms(uia_last_password_field_answer(hwnd).as_ref());
    password_rects_for_fast_visual(
        &LAST_PASSWORD_RECTS,
        hwnd,
        query.wait(wait_ms),
        uia_last_password_field_answer(hwnd),
    )
}

/// What was looked at.
struct Seen<'a> {
    raw: RawCapture,
    /// What floats above the window.
    popups: Vec<(isize, Rect)>,
    hidden: Hidden<'a>,
}

/// The pixels of a window that others may lie over, with what floats above it. What must not be
/// seen is not in the picture in the first place.
fn look_behind<'a>(window: &WindowInfo, policy: &'a PolicyEngine) -> WinUseResult<Seen<'a>> {
    if policy.is_sensitive_window(window) {
        return Err(WinUseError::PolicyDenied(
            "This window is blocked or sensitive; it cannot be looked at.".into(),
        ));
    }
    let mut popups = floating_popups(window.hwnd);
    let hidden = Hidden::above(policy, &popups);
    popups.retain(|(hwnd, _)| !hidden.windows().contains(hwnd));
    Ok(Seen {
        raw: capture_behind(window.hwnd, &popups)?,
        popups,
        hidden,
    })
}

/// A full observation: the picture, the controls in it (numbered), and the text that UI
/// Automation does not know when it knows too little.
///
/// The picture is taken first. The controls, the password fields and, where it is likely to
/// be needed, the text are then looked up side by side, while the picture is scaled down.
pub fn observe_desktop(
    params: &ObserveParams,
    cfg: &CaptureConfig,
    policy: &PolicyEngine,
) -> WinUseResult<ObservationResult> {
    let total_t0 = Instant::now();

    let active_window = params
        .hwnd
        .and_then(get_window_info)
        .or_else(get_foreground_window_info);

    // Sensitive / protected windows (password managers, DeskUse's own console, OAuth
    // consent, approval dialogs) are read before the pixels are taken and again after, and
    // both readings are hidden (see `Hidden`), so BOTH OCR pixel input and UIA element output
    // are scrubbed before anything is returned to the AI.
    let root_hwnd = params
        .hwnd
        .filter(|&h| h != 0)
        .or_else(|| active_window.as_ref().map(|w| w.hwnd))
        .unwrap_or(0);
    let seen = if params.behind {
        let window = active_window.as_ref();
        look_behind(
            window.ok_or(WinUseError::WindowNotFound(root_hwnd))?,
            policy,
        )?
    } else {
        let mut hidden = Hidden::before(policy);
        if let Some(aw) = &active_window {
            hidden.check(aw);
        }
        Seen {
            raw: capture_screen_or_window(params.hwnd, params.monitor_index)?,
            popups: floating_popups(root_hwnd),
            hidden,
        }
    };
    let Seen {
        mut raw,
        popups,
        mut hidden,
    } = seen;
    let capture_rect = raw.capture_rect;
    let pid = active_window.as_ref().map_or(0, |w| w.pid);

    // On threads of their own from here: the search for controls and, because that search
    // can be cut short, a separate question about password fields.
    let collecting = start_collecting(UiaCollectRequest {
        hwnd: params.hwnd,
        popups: popups.iter().map(|(hwnd, _)| *hwnd).collect(),
        capture_rect,
        max_elements: cfg.som_max_elements,
        max_depth: cfg.uia_max_depth,
        timeout_ms: (cfg.uia_timeout_sec * 1000.0).round() as u64,
        only: None,
    });
    let password_query = uia_ask_password_fields(root_hwnd, capture_rect);
    if !params.behind {
        hidden.look_again();
    }

    // Mask sensitive window pixels in raw BGRA BEFORE running offline WinRT OCR so pairing codes
    // or credentials visible inside control console / OAuth / password-manager windows can NEVER
    // be extracted via OCR text.
    mask_bgra_regions(
        &mut raw.bgra,
        raw.width,
        raw.height,
        &relative_to_capture(&hidden.places(capture_rect), capture_rect),
    );
    let text_area = ocr_area(
        params.include_ocr == Some(true),
        capture_rect,
        active_window.as_ref().map(|w| w.rect),
        &popups.iter().map(|(_, r)| *r).collect::<Vec<_>>(),
    );
    let read_text = || {
        run_winrt_ocr_bgra(
            &raw.bgra,
            raw.width,
            raw.height,
            capture_rect,
            text_area,
            1,
            cfg.som_max_elements,
        )
    };
    let ocr_likely = should_run_ocr(params.include_ocr, cfg, 0)
        && (params.include_ocr == Some(true) || needed_ocr_before(pid));

    let t_picture = Instant::now();
    let (mut picture, uia_resp, ocr_out) = std::thread::scope(|scope| {
        let reading = ocr_likely.then(|| scope.spawn(read_text));
        let picture = Picture::of(&raw, cfg.max_image_edge);
        let controls = collecting.wait();
        let text: Option<OcrOutcome> =
            should_run_ocr(params.include_ocr, cfg, controls.told).then(|| {
                reading
                    .and_then(|reading| reading.join().ok())
                    .unwrap_or_else(read_text)
            });
        (picture, controls, text)
    });
    if params.include_ocr.is_none() {
        remember_ocr_need(pid, ocr_out.is_some());
    }

    // The search takes time: a sensitive window that opened or moved while it ran (an
    // approval dialog, for example) is in this reading, so its controls are dropped from the
    // element list like those of the windows seen earlier.
    if !params.behind {
        hidden.look_again();
    }
    let sensitive_places = hidden.places(capture_rect);

    // Password fields: what the search has seen, and what the separate question found. An
    // empty answer of a search that was cut short is not remembered.
    let mut password_rects = password_rects_for(root_hwnd, password_query);
    for rect in &uia_resp.password_rects {
        if !password_rects.contains(rect) {
            password_rects.push(*rect);
        }
    }
    if !password_rects.is_empty() {
        remember_password_rects(&LAST_PASSWORD_RECTS, root_hwnd, &password_rects);
    }

    let mut elements: Vec<ElementNode> = uia_resp.elements;
    let ocr_ms = ocr_out.as_ref().map_or(0.0, |o| o.elapsed_ms);
    let mut ocr_used = false;
    if let Some(ocr_out) = ocr_out {
        let room = cfg.som_max_elements.saturating_sub(elements.len());
        let window_at = |rect: Rect| {
            let (x, y) = rect.center();
            params
                .hwnd
                .filter(|&h| h != 0)
                .or_else(|| crate::dpi::window_from_point(x, y).map(|w| w.hwnd))
                .filter(|&h| h != 0)
                .unwrap_or(root_hwnd)
        };
        let first = elements.len() as u32 + 1;
        let title = active_window.as_ref().map_or("", |w| w.title.as_str());
        let lines: Vec<ElementNode> = ocr_out
            .elements
            .into_iter()
            // What is typed into a password field is dots, or the password.
            .filter(|el| !password_rects.iter().any(|p| p.intersects(&el.rect)))
            // As a help for what the program does not tell, it need not say again what it does.
            .filter(|el| params.include_ocr.is_some() || !is_known(el, &elements, title))
            .take(room)
            .zip(first..)
            .map(|(el, element_id)| ElementNode {
                element_id,
                hwnd: window_at(el.rect),
                ..el
            })
            .collect();
        elements.extend(lines);
        ocr_used = elements.len() >= first as usize;
    }

    // Drop any UIA/OCR element belonging to a sensitive window (or an unattributed element whose
    // center lies inside a sensitive window rect) so secrets/pairing codes never leak via SoM JSON.
    if !hidden.windows().is_empty() {
        elements.retain(|el| {
            if el.hwnd != 0 {
                !hidden.windows().contains(&el.hwnd)
            } else {
                let (cx, cy) = el.rect.center();
                !sensitive_places
                    .iter()
                    .any(|r| cx >= r.left && cx < r.right && cy >= r.top && cy < r.bottom)
            }
        });
    }

    // Everything that must not be seen goes black before anything is drawn on the picture.
    let mut black = sensitive_places;
    black.extend(password_rects);
    let redacted_regions = picture.black_out(&black);

    // Map element rects into resized screenshot coordinate space & redact PII text.
    for el in &mut elements {
        el.image_rect = picture.place(el.rect);
        el.redact(|text| policy.redact_text(text));
        if el.is_password {
            el.name = "[PASSWORD_FIELD]".to_string();
        }
    }
    if params.include_som {
        draw_som_overlay(&mut picture.image, &elements, params.draw_grid);
    }
    let redact_and_som_ms =
        (t_picture.elapsed().as_secs_f64() * 1000.0 - uia_resp.elapsed_ms.max(ocr_ms)).max(0.0);

    let t_enc = Instant::now();
    let (image_bytes, mime_type) = encode_image(&picture.image, cfg)?;
    let encode_ms = t_enc.elapsed().as_secs_f64() * 1000.0;

    Ok(ObservationResult {
        observation_id: Uuid::new_v4().to_string(),
        timestamp: UtcTimestamp::now(),
        mode: params.mode,
        target_hwnd: params.hwnd,
        active_window,
        capture_rect,
        image_width: picture.image.width(),
        image_height: picture.image.height(),
        scale_x: picture.scale_x,
        scale_y: picture.scale_y,
        mime_type,
        image_bytes,
        elements,
        redacted_regions,
        ocr_used,
        timing_ms: CaptureTimingMs {
            screenshot_ms: round2(raw.elapsed_ms),
            uia_ms: round2(uia_resp.elapsed_ms),
            ocr_ms: round2(ocr_ms),
            redact_and_som_ms: round2(redact_and_som_ms),
            encode_ms: round2(encode_ms),
            total_ms: round2(total_t0.elapsed().as_secs_f64() * 1000.0),
        },
    })
}

/// A part of the screen (screen coordinates) at its full resolution, enlarged when it is small.
/// What an observation hides is hidden here too. Coordinates in the picture lead back to the
/// screen like those of any other observation.
pub fn observe_place(
    place: Rect,
    cfg: &CaptureConfig,
    policy: &PolicyEngine,
    mode: IsolationMode,
) -> WinUseResult<ObservationResult> {
    let total_t0 = Instant::now();
    let mut hidden = Hidden::before(policy);
    let raw = capture_place(place)?;
    let (x, y) = place.center();
    let window = window_from_point(x, y);
    let at_center = window.as_ref().map_or(0, |w| w.hwnd);
    let black = everything_to_hide(&mut hidden, at_center, place);
    let mut picture = Picture::large(&raw, cfg.max_image_edge);
    let redacted_regions = picture.black_out(&black);
    let t_enc = Instant::now();
    let (image_bytes, mime_type) = encode_image(&picture.image, cfg)?;
    Ok(ObservationResult {
        observation_id: Uuid::new_v4().to_string(),
        timestamp: UtcTimestamp::now(),
        mode,
        target_hwnd: None,
        active_window: window,
        capture_rect: place,
        image_width: picture.image.width(),
        image_height: picture.image.height(),
        scale_x: picture.scale_x,
        scale_y: picture.scale_y,
        mime_type,
        image_bytes,
        elements: Vec::new(),
        redacted_regions,
        ocr_used: false,
        timing_ms: CaptureTimingMs {
            screenshot_ms: round2(raw.elapsed_ms),
            encode_ms: round2(t_enc.elapsed().as_secs_f64() * 1000.0),
            total_ms: round2(total_t0.elapsed().as_secs_f64() * 1000.0),
            ..CaptureTimingMs::default()
        },
    })
}

/// The same for a part of a window that others may lie over, `place` in the pixels of the
/// screen; the whole window without it.
pub fn observe_place_behind(
    window: &WindowInfo,
    place: Option<Rect>,
    cfg: &CaptureConfig,
    policy: &PolicyEngine,
    mode: IsolationMode,
) -> WinUseResult<ObservationResult> {
    let total_t0 = Instant::now();
    let raw = look_behind(window, policy)?.raw;
    let mut picture = match place {
        Some(place) => {
            let part = part_of(&raw, place).ok_or_else(|| {
                WinUseError::InvalidParams("this place is not in the window".into())
            })?;
            Picture::large(&part, cfg.max_image_edge)
        }
        None => Picture::of(&raw, cfg.max_image_edge),
    };
    let capture_rect = picture.capture_rect;
    let query = uia_ask_password_fields(window.hwnd, capture_rect);
    let redacted_regions = picture.black_out(&password_rects_for(window.hwnd, query));
    let t_enc = Instant::now();
    let (image_bytes, mime_type) = encode_image(&picture.image, cfg)?;
    Ok(ObservationResult {
        observation_id: Uuid::new_v4().to_string(),
        timestamp: UtcTimestamp::now(),
        mode,
        target_hwnd: Some(window.hwnd),
        active_window: Some(window.clone()),
        capture_rect,
        image_width: picture.image.width(),
        image_height: picture.image.height(),
        scale_x: picture.scale_x,
        scale_y: picture.scale_y,
        mime_type,
        image_bytes,
        elements: Vec::new(),
        redacted_regions,
        ocr_used: false,
        timing_ms: CaptureTimingMs {
            screenshot_ms: round2(raw.elapsed_ms),
            encode_ms: round2(t_enc.elapsed().as_secs_f64() * 1000.0),
            total_ms: round2(total_t0.elapsed().as_secs_f64() * 1000.0),
            ..CaptureTimingMs::default()
        },
    })
}

/// The part of a picture that shows `place` (screen coordinates).
fn part_of(raw: &RawCapture, place: Rect) -> Option<RawCapture> {
    let place = place.intersection(raw.capture_rect)?;
    let (left, top) = (
        (place.left - raw.capture_rect.left) as usize,
        (place.top - raw.capture_rect.top) as usize,
    );
    let (width, height) = (place.width() as usize, place.height() as usize);
    let line = raw.width as usize * 4;
    let lines = raw.bgra.chunks_exact(line).skip(top).take(height);
    let bgra = lines
        .flat_map(|line| &line[left * 4..(left + width) * 4])
        .copied()
        .collect();
    Some(RawCapture {
        bgra,
        width: width as u32,
        height: height as u32,
        capture_rect: place,
        elapsed_ms: raw.elapsed_ms,
    })
}

/// The text in a window that others may lie over, read from its pixels.
pub fn read_behind(window: &WindowInfo, policy: &PolicyEngine) -> WinUseResult<Vec<TextLine>> {
    let mut raw = look_behind(window, policy)?.raw;
    let place = raw.capture_rect;
    let query = uia_ask_password_fields(window.hwnd, place);
    let black = password_rects_for(window.hwnd, query);
    mask_bgra_regions(
        &mut raw.bgra,
        raw.width,
        raw.height,
        &relative_to_capture(&black, place),
    );
    let mut lines = read_text(&raw.bgra, raw.width, raw.height, place, place);
    lines.retain(|line| !black.iter().any(|h| h.intersects(&line.rect)));
    Ok(lines)
}

/// The text in a part of the screen, read from its pixels: for programs that UI Automation
/// cannot see into. What an observation hides is left out.
pub fn read_place(place: Rect, hwnd: isize, policy: &PolicyEngine) -> WinUseResult<Vec<TextLine>> {
    let mut hidden = Hidden::before(policy);
    let mut raw = capture_place(place)?;
    let black = everything_to_hide(&mut hidden, hwnd, place);
    mask_bgra_regions(
        &mut raw.bgra,
        raw.width,
        raw.height,
        &relative_to_capture(&black, place),
    );
    let mut lines = read_text(&raw.bgra, raw.width, raw.height, raw.capture_rect, place);
    lines.retain(|line| !black.iter().any(|h| h.intersects(&line.rect)));
    Ok(lines)
}

/// For a picture of a part of the screen that was just taken: the sensitive windows, and the
/// password fields of window `hwnd` and of the one in front, which need not be the same.
fn everything_to_hide(hidden: &mut Hidden, hwnd: isize, place: Rect) -> Vec<Rect> {
    hidden.look_again();
    let mut black = hidden.places(place);
    let front = get_foreground_window_info().map_or(0, |w| w.hwnd);
    let mut windows = vec![hwnd, front];
    windows.dedup();
    for window in windows {
        // One at a time: only one such question can be on its way.
        let query = uia_ask_password_fields(window, place);
        black.extend(password_rects_for(window, query));
    }
    black
}

/// Only the picture, for the answer to an action: the screen including popups and dropdowns,
/// with sensitive windows and the password fields of the target (or foreground) window blacked
/// out. The password fields come from one bounded UI Automation query that is answered while
/// the picture is scaled down, instead of from a search for all controls.
pub fn observe_fast_visual(
    hwnd: Option<isize>,
    monitor_index: i32,
    draw_grid: bool,
    cfg: &CaptureConfig,
    policy: &PolicyEngine,
    mode: IsolationMode,
) -> WinUseResult<ObservationResult> {
    let total_t0 = Instant::now();
    let active_window = hwnd
        .and_then(get_window_info)
        .or_else(get_foreground_window_info);

    // Sensitive windows are read before the pixels are taken and again after; both readings
    // are masked.
    let mut hidden = Hidden::before(policy);
    if let Some(aw) = &active_window {
        hidden.check(aw);
    }

    let raw = capture_screen_or_window(hwnd, monitor_index)?;
    let capture_rect = raw.capture_rect;
    // Same scope as a full observation: the captured window, else the foreground window.
    let root_hwnd = active_window.as_ref().map(|w| w.hwnd).unwrap_or(0);
    let password_query = uia_ask_password_fields(root_hwnd, capture_rect);

    let t_redact = Instant::now();
    hidden.look_again();
    let mut picture = Picture::of(&raw, cfg.max_image_edge);
    let mut black = hidden.places(capture_rect);
    black.extend(password_rects_for(root_hwnd, password_query));
    let redacted_regions = picture.black_out(&black);
    if draw_grid {
        draw_som_overlay(&mut picture.image, &[], true);
    }
    let redact_and_som_ms = t_redact.elapsed().as_secs_f64() * 1000.0;

    let t_enc = Instant::now();
    let (image_bytes, mime_type) = encode_image(&picture.image, cfg)?;
    let encode_ms = t_enc.elapsed().as_secs_f64() * 1000.0;

    Ok(ObservationResult {
        observation_id: Uuid::new_v4().to_string(),
        timestamp: UtcTimestamp::now(),
        mode,
        target_hwnd: hwnd,
        active_window,
        capture_rect,
        image_width: picture.image.width(),
        image_height: picture.image.height(),
        scale_x: picture.scale_x,
        scale_y: picture.scale_y,
        mime_type,
        image_bytes,
        elements: Vec::new(),
        redacted_regions,
        ocr_used: false,
        timing_ms: CaptureTimingMs {
            screenshot_ms: round2(raw.elapsed_ms),
            uia_ms: 0.0,
            ocr_ms: 0.0,
            redact_and_som_ms: round2(redact_and_som_ms),
            encode_ms: round2(encode_ms),
            total_ms: round2(total_t0.elapsed().as_secs_f64() * 1000.0),
        },
    })
}

fn mask_bgra_regions(bgra: &mut [u8], width: u32, height: u32, regions: &[Rect]) {
    let w = width as i32;
    let h = height as i32;
    let stride = (width as usize) * 4;
    for r in regions {
        let x0 = r.left.clamp(0, w);
        let y0 = r.top.clamp(0, h);
        let x1 = r.right.clamp(0, w);
        let y1 = r.bottom.clamp(0, h);
        if x1 <= x0 || y1 <= y0 {
            continue;
        }
        for y in y0..y1 {
            let row_start = (y as usize) * stride;
            for x in x0..x1 {
                let idx = row_start + (x as usize) * 4;
                if idx + 3 < bgra.len() {
                    bgra[idx] = 0;
                    bgra[idx + 1] = 0;
                    bgra[idx + 2] = 0;
                    bgra[idx + 3] = 255;
                }
            }
        }
    }
}

#[inline]
fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use winuse_common::RowCell;

    #[test]
    fn a_picture_is_scaled_marked_and_encoded() {
        let mut picture = Picture::of(&captured(Rect::new(0, 0, 1920, 1080), [55, 40, 30]), 1440);
        assert_eq!(picture.image.width(), 1440);
        assert!((picture.scale_x - 1920.0 / 1440.0).abs() < 0.01);
        assert!((picture.scale_y - 1080.0 / 810.0).abs() < 0.01);
        assert_eq!(
            picture.place(Rect::new(400, 200, 800, 300)),
            Rect::new(300, 150, 600, 225)
        );
        let el = ElementNode {
            element_id: 42,
            name: "OK".into(),
            control_type: "Button".into(),
            image_rect: Rect::new(100, 100, 220, 140),
            ..Default::default()
        };
        draw_som_overlay(&mut picture.image, &[el], true);
        assert_ne!(
            picture.image.get_pixel(101, 120).0,
            [30, 40, 55],
            "the mark"
        );
        let (bytes, mime) = encode_image(&picture.image, &CaptureConfig::default()).unwrap();
        assert_eq!(mime, "image/jpeg");
        assert!(!bytes.is_empty());
    }

    /// A capture in one colour, given as Windows stores it: blue, green, red.
    fn captured(rect: Rect, [b, g, r]: [u8; 3]) -> RawCapture {
        let (width, height) = (rect.width() as u32, rect.height() as u32);
        RawCapture {
            bgra: [b, g, r, 0].repeat((width * height) as usize),
            width,
            height,
            capture_rect: rect,
            elapsed_ms: 0.0,
        }
    }

    #[test]
    fn text_is_read_where_the_program_is_unless_the_whole_picture_was_asked_for() {
        let screen = Rect::new(0, 0, 1920, 1080);
        let window = Rect::new(200, 100, 900, 700);
        let menu = Rect::new(850, 300, 1100, 760);
        assert_eq!(ocr_area(true, screen, Some(window), &[menu]), screen);
        assert_eq!(ocr_area(false, screen, Some(window), &[]), window);
        assert_eq!(
            ocr_area(false, screen, Some(window), &[menu]),
            Rect::new(200, 100, 1100, 760)
        );
        // The window is on another monitor, or there is none.
        let elsewhere = Rect::new(2000, 0, 2500, 400);
        assert_eq!(ocr_area(false, screen, Some(elsewhere), &[]), screen);
        assert_eq!(ocr_area(false, screen, None, &[]), screen);
    }

    #[test]
    fn a_program_that_needed_text_recognition_is_remembered_until_it_does_not() {
        let (a, b) = (4_000_001, 4_000_002);
        remember_ocr_need(a, true);
        remember_ocr_need(a, true);
        assert!(needed_ocr_before(a) && !needed_ocr_before(b));
        remember_ocr_need(a, false);
        assert!(!needed_ocr_before(a));
        remember_ocr_need(0, true);
        assert!(
            !needed_ocr_before(0),
            "an unknown process is not remembered"
        );
        for n in 0..40 {
            remember_ocr_need(5_000_000 + n, true);
        }
        assert!(NEEDS_OCR.lock().len() <= 16);
    }

    #[test]
    fn places_are_found_again_in_a_capture_that_does_not_start_at_the_origin() {
        let capture = Rect::new(1000, 200, 1800, 800);
        assert_eq!(
            relative_to_capture(&[Rect::new(900, 300, 1500, 700)], capture),
            vec![Rect::new(-100, 100, 500, 500)]
        );
    }

    /// The screenshot attached after each action masked sensitive windows only. It now masks
    /// password fields as well, exactly like a full observation: same rectangles, same fill.
    #[test]
    fn fast_visual_screenshot_masks_password_fields_and_sensitive_windows() {
        // A capture that does not start at the screen origin (second monitor / single window).
        let capture = Rect::new(1920, 100, 1920 + 800, 100 + 600);
        let password_field = Rect::new(1920 + 300, 100 + 200, 1920 + 500, 100 + 230);
        let sensitive_window = Rect::new(1920 + 600, 100 + 400, 1920 + 900, 100 + 700);
        let elsewhere = Rect::new(0, 0, 400, 300); // on another monitor

        // White everywhere; a secret in the password field, to see whether any of it shows.
        let mut raw = captured(capture, [255, 255, 255]);
        for y in 200..230 {
            for x in 300..500 {
                let at = (y * 800 + x) * 4;
                raw.bgra[at..at + 3].copy_from_slice(&[0, 0, 255]);
            }
        }
        // At full size and scaled down, where every pixel mixes its neighbours.
        for max_edge in [0, 500, 320] {
            let mut picture = Picture::of(&raw, max_edge);
            let count = picture.black_out(&[sensitive_window, elsewhere, password_field]);
            assert_eq!(
                count, 2,
                "the one on another monitor is not in this capture"
            );
            let at = |x: f64, y: f64| {
                let (x, y) = (x / picture.scale_x, y / picture.scale_y);
                picture.image.get_pixel(x as u32, y as u32).0
            };
            let dark = [14, 14, 18];
            assert_eq!(at(400.0, 215.0), dark, "inside the password field");
            assert_eq!(at(700.0, 500.0), dark, "inside the sensitive window");
            assert_eq!(at(400.0, 185.0), [255; 3], "just above the password field");
            assert_eq!(at(100.0, 100.0), [255; 3], "ordinary content stays visible");
            // The secret was pure red. The border of a black box is a darker red.
            let shows = picture
                .image
                .pixels()
                .filter(|p| p.0[0] > 225 && p.0[1] < 200)
                .count();
            assert_eq!(shows, 0, "{max_edge}: the secret shines through");
        }
    }

    /// An answer about all of a window.
    fn all(rects: Vec<Rect>) -> PasswordFields {
        PasswordFields {
            rects,
            complete: true,
        }
    }

    /// A chart next to a log-in form needed seconds to tell of itself. After a minute nobody
    /// asked for the field in the form any more either, and it was in the pictures.
    #[test]
    fn a_password_field_next_to_something_slow_stays_masked() {
        let memo: Mutex<Vec<PasswordRectMemo>> = Mutex::new(Vec::new());
        let field = Rect::new(10, 10, 110, 40);
        let other = Rect::new(10, 50, 110, 80);
        let part = |rects: &[Rect]| PasswordFields {
            rects: rects.to_vec(),
            complete: false,
        };
        let masked = |query, late| password_rects_for_fast_visual(&memo, 500, query, late);
        assert_eq!(masked(Ok(part(&[field])), None), [field]);
        // One that was known is not gone because a part of the window does not tell of it, however
        // long ago that was.
        memo.lock()[0].seen_at = Instant::now() - PASSWORD_RECT_MEMO_TTL * 3;
        assert_eq!(masked(Ok(part(&[other])), None), [other, field]);
        assert_eq!(masked(Ok(part(&[])), None), [other, field]);
        let late = PasswordFieldAnswer {
            hwnd: 500,
            fields: part(&[]),
            finished_at: Instant::now(),
            took: Duration::from_secs(3),
        };
        let unknown = || Err("has not finished".to_string());
        assert_eq!(masked(unknown(), Some(late)), [other, field]);
        // Another window has its own, and an answer about everything counts alone.
        let elsewhere = password_rects_for_fast_visual(&memo, 501, Ok(part(&[])), None);
        assert!(elsewhere.is_empty());
        assert_eq!(masked(Ok(all(vec![other])), None), [other]);
        assert_eq!(masked(unknown(), None), [other]);
    }

    #[test]
    fn password_fields_stay_masked_when_one_live_query_fails() {
        let memo: Mutex<Vec<PasswordRectMemo>> = Mutex::new(Vec::new());
        let field = Rect::new(10, 10, 110, 40);
        let timeout = || Err::<PasswordFields, String>("timed out".to_string());

        // Nothing known and the query fails: nothing to mask (same as a full observation whose
        // UI Automation walk timed out).
        assert!(password_rects_for_fast_visual(&memo, 500, timeout(), None).is_empty());

        // A successful query is used and remembered for that window.
        assert_eq!(
            password_rects_for_fast_visual(&memo, 500, Ok(all(vec![field])), None),
            vec![field]
        );
        // The next query of the same window times out: the field is still masked.
        assert_eq!(
            password_rects_for_fast_visual(&memo, 500, timeout(), None),
            vec![field]
        );
        // Another window does not inherit it.
        assert!(password_rects_for_fast_visual(&memo, 501, timeout(), None).is_empty());
        // A successful query that finds no field is authoritative and clears the memory.
        assert!(password_rects_for_fast_visual(&memo, 500, Ok(all(vec![])), None).is_empty());
        assert!(password_rects_for_fast_visual(&memo, 500, timeout(), None).is_empty());

        // Rectangles remembered from a full observation are used the same way, until they are
        // older than the limit.
        remember_password_rects(&memo, 700, &[field]);
        assert_eq!(
            password_rects_for_fast_visual(&memo, 700, timeout(), None),
            vec![field]
        );
        memo.lock().last_mut().unwrap().seen_at =
            Instant::now() - PASSWORD_RECT_MEMO_TTL - Duration::from_secs(1);
        assert!(password_rects_for_fast_visual(&memo, 700, timeout(), None).is_empty());
        // Window handle 0 (no window) never remembers anything.
        remember_password_rects(&memo, 0, &[field]);
        assert!(password_rects_for_fast_visual(&memo, 0, timeout(), None).is_empty());
    }

    /// A window whose password-field query takes longer than the budget (a large accessibility
    /// tree) must not cost every action the whole budget and still end up unmasked: its next
    /// screenshot does not wait, and masks what the query that finished in the background found.
    #[test]
    fn slow_windows_mask_from_the_last_finished_query_without_waiting_again() {
        let budget = Duration::from_millis(FAST_VISUAL_PASSWORD_QUERY_MS);
        let field = Rect::new(10, 10, 110, 40);
        let answer = |hwnd: isize, took: Duration, age: Duration| PasswordFieldAnswer {
            hwnd,
            fields: all(vec![field]),
            finished_at: Instant::now() - age,
            took,
        };
        let fresh = Duration::ZERO;

        // Nothing known, or a window that answers within the budget: wait for the live answer.
        assert_eq!(password_query_wait_ms(None), FAST_VISUAL_PASSWORD_QUERY_MS);
        let quick = answer(500, budget / 4, fresh);
        assert_eq!(
            password_query_wait_ms(Some(&quick)),
            FAST_VISUAL_PASSWORD_QUERY_MS
        );
        // The last query of this window overran, or nearly did: do not wait for the next one.
        let slow = answer(500, budget + Duration::from_millis(120), fresh);
        assert_eq!(password_query_wait_ms(Some(&slow)), 0);
        let nearly = answer(500, budget * 7 / 8, fresh);
        assert_eq!(password_query_wait_ms(Some(&nearly)), 0);
        // ... unless that was so long ago that its answer is no longer used anyway.
        let stale = answer(
            500,
            budget * 2,
            PASSWORD_RECT_MEMO_TTL + Duration::from_secs(1),
        );
        assert_eq!(
            password_query_wait_ms(Some(&stale)),
            FAST_VISUAL_PASSWORD_QUERY_MS
        );

        let unknown = || Err::<PasswordFields, String>("has not finished".to_string());
        // The answer that arrived after an earlier screenshot stopped waiting is used.
        let memo: Mutex<Vec<PasswordRectMemo>> = Mutex::new(Vec::new());
        assert_eq!(
            password_rects_for_fast_visual(&memo, 500, unknown(), Some(slow.clone())),
            vec![field]
        );
        // It is remembered like any other answer, and it is not applied to another window.
        assert_eq!(
            password_rects_for_fast_visual(&memo, 500, unknown(), None),
            vec![field]
        );
        assert!(
            password_rects_for_fast_visual(&memo, 501, unknown(), Some(slow.clone())).is_empty()
        );
        // A late answer replaces older knowledge, also when it says "no password field" ...
        let memo: Mutex<Vec<PasswordRectMemo>> = Mutex::new(Vec::new());
        remember_password_rects(&memo, 500, &[field]);
        memo.lock().last_mut().unwrap().seen_at = Instant::now() - Duration::from_secs(5);
        let mut none_found = answer(500, budget * 2, fresh);
        none_found.fields.rects.clear();
        assert!(password_rects_for_fast_visual(&memo, 500, unknown(), Some(none_found)).is_empty());
        // ... but not knowledge that is newer than itself.
        let memo: Mutex<Vec<PasswordRectMemo>> = Mutex::new(Vec::new());
        remember_password_rects(&memo, 500, &[field]);
        let mut older = answer(500, budget * 2, Duration::from_secs(5));
        older.fields.rects.clear();
        assert_eq!(
            password_rects_for_fast_visual(&memo, 500, unknown(), Some(older)),
            vec![field]
        );
        // A live answer always wins over a late one.
        assert!(password_rects_for_fast_visual(&memo, 500, Ok(all(vec![])), Some(slow)).is_empty());
    }

    /// Read-only smoke test of the live query against whatever window is in the foreground:
    /// it must come back within its time budget, with an answer or with an explicit error.
    #[test]
    fn password_field_query_returns_within_its_budget() {
        // A thread of its own: a foreground window that does not answer holds up this test only.
        let query = crate::uia::IsolatedPasswordQuery::new();
        assert_eq!(query.rects(0, Rect::new(0, 0, 10, 10), 50), Ok(all(vec![])));
        let Some(fg) = get_foreground_window_info() else {
            return;
        };
        // The first call also starts the UI Automation worker; the second one is the cost a
        // post-action screenshot normally pays.
        for label in ["first (cold worker)", "second (warm worker)"] {
            let started = Instant::now();
            let result = query.rects(fg.hwnd, fg.rect, FAST_VISUAL_PASSWORD_QUERY_MS);
            let elapsed = started.elapsed();
            assert!(
                elapsed < Duration::from_millis(FAST_VISUAL_PASSWORD_QUERY_MS + 600),
                "query took {elapsed:?}"
            );
            println!(
                "password-field query on the foreground window, {label}: {:?} in {:.1} ms",
                result.as_ref().map(|fields| fields.rects.len()),
                elapsed.as_secs_f64() * 1000.0
            );
        }
    }

    /// Reading the pixels of a small dialog gave every label and every button twice.
    #[test]
    fn text_that_is_known_is_not_given_again() {
        let at = |kind: &str, name: &str, at: [i32; 4]| ElementNode {
            control_type: kind.into(),
            name: name.into(),
            rect: Rect::new(at[0], at[1], at[2], at[3]),
            ..Default::default()
        };
        let controls = [
            ElementNode {
                automation_id: "Close".into(),
                ..at("Button", "Close", [300, 0, 340, 30])
            },
            at("Button", "Cancel", [0, 100, 100, 130]),
            ElementNode {
                value: Some("Bonn".into()),
                ..at("Edit", "", [200, 100, 300, 130])
            },
            at("Button", "Weather", [0, 200, 100, 300]),
            ElementNode {
                cells: vec![RowCell {
                    head: "Paid".into(),
                    text: "tomorrow".into(),
                }],
                ..at("DataItem", "Row 3", [200, 200, 300, 220])
            },
            at("Button", "", [0, 400, 100, 430]),
        ];
        let known = |text: &str, x: i32, y: i32| {
            let line = at("OcrText", text, [x, y, x + 60, y + 12]);
            is_known(&line, &controls, "Orders - Mail")
        };
        assert!(known("CanceI", 20, 110) && known("Bonn", 210, 110));
        assert!(
            known("C\u{98de}c", 20, 110),
            "nothing else is in this button"
        );
        assert!(!known("Cancel", 120, 110), "it stands somewhere else");
        // A tile and a row show more than their name.
        assert!(known("Weather", 20, 210) && !known("21 degrees", 20, 240));
        assert!(!known("Miller", 210, 204) && known("tomorrow", 210, 204));
        assert!(!known("Send", 20, 410), "the button does not say so");
        assert!(known("Orders", 30, 10) && !known("Reply", 30, 10));
        assert!(!known("Orders", 30, 60), "that is not the title bar");
    }

    #[test]
    fn ocr_runs_when_asked_or_as_fallback_for_sparse_uia_trees() {
        let cfg = CaptureConfig::default();
        assert!(cfg.enable_ocr_fallback);
        let min = cfg.ocr_min_uia_elements;
        assert!(min > 0);
        // Explicit choice always wins.
        assert!(should_run_ocr(Some(true), &cfg, 500));
        assert!(!should_run_ocr(Some(false), &cfg, 0));
        // Omitted: only when UI Automation found fewer than the threshold.
        assert!(should_run_ocr(None, &cfg, 0));
        assert!(should_run_ocr(None, &cfg, min - 1));
        assert!(!should_run_ocr(None, &cfg, min));
        // Fallback switched off: omitted means no OCR.
        let off = CaptureConfig {
            enable_ocr_fallback: false,
            ..Default::default()
        };
        assert!(!should_run_ocr(None, &off, 0));
        assert!(should_run_ocr(Some(true), &off, 0));
    }
}
