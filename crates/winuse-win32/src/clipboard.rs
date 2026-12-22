//! The clipboard: text, files and pictures.

use std::path::PathBuf;
use std::time::Duration;

use image::RgbImage;
use windows::core::w;
use windows::Win32::Foundation::{HANDLE, HGLOBAL, HWND};
use windows::Win32::Graphics::Gdi::{
    GetDC, GetDIBits, GetObjectW, ReleaseDC, BITMAP, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
    DIB_RGB_COLORS, HBITMAP,
};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, GetClipboardSequenceNumber,
    IsClipboardFormatAvailable, OpenClipboard, RegisterClipboardFormatW, SetClipboardData,
};
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows::Win32::UI::Shell::{DragQueryFileW, DROPFILES, HDROP};
use winuse_common::{WinUseError, WinUseResult};

const CF_BITMAP: u32 = 2;
const CF_UNICODETEXT: u32 = 13;
const CF_HDROP: u32 = 15;
/// `DROPEFFECT_COPY`: pasting the files copies them, it does not move them.
const COPY: u32 = 1;
/// Longest text that is read, in UTF-16 units.
const TEXT_MAX: usize = 2 * 1024 * 1024;
/// Largest picture that is read, in pixels.
const PIXELS_MAX: i64 = 64 * 1024 * 1024;

/// What the clipboard has to offer.
#[derive(Debug, Clone, PartialEq)]
pub enum Clipboard {
    Text(String),
    /// Files that were copied in Explorer or another program.
    Files(Vec<PathBuf>),
    Picture(RgbImage),
    /// Nothing, or something only one program understands.
    Other,
}

/// The clipboard, open until this is dropped. Only one program can have it at a time.
struct Open;

impl Open {
    fn now() -> WinUseResult<Self> {
        // Another program holds it for a moment only: a clipboard history, a remote desktop.
        for attempt in 0..12 {
            if attempt > 0 {
                std::thread::sleep(Duration::from_millis(15));
            }
            // SAFETY: closed again when the value is dropped.
            if unsafe { OpenClipboard(HWND::default()) }.is_ok() {
                return Ok(Self);
            }
        }
        Err(WinUseError::Internal(
            "another program keeps the clipboard busy; try again".into(),
        ))
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        // SAFETY: opened by this value.
        unsafe {
            let _ = CloseClipboard();
        }
    }
}

/// A number that is another one as soon as something else is on the clipboard.
pub fn clipboard_number() -> u32 {
    // SAFETY: a plain call.
    unsafe { GetClipboardSequenceNumber() }
}

/// Read the clipboard: text if there is any, else files, else a picture.
pub fn clipboard_read() -> WinUseResult<Clipboard> {
    let _open = Open::now()?;
    // SAFETY: the clipboard is open; the handles belong to it and are only read.
    unsafe {
        if IsClipboardFormatAvailable(CF_UNICODETEXT).is_ok() {
            return Ok(Clipboard::Text(text()?));
        }
        if IsClipboardFormatAvailable(CF_HDROP).is_ok() {
            return Ok(Clipboard::Files(files()));
        }
        if IsClipboardFormatAvailable(CF_BITMAP).is_ok() {
            if let Some(picture) = picture() {
                return Ok(Clipboard::Picture(picture));
            }
        }
    }
    Ok(Clipboard::Other)
}

/// Only the text of the clipboard.
pub fn clipboard_read_text() -> WinUseResult<String> {
    match clipboard_read()? {
        Clipboard::Text(text) => Ok(text),
        _ => Err(WinUseError::Internal(
            "clipboard does not contain text".into(),
        )),
    }
}

pub fn clipboard_write_text(text: &str) -> WinUseResult<()> {
    let wide: Vec<u16> = text.encode_utf16().chain([0]).collect();
    let bytes: Vec<u8> = wide.iter().flat_map(|unit| unit.to_le_bytes()).collect();
    let _open = Open::now()?;
    // SAFETY: the clipboard is open.
    unsafe {
        let _ = EmptyClipboard();
        put(CF_UNICODETEXT, &bytes)
    }
}

/// Offer files, as if they had been copied in Explorer: a chat window or a mail takes them as
/// attachments when they are pasted.
pub fn clipboard_write_files(paths: &[PathBuf]) -> WinUseResult<()> {
    let list = drop_list(paths);
    let _open = Open::now()?;
    // SAFETY: the clipboard is open.
    unsafe {
        let _ = EmptyClipboard();
        put(CF_HDROP, &list)?;
        put(
            RegisterClipboardFormatW(w!("Preferred DropEffect")),
            &COPY.to_le_bytes(),
        )
    }
}

/// Files the way the clipboard wants them: a header, then the paths with a zero behind each
/// and one more at the end.
fn drop_list(paths: &[PathBuf]) -> Vec<u8> {
    use std::os::windows::ffi::OsStrExt;
    let header = DROPFILES {
        pFiles: std::mem::size_of::<DROPFILES>() as u32,
        fWide: true.into(),
        ..Default::default()
    };
    let size = std::mem::size_of::<DROPFILES>();
    // SAFETY: a plain structure without pointers, read as its bytes.
    let mut out =
        unsafe { std::slice::from_raw_parts((&raw const header).cast::<u8>(), size) }.to_vec();
    for path in paths {
        for unit in path.as_os_str().encode_wide().chain([0]) {
            out.extend(unit.to_le_bytes());
        }
    }
    out.extend([0, 0]);
    out
}

/// Hand `bytes` over to the open clipboard.
unsafe fn put(format: u32, bytes: &[u8]) -> WinUseResult<()> {
    let failed = |e: windows::core::Error| WinUseError::Internal(format!("clipboard: {e}"));
    let memory = GlobalAlloc(GMEM_MOVEABLE, bytes.len()).map_err(failed)?;
    let to = GlobalLock(memory).cast::<u8>();
    if to.is_null() {
        return Err(WinUseError::Internal("clipboard: no memory".into()));
    }
    std::ptr::copy_nonoverlapping(bytes.as_ptr(), to, bytes.len());
    let _ = GlobalUnlock(memory);
    // From here on the memory belongs to Windows.
    SetClipboardData(format, HANDLE(memory.0)).map_err(failed)?;
    Ok(())
}

unsafe fn text() -> WinUseResult<String> {
    let handle = GetClipboardData(CF_UNICODETEXT)
        .map_err(|_| WinUseError::Internal("clipboard does not contain text".into()))?;
    let memory = HGLOBAL(handle.0);
    let from = GlobalLock(memory) as *const u16;
    if from.is_null() {
        return Ok(String::new());
    }
    let length = (0..TEXT_MAX)
        .find(|&n| *from.add(n) == 0)
        .unwrap_or(TEXT_MAX);
    let text = String::from_utf16_lossy(std::slice::from_raw_parts(from, length));
    let _ = GlobalUnlock(memory);
    Ok(text)
}

unsafe fn files() -> Vec<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    let Ok(handle) = GetClipboardData(CF_HDROP) else {
        return Vec::new();
    };
    let list = HDROP(handle.0);
    let count = DragQueryFileW(list, u32::MAX, None).min(1_000);
    (0..count)
        .map(|n| {
            let length = DragQueryFileW(list, n, None) as usize;
            let mut path = vec![0u16; length + 1];
            let copied = DragQueryFileW(list, n, Some(&mut path)) as usize;
            PathBuf::from(std::ffi::OsString::from_wide(&path[..copied]))
        })
        .collect()
}

/// The picture on the clipboard. Windows turns the other picture formats into this one.
unsafe fn picture() -> Option<RgbImage> {
    let bitmap = HBITMAP(GetClipboardData(CF_BITMAP).ok()?.0);
    let mut about = BITMAP::default();
    let size = std::mem::size_of::<BITMAP>() as i32;
    if GetObjectW(bitmap, size, Some((&raw mut about).cast())) == 0 {
        return None;
    }
    let (width, height) = (about.bmWidth, about.bmHeight.abs());
    if width <= 0 || height <= 0 || i64::from(width) * i64::from(height) > PIXELS_MAX {
        return None;
    }
    let mut info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height, // top-down
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bgra = vec![0u8; width as usize * height as usize * 4];
    let screen = GetDC(HWND::default());
    let lines = GetDIBits(
        screen,
        bitmap,
        0,
        height as u32,
        Some(bgra.as_mut_ptr().cast()),
        &mut info,
        DIB_RGB_COLORS,
    );
    ReleaseDC(HWND::default(), screen);
    let rgb = bgra
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|[b, g, r, _]| [*r, *g, *b])
        .collect();
    (lines == height)
        .then(|| RgbImage::from_raw(width as u32, height as u32, rgb))
        .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The clipboard belongs to the person who runs the tests, so only the bytes are looked
    /// at that would go there.
    #[test]
    fn a_list_of_files_has_the_form_that_explorer_reads() {
        let paths = [r"C:\a.txt", r"D:\Ordner\\u{65e5}.pdf"].map(PathBuf::from);
        let list = drop_list(&paths);
        assert_eq!(list[..4], 20u32.to_le_bytes(), "where the paths begin");
        assert_eq!(list[16..20], 1u32.to_le_bytes(), "wide characters");
        let units: Vec<u16> = list[20..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|unit| u16::from_le_bytes(*unit))
            .collect();
        let text = String::from_utf16(&units).unwrap();
        assert_eq!(text, "C:\\a.txt\0D:\\Ordner\\\\u{65e5}.pdf\0\0");
        assert_eq!(drop_list(&[]).len(), 22);
    }
}
