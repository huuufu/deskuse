//! Text as coverage masks. GDI draws each line four times as large, and the result is
//! averaged down: smooth letters at every scale factor, without hinting that would make the
//! same word look different at 100 % and 150 %.

use std::rc::Rc;

/// GDI draws at this multiple of the wanted size.
const OVERSAMPLE: usize = 4;
/// Masks that are kept: the few lines that are on screen, and the last ones that were.
const CACHE: usize = 48;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Weight {
    Regular,
    Semibold,
}

/// One line of text, ready to be painted in any colour.
pub(crate) struct TextMask {
    pub width: usize,
    pub coverage: Vec<u8>,
    /// Rows from the top of the mask to the line the letters stand on.
    pub baseline: i32,
}

impl TextMask {
    /// Top row of the mask that puts the letters in the middle of `center_y`. Capital letters
    /// and CJK characters both have their middle about 0.36 em above the baseline.
    pub fn top_for_center(&self, center_y: f32, size_px: f32) -> i32 {
        (center_y + size_px * 0.36).round() as i32 - self.baseline
    }
}

#[derive(PartialEq, Clone)]
struct Key {
    text: String,
    size_px: u32,
    weight: Weight,
    max_width: usize,
    face: &'static str,
}

/// Draws text in the interface font of a language and keeps the results.
pub(crate) struct TextPainter {
    cache: Vec<(Key, Rc<TextMask>)>,
    #[cfg(windows)]
    gdi: Option<gdi::Surface>,
}

/// The interface font for a UI language: the brand font for Latin text, and for Chinese and
/// Japanese the system font of that language, so its own character forms are used.
pub(crate) fn interface_font(language: &str) -> &'static str {
    let language = language.to_ascii_lowercase();
    if language.starts_with("zh-tw") || language.starts_with("zh-hk") {
        "Microsoft JhengHei UI"
    } else if language.starts_with("zh") {
        "Microsoft YaHei UI"
    } else if language.starts_with("ja") {
        "Yu Gothic UI"
    } else if language.starts_with("ko") {
        "Malgun Gothic"
    } else {
        "Segoe UI"
    }
}

impl TextPainter {
    pub fn new() -> Self {
        Self {
            cache: Vec::new(),
            #[cfg(windows)]
            gdi: None,
        }
    }

    /// `text` on one line, at most `max_width` pixels wide (cut with an ellipsis).
    pub fn line(
        &mut self,
        face: &'static str,
        text: &str,
        size_px: f32,
        weight: Weight,
        max_width: f32,
    ) -> Rc<TextMask> {
        let key = Key {
            text: text.to_string(),
            size_px: (size_px * 4.0).round() as u32,
            weight,
            max_width: max_width.max(1.0) as usize,
            face,
        };
        if let Some(pos) = self.cache.iter().position(|(k, _)| *k == key) {
            let hit = self.cache.remove(pos);
            let mask = Rc::clone(&hit.1);
            self.cache.push(hit);
            return mask;
        }
        let mask = Rc::new(self.draw(&key));
        if self.cache.len() >= CACHE {
            self.cache.remove(0);
        }
        self.cache.push((key, Rc::clone(&mask)));
        mask
    }

    #[cfg(windows)]
    fn draw(&mut self, key: &Key) -> TextMask {
        let surface = self.gdi.get_or_insert_with(gdi::Surface::new);
        surface.draw(key).unwrap_or_else(|| empty(key))
    }

    #[cfg(not(windows))]
    fn draw(&mut self, key: &Key) -> TextMask {
        empty(key)
    }
}

/// What is painted when no font can be used: nothing, but with the height of a line.
fn empty(key: &Key) -> TextMask {
    TextMask {
        width: 0,
        coverage: Vec::new(),
        baseline: key.size_px as i32 / 4,
    }
}

/// Average blocks of `OVERSAMPLE` x `OVERSAMPLE` pixels of a 32-bit image into one coverage
/// byte. The text is white on black, so any colour channel is the coverage.
fn downsample(pixels: &[u32], stride: usize, width: usize, height: usize) -> Vec<u8> {
    let mut out = vec![0u8; width * height];
    for (y, line) in out.chunks_exact_mut(width.max(1)).enumerate() {
        for (x, dst) in line.iter_mut().enumerate() {
            let mut sum = 0u32;
            for row in 0..OVERSAMPLE {
                let start = (y * OVERSAMPLE + row) * stride + x * OVERSAMPLE;
                sum += pixels[start..start + OVERSAMPLE]
                    .iter()
                    .map(|p| p & 0xff)
                    .sum::<u32>();
            }
            *dst = (sum / (OVERSAMPLE * OVERSAMPLE) as u32) as u8;
        }
    }
    out
}

#[cfg(windows)]
mod gdi {
    use super::{downsample, Key, TextMask, Weight, OVERSAMPLE};
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{COLORREF, HANDLE, HWND, SIZE};
    use windows::Win32::Graphics::Gdi::{
        CreateCompatibleDC, CreateDIBSection, CreateFontW, DeleteDC, DeleteObject, GdiFlush, GetDC,
        GetTextExtentExPointW, GetTextExtentPoint32W, GetTextMetricsW, ReleaseDC, SelectObject,
        SetBkMode, SetTextColor, TextOutW, ANTIALIASED_QUALITY, BITMAPINFO, BITMAPINFOHEADER,
        CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DEFAULT_PITCH, DIB_RGB_COLORS, HBITMAP, HDC, HGDIOBJ,
        OUT_TT_PRECIS, TEXTMETRICW, TRANSPARENT,
    };

    /// A memory device context with a 32-bit bitmap that grows when a line needs more room.
    pub(super) struct Surface {
        dc: HDC,
        bitmap: HBITMAP,
        original: HGDIOBJ,
        bits: *mut u32,
        width: usize,
        height: usize,
    }

    impl Surface {
        pub fn new() -> Self {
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

        fn ensure(&mut self, width: usize, height: usize) -> bool {
            if self.dc.is_invalid() {
                return false;
            }
            if width <= self.width && height <= self.height && !self.bits.is_null() {
                return true;
            }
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
            // SAFETY: `info` describes a top-down 32-bit bitmap of the size used below, and the
            // old bitmap is deselected before it is deleted.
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
                let Ok(bitmap) = made else {
                    return false;
                };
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
            !self.bits.is_null()
        }

        pub fn draw(&mut self, key: &Key) -> Option<TextMask> {
            if self.dc.is_invalid() {
                return None;
            }
            // `size_px` counts quarters of a pixel, which is the size on the large bitmap.
            let height = -((key.size_px as usize * OVERSAMPLE / 4) as i32);
            let weight = match key.weight {
                Weight::Regular => 400,
                Weight::Semibold => 600,
            };
            let face: Vec<u16> = key.face.encode_utf16().chain([0]).collect();
            // SAFETY: plain GDI calls on objects owned here; the font is deselected before it
            // is deleted, and the bitmap is only read after GdiFlush.
            unsafe {
                let font = CreateFontW(
                    height,
                    0,
                    0,
                    0,
                    weight,
                    0,
                    0,
                    0,
                    DEFAULT_CHARSET.0 as u32,
                    OUT_TT_PRECIS.0 as u32,
                    CLIP_DEFAULT_PRECIS.0 as u32,
                    ANTIALIASED_QUALITY.0 as u32,
                    DEFAULT_PITCH.0 as u32,
                    PCWSTR(face.as_ptr()),
                );
                if font.is_invalid() {
                    return None;
                }
                let previous = SelectObject(self.dc, font);
                let mask = self.draw_selected(key);
                SelectObject(self.dc, previous);
                let _ = DeleteObject(font);
                mask
            }
        }

        unsafe fn draw_selected(&mut self, key: &Key) -> Option<TextMask> {
            let mut metrics = TEXTMETRICW::default();
            if !GetTextMetricsW(self.dc, &mut metrics).as_bool() {
                return None;
            }
            let units = self.fit(&key.text, key.max_width * OVERSAMPLE);
            let mut size = SIZE::default();
            if units.is_empty() || !GetTextExtentPoint32W(self.dc, &units, &mut size).as_bool() {
                return None;
            }
            // Letters may lean a little over their box: one pixel of room on both sides.
            let width = (size.cx as usize).div_ceil(OVERSAMPLE) + 2;
            let height = (size.cy as usize).div_ceil(OVERSAMPLE);
            // Whole pixels above the baseline, so every size stands on the pixel grid.
            let ascent = (metrics.tmAscent as usize).div_ceil(OVERSAMPLE);
            let top = (ascent * OVERSAMPLE) as i32 - metrics.tmAscent;
            let rows = height + 1;
            if !self.ensure(width * OVERSAMPLE, rows * OVERSAMPLE) {
                return None;
            }
            // SAFETY: `ensure` made the bitmap at least this large, and nothing else uses it.
            let pixels = std::slice::from_raw_parts_mut(self.bits, self.width * self.height);
            pixels.fill(0);
            SetBkMode(self.dc, TRANSPARENT);
            SetTextColor(self.dc, COLORREF(0x00ff_ffff));
            let _ = TextOutW(self.dc, OVERSAMPLE as i32, top, &units);
            let _ = GdiFlush();
            Some(TextMask {
                width,
                coverage: downsample(pixels, self.width, width, rows),
                baseline: ascent as i32,
            })
        }

        /// The text as UTF-16, cut with an ellipsis when it is wider than `max`.
        unsafe fn fit(&self, text: &str, max: usize) -> Vec<u16> {
            let units: Vec<u16> = text.encode_utf16().collect();
            let mut size = SIZE::default();
            if !GetTextExtentPoint32W(self.dc, &units, &mut size).as_bool()
                || size.cx as usize <= max
            {
                return units;
            }
            let dots: Vec<u16> = "\u{2026}".encode_utf16().collect();
            let mut tail = SIZE::default();
            let _ = GetTextExtentPoint32W(self.dc, &dots, &mut tail);
            let room = max.saturating_sub(tail.cx as usize) as i32;
            let mut fits = 0i32;
            let ok = GetTextExtentExPointW(
                self.dc,
                PCWSTR(units.as_ptr()),
                units.len() as i32,
                room,
                Some(&mut fits),
                None,
                &mut size,
            );
            let mut end = if ok.as_bool() {
                (fits.max(0) as usize).min(units.len())
            } else {
                0
            };
            // Never cut a surrogate pair in half.
            if end > 0 && (0xd800..0xdc00).contains(&units[end - 1]) {
                end -= 1;
            }
            let mut cut = units[..end].to_vec();
            while cut.last() == Some(&(' ' as u16)) {
                cut.pop();
            }
            cut.extend(dots);
            cut
        }
    }

    impl Drop for Surface {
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
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn four_by_four_blocks_become_one_coverage_value() {
        let stride = 10;
        let mut pixels = vec![0u32; stride * 8];
        for row in pixels.chunks_exact_mut(stride).take(4) {
            row[0..4].fill(0x00ff_ffff);
            row[4..6].fill(0x00ff_ffff);
        }
        assert_eq!(downsample(&pixels, stride, 2, 2), vec![255, 127, 0, 0]);
    }

    #[test]
    fn every_language_has_an_interface_font() {
        assert_eq!(interface_font("zh-CN"), "Microsoft YaHei UI");
        assert_eq!(interface_font("ja"), "Yu Gothic UI");
        assert_eq!(interface_font("en"), "Segoe UI");
        assert_eq!(interface_font("fr"), "Segoe UI");
    }

    #[cfg(windows)]
    #[test]
    fn a_line_is_drawn_cut_and_cached() {
        let mut painter = TextPainter::new();
        let face = interface_font("en");
        let full = painter.line(
            face,
            "Controlling the pointer",
            13.0,
            Weight::Semibold,
            900.0,
        );
        assert!(full.width > 60 && full.width < 300, "{}", full.width);
        assert!(full.coverage.iter().any(|&c| c > 200), "letters are there");
        assert_eq!(full.coverage.len() % full.width, 0);

        let cut = painter.line(
            face,
            "Controlling the pointer",
            13.0,
            Weight::Semibold,
            60.0,
        );
        assert!(cut.width <= 63, "{}", cut.width);

        let again = painter.line(
            face,
            "Controlling the pointer",
            13.0,
            Weight::Semibold,
            900.0,
        );
        assert!(Rc::ptr_eq(&full, &again));
        for n in 0..CACHE * 2 {
            painter.line(face, &n.to_string(), 13.0, Weight::Regular, 100.0);
        }
        assert!(painter.cache.len() <= CACHE);
    }
}
