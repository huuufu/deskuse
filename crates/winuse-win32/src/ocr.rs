use std::time::Instant;
use winuse_common::{ElementNode, Rect};

#[cfg(windows)]
use {
    parking_lot::Mutex, std::sync::OnceLock, windows::Graphics::Imaging::BitmapPixelFormat,
    windows::Graphics::Imaging::SoftwareBitmap, windows::Media::Ocr::OcrEngine,
    windows::Security::Cryptography::CryptographicBuffer,
};

pub struct OcrOutcome {
    pub elements: Vec<ElementNode>,
    pub elapsed_ms: f64,
}

/// A picture is read in horizontal bands at the same time, none lower than this.
const BAND_MIN_HEIGHT: u32 = 150;
const BANDS_MAX: u32 = 8;
/// Every band looks this far into its neighbours, so that a line on the border is read whole
/// by one of them.
const OVERLAP: u32 = 48;

/// Read the text inside `area` (screen coordinates) of a captured picture with the offline
/// text recognition of Windows. `capture_rect` is where the picture was taken.
pub fn run_winrt_ocr_bgra(
    bgra: &[u8],
    width: u32,
    height: u32,
    capture_rect: Rect,
    area: Rect,
    start_element_id: u32,
    max_elements: usize,
) -> OcrOutcome {
    let t0 = Instant::now();
    let lines = read_in_bands(bgra, width, height, capture_rect, area);
    let elements = lines
        .into_iter()
        .take(max_elements)
        .zip(start_element_id..)
        .map(|((name, rect), element_id)| ElementNode {
            element_id,
            name,
            control_type: "OcrText".to_string(),
            rect,
            image_rect: rect,
            is_enabled: true,
            is_interactive: true,
            source: "ocr".to_string(),
            ..Default::default()
        })
        .collect();
    OcrOutcome {
        elements,
        elapsed_ms: t0.elapsed().as_secs_f64() * 1000.0,
    }
}

/// How the lines `0..height` are divided: for each band the part it answers for, and the part
/// it looks at.
fn bands(height: u32, most: u32) -> Vec<((u32, u32), (u32, u32))> {
    let count = (height / BAND_MIN_HEIGHT).clamp(1, most.clamp(1, BANDS_MAX));
    (0..count)
        .map(|n| {
            let own = (height * n / count, height * (n + 1) / count);
            let seen = (own.0.saturating_sub(OVERLAP), (own.1 + OVERLAP).min(height));
            (own, seen)
        })
        .collect()
}

fn read_in_bands(
    bgra: &[u8],
    width: u32,
    height: u32,
    capture_rect: Rect,
    area: Rect,
) -> Vec<(String, Rect)> {
    // The part of the picture to read, in its own pixels.
    let clip = |v: i32, most: u32| v.clamp(0, most as i32) as u32;
    let (left, right) = (
        clip(area.left - capture_rect.left, width),
        clip(area.right - capture_rect.left, width),
    );
    let (top, bottom) = (
        clip(area.top - capture_rect.top, height),
        clip(area.bottom - capture_rect.top, height),
    );
    if right <= left || bottom <= top {
        return Vec::new();
    }
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get() as u32 / 2);
    let mut lines: Vec<(String, Rect)> = std::thread::scope(|scope| {
        let readers: Vec<_> = bands(bottom - top, threads)
            .into_iter()
            .map(|(own, seen)| {
                scope.spawn(move || {
                    let (w, h) = (right - left, seen.1 - seen.0);
                    let mut part = Vec::with_capacity((w * h * 4) as usize);
                    for y in top + seen.0..top + seen.1 {
                        let line = (y * width) as usize;
                        let from = (line + left as usize) * 4;
                        part.extend_from_slice(&bgra[from..from + w as usize * 4]);
                    }
                    let (dx, dy) = (
                        capture_rect.left + left as i32,
                        capture_rect.top + (top + seen.0) as i32,
                    );
                    read_lines(&part, w, h)
                        .into_iter()
                        .map(|(text, r)| {
                            let at = Rect::new(r.left, r.top, r.right, r.bottom);
                            let middle = (at.top + at.bottom) / 2 + seen.0 as i32;
                            (text, at, middle)
                        })
                        // A line on the border is read by both bands and belongs to the one
                        // that its middle lies in.
                        .filter(|(_, _, middle)| *middle >= own.0 as i32 && *middle < own.1 as i32)
                        .map(|(text, r, _)| {
                            let at =
                                Rect::new(r.left + dx, r.top + dy, r.right + dx, r.bottom + dy);
                            (text, at)
                        })
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        readers
            .into_iter()
            .flat_map(|reader| reader.join().unwrap_or_default())
            .collect()
    });
    lines.sort_by_key(|(_, r)| (r.top, r.left));
    lines
}

#[cfg(windows)]
fn read_lines(bgra: &[u8], width: u32, height: u32) -> Vec<(String, Rect)> {
    recognize(bgra, width, height).unwrap_or_else(|e| {
        tracing::debug!("WinRT OCR fallback unavailable: {e}");
        Vec::new()
    })
}

#[cfg(not(windows))]
fn read_lines(_bgra: &[u8], _width: u32, _height: u32) -> Vec<(String, Rect)> {
    Vec::new()
}

/// A recognizer for the languages of the person, for as long as `read` needs it. One reads one
/// picture at a time: when it is asked for a second one, it gives up the first (`E_ABORT`). So
/// every band has its own. Making one loads its language data, so they are kept.
#[cfg(windows)]
fn with_engine<T>(
    read: impl FnOnce(&OcrEngine) -> windows::core::Result<T>,
) -> windows::core::Result<T> {
    static IDLE: Mutex<Vec<OcrEngine>> = Mutex::new(Vec::new());
    let idle = IDLE.lock().pop();
    let engine = match idle {
        Some(engine) => engine,
        None => OcrEngine::TryCreateFromUserProfileLanguages()?,
    };
    let result = read(&engine);
    let mut idle = IDLE.lock();
    if idle.len() < BANDS_MAX as usize {
        idle.push(engine);
    }
    result
}

/// The lines of text in a picture and where they are.
#[cfg(windows)]
fn recognize(bgra: &[u8], width: u32, height: u32) -> windows::core::Result<Vec<(String, Rect)>> {
    let bitmap = SoftwareBitmap::CreateCopyFromBuffer(
        &CryptographicBuffer::CreateFromByteArray(bgra)?,
        BitmapPixelFormat::Bgra8,
        width as i32,
        height as i32,
    )?;
    let mut out = Vec::new();
    let read = with_engine(|engine| engine.RecognizeAsync(&bitmap)?.get())?;
    for line in read.Lines()? {
        let text = line.Text()?.to_string().trim().to_string();
        let mut edges: Option<(f32, f32, f32, f32)> = None;
        for word in line.Words()? {
            let b = word.BoundingRect()?;
            let (l, t, r, b) = (b.X, b.Y, b.X + b.Width, b.Y + b.Height);
            edges = Some(match edges {
                Some((l0, t0, r0, b0)) => (l0.min(l), t0.min(t), r0.max(r), b0.max(b)),
                None => (l, t, r, b),
            });
        }
        let Some((l, t, r, b)) = edges else {
            continue;
        };
        let rect = Rect::new(
            l.round() as i32,
            t.round() as i32,
            r.round() as i32,
            b.round() as i32,
        );
        if !text.is_empty() && rect.is_valid() {
            out.push((text, rect));
        }
    }
    Ok(out)
}

#[cfg(windows)]
pub fn is_winrt_ocr_available() -> bool {
    static AVAILABLE: OnceLock<bool> = OnceLock::new();
    *AVAILABLE.get_or_init(|| with_engine(|_| Ok(())).is_ok())
}

#[cfg(not(windows))]
pub fn is_winrt_ocr_available() -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A picture in which each of these lines stands in a band of its own.
    #[cfg(windows)]
    fn picture_of(lines: &[&str], width: i32, band: i32) -> Vec<u8> {
        use windows::core::w;
        use windows::Win32::Foundation::RECT;
        use windows::Win32::Graphics::Gdi::*;
        let height = band * lines.len() as i32;
        // SAFETY: draws into a bitmap of its own, whose bits are copied before it is deleted.
        unsafe {
            let dc = CreateCompatibleDC(None);
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: width,
                    biHeight: -height,
                    biPlanes: 1,
                    biBitCount: 32,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits = std::ptr::null_mut();
            let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, None, 0).unwrap();
            let before = SelectObject(dc, bitmap);
            let whole = RECT {
                left: 0,
                top: 0,
                right: width,
                bottom: height,
            };
            FillRect(dc, &whole, HBRUSH(GetStockObject(WHITE_BRUSH).0));
            let font = CreateFontW(30, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 4, 0, w!("Segoe UI"));
            let old = SelectObject(dc, font);
            for (n, line) in (0..).zip(lines).filter(|(_, line)| !line.is_empty()) {
                let mut place = RECT {
                    left: 20,
                    top: band * n + band / 2 - 20,
                    right: width,
                    bottom: band * (n + 1),
                };
                let mut text: Vec<u16> = line.encode_utf16().collect();
                DrawTextW(dc, &mut text, &mut place, DT_LEFT | DT_SINGLELINE);
            }
            let _ = GdiFlush();
            let size = (width * height * 4) as usize;
            let pixels = std::slice::from_raw_parts(bits as *const u8, size).to_vec();
            SelectObject(dc, old);
            SelectObject(dc, before);
            let _ = DeleteObject(font);
            let _ = DeleteObject(bitmap);
            let _ = DeleteDC(dc);
            pixels
        }
    }

    /// The bands were read at the same time by one recognizer, which gives up a picture when it
    /// gets the next. Most of the text of a window was missing, and nobody said so.
    #[cfg(windows)]
    #[test]
    fn no_band_is_lost_when_several_are_read_at_the_same_time() {
        if !is_winrt_ocr_available() {
            println!("no text recognition on this PC");
            return;
        }
        let lines = [
            "the first band here",
            "",
            "the third one is long",
            "another band here",
            "",
            "the last words here",
        ];
        let (width, band) = (600, BAND_MIN_HEIGHT as i32);
        let picture = picture_of(&lines, width, band);
        let whole = Rect::new(0, 0, width, band * lines.len() as i32);
        for _ in 0..3 {
            let read = read_in_bands(&picture, width as u32, whole.height() as u32, whole, whole);
            // Which words it makes of them depends on the language; where they are does not.
            let mut found: Vec<i32> = read
                .iter()
                .map(|(_, rect)| rect.center().1 / band)
                .collect();
            found.dedup();
            assert_eq!(found, [0, 2, 3, 5], "{read:?}");
        }
    }

    #[test]
    fn the_bands_cover_every_line_once_and_look_over_their_borders() {
        for height in [1, 90, 149, 150, 299, 300, 720, 1080, 1440, 2160] {
            for most in [0, 1, 3, 8, 64] {
                let all = bands(height, most);
                assert!(all.len() <= BANDS_MAX as usize && !all.is_empty());
                let mut next = 0;
                for (own, seen) in &all {
                    assert_eq!(own.0, next, "{height}");
                    assert!(own.1 > own.0);
                    assert_eq!(seen.0, own.0.saturating_sub(OVERLAP));
                    assert_eq!(seen.1, (own.1 + OVERLAP).min(height));
                    next = own.1;
                }
                assert_eq!(next, height);
            }
        }
        assert_eq!(bands(1080, 12).len(), 7);
        assert_eq!(bands(1080, 4).len(), 4);
    }

    #[test]
    fn an_area_outside_of_the_picture_has_no_text() {
        let place = Rect::new(100, 100, 110, 105);
        let picture = vec![255; 10 * 5 * 4];
        let away = Rect::new(500, 500, 600, 600);
        let out = run_winrt_ocr_bgra(&picture, 10, 5, place, away, 1, 10);
        assert!(out.elements.is_empty());
    }
}
