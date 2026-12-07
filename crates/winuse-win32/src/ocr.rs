use std::time::Instant;
use winuse_common::{ElementNode, Rect};

#[cfg(windows)]
use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
#[cfg(windows)]
use windows::Media::Ocr::OcrEngine;
#[cfg(windows)]
use windows::Security::Cryptography::CryptographicBuffer;

pub struct OcrOutcome {
    pub elements: Vec<ElementNode>,
    pub elapsed_ms: f64,
}

/// Offline Windows WinRT OCR (`Windows.Media.Ocr`) directly over BGRA capture buffer (zero subprocess overhead).
pub fn run_winrt_ocr_bgra(
    bgra: &[u8],
    width: u32,
    height: u32,
    capture_rect: Rect,
    start_element_id: u32,
    max_elements: usize,
) -> OcrOutcome {
    let t0 = Instant::now();
    #[cfg(windows)]
    {
        match ocr_impl(
            bgra,
            width,
            height,
            capture_rect,
            start_element_id,
            max_elements,
        ) {
            Ok(elements) => OcrOutcome {
                elements,
                elapsed_ms: t0.elapsed().as_secs_f64() * 1000.0,
            },
            Err(e) => {
                tracing::debug!("WinRT OCR fallback unavailable: {e}");
                OcrOutcome {
                    elements: Vec::new(),
                    elapsed_ms: t0.elapsed().as_secs_f64() * 1000.0,
                }
            }
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (
            bgra,
            width,
            height,
            capture_rect,
            start_element_id,
            max_elements,
        );
        OcrOutcome {
            elements: Vec::new(),
            elapsed_ms: t0.elapsed().as_secs_f64() * 1000.0,
        }
    }
}

#[cfg(windows)]
fn ocr_impl(
    bgra: &[u8],
    width: u32,
    height: u32,
    capture_rect: Rect,
    start_element_id: u32,
    max_elements: usize,
) -> windows::core::Result<Vec<ElementNode>> {
    let engine = OcrEngine::TryCreateFromUserProfileLanguages()?;
    let ibuf = CryptographicBuffer::CreateFromByteArray(bgra)?;
    let bitmap = SoftwareBitmap::CreateCopyFromBuffer(
        &ibuf,
        BitmapPixelFormat::Bgra8,
        width as i32,
        height as i32,
    )?;

    let result = engine.RecognizeAsync(&bitmap)?.get()?;
    let lines = result.Lines()?;
    let line_count = lines.Size()?;
    let mut out = Vec::with_capacity(line_count.min(max_elements as u32) as usize);
    let mut next_id = start_element_id;

    for i in 0..line_count {
        if out.len() >= max_elements {
            break;
        }
        let line = lines.GetAt(i)?;
        let text = line.Text()?.to_string();
        let trimmed = text.trim();
        if trimmed.is_empty() {
            continue;
        }
        let words = line.Words()?;
        let wcount = words.Size()?;
        if wcount == 0 {
            continue;
        }
        let mut left = f32::MAX;
        let mut top = f32::MAX;
        let mut right = f32::MIN;
        let mut bottom = f32::MIN;
        for wi in 0..wcount {
            let word = words.GetAt(wi)?;
            let b = word.BoundingRect()?;
            left = left.min(b.X);
            top = top.min(b.Y);
            right = right.max(b.X + b.Width);
            bottom = bottom.max(b.Y + b.Height);
        }
        if right <= left || bottom <= top {
            continue;
        }
        let screen_rect = Rect::new(
            capture_rect.left + left.round() as i32,
            capture_rect.top + top.round() as i32,
            capture_rect.left + right.round() as i32,
            capture_rect.top + bottom.round() as i32,
        );
        out.push(ElementNode {
            element_id: next_id,
            name: trimmed.to_string(),
            control_type: "OcrText".to_string(),
            automation_id: String::new(),
            class_name: String::new(),
            value: None,
            rect: screen_rect,
            image_rect: screen_rect,
            is_enabled: true,
            is_password: false,
            is_interactive: true,
            source: "ocr".to_string(),
            patterns: Vec::new(),
            hwnd: 0,
            native_hwnd: 0,
            runtime_id: Vec::new(),
        });
        next_id += 1;
    }

    Ok(out)
}

#[cfg(windows)]
pub fn is_winrt_ocr_available() -> bool {
    OcrEngine::TryCreateFromUserProfileLanguages().is_ok()
}

#[cfg(not(windows))]
pub fn is_winrt_ocr_available() -> bool {
    false
}
