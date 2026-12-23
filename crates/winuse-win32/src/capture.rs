use std::io::Cursor;
use std::time::Instant;

use fast_image_resize::images::{Image as FirImage, ImageRef as FirImageRef};
use fast_image_resize::{FilterType, PixelType, ResizeAlg, ResizeOptions, Resizer};
use image::{ImageFormat, RgbImage};
use jpeg_encoder::{ColorType, Encoder, SamplingFactor};
use winuse_common::{CaptureConfig, Rect, WinUseError, WinUseResult};

#[cfg(windows)]
use windows::Win32::Foundation::{HANDLE, HWND, RECT};
#[cfg(windows)]
use windows::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject,
    GdiFlush, GetDC, GetDIBits, ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
    DIB_RGB_COLORS, SRCCOPY,
};
#[cfg(windows)]
use windows::Win32::Storage::Xps::{PrintWindow, PRINT_WINDOW_FLAGS};
#[cfg(windows)]
use windows::Win32::UI::WindowsAndMessaging::GetWindowRect;

use crate::dpi::{
    get_window_info, init_dpi_awareness, is_window_occluded, list_monitors,
    union_process_visible_rect, virtual_screen_rect,
};
#[cfg(windows)]
use crate::dpi::{is_window_answering, windows_inside, windows_of_silent_threads};

pub struct RawCapture {
    /// Four bytes per pixel (blue, green, red, unused), lines without padding.
    pub bgra: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub capture_rect: Rect,
    pub elapsed_ms: f64,
}

/// Pixels of a monitor (`monitor_index`, or all of them for a negative one) or of a window.
/// For a visible window the picture is taken from the screen, over the union of the window and
/// the floating popups and dropdowns of its process (search results, context menus), so that a
/// popup with a window of its own is never missing.
pub fn capture_screen_or_window(
    target_hwnd: Option<isize>,
    monitor_index: i32,
) -> WinUseResult<RawCapture> {
    init_dpi_awareness();
    let t0 = Instant::now();
    // The AI must not see its own pointer and status pill.
    #[cfg(windows)]
    let _aside = crate::overlay::step_aside();

    if let Some(hwnd_val) = target_hwnd {
        let win = get_window_info(hwnd_val).ok_or(WinUseError::WindowNotFound(hwnd_val))?;
        if !win.rect.is_valid() {
            return Err(WinUseError::WindowNotFound(hwnd_val));
        }
        if win.is_visible && !win.is_minimized {
            if !is_window_occluded(hwnd_val, win.rect, win.pid) {
                let capture_rect = union_process_visible_rect(hwnd_val).unwrap_or(win.rect);
                if let Ok(raw) = capture_region(capture_rect, t0) {
                    return Ok(raw);
                }
            } else if let Ok(raw) = capture_hwnd_print_window(hwnd_val, win.rect, t0) {
                // Target window is occluded by another app -> capture it cleanly off-screen via PrintWindow.
                return Ok(raw);
            }
        }
        if let Ok(raw) = capture_hwnd_print_window(hwnd_val, win.rect, t0) {
            return Ok(raw);
        }
        return capture_region(win.rect, t0);
    }

    let rect = if monitor_index < 0 {
        virtual_screen_rect()
    } else {
        let monitors = list_monitors();
        monitors
            .get(monitor_index as usize)
            .or_else(|| monitors.first())
            .map(|m| m.rect)
            .unwrap_or_else(virtual_screen_rect)
    };

    capture_region(rect, t0)
}

/// The pixels of `rect` in screen coordinates: from the duplicated desktop when that is open,
/// else with GDI.
#[cfg(windows)]
fn capture_region(rect: Rect, t0: Instant) -> WinUseResult<RawCapture> {
    let bgra = crate::duplication::grab(rect)
        .or_else(|| copy_with_gdi(rect))
        .ok_or_else(|| {
            WinUseError::Internal(
                "Windows gave no picture of the screen (it is locked, the window of the Remote Desktop client is minimized, or this session has no interactive desktop)"
                    .into(),
            )
        })?;
    Ok(RawCapture {
        bgra,
        width: rect.width() as u32,
        height: rect.height() as u32,
        capture_rect: rect,
        elapsed_ms: t0.elapsed().as_secs_f64() * 1000.0,
    })
}

/// Copy `rect` of the screen with GDI, as BGRA. The desktop window manager composes layered
/// windows into the screen, so they are in the copy without `CAPTUREBLT`, which costs as much
/// again and makes the mouse pointer flicker.
#[cfg(windows)]
pub(crate) fn copy_with_gdi(rect: Rect) -> Option<Vec<u8>> {
    if !rect.is_valid() {
        return None;
    }
    let (w, h) = (rect.width(), rect.height());
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h, // top-down
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    // SAFETY: every object is checked before it is used and freed afterwards; the bitmap
    // holds `w` x `h` pixels of four bytes and lives until they are copied.
    unsafe {
        let screen = GetDC(HWND::default());
        if screen.is_invalid() {
            return None;
        }
        let memory = CreateCompatibleDC(screen);
        let mut bits = std::ptr::null_mut();
        let bitmap = CreateDIBSection(
            screen,
            &info,
            DIB_RGB_COLORS,
            &mut bits,
            HANDLE::default(),
            0,
        );
        let mut copy = None;
        if let Ok(bitmap) = bitmap {
            let before = SelectObject(memory, bitmap);
            let copied = BitBlt(memory, 0, 0, w, h, screen, rect.left, rect.top, SRCCOPY);
            let _ = GdiFlush();
            if copied.is_ok() && !bits.is_null() {
                let bytes = w as usize * h as usize * 4;
                copy = Some(std::slice::from_raw_parts(bits.cast::<u8>(), bytes).to_vec());
            }
            SelectObject(memory, before);
            let _ = DeleteObject(bitmap);
        }
        let _ = DeleteDC(memory);
        ReleaseDC(HWND::default(), screen);
        copy
    }
}

/// What a window and `popups` (what floats above it, topmost first) look like, taken from the
/// windows themselves and not from the screen: nothing that lies over them is in the picture,
/// and nothing around them either.
#[cfg(windows)]
pub fn capture_behind(hwnd: isize, popups: &[(isize, Rect)]) -> WinUseResult<RawCapture> {
    init_dpi_awareness();
    let started = Instant::now();
    let window = get_window_info(hwnd).ok_or(WinUseError::WindowNotFound(hwnd))?;
    let main = capture_hwnd_print_window(hwnd, window.rect, started)?;
    if popups.is_empty() {
        return Ok(main);
    }
    let place = popups.iter().fold(window.rect, |all, (_, r)| all.union(*r));
    let (width, height) = (place.width() as usize, place.height() as usize);
    let mut whole = RawCapture {
        bgra: vec![0; width * height * 4],
        width: width as u32,
        height: height as u32,
        capture_rect: place,
        elapsed_ms: 0.0,
    };
    lay_over(&mut whole, &main);
    for (popup, rect) in popups.iter().rev() {
        // A menu can be gone again by now.
        if let Ok(picture) = capture_hwnd_print_window(*popup, *rect, started) {
            lay_over(&mut whole, &picture);
        }
    }
    whole.elapsed_ms = started.elapsed().as_secs_f64() * 1000.0;
    Ok(whole)
}

#[cfg(not(windows))]
pub fn capture_behind(hwnd: isize, _popups: &[(isize, Rect)]) -> WinUseResult<RawCapture> {
    Err(WinUseError::WindowNotFound(hwnd))
}

/// Put a picture of a window into a larger one, at its place. The shadow around a menu is
/// transparent where the program says so; most programs say nothing, then every pixel counts.
fn lay_over(whole: &mut RawCapture, part: &RawCapture) {
    let says = part.bgra.as_chunks::<4>().0.iter().any(|p| p[3] != 0);
    let (dx, dy) = (
        part.capture_rect.left - whole.capture_rect.left,
        part.capture_rect.top - whole.capture_rect.top,
    );
    let (wide, high) = (whole.width as i32, whole.height as i32);
    for (y, line) in part.bgra.chunks_exact(part.width as usize * 4).enumerate() {
        let y = y as i32 + dy;
        if y < 0 || y >= high {
            continue;
        }
        for (x, from) in line.as_chunks::<4>().0.iter().enumerate() {
            let x = x as i32 + dx;
            if x < 0 || x >= wide {
                continue;
            }
            let at = (y as usize * wide as usize + x as usize) * 4;
            let to = &mut whole.bgra[at..at + 4];
            let rest = if says { 255 - u16::from(from[3]) } else { 0 };
            for (to, &from) in to.iter_mut().zip(&from[..3]) {
                // The colour is multiplied with its strength already.
                *to = (u16::from(from) + u16::from(*to) * rest / 255).min(255) as u8;
            }
        }
    }
}

#[cfg(windows)]
fn capture_hwnd_print_window(
    hwnd_val: isize,
    dwm_rect: Rect,
    t0: Instant,
) -> WinUseResult<RawCapture> {
    let dst_w = dwm_rect.width().max(1) as u32;
    let dst_h = dwm_rect.height().max(1) as u32;
    let hwnd = HWND(hwnd_val as *mut std::ffi::c_void);
    // Windows asks the program to draw. One that hangs would keep this thread for ever, and so
    // would a window inside of it that has a thread of its own.
    if !is_window_answering(hwnd_val, std::time::Duration::from_millis(400)) {
        return Err(WinUseError::Timeout(
            "the program does not answer, so there is no picture of its window".into(),
        ));
    }
    if !windows_of_silent_threads(hwnd_val, &windows_inside(hwnd_val)).is_empty() {
        return Err(WinUseError::Timeout(
            "a part of the window does not answer, so there is no picture of it. Its other controls can be used by name, with 'find'"
                .into(),
        ));
    }

    unsafe {
        // PrintWindow renders from GetWindowRect(0, 0) which on Windows 10/11 includes invisible ~7-8px
        // DWM shadow borders. Render into full GetWindowRect dimensions and crop cleanly to dwm_rect
        // so screenshot coordinates match DWMWA_EXTENDED_FRAME_BOUNDS pixel-for-pixel.
        let mut full_rc = RECT::default();
        let (cap_w, cap_h, crop_x, crop_y) = if GetWindowRect(hwnd, &mut full_rc).is_ok()
            && full_rc.right > full_rc.left
            && full_rc.bottom > full_rc.top
        {
            let fw = (full_rc.right - full_rc.left) as u32;
            let fh = (full_rc.bottom - full_rc.top) as u32;
            let ox = (dwm_rect.left - full_rc.left).max(0) as u32;
            let oy = (dwm_rect.top - full_rc.top).max(0) as u32;
            if ox.saturating_add(dst_w) <= fw && oy.saturating_add(dst_h) <= fh {
                (fw, fh, ox, oy)
            } else {
                (dst_w, dst_h, 0, 0)
            }
        } else {
            (dst_w, dst_h, 0, 0)
        };

        let hdc_screen = GetDC(HWND::default());
        let hdc_mem = CreateCompatibleDC(hdc_screen);
        let hbm = CreateCompatibleBitmap(hdc_screen, cap_w as i32, cap_h as i32);
        let old = SelectObject(hdc_mem, hbm);

        // PW_RENDERFULLCONTENT = 0x2 captures DirectComposition / Electron / WinUI windows off-screen.
        let ok = PrintWindow(hwnd, hdc_mem, PRINT_WINDOW_FLAGS(2)).as_bool();
        let mut full_bgra = vec![0u8; (cap_w as usize) * (cap_h as usize) * 4];
        let mut bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: cap_w as i32,
                biHeight: -(cap_h as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let lines = if ok {
            GetDIBits(
                hdc_mem,
                hbm,
                0,
                cap_h,
                Some(full_bgra.as_mut_ptr() as *mut std::ffi::c_void),
                &mut bmi,
                DIB_RGB_COLORS,
            )
        } else {
            0
        };

        SelectObject(hdc_mem, old);
        let _ = DeleteObject(hbm);
        let _ = DeleteDC(hdc_mem);
        ReleaseDC(HWND::default(), hdc_screen);

        if lines == 0 {
            return Err(WinUseError::Internal(
                "PrintWindow returned empty frame".into(),
            ));
        }

        let bgra = if cap_w == dst_w && cap_h == dst_h && crop_x == 0 && crop_y == 0 {
            full_bgra
        } else {
            let mut cropped = vec![0u8; (dst_w as usize) * (dst_h as usize) * 4];
            let src_stride = (cap_w as usize) * 4;
            let dst_stride = (dst_w as usize) * 4;
            let x_off = (crop_x as usize) * 4;
            for row in 0..(dst_h as usize) {
                let src_start = ((crop_y as usize) + row) * src_stride + x_off;
                let dst_start = row * dst_stride;
                cropped[dst_start..dst_start + dst_stride]
                    .copy_from_slice(&full_bgra[src_start..src_start + dst_stride]);
            }
            cropped
        };

        Ok(RawCapture {
            bgra,
            width: dst_w,
            height: dst_h,
            capture_rect: dwm_rect,
            elapsed_ms: t0.elapsed().as_secs_f64() * 1000.0,
        })
    }
}

#[cfg(not(windows))]
fn capture_region(rect: Rect, t0: Instant) -> WinUseResult<RawCapture> {
    let w = rect.width().max(1) as u32;
    let h = rect.height().max(1) as u32;
    Ok(RawCapture {
        bgra: vec![0u8; (w as usize) * (h as usize) * 4],
        width: w,
        height: h,
        capture_rect: rect,
        elapsed_ms: t0.elapsed().as_secs_f64() * 1000.0,
    })
}

#[cfg(not(windows))]
fn capture_hwnd_print_window(
    _hwnd_val: isize,
    rect: Rect,
    t0: Instant,
) -> WinUseResult<RawCapture> {
    capture_region(rect, t0)
}

/// The pixels of a place on the screen, without DeskUse's own overlay.
#[cfg(windows)]
pub fn capture_place(rect: Rect) -> WinUseResult<RawCapture> {
    init_dpi_awareness();
    let started = Instant::now();
    let _aside = crate::overlay::step_aside();
    capture_region(rect, started)
}

/// A captured picture made to fit: no edge longer than `max_edge` (0: as it is). Also returns
/// how many captured pixels one pixel of the result stands for, across and down.
pub fn shrink(bgra: &[u8], width: u32, height: u32, max_edge: u32) -> (RgbImage, f64, f64) {
    let longest = width.max(height);
    let ratio = if max_edge > 0 && longest > max_edge {
        f64::from(max_edge) / f64::from(longest)
    } else {
        1.0
    };
    scaled(bgra, width, height, ratio)
}

/// A picture made to fit: no edge longer than `max_edge` (0: as it is).
pub fn fit(picture: RgbImage, max_edge: u32) -> RgbImage {
    let (width, height) = picture.dimensions();
    if max_edge == 0 || width.max(height) <= max_edge {
        return picture;
    }
    let bgra: Vec<u8> = picture
        .pixels()
        .flat_map(|p| [p.0[2], p.0[1], p.0[0], 255])
        .collect();
    shrink(&bgra, width, height, max_edge).0
}

/// A small part of the screen made easier to read: enlarged up to three times, but not beyond
/// `max_edge`. A part that is larger than that is made to fit.
pub fn enlarge(bgra: &[u8], width: u32, height: u32, max_edge: u32) -> (RgbImage, f64, f64) {
    let room = f64::from(max_edge.max(1)) / f64::from(width.max(height).max(1));
    // A little larger is not easier to read, only less sharp.
    let ratio = match room.min(3.0) {
        ratio if (1.0..1.25).contains(&ratio) => 1.0,
        ratio => ratio,
    };
    scaled(bgra, width, height, ratio)
}

fn scaled(bgra: &[u8], width: u32, height: u32, ratio: f64) -> (RgbImage, f64, f64) {
    match resized(bgra, width, height, ratio) {
        Some((pixels, w, h)) => (
            rgb_image(&pixels, w, h),
            f64::from(width) / f64::from(w),
            f64::from(height) / f64::from(h),
        ),
        None => (rgb_image(bgra, width, height), 1.0, 1.0),
    }
}

/// A picture `ratio` times as large, with its size, in the same pixels. `None` when it stays as
/// it is.
pub(crate) fn resized(
    bgra: &[u8],
    width: u32,
    height: u32,
    ratio: f64,
) -> Option<(Vec<u8>, u32, u32)> {
    if ratio == 1.0 {
        return None;
    }
    let fit = |edge: u32| (f64::from(edge) * ratio).round().max(1.0) as u32;
    let (w, h) = (fit(width), fit(height));
    let mut other = FirImage::new(w, h, PixelType::U8x4);
    let filter = if ratio < 1.0 {
        FilterType::Bilinear
    } else {
        FilterType::CatmullRom
    };
    // The fourth byte is no transparency.
    let options = ResizeOptions::new()
        .resize_alg(ResizeAlg::Convolution(filter))
        .use_alpha(false);
    let from = FirImageRef::new(width, height, bgra, PixelType::U8x4).ok()?;
    Resizer::new()
        .resize(&from, &mut other, Some(&options))
        .ok()?;
    Some((other.into_vec(), w, h))
}

fn rgb_image(bgra: &[u8], width: u32, height: u32) -> RgbImage {
    let mut image = RgbImage::new(width, height);
    let pixels = image.as_chunks_mut::<3>().0.iter_mut();
    for (to, from) in pixels.zip(bgra.as_chunks::<4>().0) {
        *to = [from[2], from[1], from[0]];
    }
    image
}

/// The picture as a JPEG or PNG file, and its type.
pub fn encode_image(img: &RgbImage, cfg: &CaptureConfig) -> WinUseResult<(Vec<u8>, String)> {
    let mut out = Vec::with_capacity(256 * 1024);
    if cfg.image_format.eq_ignore_ascii_case("PNG") {
        img.write_to(&mut Cursor::new(&mut out), ImageFormat::Png)
            .map_err(|e| WinUseError::Internal(format!("PNG encode failed: {e}")))?;
        return Ok((out, "image/png".to_string()));
    }
    let too_large = || WinUseError::Internal("the picture is too large for a JPEG file".into());
    let width = u16::try_from(img.width()).map_err(|_| too_large())?;
    let height = u16::try_from(img.height()).map_err(|_| too_large())?;
    let mut encoder = Encoder::new(&mut out, cfg.jpeg_quality.clamp(40, 98));
    // Full colour resolution: coloured text on a coloured ground gets unreadable without.
    encoder.set_sampling_factor(SamplingFactor::F_1_1);
    encoder
        .encode(img.as_raw(), width, height, ColorType::Rgb)
        .map_err(|e| WinUseError::Internal(format!("JPEG encode failed: {e}")))?;
    Ok((out, "image/jpeg".to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_is_made_to_fit_with_its_colours_in_the_right_order() {
        // Orange, as Windows stores it: blue, green, red.
        let bgra = [20u8, 140, 250, 0].repeat(1920 * 1080);
        let (small, sx, sy) = shrink(&bgra, 1920, 1080, 1280);
        assert_eq!(small.dimensions(), (1280, 720));
        assert_eq!((sx, sy), (1.5, 1.5));
        assert!(small.pixels().all(|p| p.0 == [250, 140, 20]));

        // Small enough, or no limit: untouched.
        for limit in [0, 1920, 4000] {
            let (same, sx, sy) = shrink(&bgra, 1920, 1080, limit);
            assert_eq!(same.dimensions(), (1920, 1080), "{limit}");
            assert_eq!((sx, sy), (1.0, 1.0));
        }
        // A small part is enlarged, at most three times and only when that helps.
        for ((w, h), (new_w, new_h)) in [
            ((200, 100), (600, 300)),
            ((640, 100), (1280, 200)),
            ((1100, 100), (1100, 100)),
            ((1920, 1080), (1280, 720)),
        ] {
            let part = &bgra[..(w * h * 4) as usize];
            let (large, sx, sy) = enlarge(part, w, h, 1280);
            assert_eq!(large.dimensions(), (new_w, new_h));
            assert_eq!(sx, f64::from(w) / f64::from(new_w));
            assert_eq!(sy, f64::from(h) / f64::from(new_h));
            assert_eq!(large.get_pixel(new_w / 2, new_h / 2).0, [250, 140, 20]);
        }
        // Tall pictures are measured along their height.
        let (tall, ..) = shrink(&bgra, 1080, 1920, 1280);
        assert_eq!(tall.dimensions(), (720, 1280));
    }

    #[test]
    fn an_encoded_picture_can_be_read_again_and_keeps_coloured_edges() {
        let mut img = RgbImage::from_pixel(320, 200, image::Rgb([255, 255, 255]));
        for y in 0..200 {
            for x in (0..320).filter(|x| x % 8 < 2) {
                img.put_pixel(x, y, image::Rgb([200, 0, 0]));
            }
        }
        for (format, kind) in [("JPEG", "image/jpeg"), ("PNG", "image/png")] {
            let cfg = CaptureConfig {
                image_format: format.into(),
                ..CaptureConfig::default()
            };
            let (bytes, mime) = encode_image(&img, &cfg).unwrap();
            assert_eq!(mime, kind);
            let read = image::load_from_memory(&bytes).unwrap().to_rgb8();
            assert_eq!(read.dimensions(), (320, 200));
            // A red line two pixels wide stays red; with halved colour resolution it is grey.
            let [r, g, b] = read.get_pixel(80, 100).0;
            assert!(r > 150 && g < 70 && b < 70, "{format}: {r} {g} {b}");
        }
    }
}
