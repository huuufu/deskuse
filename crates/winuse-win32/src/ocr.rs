use crate::capture::resized;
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

/// A piece of text that was read from pixels.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TextLine {
    pub text: String,
    /// On the screen.
    pub rect: Rect,
    /// The words and where each of them is. In Chinese and Japanese every character is one.
    pub words: Vec<(String, Rect)>,
}

impl TextLine {
    fn of(mut words: Vec<(String, Rect)>) -> Option<Self> {
        let rect = words.iter().map(|(_, r)| *r).reduce(|a, b| a.union(b))?;
        let height = words.iter().map(|(_, r)| r.height()).max()?;
        with_capital_i(&mut words, height);
        let mut text = String::new();
        let mut end = rect.left;
        for (word, at) in &words {
            let last = text.chars().next_back();
            let word = match last {
                Some(last) if !is_east_asian(last) => word.chars().map(half_width).collect(),
                _ => word.clone(),
            };
            let gap = at.left - end;
            if !text.is_empty() && !are_joined(&text, &word, gap, height) {
                text.push(' ');
            }
            text.push_str(&word);
            end = at.right;
        }
        (!text.is_empty() && rect.is_valid()).then_some(Self { text, rect, words })
    }

    /// The words that `wanted` is written in, as a line of their own, and what this line says.
    /// Capitals do not matter, and neither do spaces: a word is read in pieces now and then, and
    /// the line has it in one then.
    ///
    /// With `loosely` letters that look alike are the same, for whole words: small ones are read
    /// as `lnsert` and `TooIs`.
    pub fn part(&self, wanted: &str, loosely: bool) -> Option<(Self, String)> {
        let (first, last, whole_words) = self.words_with(wanted, loosely)?;
        if loosely && !whole_words {
            return None;
        }
        let part = Self::of(self.words[first..=last].to_vec())?;
        let is_as_written = self.text.to_lowercase().contains(&wanted.to_lowercase());
        if is_as_written || !whole_words {
            return Some((part, self.text.clone()));
        }
        let mut words = self.words.clone();
        words.splice(first..=last, [(wanted.trim().to_string(), part.rect)]);
        Some((part, Self::of(words)?.text))
    }

    /// The first and the last word that `wanted` is in, and whether these words say nothing else.
    fn words_with(&self, wanted: &str, loosely: bool) -> Option<(usize, usize, bool)> {
        let wanted = letters_of(wanted, loosely);
        if wanted.is_empty() {
            return None;
        }
        // Every letter of the line with the word it belongs to.
        let letters: Vec<(char, usize)> = self
            .words
            .iter()
            .enumerate()
            .flat_map(|(n, (word, _))| {
                let letters = letters_of(word, loosely);
                letters.into_iter().map(move |c| (c, n))
            })
            .collect();
        let at = letters
            .windows(wanted.len())
            .position(|w| w.iter().map(|(c, _)| c).eq(&wanted))?;
        let end = at + wanted.len();
        let (first, last) = (letters[at].1, letters[end - 1].1);
        let begins = at == 0 || letters[at - 1].1 != first;
        let ends = letters.get(end).is_none_or(|(_, n)| *n != last);
        Some((first, last, begins && ends))
    }
}

/// The letters of a text as they are compared: small ones, without spaces. With `loosely` those
/// that are taken for each other are the same one. A recognizer for an East Asian language reads
/// a capital I also as one of three of its own signs.
pub(crate) fn letters_of(text: &str, loosely: bool) -> Vec<char> {
    let visible = text.chars().filter(|c| !c.is_whitespace());
    let small = visible.map(half_width).flat_map(char::to_lowercase);
    let seen = |c| match c {
        'i' | '|' | '\u{4E28}' | '\u{300A}' | '\u{5DE5}' if loosely => 'l',
        c => c,
    };
    small.map(seen).collect()
}

/// Puts a capital I where the stroke U+4E28 was read as a part of a Latin word. No text has that
/// one there.
fn with_capital_i(words: &mut [(String, Rect)], height: i32) {
    const STROKE: char = '\u{4E28}';
    let is_latin = |c: Option<char>| c.is_some_and(|c| c.is_ascii_alphabetic());
    for n in 0..words.len() {
        let (before, rest) = words.split_at(n);
        let Some(((word, at), after)) = rest.split_first() else {
            return;
        };
        let is_in_a_word = word.contains(|c: char| c.is_ascii_alphabetic())
            || before.last().is_some_and(|(word, was)| {
                is_one_word(at.left - was.right, height) && is_latin(word.chars().next_back())
            })
            || after.first().is_some_and(|(word, next)| {
                is_one_word(next.left - at.right, height) && is_latin(word.chars().next())
            });
        if word.contains(STROKE) && is_in_a_word {
            words[n].0 = word.replace(STROKE, "I");
        }
    }
}

/// A sign as wide as a letter for one that is as wide as a Chinese character: the recognizer for
/// an East Asian language reads `1,250` with such a comma, and as three words.
fn half_width(c: char) -> char {
    match c {
        '\u{FF01}'..='\u{FF5E}' => char::from_u32(c as u32 - 0xFEE0).unwrap_or(c),
        c => c,
    }
}

/// Whether what was read as a word of its own belongs to the text before it: `gap` pixels are
/// between them, in a line that is `height` pixels high.
fn are_joined(before: &str, word: &str, gap: i32, height: i32) -> bool {
    let (Some(last), Some(first)) = (before.chars().next_back(), word.chars().next()) else {
        return true;
    };
    if is_east_asian(last) && is_east_asian(first) {
        return true;
    }
    if is_one_word(gap, height) {
        return true;
    }
    let is_sign = |c: char| matches!(c, '.' | ',' | ':');
    let near = gap * 2 <= height;
    let in_a_number = || {
        let mut before = before.chars().rev().skip(1);
        is_sign(last) && first.is_ascii_digit() && before.next().is_some_and(|c| c.is_ascii_digit())
    };
    near && (in_a_number() || (is_sign(first) && last.is_ascii_alphanumeric()))
}

/// Whether so many pixels lie between two letters of a word, in a line that is `height` pixels
/// high. A space is wider than a fifth of the height, and this gap narrower than a tenth. Words
/// are often read in pieces.
fn is_one_word(gap: i32, height: i32) -> bool {
    gap * 100 <= height * 15
}

/// Characters that are written without spaces between them.
fn is_east_asian(c: char) -> bool {
    matches!(c,
        '\u{3000}'..='\u{30FF}'
        | '\u{31F0}'..='\u{31FF}'
        | '\u{3400}'..='\u{4DBF}'
        | '\u{4E00}'..='\u{9FFF}'
        | '\u{F900}'..='\u{FAFF}'
        | '\u{FF00}'..='\u{FFEF}'
        | '\u{20000}'..='\u{3FFFF}')
}

/// The recognizer takes everything at one height for one line: a whole menu bar, all columns
/// of a table. Words that are further apart than a line is high belong to different things.
fn split_at_gaps(words: Vec<(String, Rect)>) -> Vec<TextLine> {
    let mut parts: Vec<Vec<(String, Rect)>> = Vec::new();
    for word in words {
        let next = parts.last().and_then(|part| part.last()).filter(|last| {
            let height = last.1.height().max(word.1.height());
            word.1.left - last.1.right <= height.max(12)
        });
        match next {
            Some(_) => parts.last_mut().expect("has a last word").push(word),
            None => parts.push(vec![word]),
        }
    }
    parts.into_iter().filter_map(TextLine::of).collect()
}

/// A picture is read in horizontal bands at the same time, none lower than this.
const BAND_MIN_HEIGHT: u32 = 150;
const BANDS_MAX: u32 = 8;
/// Every band looks this far into its neighbours, so that a line on the border is read whole
/// by one of them.
const OVERLAP: u32 = 48;

/// How much a picture of a monitor with this scaling (1.5 for 150 %) is enlarged before it is
/// read. The recognizer is made for photos of paper and misses a third of the words that are as
/// small as those of a program at 100 %. Letters twice as large cost a quarter more time, and
/// larger ones bring nothing.
fn enlarged_by(scaling: f64) -> f64 {
    match (2.25 / scaling).min(2.0) {
        // A little larger is only less sharp.
        ratio if ratio < 1.2 => 1.0,
        ratio => ratio,
    }
}

/// The scaling of the monitor that shows the middle of a place.
fn scaling_at(place: Rect) -> f64 {
    let (x, y) = place.center();
    let monitors = crate::dpi::list_monitors();
    let monitor = monitors.iter().find(|m| m.rect.contains(x, y));
    monitor.map_or(1.0, |m| m.scale_factor)
}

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
    let lines = read_text(bgra, width, height, capture_rect, area);
    let elements = lines
        .into_iter()
        .take(max_elements)
        .zip(start_element_id..)
        .map(|(line, element_id)| ElementNode {
            element_id,
            name: line.text,
            control_type: "OcrText".to_string(),
            rect: line.rect,
            image_rect: line.rect,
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

/// The text inside `area` (screen coordinates) of a captured picture, in reading order.
pub fn read_text(
    bgra: &[u8],
    width: u32,
    height: u32,
    capture_rect: Rect,
    area: Rect,
) -> Vec<TextLine> {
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
    let ratio = enlarged_by(scaling_at(area));
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get() as u32 / 2);
    let mut lines: Vec<TextLine> = std::thread::scope(|scope| {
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
                    read_lines(&part, w, h, ratio)
                        .into_iter()
                        // A line on the border is read by both bands and belongs to the one
                        // that its middle lies in.
                        .filter(|words| {
                            let whole = words.iter().map(|(_, r)| *r).reduce(|a, b| a.union(b));
                            let middle = whole.map_or(0, |r| (r.top + r.bottom) / 2);
                            let middle = middle + seen.0 as i32;
                            middle >= own.0 as i32 && middle < own.1 as i32
                        })
                        .flat_map(|words| {
                            let on_screen = words.into_iter().map(|(text, r)| {
                                let (l, t) = (r.left + dx, r.top + dy);
                                (text, Rect::new(l, t, r.right + dx, r.bottom + dy))
                            });
                            split_at_gaps(on_screen.collect())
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
    lines.sort_by_key(|line| (line.rect.top, line.rect.left));
    lines
}

/// The words of a line and where they are in the picture.
type Words = Vec<(String, Rect)>;

/// Read a picture that is enlarged by `ratio` first. The places are those in the picture as it
/// was.
#[cfg(windows)]
fn read_lines(bgra: &[u8], width: u32, height: u32, ratio: f64) -> Vec<Words> {
    // Longer edges are refused, and all monitors side by side can have one.
    let longest = OcrEngine::MaxImageDimension().unwrap_or(2_600);
    let ratio = ratio.min(f64::from(longest) / f64::from(width.max(height).max(1)));
    let other = resized(bgra, width, height, ratio);
    let (pixels, w, h) = match &other {
        Some((pixels, w, h)) => (&pixels[..], *w, *h),
        None => (bgra, width, height),
    };
    let mut lines = recognize(pixels, w, h).unwrap_or_else(|e| {
        tracing::debug!("WinRT OCR fallback unavailable: {e}");
        Vec::new()
    });
    let (across, down) = (
        f64::from(width) / f64::from(w.max(1)),
        f64::from(height) / f64::from(h.max(1)),
    );
    let back = |v: i32, by: f64| (f64::from(v) * by).round() as i32;
    for (_, r) in lines.iter_mut().flatten() {
        *r = Rect::new(
            back(r.left, across),
            back(r.top, down),
            back(r.right, across),
            back(r.bottom, down),
        );
    }
    lines
}

#[cfg(not(windows))]
fn read_lines(_bgra: &[u8], _width: u32, _height: u32, _ratio: f64) -> Vec<Words> {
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

/// The lines of text in a picture.
#[cfg(windows)]
fn recognize(bgra: &[u8], width: u32, height: u32) -> windows::core::Result<Vec<Words>> {
    let bitmap = SoftwareBitmap::CreateCopyFromBuffer(
        &CryptographicBuffer::CreateFromByteArray(bgra)?,
        BitmapPixelFormat::Bgra8,
        width as i32,
        height as i32,
    )?;
    let mut out = Vec::new();
    let read = with_engine(|engine| engine.RecognizeAsync(&bitmap)?.get())?;
    for line in read.Lines()? {
        let mut words = Words::new();
        for word in line.Words()? {
            let text = word.Text()?.to_string().trim().to_string();
            let b = word.BoundingRect()?;
            let rect = Rect::new(
                b.X.round() as i32,
                b.Y.round() as i32,
                (b.X + b.Width).round() as i32,
                (b.Y + b.Height).round() as i32,
            );
            if !text.is_empty() {
                words.push((text, rect));
            }
        }
        if !words.is_empty() {
            out.push(words);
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
            let read = read_text(&picture, width as u32, whole.height() as u32, whole, whole);
            // Which words it makes of them depends on the language; where they are does not.
            let mut found: Vec<i32> = read
                .iter()
                .map(|line| line.rect.center().1 / band)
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

    fn words(line: &[(&str, i32, i32)]) -> Vec<(String, Rect)> {
        line.iter()
            .map(|(text, from, to)| (text.to_string(), Rect::new(*from, 10, *to, 26)))
            .collect()
    }

    #[test]
    fn a_menu_bar_is_several_things_and_a_sentence_is_one() {
        let bar = words(&[
            ("File", 0, 24),
            ("Edit", 60, 84),
            ("Page", 120, 150),
            ("Setup", 155, 190),
        ]);
        let parts = split_at_gaps(bar);
        let texts: Vec<&str> = parts.iter().map(|p| p.text.as_str()).collect();
        assert_eq!(texts, ["File", "Edit", "Page Setup"]);
        assert_eq!(parts[2].rect, Rect::new(120, 10, 190, 26));
        let sentence = words(&[("Save", 0, 30), ("your", 35, 65), ("work", 72, 100)]);
        assert_eq!(split_at_gaps(sentence).len(), 1);
        assert!(split_at_gaps(Vec::new()).is_empty());
    }

    #[test]
    fn chinese_and_japanese_are_put_together_without_spaces() {
        let line = words(&[
            ("\u{8bbe}", 0, 16),
            ("\u{7f6e}", 17, 33),
            ("Wi-Fi", 38, 70),
            ("\u{306e}", 74, 90),
        ]);
        let line = TextLine::of(line).unwrap();
        assert_eq!(line.text, "\u{8bbe}\u{7f6e} Wi-Fi \u{306e}");
        assert_eq!(TextLine::of(Vec::new()), None);
    }

    #[test]
    fn a_word_in_a_line_is_where_it_is_written() {
        let line = words(&[
            ("Open", 0, 30),
            ("the", 35, 55),
            ("Settings", 60, 110),
            ("page", 115, 140),
        ]);
        let line = TextLine::of(line).unwrap();
        let place = |wanted: &str| {
            line.part(wanted, false)
                .map(|(p, _)| (p.text, p.rect.left, p.rect.right))
        };
        assert_eq!(place("settings"), Some(("Settings".into(), 60, 110)));
        assert_eq!(
            place("The  SETTINGS"),
            Some(("the Settings".into(), 35, 110))
        );
        // A part of a word is as exact as it gets.
        assert_eq!(place("ettin"), Some(("Settings".into(), 60, 110)));
        assert_eq!(place("close"), None);
        assert_eq!(place(" "), None);
        let cjk = words(&[
            ("\u{53d1}", 0, 16),
            ("\u{9001}", 17, 33),
            ("\u{6d88}", 34, 50),
        ]);
        let line = TextLine::of(cjk).unwrap();
        let (part, _) = line.part("\u{53d1}\u{9001}", false).unwrap();
        assert_eq!((part.rect.left, part.rect.right), (0, 33));
    }

    /// The recognizer for Chinese read every "Invoice" of a list as a stroke and "nvoice", and
    /// nothing found it.
    #[test]
    fn a_capital_i_that_was_read_as_a_chinese_sign_is_found() {
        let line = |sign: char| {
            let sign = sign.to_string();
            let read = words(&[(&sign, 0, 4), ("nvoice", 5, 40), ("105", 46, 66)]);
            TextLine::of(read).unwrap()
        };
        let read = line('\u{4E28}');
        assert_eq!(read.text, "Invoice 105");
        assert_eq!(read.part("Invoice 1", false).unwrap().0.rect.left, 0);
        for sign in ['\u{300A}', '\u{5DE5}', '|', 'l'] {
            let read = line(sign);
            assert_eq!(read.part("Invoice 105", false), None);
            let (part, name) = read.part("Invoice 105", true).unwrap();
            assert_eq!((part.rect.left, name.as_str()), (0, "Invoice 105"));
        }
        // A line between two things stays one.
        let text = |read: &[(&str, i32, i32)]| TextLine::of(words(read)).unwrap().text;
        let apart = [("File", 0, 20), ("\u{4E28}", 30, 34), ("Edit", 44, 64)];
        assert_eq!(text(&apart), "File \u{4E28} Edit");
        let chinese = [("\u{6587}", 0, 16), ("\u{4E28}", 17, 33)];
        assert_eq!(text(&chinese), "\u{6587}\u{4E28}");
    }

    /// Where small letters were read as others, or a word in two pieces, what a call looked for
    /// was not there, although everybody could see it.
    #[test]
    fn a_word_is_found_as_it_was_read() {
        let menu = words(&[
            ("File", 0, 20),
            ("lnsert", 28, 58),
            ("TooIs", 66, 94),
            ("Messag", 102, 140),
            ("e", 143, 148),
        ]);
        let menu = TextLine::of(menu).unwrap();
        assert_eq!(menu.text, "File lnsert TooIs Messag e");
        let found = |wanted: &str, loosely| {
            let (part, line) = menu.part(wanted, loosely)?;
            Some((part.rect.left, line))
        };
        let line = |text: &str| Some(text.to_string());
        assert_eq!(found("file", false), Some((0, menu.text.clone())));
        assert_eq!(
            found("Message", false).map(|f| f.1),
            line("File lnsert TooIs Message")
        );
        assert_eq!(found("Insert", false), None);
        assert_eq!(
            found("Insert", true),
            Some((28, "File Insert TooIs Messag e".into()))
        );
        assert_eq!(
            found("tools", true).map(|f| f.1),
            line("File lnsert tools Messag e")
        );
        // Not a part of a word: too much looks like it.
        assert_eq!(found("Tool", true), None);
        assert_eq!(found("Delete", true), None);
    }

    /// The recognizer for Chinese reads the signs of a number as wide ones, and as words of their
    /// own, and many a word in pieces.
    #[test]
    fn spaces_are_where_the_letters_are_apart() {
        let text = |line: &[(&str, i32, i32)]| TextLine::of(words(line)).unwrap().text;
        // The letters are 16 pixels high here.
        assert_eq!(text(&[("Ca", 0, 14), ("ncel", 16, 40)]), "Cancel");
        assert_eq!(text(&[("Save", 0, 30), ("as", 34, 48)]), "Save as");
        let price = [
            ("1", 0, 6),
            ("\u{ff0c}", 7, 9),
            ("250", 14, 38),
            ("\u{ff0e}", 39, 41),
            ("00", 45, 61),
        ];
        assert_eq!(text(&price), "1,250.00");
        assert_eq!(text(&[("Name", 0, 30), ("\u{ff1a}", 35, 38)]), "Name:");
        assert_eq!(text(&[("9:30", 0, 30), ("Uhr", 36, 60)]), "9:30 Uhr");
        // In a Chinese sentence the wide sign is the right one.
        let sentence = [
            ("\u{597d}", 0, 16),
            ("\u{ff0c}", 17, 22),
            ("\u{7684}", 26, 42),
        ];
        assert_eq!(text(&sentence), "\u{597d}\u{ff0c}\u{7684}");
    }

    #[test]
    fn small_letters_are_enlarged_before_they_are_read() {
        assert_eq!(enlarged_by(1.0), 2.0);
        assert_eq!(enlarged_by(1.25), 1.8);
        assert_eq!(enlarged_by(1.5), 1.5);
        for scaling in [2.0, 2.5, 3.0] {
            assert_eq!(enlarged_by(scaling), 1.0);
        }
    }

    /// The places are those in the picture as it was taken, also where it was made smaller to be
    /// read at all.
    #[cfg(windows)]
    #[test]
    fn an_enlarged_picture_has_its_words_where_they_are() {
        if !is_winrt_ocr_available() {
            println!("no text recognition on this PC");
            return;
        }
        let (width, band) = (600, 100);
        let picture = picture_of(&["", "the words are here", ""], width, band);
        let place = |ratio| {
            let lines = read_lines(&picture, width as u32, 3 * band as u32, ratio);
            let words = lines.into_iter().flatten().map(|(_, r)| r);
            words.reduce(|a, b| a.union(b)).expect("has words")
        };
        let as_it_is = place(1.0);
        for ratio in [1.5, 2.0, 3.0] {
            let enlarged = place(ratio);
            for (a, b) in [
                (as_it_is.left, enlarged.left),
                (as_it_is.top, enlarged.top),
                (as_it_is.right, enlarged.right),
                (as_it_is.bottom, enlarged.bottom),
            ] {
                assert!((a - b).abs() <= 3, "{ratio}: {as_it_is:?} {enlarged:?}");
            }
        }
        // Wider than the recognizer takes: all monitors side by side.
        let longest = OcrEngine::MaxImageDimension().unwrap() as i32;
        let wide = longest + 2_000;
        let picture = picture_of(&["the words are here"], wide, band);
        let lines = read_lines(&picture, wide as u32, band as u32, 2.0);
        let first = lines.iter().flatten().map(|(_, r)| r.left).min();
        assert!(first.is_some_and(|x| (10..60).contains(&x)), "{lines:?}");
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
