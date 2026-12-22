//! Pixels of the screen from the Desktop Duplication API, and what changed in them.
//!
//! Copying a full HD screen with GDI takes tens of milliseconds, because Windows reads the
//! composed picture back from the graphics card line by line. Duplication hands out the
//! picture itself, together with the places that changed since the last time, so a
//! screenshot costs a few milliseconds and the server can tell when the screen has come to
//! rest after an action.
//!
//! Opening the connection takes a few hundred milliseconds (a graphics device has to be made),
//! so it happens on a thread of its own while GDI does the work, and it is closed again when
//! it has not been used for a while. Everything here can fail at any time (a mode change, a
//! UAC prompt, a graphics driver without support, a rotated screen); then GDI takes over.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use windows::core::Interface;
use windows::Win32::Foundation::{HMODULE, RECT};
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_UNKNOWN;
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Texture2D, D3D11_BOX,
    D3D11_CPU_ACCESS_READ, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_MAPPED_SUBRESOURCE,
    D3D11_MAP_READ, D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC, D3D11_USAGE_STAGING,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_MODE_ROTATION_IDENTITY, DXGI_MODE_ROTATION_UNSPECIFIED,
    DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, IDXGIAdapter1, IDXGIFactory1, IDXGIOutput1, IDXGIOutputDuplication,
    IDXGIResource, DXGI_ERROR_WAIT_TIMEOUT, DXGI_OUTDUPL_FRAME_INFO, DXGI_OUTDUPL_MOVE_RECT,
};
use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CMONITORS};
use winuse_common::Rect;

use crate::capture::copy_with_gdi;

/// The connection is closed when nobody has used it for this long.
const IDLE: Duration = Duration::from_secs(30);
/// After a failure it is not tried again for this long.
const RETRY_AFTER: Duration = Duration::from_secs(60);
/// A first copy slower than this means that GDI is no worse (a software renderer).
const SLOW_COPY: Duration = Duration::from_millis(40);
/// More changed places than this are read as one.
const MANY_RECTS: usize = 24;

enum State {
    Closed,
    /// A thread is opening it.
    Opening,
    Open(u64, Desktop),
    Unavailable(Instant),
}

static STATE: Mutex<State> = Mutex::new(State::Closed);

/// The connection broke: the screen mode changed, or another desktop is on the screen.
struct Lost;

/// Which connection it is. What has changed is only known as long as one lasts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct Connection(u64);

struct Desktop {
    factory: IDXGIFactory1,
    outputs: Vec<Output>,
    /// `outputs` are all monitors, so what lies outside of them is not on any screen.
    all: bool,
    used: Instant,
}

// SAFETY: Direct3D 11 and DXGI objects are not bound to a thread. They must not be used by two
// threads at the same time, which the mutex around `STATE` rules out.
unsafe impl Send for Desktop {}

struct Output {
    rect: Rect,
    context: ID3D11DeviceContext,
    duplication: IDXGIOutputDuplication,
    staging: ID3D11Texture2D,
    /// The last picture of the screen, BGRA without padding.
    pixels: Vec<u8>,
    complete: bool,
    /// What a screenshot has found changed. Whoever waits for changes has not seen it yet.
    untold: Vec<Rect>,
}

/// Open the connection in the background, unless it is open or was refused a moment ago.
pub(crate) fn warm_up() {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    {
        let mut state = STATE.lock();
        match &*state {
            State::Closed => {}
            State::Unavailable(since) if since.elapsed() >= RETRY_AFTER => {}
            _ => return,
        }
        *state = State::Opening;
    }
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let started = std::thread::Builder::new()
        .name("deskuse-screen".into())
        .spawn(move || {
            let opened = Desktop::open();
            *STATE.lock() = match opened {
                Some(desktop) => State::Open(id, desktop),
                None => State::Unavailable(Instant::now()),
            };
            close_when_idle(id);
        });
    if started.is_err() {
        *STATE.lock() = State::Unavailable(Instant::now());
    }
}

/// Whether this PC does not hand out the picture of its screen.
pub(crate) fn was_refused() -> bool {
    matches!(&*STATE.lock(), State::Unavailable(since) if since.elapsed() < RETRY_AFTER)
}

fn close_when_idle(id: u64) {
    loop {
        std::thread::sleep(IDLE / 6);
        let mut state = STATE.lock();
        match &*state {
            State::Open(open, desktop) if *open == id => {
                if desktop.used.elapsed() >= IDLE {
                    *state = State::Closed;
                    return;
                }
            }
            _ => return,
        }
    }
}

/// Use the connection if there is one. A lost one is closed and opened again in the
/// background.
fn with_desktop<T>(
    use_it: impl FnOnce(Connection, &mut Desktop) -> Result<Option<T>, Lost>,
) -> Option<T> {
    let mut state = STATE.lock();
    let State::Open(id, desktop) = &mut *state else {
        drop(state);
        warm_up();
        return None;
    };
    desktop.used = Instant::now();
    match use_it(Connection(*id), desktop) {
        Ok(result) => result,
        Err(Lost) => {
            *state = State::Closed;
            drop(state);
            warm_up();
            None
        }
    }
}

/// The pixels of `rect` in screen coordinates, BGRA. `None`: use GDI this time.
pub(crate) fn grab(rect: Rect) -> Option<Vec<u8>> {
    if !rect.is_valid() {
        return None;
    }
    with_desktop(|_, desktop| desktop.grab(rect))
}

/// Forget what has changed so far. The next [`next_change`] with the connection that is
/// returned reports only what comes after this. `None` when changes cannot be seen here.
pub(crate) fn forget_changes() -> Option<Connection> {
    with_desktop(|connection, desktop| {
        desktop.check()?;
        for output in &mut desktop.outputs {
            output.catch_up()?;
            output.untold.clear();
        }
        Ok(Some(connection))
    })
}

/// What happened on the screen.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Change {
    /// Something inside of this place looks different now.
    At(Rect),
    Nothing,
}

/// Wait at most `wait` for a change inside `region`. Only pixels that really look different
/// count: many programs draw the same picture again, and the overlay, which no screenshot
/// contains, moves too. `counts` can leave places out of account. `None` when changes cannot be
/// seen here: there is no connection, it is another one than `since`, or `region` lies on a
/// monitor that is not watched.
pub(crate) fn next_change(
    since: Connection,
    region: Rect,
    wait: Duration,
    counts: &dyn Fn(Rect) -> bool,
) -> Option<Change> {
    with_desktop(|connection, desktop| {
        desktop.check()?;
        if connection != since || !desktop.sees(region) {
            return Ok(None);
        }
        let mut parts: Vec<&mut Output> = desktop
            .outputs
            .iter_mut()
            .filter(|o| o.rect.intersects(&region))
            .collect();
        let deadline = Instant::now() + wait;
        let alone = parts.len() == 1;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            let mut seen: Option<Rect> = None;
            for output in &mut parts {
                let wait = if alone { left.as_millis() as u32 } else { 0 };
                let changed = match std::mem::take(&mut output.untold) {
                    untold if untold.is_empty() => output.next(wait)?.unwrap_or_default(),
                    untold => untold,
                };
                for place in changed {
                    if let Some(inside) = place.intersection(region).filter(|p| counts(*p)) {
                        seen = Some(seen.map_or(inside, |s| s.union(inside)));
                    }
                }
            }
            if let Some(place) = seen {
                return Ok(Some(Change::At(place)));
            }
            if left.is_zero() {
                return Ok(Some(Change::Nothing));
            }
            if !alone {
                std::thread::sleep(left.min(Duration::from_millis(4)));
            }
        }
    })
}

impl Desktop {
    fn open() -> Option<Self> {
        let mut outputs = Vec::new();
        // SAFETY: plain DXGI calls; the enumerations end with an error.
        let (factory, monitors) = unsafe {
            let factory: IDXGIFactory1 = CreateDXGIFactory1().ok()?;
            for adapter in (0..).map_while(|n| factory.EnumAdapters1(n).ok()) {
                outputs.extend(open_adapter(&adapter));
            }
            (factory, GetSystemMetrics(SM_CMONITORS))
        };
        if outputs.is_empty() {
            return None;
        }
        Some(Self {
            factory,
            all: outputs.len() == usize::try_from(monitors).unwrap_or(0),
            outputs,
            used: Instant::now(),
        })
    }

    /// Monitors that were added, removed or moved show up here before they cause an error.
    fn check(&self) -> Result<(), Lost> {
        // SAFETY: plain call.
        if unsafe { self.factory.IsCurrent() }.as_bool() {
            Ok(())
        } else {
            Err(Lost)
        }
    }

    /// Whether everything of `rect` that is on a monitor can be seen from here. A monitor that
    /// stands upright, or one its driver does not hand out, cannot.
    fn sees(&self, rect: Rect) -> bool {
        let seen: i64 = self
            .outputs
            .iter()
            .filter_map(|o| o.rect.intersection(rect))
            .map(|r| r.area())
            .sum();
        seen > 0 && (seen >= rect.area() || self.all)
    }

    fn grab(&mut self, rect: Rect) -> Result<Option<Vec<u8>>, Lost> {
        self.check()?;
        if !self.sees(rect) {
            return Ok(None);
        }
        for output in &mut self.outputs {
            if output.rect.intersects(&rect) {
                output.catch_up()?;
            }
        }
        if let Some(output) = self.outputs.iter().find(|o| o.rect == rect) {
            return Ok(Some(output.pixels.clone()));
        }
        let (width, height) = (rect.width() as usize, rect.height() as usize);
        let mut out = vec![0u8; width * height * 4];
        for output in &self.outputs {
            let Some(part) = output.rect.intersection(rect) else {
                continue;
            };
            let from = output.rect.width() as usize * 4;
            let length = part.width() as usize * 4;
            for y in part.top..part.bottom {
                let source = (y - output.rect.top) as usize * from
                    + (part.left - output.rect.left) as usize * 4;
                let target =
                    ((y - rect.top) as usize * width + (part.left - rect.left) as usize) * 4;
                out[target..target + length]
                    .copy_from_slice(&output.pixels[source..source + length]);
            }
        }
        Ok(Some(out))
    }
}

/// The outputs of one graphics card that can be used.
fn open_adapter(adapter: &IDXGIAdapter1) -> Vec<Output> {
    let mut device: Option<(ID3D11Device, ID3D11DeviceContext)> = None;
    let mut found = Vec::new();
    // SAFETY: plain DXGI and Direct3D calls whose results are checked.
    unsafe {
        for output in (0..).map_while(|n| adapter.EnumOutputs(n).ok()) {
            let Ok(about) = output.GetDesc() else {
                continue;
            };
            if !about.AttachedToDesktop.as_bool() {
                continue;
            }
            if device.is_none() {
                let (mut made, mut context) = (None, None);
                let result = D3D11CreateDevice(
                    adapter,
                    D3D_DRIVER_TYPE_UNKNOWN,
                    HMODULE::default(),
                    D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                    None,
                    D3D11_SDK_VERSION,
                    Some(&mut made),
                    None,
                    Some(&mut context),
                );
                device = made.zip(context).filter(|_| result.is_ok());
            }
            let Some((device, context)) = &device else {
                return found;
            };
            let at = about.DesktopCoordinates;
            let rect = Rect::new(at.left, at.top, at.right, at.bottom);
            let opened = output
                .cast::<IDXGIOutput1>()
                .ok()
                .and_then(|output| Output::open(&output, device, context, rect));
            if let Some(output) = opened {
                found.push(output);
            }
        }
    }
    found
}

impl Output {
    fn open(
        output: &IDXGIOutput1,
        device: &ID3D11Device,
        context: &ID3D11DeviceContext,
        rect: Rect,
    ) -> Option<Self> {
        let (width, height) = (rect.width() as u32, rect.height() as u32);
        // SAFETY: plain DXGI and Direct3D calls whose results are checked.
        let (duplication, staging) = unsafe {
            let duplication = output.DuplicateOutput(device).ok()?;
            let about = duplication.GetDesc();
            let upright = about.Rotation == DXGI_MODE_ROTATION_IDENTITY
                || about.Rotation == DXGI_MODE_ROTATION_UNSPECIFIED;
            let mode = about.ModeDesc;
            if !upright
                || mode.Format != DXGI_FORMAT_B8G8R8A8_UNORM
                || (mode.Width, mode.Height) != (width, height)
            {
                return None;
            }
            let mut staging = None;
            device
                .CreateTexture2D(
                    &D3D11_TEXTURE2D_DESC {
                        Width: width,
                        Height: height,
                        MipLevels: 1,
                        ArraySize: 1,
                        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                        SampleDesc: DXGI_SAMPLE_DESC {
                            Count: 1,
                            Quality: 0,
                        },
                        Usage: D3D11_USAGE_STAGING,
                        BindFlags: 0,
                        CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
                        MiscFlags: 0,
                    },
                    None,
                    Some(&mut staging),
                )
                .ok()?;
            (duplication, staging?)
        };
        let mut opened = Self {
            rect,
            context: context.clone(),
            duplication,
            staging,
            pixels: vec![0; width as usize * height as usize * 4],
            complete: false,
            untold: Vec::new(),
        };
        opened.is_true_to_the_screen().then_some(opened)
    }

    /// Some drivers and remote sessions hand out black or old pictures. The first ones are
    /// compared with what GDI sees before anything here is believed.
    fn is_true_to_the_screen(&mut self) -> bool {
        for _ in 0..4 {
            let started = Instant::now();
            if self.next(120).is_err() {
                return false;
            }
            if self.complete && started.elapsed() > SLOW_COPY + Duration::from_millis(120) {
                return false;
            }
            let Some(seen) = copy_with_gdi(self.rect) else {
                return false;
            };
            if self.catch_up().is_err() {
                return false;
            }
            if self.complete && alike(&self.pixels, &seen) {
                return true;
            }
        }
        false
    }

    /// Take in everything that has changed up to now.
    fn catch_up(&mut self) -> Result<(), Lost> {
        // More than a few frames in a row means that the screen moves all the time; the
        // newest picture is good enough then.
        for _ in 0..4 {
            let Some(changed) = self.next(0)? else {
                break;
            };
            self.untold.extend(changed);
        }
        if self.untold.len() > MANY_RECTS {
            let whole = self.untold.drain(..).reduce(|a, b| a.union(b));
            self.untold.extend(whole);
        }
        Ok(())
    }

    /// Take in the next picture, waiting at most `wait_ms` for one: the places that look
    /// different, in screen coordinates. `None` when there was no new picture.
    fn next(&mut self, wait_ms: u32) -> Result<Option<Vec<Rect>>, Lost> {
        let mut info = DXGI_OUTDUPL_FRAME_INFO::default();
        let mut resource: Option<IDXGIResource> = None;
        // SAFETY: both structures are valid for the call. A frame that was acquired is
        // released below, whatever happens in between.
        match unsafe {
            self.duplication
                .AcquireNextFrame(wait_ms, &mut info, &mut resource)
        } {
            Ok(()) => {}
            Err(e) if e.code() == DXGI_ERROR_WAIT_TIMEOUT => return Ok(None),
            Err(_) => return Err(Lost),
        }
        // Without a present time only the mouse pointer has moved, which is not in the picture.
        let changed = if info.LastPresentTime == 0 && self.complete {
            Some(Vec::new())
        } else {
            resource
                .and_then(|r| r.cast::<ID3D11Texture2D>().ok())
                .and_then(|picture| {
                    let places = self.places(&info);
                    self.take_in(&picture, &places)
                })
        };
        // SAFETY: the frame acquired above.
        let released = unsafe { self.duplication.ReleaseFrame() };
        match (changed, released) {
            (Some(changed), Ok(())) => Ok(Some(changed)),
            _ => Err(Lost),
        }
    }

    /// The places of the new picture that may be different, relative to the output.
    fn places(&self, info: &DXGI_OUTDUPL_FRAME_INFO) -> Vec<Rect> {
        let whole = Rect::new(0, 0, self.rect.width(), self.rect.height());
        if !self.complete {
            return vec![whole];
        }
        let bytes = info.TotalMetadataBufferSize as usize;
        let mut places: Vec<Rect> = Vec::new();
        // SAFETY: the buffers are at least as large as the sizes passed along.
        unsafe {
            let mut needed = 0u32;
            let count = bytes / std::mem::size_of::<DXGI_OUTDUPL_MOVE_RECT>() + 1;
            let mut moved = vec![DXGI_OUTDUPL_MOVE_RECT::default(); count];
            let size = std::mem::size_of_val(moved.as_slice()) as u32;
            let ok = self
                .duplication
                .GetFrameMoveRects(size, moved.as_mut_ptr(), &mut needed);
            if ok.is_err() {
                return vec![whole];
            }
            let count = needed as usize / std::mem::size_of::<DXGI_OUTDUPL_MOVE_RECT>();
            places.extend(
                moved
                    .iter()
                    .take(count)
                    .map(|m| from_rect(m.DestinationRect)),
            );

            let count = bytes / std::mem::size_of::<RECT>() + 1;
            let mut dirty = vec![RECT::default(); count];
            let size = std::mem::size_of_val(dirty.as_slice()) as u32;
            let ok = self
                .duplication
                .GetFrameDirtyRects(size, dirty.as_mut_ptr(), &mut needed);
            if ok.is_err() {
                return vec![whole];
            }
            let count = needed as usize / std::mem::size_of::<RECT>();
            places.extend(dirty.iter().take(count).copied().map(from_rect));
        }
        let mut places: Vec<Rect> = places
            .into_iter()
            .filter_map(|r| r.intersection(whole))
            .collect();
        if places.len() > MANY_RECTS {
            places = places
                .into_iter()
                .reduce(|a, b| a.union(b))
                .into_iter()
                .collect();
        }
        places
    }

    /// Copy `places` of `picture` into `pixels`; the parts that were really different, in
    /// screen coordinates.
    fn take_in(&mut self, picture: &ID3D11Texture2D, places: &[Rect]) -> Option<Vec<Rect>> {
        let (width, height) = (self.rect.width() as usize, self.rect.height() as usize);
        let mut changed = Vec::new();
        // SAFETY: both textures have the size of the output and `places` lie inside of it.
        // The mapped memory holds `height` lines of `RowPitch` bytes, the last one at least
        // `width` pixels long, until it is unmapped.
        unsafe {
            for r in places {
                let part = D3D11_BOX {
                    left: r.left as u32,
                    top: r.top as u32,
                    front: 0,
                    right: r.right as u32,
                    bottom: r.bottom as u32,
                    back: 1,
                };
                self.context.CopySubresourceRegion(
                    &self.staging,
                    0,
                    part.left,
                    part.top,
                    0,
                    picture,
                    0,
                    Some(&part),
                );
            }
            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            self.context
                .Map(&self.staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))
                .ok()?;
            let pitch = mapped.RowPitch as usize;
            let new = std::slice::from_raw_parts(
                mapped.pData.cast::<u8>(),
                pitch * (height - 1) + width * 4,
            );
            for r in places {
                changed.extend(take_over(&mut self.pixels, width, new, pitch, *r));
            }
            self.context.Unmap(&self.staging, 0);
        }
        self.complete = true;
        let (dx, dy) = (self.rect.left, self.rect.top);
        for r in &mut changed {
            *r = Rect::new(r.left + dx, r.top + dy, r.right + dx, r.bottom + dy);
        }
        Some(changed)
    }
}

fn from_rect(r: RECT) -> Rect {
    Rect::new(r.left, r.top, r.right, r.bottom)
}

/// Copy `rect` of `new` (`pitch` bytes per line) into `old` (`width` pixels per line). Returns
/// the smallest rectangle around the pixels that were different, or `None` when none was.
fn take_over(old: &mut [u8], width: usize, new: &[u8], pitch: usize, rect: Rect) -> Option<Rect> {
    let (left, right) = (rect.left as usize, rect.right as usize);
    let mut changed: Option<Rect> = None;
    for y in rect.top as usize..rect.bottom as usize {
        let from = &new[y * pitch + left * 4..y * pitch + right * 4];
        let to = &mut old[(y * width + left) * 4..(y * width + right) * 4];
        if from == to {
            continue;
        }
        let whole = changed.is_some_and(|c| c.left == rect.left && c.right == rect.right);
        let (first, last) = if whole {
            (0, right - left - 1)
        } else {
            let mut pairs = from.as_chunks::<4>().0.iter().zip(to.as_chunks::<4>().0);
            let first = pairs.position(|(a, b)| a != b).unwrap_or(0);
            let last = pairs.rposition(|(a, b)| a != b);
            (first, last.map_or(first, |n| first + 1 + n))
        };
        let line = Rect::new(
            (left + first) as i32,
            y as i32,
            (left + last + 1) as i32,
            y as i32 + 1,
        );
        changed = Some(changed.map_or(line, |c| c.union(line)));
        to.copy_from_slice(from);
    }
    changed
}

/// Whether two pictures of the same screen, taken a moment apart, show the same thing. Looks
/// at a few thousand points; a video may play in a part of them.
fn alike(a: &[u8], b: &[u8]) -> bool {
    let (a, b) = (a.as_chunks::<4>().0, b.as_chunks::<4>().0);
    if a.len() != b.len() || a.is_empty() {
        return false;
    }
    // A step that is no multiple of any usual line length, so the points spread out.
    let step = (a.len() / 4_001).max(1) | 1;
    let near = |x: u8, y: u8| x.abs_diff(y) <= 6;
    let points = a.iter().zip(b).step_by(step);
    let total = points.len();
    let same = points
        .filter(|(a, b)| near(a[0], b[0]) && near(a[1], b[1]) && near(a[2], b[2]))
        .count();
    same * 10 >= total * 7
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: usize = 8;

    fn picture(pitch: usize, marks: &[(usize, usize)]) -> Vec<u8> {
        let mut p = vec![7u8; pitch * 6];
        for (x, y) in marks {
            p[y * pitch + x * 4] = 200;
        }
        p
    }

    #[test]
    fn only_pixels_that_look_different_count_as_a_change() {
        let pitch = W * 4 + 16;
        let mut old = picture(W * 4, &[]);
        let whole = Rect::new(0, 0, W as i32, 6);

        // Drawn again with the same content.
        assert_eq!(
            take_over(&mut old, W, &picture(pitch, &[]), pitch, whole),
            None
        );

        // A caret: one pixel wide, two lines high.
        let caret = picture(pitch, &[(3, 2), (3, 3)]);
        assert_eq!(
            take_over(&mut old, W, &caret, pitch, whole),
            Some(Rect::new(3, 2, 4, 4))
        );
        assert_eq!(old[(2 * W + 3) * 4], 200, "the new picture is kept");
        assert_eq!(take_over(&mut old, W, &caret, pitch, whole), None);

        // Two places: the rectangle around both.
        let two = picture(pitch, &[(3, 2), (3, 3), (1, 1), (6, 5)]);
        assert_eq!(
            take_over(&mut old, W, &two, pitch, whole),
            Some(Rect::new(1, 1, 7, 6))
        );
    }

    #[test]
    fn nothing_outside_of_the_given_place_is_read_or_written() {
        let pitch = W * 4;
        let mut old = picture(pitch, &[]);
        let new = picture(pitch, &[(0, 0), (4, 2), (7, 5)]);
        let place = Rect::new(2, 1, 6, 4);
        assert_eq!(
            take_over(&mut old, W, &new, pitch, place),
            Some(Rect::new(4, 2, 5, 3))
        );
        assert_eq!(old, picture(pitch, &[(4, 2)]));
    }

    #[test]
    fn a_change_over_the_whole_width_is_measured_right_in_every_line() {
        let pitch = W * 4;
        let mut old = picture(pitch, &[]);
        let marks: Vec<_> = (0..W).map(|x| (x, 0)).chain([(5, 4)]).collect();
        assert_eq!(
            take_over(
                &mut old,
                W,
                &picture(pitch, &marks),
                pitch,
                Rect::new(0, 0, 8, 6)
            ),
            Some(Rect::new(0, 0, 8, 5))
        );
    }

    #[test]
    fn a_black_or_old_picture_is_not_believed() {
        let screen: Vec<u8> = (0..400 * 300 * 4).map(|n| (n * 31 % 251) as u8).collect();
        assert!(alike(&screen, &screen));
        assert!(!alike(&vec![0; screen.len()], &screen));
        assert!(!alike(&screen[4..], &screen));
        // A video that covers a quarter of the screen.
        let mut playing = screen.clone();
        for v in &mut playing[..400 * 75 * 4] {
            *v = v.wrapping_add(90);
        }
        assert!(alike(&playing, &screen));
    }
}
