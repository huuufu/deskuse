//! A small software canvas for the overlay.
//!
//! Shapes are signed distance fields: a function that says how far a point is from an edge,
//! negative inside. That gives exact anti-aliasing at every size and scale factor, and soft
//! shadows and glows for free, without a graphics device. The windows are small, so this is
//! cheap: a pointer frame is about 200 x 200 pixels.

/// A colour with straight (not premultiplied) alpha; every part is 0..=1.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Rgba {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Rgba {
    /// Opaque colour from `0xRRGGBB`.
    pub const fn hex(rgb: u32) -> Self {
        Self {
            r: ((rgb >> 16) & 0xff) as f32 / 255.0,
            g: ((rgb >> 8) & 0xff) as f32 / 255.0,
            b: (rgb & 0xff) as f32 / 255.0,
            a: 1.0,
        }
    }

    /// The same colour with its alpha multiplied by `factor`.
    pub fn fade(self, factor: f32) -> Self {
        Self {
            a: self.a * factor,
            ..self
        }
    }

    /// This colour on top of `under`, as one colour with straight alpha.
    pub fn over(self, under: Self) -> Self {
        let rest = under.a * (1.0 - self.a);
        let a = self.a + rest;
        if a <= 0.0 {
            return Self { a: 0.0, ..self };
        }
        Self {
            r: (self.r * self.a + under.r * rest) / a,
            g: (self.g * self.a + under.g * rest) / a,
            b: (self.b * self.a + under.b * rest) / a,
            a,
        }
    }

    pub fn mix(self, other: Self, t: f32) -> Self {
        let t = t.clamp(0.0, 1.0);
        let lerp = |a: f32, b: f32| a + (b - a) * t;
        Self {
            r: lerp(self.r, other.r),
            g: lerp(self.g, other.g),
            b: lerp(self.b, other.b),
            a: lerp(self.a, other.a),
        }
    }
}

/// A region of the canvas in pixels; the painter visits every pixel whose centre is inside.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Area {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

impl Area {
    pub fn around(cx: f32, cy: f32, half_w: f32, half_h: f32) -> Self {
        Self {
            left: cx - half_w,
            top: cy - half_h,
            right: cx + half_w,
            bottom: cy + half_h,
        }
    }
}

/// Premultiplied pixels in the order Windows wants them: blue, green, red, alpha.
pub(crate) struct Canvas {
    width: usize,
    height: usize,
    /// Columns that may be painted.
    clip: (usize, usize),
    px: Vec<[f32; 4]>,
}

impl Canvas {
    pub fn new(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            clip: (0, width),
            px: vec![[0.0; 4]; width * height],
        }
    }

    /// An empty canvas of the given size that keeps the allocation.
    pub fn reset(&mut self, width: usize, height: usize) {
        self.width = width;
        self.height = height;
        self.clip = (0, width);
        self.px.clear();
        self.px.resize(width * height, [0.0; 4]);
    }

    pub fn width(&self) -> usize {
        self.width
    }

    pub fn height(&self) -> usize {
        self.height
    }

    /// Paint only between these columns until the next `reset`.
    pub fn clip_columns(&mut self, from: f32, to: f32) {
        let from = (from.max(0.0) as usize).min(self.width);
        self.clip = (from, (to.max(0.0) as usize).clamp(from, self.width));
    }

    /// Paint `area`: `color` gets the centre of each pixel and returns what goes over it.
    #[inline]
    pub fn paint(&mut self, area: Area, color: impl Fn(f32, f32) -> Rgba) {
        let x0 = (area.left.floor().max(0.0) as usize).max(self.clip.0);
        let y0 = area.top.floor().max(0.0) as usize;
        let x1 = (area.right.ceil().max(0.0) as usize).min(self.clip.1);
        let y1 = (area.bottom.ceil().max(0.0) as usize).min(self.height);
        for y in y0..y1 {
            let row = &mut self.px[y * self.width..(y + 1) * self.width];
            for (x, dst) in row.iter_mut().enumerate().take(x1).skip(x0) {
                let c = color(x as f32 + 0.5, y as f32 + 0.5);
                if c.a <= 0.0 {
                    continue;
                }
                let a = c.a.min(1.0);
                let keep = 1.0 - a;
                dst[0] = c.b * a + dst[0] * keep;
                dst[1] = c.g * a + dst[1] * keep;
                dst[2] = c.r * a + dst[2] * keep;
                dst[3] = a + dst[3] * keep;
            }
        }
    }

    /// Take away what is painted in `area`: `part` says how much of it at each pixel.
    pub fn erase(&mut self, area: Area, part: impl Fn(f32, f32) -> f32) {
        let (x0, y0) = (area.left.max(0.0) as usize, area.top.max(0.0) as usize);
        let x1 = (area.right.ceil().max(0.0) as usize).min(self.width);
        let y1 = (area.bottom.ceil().max(0.0) as usize).min(self.height);
        for y in y0..y1 {
            let row = &mut self.px[y * self.width..(y + 1) * self.width];
            for (x, dst) in row.iter_mut().enumerate().take(x1).skip(x0) {
                let keep = 1.0 - part(x as f32 + 0.5, y as f32 + 0.5).clamp(0.0, 1.0);
                *dst = dst.map(|v| v * keep);
            }
        }
    }

    /// The pixels as 8-bit BGRA with straight alpha, as icons have them.
    pub fn straight_bgra(&self) -> Vec<u8> {
        let straight = |[b, g, r, a]: &[f32; 4]| {
            let un = if *a > 0.0 { 1.0 / a } else { 0.0 };
            [b * un, g * un, r * un, *a].map(|v| quantize(v, 0.0))
        };
        self.px.iter().flat_map(straight).collect()
    }

    /// Paint a coverage mask (text) in one colour with its top left corner at `x`, `y`. Whole
    /// pixels only: a mask is already anti-aliased, and moving it by a fraction blurs it.
    pub fn mask(&mut self, x: i32, y: i32, width: usize, coverage: &[u8], color: Rgba) {
        if width == 0 {
            return;
        }
        for (row, line) in coverage.chunks_exact(width).enumerate() {
            let cy = y + row as i32;
            if cy < 0 || cy as usize >= self.height {
                continue;
            }
            for (col, &cover) in line.iter().enumerate() {
                let cx = x + col as i32;
                if cover == 0 || cx < self.clip.0 as i32 || cx >= self.clip.1 as i32 {
                    continue;
                }
                let a = color.a * (cover as f32 / 255.0);
                let keep = 1.0 - a;
                let dst = &mut self.px[cy as usize * self.width + cx as usize];
                dst[0] = color.b * a + dst[0] * keep;
                dst[1] = color.g * a + dst[1] * keep;
                dst[2] = color.r * a + dst[2] * keep;
                dst[3] = a + dst[3] * keep;
            }
        }
    }

    /// Write the pixels as 8-bit premultiplied BGRA into an image with `stride` bytes per
    /// line. Soft glows span only a few steps of 8 bits, which shows as rings; a fixed noise
    /// pattern of less than one step hides them.
    pub fn write_bgra(&self, out: &mut [u8], stride: usize) {
        if self.width == 0 {
            return;
        }
        let lines = self.px.chunks_exact(self.width);
        for (y, (row, line)) in lines.zip(out.chunks_mut(stride)).enumerate() {
            let (pixels, _) = line.as_chunks_mut::<4>();
            for (x, (src, dst)) in row.iter().zip(pixels).enumerate() {
                if src[3] <= 0.0 {
                    dst.fill(0);
                    continue;
                }
                let noise = dither(x, y);
                let alpha = quantize(src[3], noise);
                dst[0] = quantize(src[0], noise).min(alpha);
                dst[1] = quantize(src[1], noise).min(alpha);
                dst[2] = quantize(src[2], noise).min(alpha);
                dst[3] = alpha;
            }
        }
    }

    /// Straight-alpha pixel, for tests.
    #[cfg(test)]
    pub fn at(&self, x: usize, y: usize) -> Rgba {
        let [b, g, r, a] = self.px[y * self.width + x];
        let un = if a > 0.0 { 1.0 / a } else { 0.0 };
        Rgba {
            r: r * un,
            g: g * un,
            b: b * un,
            a,
        }
    }
}

#[inline]
fn quantize(value: f32, noise: f32) -> u8 {
    (value * 255.0 + 0.5 + noise).clamp(0.0, 255.0) as u8
}

/// Interleaved gradient noise in -0.5..0.5: looks even, and is the same in every frame.
#[inline]
fn dither(x: usize, y: usize) -> f32 {
    let v = 52.982_918 * (0.067_110_56 * x as f32 + 0.005_837_15 * y as f32).fract();
    v.fract() - 0.5
}

/// How much of a pixel lies inside an edge at distance `d` from its centre.
#[inline]
pub(crate) fn cover(d: f32) -> f32 {
    (0.5 - d).clamp(0.0, 1.0)
}

/// 0 at `from`, 1 at `to`, smooth at both ends. Works in both directions.
#[inline]
pub(crate) fn smoothstep(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Brightness of a soft round light at `d` of its radius: 1 in the middle, 0 at the rim, and
/// flat at both, so neither a spike nor an edge shows.
#[inline]
pub(crate) fn glow(d: f32, radius: f32) -> f32 {
    let t = (d / radius).abs();
    if t >= 1.0 {
        return 0.0;
    }
    let k = 1.0 - t * t;
    k * k * k
}

/// Distance to a rounded rectangle given by its centre and half size.
#[inline]
pub(crate) fn round_rect(
    x: f32,
    y: f32,
    cx: f32,
    cy: f32,
    half_w: f32,
    half_h: f32,
    r: f32,
) -> f32 {
    let r = r.min(half_w).min(half_h);
    let qx = (x - cx).abs() - (half_w - r);
    let qy = (y - cy).abs() - (half_h - r);
    qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r
}

/// Distance to the line from `a` to `b` (always positive; subtract half a stroke width).
#[inline]
pub(crate) fn segment(x: f32, y: f32, a: (f32, f32), b: (f32, f32)) -> f32 {
    let (ex, ey) = (b.0 - a.0, b.1 - a.1);
    let (px, py) = (x - a.0, y - a.1);
    let len_sq = ex * ex + ey * ey;
    let t = if len_sq > 0.0 {
        ((px * ex + py * ey) / len_sq).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (px - ex * t).hypot(py - ey * t)
}

/// Distance to a closed polygon: the nearest edge, negative when a ray from the point
/// crosses the outline an odd number of times.
#[inline]
pub(crate) fn polygon(x: f32, y: f32, points: &[(f32, f32)]) -> f32 {
    let mut nearest = f32::MAX;
    let mut inside = false;
    let Some(&last) = points.last() else {
        return f32::MAX;
    };
    let mut prev = last;
    for &p in points {
        nearest = nearest.min(segment(x, y, prev, p));
        if (p.1 > y) != (prev.1 > y) && x < (prev.0 - p.0) * (y - p.1) / (prev.1 - p.1) + p.0 {
            inside = !inside;
        }
        prev = p;
    }
    if inside {
        -nearest
    } else {
        nearest
    }
}

/// `points` (clockwise on screen) with every edge moved inwards by `by`. Growing the result
/// by the same distance gives the original outline with round corners.
pub(crate) fn inset(points: &[(f32, f32)], by: f32) -> Vec<(f32, f32)> {
    let n = points.len();
    let edge = |i: usize| {
        let (a, b) = (points[i % n], points[(i + 1) % n]);
        let len = (b.0 - a.0).hypot(b.1 - a.1).max(1e-6);
        let dir = ((b.0 - a.0) / len, (b.1 - a.1) / len);
        // The inside is on the right-hand side of a clockwise edge (y grows downwards).
        let origin = (a.0 - dir.1 * by, a.1 + dir.0 * by);
        (origin, dir)
    };
    (0..n)
        .map(|i| {
            let (p, u) = edge(i + n - 1);
            let (q, v) = edge(i);
            let det = u.0 * v.1 - u.1 * v.0;
            if det.abs() < 1e-6 {
                return q;
            }
            let t = ((q.0 - p.0) * v.1 - (q.1 - p.1) * v.0) / det;
            (p.0 + u.0 * t, p.1 + u.1 * t)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SQUARE: [(f32, f32); 4] = [(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)];

    #[test]
    fn distances_are_negative_inside_and_exact_outside() {
        assert_eq!(polygon(5.0, 5.0, &SQUARE), -5.0);
        assert_eq!(polygon(5.0, 1.0, &SQUARE), -1.0);
        assert_eq!(polygon(13.0, 5.0, &SQUARE), 3.0);
        assert_eq!(polygon(13.0, 14.0, &SQUARE), 5.0);
        assert_eq!(round_rect(5.0, 5.0, 5.0, 5.0, 5.0, 5.0, 0.0), -5.0);
        assert_eq!(round_rect(13.0, 5.0, 5.0, 5.0, 5.0, 5.0, 2.0), 3.0);
        assert_eq!(segment(3.0, 4.0, (0.0, 0.0), (0.0, 0.0)), 5.0);
        assert_eq!(segment(5.0, 2.0, (0.0, 0.0), (10.0, 0.0)), 2.0);
        // A concave outline: the notch is outside.
        let dart = [(0.0, 0.0), (20.0, 10.0), (6.0, 10.0), (0.0, 20.0)];
        assert!(polygon(3.0, 8.0, &dart) < 0.0);
        assert!(polygon(12.0, 13.0, &dart) > 0.0);
    }

    #[test]
    fn an_inset_outline_is_the_same_distance_inside_everywhere() {
        let small = inset(&SQUARE, 2.0);
        let expected = [(2.0, 2.0), (8.0, 2.0), (8.0, 8.0), (2.0, 8.0)];
        for (got, want) in small.iter().zip(expected) {
            assert!((got.0 - want.0).abs() < 1e-4 && (got.1 - want.1).abs() < 1e-4);
        }
    }

    #[test]
    fn paint_blends_over_what_is_there_and_stays_inside_the_canvas() {
        let mut c = Canvas::new(4, 4);
        let all = Area::around(2.0, 2.0, 100.0, 100.0);
        c.paint(all, |_, _| Rgba::hex(0xff0000));
        c.paint(all, |_, _| Rgba::hex(0x0000ff).fade(0.5));
        let p = c.at(3, 3);
        assert!((p.r - 0.5).abs() < 1e-3 && (p.b - 0.5).abs() < 1e-3 && p.a == 1.0);
        c.mask(-1, 3, 3, &[255; 6], Rgba::hex(0xffffff));
        assert_eq!(c.at(0, 3).r, 1.0);
        assert_eq!(c.at(1, 3).g, 1.0);
        assert!(c.at(2, 3).g < 0.1, "outside the mask");
    }

    /// The layered-window call needs premultiplied pixels: no colour may exceed its alpha,
    /// and a pixel nobody painted has to stay fully transparent.
    #[test]
    fn exported_pixels_are_premultiplied_and_untouched_pixels_stay_clear() {
        let mut c = Canvas::new(64, 64);
        c.paint(Area::around(32.0, 32.0, 20.0, 20.0), |x, y| {
            Rgba::hex(0xf59e0b).fade(glow((x - 32.0).hypot(y - 32.0), 20.0))
        });
        let mut out = vec![0u8; 64 * 64 * 4];
        c.write_bgra(&mut out, 64 * 4);
        for p in out.as_chunks::<4>().0 {
            assert!(p[0] <= p[3] && p[1] <= p[3] && p[2] <= p[3]);
        }
        assert_eq!(&out[..4], &[0, 0, 0, 0]);
        let middle = (32 * 64 + 32) * 4;
        assert!(out[middle + 3] > 250);

        let mut opaque = Canvas::new(8, 8);
        opaque.paint(Area::around(4.0, 4.0, 9.0, 9.0), |_, _| Rgba::hex(0xffffff));
        let mut out = vec![0u8; 8 * 8 * 4];
        opaque.write_bgra(&mut out, 8 * 4);
        assert!(out.iter().all(|&v| v == 255), "noise never dims a solid");
    }

    #[test]
    fn one_colour_over_another_is_the_same_as_painting_both() {
        let (top, bottom) = (Rgba::hex(0xf59e0b).fade(0.4), Rgba::hex(0x0b1220).fade(0.7));
        let all = Area::around(0.5, 0.5, 1.0, 1.0);
        let mut both = Canvas::new(1, 1);
        both.paint(all, |_, _| bottom);
        both.paint(all, |_, _| top);
        let mut once = Canvas::new(1, 1);
        once.paint(all, |_, _| top.over(bottom));
        let (a, b) = (both.at(0, 0), once.at(0, 0));
        for (x, y) in [(a.r, b.r), (a.g, b.g), (a.b, b.b), (a.a, b.a)] {
            assert!((x - y).abs() < 1e-5);
        }
        assert_eq!(top.fade(0.0).over(bottom.fade(0.0)).a, 0.0);
    }

    #[test]
    fn a_clipped_canvas_keeps_its_other_columns() {
        let mut c = Canvas::new(6, 2);
        c.clip_columns(2.0, 4.0);
        c.paint(Area::around(3.0, 1.0, 9.0, 9.0), |_, _| Rgba::hex(0xffffff));
        c.mask(0, 0, 6, &[255; 12], Rgba::hex(0xffffff));
        let row: Vec<f32> = (0..6).map(|x| c.at(x, 1).a).collect();
        assert_eq!(row, [0.0, 0.0, 1.0, 1.0, 0.0, 0.0]);
        c.reset(6, 2);
        c.paint(Area::around(3.0, 1.0, 9.0, 9.0), |_, _| Rgba::hex(0xffffff));
        assert_eq!(c.at(0, 0).a, 1.0);
    }

    #[test]
    fn soft_light_ends_without_an_edge() {
        assert_eq!(glow(0.0, 10.0), 1.0);
        assert_eq!(glow(10.0, 10.0), 0.0);
        assert!(glow(9.5, 10.0) < 0.002);
        assert_eq!(smoothstep(0.0, 1.0, -1.0), 0.0);
        assert_eq!(smoothstep(1.0, 0.0, -1.0), 1.0);
        assert_eq!(smoothstep(0.0, 2.0, 1.0), 0.5);
    }
}
