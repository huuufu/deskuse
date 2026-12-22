use std::io::Cursor;
use std::time::Instant;

use fast_image_resize::images::{Image as FirImage, ImageRef as FirImageRef};
use fast_image_resize::{PixelType, ResizeAlg, ResizeOptions, Resizer};
use image::codecs::jpeg::JpegEncoder;
use image::{ImageFormat, RgbImage};
use winuse_common::{CaptureConfig, Rect, WinUseError, WinUseResult};

#[cfg(windows)]
use windows::Win32::Foundation::{HWND, RECT};
#[cfg(windows)]
use windows::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetDIBits,
    ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, CAPTUREBLT, DIB_RGB_COLORS,
    SRCCOPY,
};
#[cfg(windows)]
use windows::Win32::Storage::Xps::{PrintWindow, PRINT_WINDOW_FLAGS};
#[cfg(windows)]
use windows::Win32::UI::WindowsAndMessaging::GetWindowRect;

use crate::dpi::{
    get_window_info, init_dpi_awareness, is_window_occluded, list_monitors,
    union_process_visible_rect, virtual_screen_rect,
};

pub struct RawCapture {
    pub rgb: RgbImage,
    pub bgra: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub capture_rect: Rect,
    pub elapsed_ms: f64,
}

/// Ultra-fast native Win32 GDI/DIB screen or window capture.
/// For visible, non-minimized target windows we prefer composited screen BitBlt over the
/// union of the window and its same-process floating popups/dropdowns (e.g. WeChat search
/// results popup, context menus) so independent popup HWNDs are NEVER missing from the frame.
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
                if let Ok(raw) = capture_region_bitblt(capture_rect, t0) {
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
        return capture_region_bitblt(win.rect, t0);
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

    capture_region_bitblt(rect, t0)
}

#[cfg(windows)]
fn capture_region_bitblt(rect: Rect, t0: Instant) -> WinUseResult<RawCapture> {
    let w = rect.width().max(1) as u32;
    let h = rect.height().max(1) as u32;

    unsafe {
        let hdc_screen = GetDC(HWND::default());
        if hdc_screen.is_invalid() {
            return Err(WinUseError::Internal(
                "GetDC(NULL) failed (non-interactive desktop?)".into(),
            ));
        }
        let hdc_mem = CreateCompatibleDC(hdc_screen);
        let hbm = CreateCompatibleBitmap(hdc_screen, w as i32, h as i32);
        let old = SelectObject(hdc_mem, hbm);

        let blt_ok = BitBlt(
            hdc_mem,
            0,
            0,
            w as i32,
            h as i32,
            hdc_screen,
            rect.left,
            rect.top,
            SRCCOPY | CAPTUREBLT,
        )
        .is_ok();

        let mut bgra = vec![0u8; (w as usize) * (h as usize) * 4];
        let mut bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w as i32,
                biHeight: -(h as i32), // top-down DIB
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };

        let lines = if blt_ok {
            GetDIBits(
                hdc_mem,
                hbm,
                0,
                h,
                Some(bgra.as_mut_ptr() as *mut std::ffi::c_void),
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
                "BitBlt/GetDIBits captured 0 scanlines (screen locked or non-interactive session)"
                    .into(),
            ));
        }

        let rgb = bgra_to_rgb_image(&bgra, w, h);
        Ok(RawCapture {
            rgb,
            bgra,
            width: w,
            height: h,
            capture_rect: rect,
            elapsed_ms: t0.elapsed().as_secs_f64() * 1000.0,
        })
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

        let rgb = bgra_to_rgb_image(&bgra, dst_w, dst_h);
        Ok(RawCapture {
            rgb,
            bgra,
            width: dst_w,
            height: dst_h,
            capture_rect: dwm_rect,
            elapsed_ms: t0.elapsed().as_secs_f64() * 1000.0,
        })
    }
}

#[cfg(not(windows))]
fn capture_region_bitblt(rect: Rect, t0: Instant) -> WinUseResult<RawCapture> {
    let w = rect.width().max(1) as u32;
    let h = rect.height().max(1) as u32;
    Ok(RawCapture {
        rgb: RgbImage::new(w, h),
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
    capture_region_bitblt(rect, t0)
}

#[inline]
fn bgra_to_rgb_image(bgra: &[u8], w: u32, h: u32) -> RgbImage {
    let mut rgb_buf = Vec::with_capacity((w as usize) * (h as usize) * 3);
    for px in bgra.as_chunks::<4>().0 {
        rgb_buf.push(px[2]);
        rgb_buf.push(px[1]);
        rgb_buf.push(px[0]);
    }
    RgbImage::from_raw(w, h, rgb_buf).expect("valid rgb buffer dimensions")
}

/// SIMD-accelerated downscale via `fast_image_resize` to fit within `max_edge`.
pub fn resize_fast(img: &RgbImage, max_edge: u32) -> (RgbImage, f64, f64) {
    let (w, h) = img.dimensions();
    let longest = w.max(h);
    if max_edge == 0 || longest <= max_edge {
        return (img.clone(), 1.0, 1.0);
    }
    let ratio = (max_edge as f64) / (longest as f64);
    let dst_w = ((w as f64) * ratio).round().max(1.0) as u32;
    let dst_h = ((h as f64) * ratio).round().max(1.0) as u32;

    let src = FirImageRef::new(w, h, img.as_raw(), PixelType::U8x3);
    if let Ok(src_img) = src {
        let mut dst_img = FirImage::new(dst_w, dst_h, PixelType::U8x3);
        let mut resizer = Resizer::new();
        let opts = ResizeOptions::new().resize_alg(ResizeAlg::Convolution(
            fast_image_resize::FilterType::Bilinear,
        ));
        if resizer.resize(&src_img, &mut dst_img, Some(&opts)).is_ok() {
            if let Some(out) = RgbImage::from_raw(dst_w, dst_h, dst_img.into_vec()) {
                return (
                    out,
                    (w as f64) / (dst_w as f64),
                    (h as f64) / (dst_h as f64),
                );
            }
        }
    }

    let fallback =
        image::imageops::resize(img, dst_w, dst_h, image::imageops::FilterType::Triangle);
    (
        fallback,
        (w as f64) / (dst_w as f64),
        (h as f64) / (dst_h as f64),
    )
}

/// Fast JPEG/PNG encoder returning `(bytes, mime_type)`.
pub fn encode_image(img: &RgbImage, cfg: &CaptureConfig) -> WinUseResult<(Vec<u8>, String)> {
    let mut out = Vec::with_capacity(128 * 1024);
    if cfg.image_format.eq_ignore_ascii_case("PNG") {
        let mut cursor = Cursor::new(&mut out);
        img.write_to(&mut cursor, ImageFormat::Png)
            .map_err(|e| WinUseError::Internal(format!("PNG encode failed: {e}")))?;
        Ok((out, "image/png".to_string()))
    } else {
        let mut enc = JpegEncoder::new_with_quality(&mut out, cfg.jpeg_quality.clamp(40, 98));
        enc.encode_image(img)
            .map_err(|e| WinUseError::Internal(format!("JPEG encode failed: {e}")))?;
        Ok((out, "image/jpeg".to_string()))
    }
}
