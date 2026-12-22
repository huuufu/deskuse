//! Draws the parts of the picture that are not text: the pointer, the click ring, the frame
//! around the target and the lit edges of the screen. Lengths are in units of 1/96 inch and
//! multiplied by `s`, the scale factor of the screen.

use winuse_common::PointerButton;

use super::canvas::{cover, glow, inset, polygon, round_rect, segment, smoothstep, Area, Canvas};
use super::motion::ease_out;
use super::scene::{PointerView, PressView, WheelView};
use super::theme::{AMBER, AMBER_DEEP, AMBER_LIGHT, AMBER_PALE, BLACK, INK, WHITE};

/// Half the width of the pointer's canvas; its hot spot is in the middle.
pub(crate) const POINTER_HALF: f32 = 112.0;
/// Half the width of the click ring's canvas.
pub(crate) const PRESS_HALF: f32 = 46.0;
/// Room around a target for its light.
pub(crate) const TARGET_MARGIN: f32 = 24.0;
/// How far the light of a screen edge reaches in.
pub(crate) const EDGE_DEPTH: f32 = 40.0;

/// The pointer of the DeskUse mark: an arrowhead without a tail. The tip is the hot spot.
const ARROW: [(f32, f32); 4] = [(0.0, 0.0), (31.0, 10.5), (16.5, 16.5), (10.5, 31.0)];
const ARROW_SIZE: f32 = 0.8;
const ARROW_ROUND: f32 = 2.6;
const ARROW_LINE: f32 = 1.9;

fn whole(half: f32, s: f32) -> f32 {
    (half * s).ceil()
}

/// Side of a square canvas with `half` units on both sides of its middle.
pub(crate) fn square(half: f32, s: f32) -> usize {
    whole(half, s) as usize * 2
}

/// The outline of the pointer without its rounding, around a hot spot at 0, 0. It stretches
/// a little in the direction it flies in.
fn arrow_outline(view: &PointerView, s: f32) -> Vec<(f32, f32)> {
    let sized: Vec<(f32, f32)> = ARROW
        .iter()
        .map(|p| (p.0 * ARROW_SIZE, p.1 * ARROW_SIZE))
        .collect();
    // Rounding takes a little off the tip and the white line adds some: move the shape so
    // that what is visible begins exactly at the hot spot.
    let half_angle = 0.5 * (sized[3].1.atan2(sized[3].0) - sized[1].1.atan2(sized[1].0));
    let off = (ARROW_ROUND * (1.0 / half_angle.sin() - 1.0) - ARROW_LINE)
        * std::f32::consts::FRAC_1_SQRT_2;

    let speed = view.vx.hypot(view.vy);
    let stretch = 1.0 + 0.32 * smoothstep(0.5, 7.0, speed / s);
    let (ux, uy) = if speed > 0.0 {
        (view.vx / speed, view.vy / speed)
    } else {
        (1.0, 0.0)
    };
    let narrow = stretch.sqrt().recip();
    inset(&sized, ARROW_ROUND)
        .into_iter()
        .map(|(x, y)| {
            let (x, y) = ((x - off) * view.size * s, (y - off) * view.size * s);
            let along = (x * ux + y * uy) * stretch;
            let across = (y * ux - x * uy) * narrow;
            (along * ux - across * uy, along * uy + across * ux)
        })
        .collect()
}

/// The pointer with its light. The canvas is `square(POINTER_HALF, s)` wide; the hot spot is
/// in its middle, moved by the part of the position that is less than a pixel.
pub(crate) fn pointer(c: &mut Canvas, view: &PointerView, s: f32) {
    let side = square(POINTER_HALF, s);
    c.reset(side, side);
    let half = (side / 2) as f32;
    let (ox, oy) = (half + view.x.fract(), half + view.y.fract());

    // The light: a wide soft one and a small strong one, around the body of the arrow.
    let (hx, hy) = (ox + 8.0 * s, oy + 8.0 * s);
    let (wide, near) = (74.0 * s, 32.0 * s);
    c.paint(Area::around(hx, hy, wide, wide), |x, y| {
        let d = (x - hx).hypot(y - hy);
        AMBER.fade(view.halo * (0.30 * glow(d, wide) + 0.30 * glow(d, near)))
    });

    trail(c, view, (ox + 6.0 * s, oy + 6.0 * s), s);
    if let Some(wheel) = &view.wheel {
        wheel_arrows(c, wheel, (ox, oy), s);
    }
    if view.held {
        let r = 15.0 * s;
        c.paint(Area::around(ox, oy, r + 4.0 * s, r + 4.0 * s), |x, y| {
            let d = ((x - ox).hypot(y - oy) - r).abs() - 1.1 * s;
            AMBER_LIGHT.fade(0.9 * cover(d) + 0.25 * glow(d.max(0.0), 4.0 * s))
        });
    }

    let outline = arrow_outline(view, s);
    let round = ARROW_ROUND * s * view.size;
    let line = ARROW_LINE * s;
    let reach = 48.0 * s;
    let body = Area {
        left: ox - reach,
        top: oy - reach,
        right: ox + reach,
        bottom: oy + reach,
    };
    let length = 21.0 * s * view.size;
    let drop = 2.6 * s;
    c.paint(body, |x, y| {
        let (px, py) = (x - ox, y - oy);
        let shade = polygon(px, py - drop, &outline) - round - line;
        let under = BLACK.fade(0.40 * smoothstep(8.0 * s, -2.5 * s, shade));
        let d = polygon(px, py, &outline) - round;
        let white = cover(d - line);
        if white <= 0.0 {
            return under;
        }
        // From light at the tip to deep at the tail, with a thin bright upper edge.
        let t = (px + py) / (2.0 * length);
        let fill = if t < 0.45 {
            AMBER_LIGHT.mix(AMBER, t / 0.45)
        } else {
            AMBER.mix(AMBER_DEEP, (t - 0.45) / 0.55)
        };
        let shine = 0.55 * glow(d + 1.6 * s, 1.5 * s) * smoothstep(length, 0.0, py);
        let arrow = WHITE.mix(fill.mix(WHITE, shine), cover(d));
        arrow.fade(white).over(under)
    });
}

/// The light the pointer leaves behind while it flies.
fn trail(c: &mut Canvas, view: &PointerView, from: (f32, f32), s: f32) {
    let speed = view.vx.hypot(view.vy);
    let strength = smoothstep(0.35 * s, 2.5 * s, speed);
    if strength <= 0.0 {
        return;
    }
    let length = (speed * 17.0).min(98.0 * s);
    let to = (
        from.0 - view.vx / speed * length,
        from.1 - view.vy / speed * length,
    );
    let width = 11.0 * s;
    let area = Area {
        left: from.0.min(to.0) - width,
        top: from.1.min(to.1) - width,
        right: from.0.max(to.0) + width,
        bottom: from.1.max(to.1) + width,
    };
    c.paint(area, |x, y| {
        let back = ((x - from.0) * (to.0 - from.0) + (y - from.1) * (to.1 - from.1))
            / (length * length).max(1.0);
        let t = back.clamp(0.0, 1.0);
        let d = segment(x, y, from, to);
        let fade = (1.0 - t).powf(1.4);
        AMBER_LIGHT
            .mix(AMBER, t)
            .fade(0.8 * strength * fade * glow(d, width * (1.0 - 0.75 * t)))
    });
}

/// Three small arrows next to the pointer that run in the direction the content is moved.
fn wheel_arrows(c: &mut Canvas, wheel: &WheelView, spot: (f32, f32), s: f32) {
    let vertical = wheel.dy != 0;
    let (dir, middle) = if vertical {
        (
            (0.0, wheel.dy as f32),
            (spot.0 - 19.0 * s, spot.1 + 10.0 * s),
        )
    } else {
        (
            (wheel.dx as f32, 0.0),
            (spot.0 + 10.0 * s, spot.1 - 19.0 * s),
        )
    };
    for n in 0..3 {
        let place = (n as f32 - 1.0) * 8.0 * s;
        let at = (middle.0 + dir.0 * place, middle.1 + dir.1 * place);
        // A light that runs through the three arrows.
        let near = 1.0 - ((wheel.phase * 4.4 - 0.7 - n as f32).abs() / 1.4).min(1.0);
        let strength = wheel.alpha * (0.28 + 0.72 * near * near * (3.0 - 2.0 * near));
        let (wing, tip) = (5.2 * s, 3.4 * s);
        let point = (at.0 + dir.0 * tip * 0.5, at.1 + dir.1 * tip * 0.5);
        let back = (at.0 - dir.0 * tip * 0.5, at.1 - dir.1 * tip * 0.5);
        let left = (back.0 - dir.1 * wing, back.1 + dir.0 * wing);
        let right = (back.0 + dir.1 * wing, back.1 - dir.0 * wing);
        c.paint(Area::around(at.0, at.1, 12.0 * s, 12.0 * s), |x, y| {
            let d = segment(x, y, left, point).min(segment(x, y, point, right));
            // A dark rim keeps the arrows visible on a white page.
            AMBER_LIGHT
                .fade(strength * cover(d - 1.35 * s))
                .over(INK.fade(0.45 * strength * strength * cover(d - 2.6 * s)))
        });
    }
}

/// The ring of a click. The canvas is `square(PRESS_HALF, s)` wide with the point in its
/// middle.
pub(crate) fn press(c: &mut Canvas, view: &PressView, s: f32) {
    let side = square(PRESS_HALF, s);
    c.reset(side, side);
    let half = (side / 2) as f32;
    let grown = ease_out(view.age);
    let gone = 1.0 - view.age;
    let radius = (5.0 + 29.0 * grown) * s;
    let line = (3.4 * (1.0 - grown) + 1.1) * 0.5 * s;
    let color = AMBER_PALE.mix(AMBER, grown);
    let second = match view.button {
        PointerButton::Left => None,
        PointerButton::Right => Some(radius * 0.62),
        PointerButton::Middle => Some(3.0 * s),
    };
    c.paint(Area::around(half, half, half, half), |x, y| {
        let d = (x - half).hypot(y - half);
        let mut ring = cover((d - radius).abs() - line);
        let mut light = glow((d - radius).abs(), 9.0 * s);
        if let Some(r) = second {
            ring = ring.max(cover((d - r).abs() - line));
            light = light.max(glow((d - r).abs(), 6.0 * s));
        }
        let flash = 0.42 * gone * gone * glow(d, (12.0 + 18.0 * grown) * s);
        let rim = 0.22 * gone * cover((d - radius).abs() - line - 0.9 * s);
        let bright = (0.95 * ring + 0.32 * light + flash).min(1.0) * gone.powf(0.8);
        color.fade(bright).over(BLACK.fade(rim))
    });
}

/// The frame around the control the AI is about to use. The canvas is the target plus
/// `TARGET_MARGIN` on every side.
pub(crate) fn target(c: &mut Canvas, width: f32, height: f32, s: f32) {
    let margin = whole(TARGET_MARGIN, s);
    let (w, h) = (width + 2.0 * margin, height + 2.0 * margin);
    c.reset(w as usize, h as usize);
    let (cx, cy) = (w / 2.0, h / 2.0);
    let grow = 3.0 * s;
    let (hw, hh) = (width / 2.0 + grow, height / 2.0 + grow);
    let r = (8.0 * s).min(hh * 0.5);
    let draw = |x: f32, y: f32| {
        let d = round_rect(x, y, cx, cy, hw, hh, r);
        let line = cover(d.abs() - 1.0 * s);
        let out = if d > 0.0 { glow(d, 18.0 * s) } else { 0.0 };
        let within = if d < 0.0 {
            0.05 + 0.13 * glow(d, 12.0 * s)
        } else {
            0.0
        };
        AMBER.fade((line + 0.36 * out + within).min(1.0))
    };
    // Only the border region of a large target is worth visiting; the tint in the middle of
    // it would hardly show.
    let band = margin + 14.0 * s;
    if width.min(height) < 3.0 * band {
        let all = Area {
            left: 0.0,
            top: 0.0,
            right: w,
            bottom: h,
        };
        c.paint(all, draw);
        return;
    }
    for area in [
        (0.0, 0.0, w, band),
        (0.0, h - band, w, h),
        (0.0, band, band, h - band),
        (w - band, band, w, h - band),
    ] {
        let (left, top, right, bottom) = area;
        c.paint(
            Area {
                left: left.round(),
                top: top.round(),
                right: right.round(),
                bottom: bottom.round(),
            },
            draw,
        );
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Side {
    Top,
    Bottom,
    Left,
    Right,
}

impl Side {
    pub const ALL: [Side; 4] = [Side::Top, Side::Bottom, Side::Left, Side::Right];
}

/// Place and size of one lit edge inside a screen of `width` x `height`: x, y, width, height.
pub(crate) fn edge_place(side: Side, width: i32, height: i32, s: f32) -> (i32, i32, i32, i32) {
    let depth = (whole(EDGE_DEPTH, s) as i32).min(height / 4).min(width / 4);
    match side {
        Side::Top => (0, 0, width, depth),
        Side::Bottom => (0, height - depth, width, depth),
        Side::Left => (0, depth, depth, height - 2 * depth),
        Side::Right => (width - depth, depth, depth, height - 2 * depth),
    }
}

/// One lit edge. The four of a screen are parts of the same light, so the corners join.
pub(crate) fn edge(c: &mut Canvas, side: Side, width: i32, height: i32, s: f32) {
    let (left, top, w, h) = edge_place(side, width, height, s);
    c.reset(w.max(0) as usize, h.max(0) as usize);
    let (cx, cy) = (width as f32 / 2.0, height as f32 / 2.0);
    let depth = (EDGE_DEPTH * s).min(w.min(h) as f32);
    let all = Area {
        left: 0.0,
        top: 0.0,
        right: w as f32,
        bottom: h as f32,
    };
    c.paint(all, |x, y| {
        let inside = -round_rect(x + left as f32, y + top as f32, cx, cy, cx, cy, 22.0 * s);
        let line = 0.92 * smoothstep(3.0 * s, 1.0 * s, inside);
        let t = (inside.max(0.0) / depth).min(1.0);
        let light = 0.46 * (1.0 - t).powf(2.6);
        AMBER_LIGHT.mix(AMBER, t * 6.0).fade(line.max(light))
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at_rest(x: f32, y: f32) -> PointerView {
        PointerView {
            x,
            y,
            alpha: 1.0,
            size: 1.0,
            vx: 0.0,
            vy: 0.0,
            halo: 0.0,
            held: false,
            wheel: None,
        }
    }

    /// What the person sees as the tip has to be the pixel that is clicked, at every scale.
    #[test]
    fn the_visible_tip_is_the_hot_spot() {
        for s in [1.0, 1.25, 1.5, 2.0, 3.0] {
            let mut c = Canvas::new(1, 1);
            pointer(&mut c, &at_rest(500.0, 300.0), s);
            let half = c.width() / 2;
            let mut first = None;
            // Along the diagonal from outside towards the arrow: the first solid pixel.
            for step in 0..40 {
                let p = half as i32 - 20 + step;
                let pixel = c.at(p as usize, p as usize);
                if pixel.a > 0.6 && pixel.g > 0.6 {
                    first = Some(p - half as i32);
                    break;
                }
            }
            let off = first.expect("the arrow is there");
            assert!((-1..=1).contains(&off), "scale {s}: tip is {off} px away");
        }
    }

    #[test]
    fn a_resting_pointer_without_light_leaves_the_canvas_edges_clear() {
        let mut c = Canvas::new(1, 1);
        let mut view = at_rest(10.0, 10.0);
        view.halo = 1.0;
        view.vx = 60.0;
        view.vy = -60.0;
        pointer(&mut c, &view, 1.0);
        let last = c.width() - 1;
        for n in 0..=last {
            for (x, y) in [(n, 0), (n, last), (0, n), (last, n)] {
                assert!(c.at(x, y).a < 0.02, "light is cut off at {x},{y}");
            }
        }
    }

    #[test]
    fn a_click_ring_grows_and_goes() {
        let ring = |age: f32| {
            let mut c = Canvas::new(1, 1);
            let view = PressView {
                x: 0.0,
                y: 0.0,
                age,
                button: PointerButton::Left,
            };
            press(&mut c, &view, 1.0);
            let half = c.width() / 2;
            let strongest = (half..c.width())
                .max_by(|a, b| c.at(*a, half).a.total_cmp(&c.at(*b, half).a))
                .unwrap();
            (strongest - half, c.at(strongest, half).a)
        };
        let (small, strong) = ring(0.05);
        let (large, weak) = ring(0.8);
        assert!(small < large, "{small} {large}");
        assert!(strong > 0.8 && weak < 0.45, "{strong} {weak}");
        assert!(ring(0.999).1 < 0.02);
    }

    #[test]
    fn the_four_edges_of_a_screen_cover_its_border_once() {
        let (w, h) = (1920, 1080);
        let mut covered = vec![0u8; (w * h) as usize];
        for side in Side::ALL {
            let (x, y, ew, eh) = edge_place(side, w, h, 1.5);
            for row in y..y + eh {
                for col in x..x + ew {
                    covered[(row * w + col) as usize] += 1;
                }
            }
        }
        assert!(covered.iter().all(|&n| n <= 1), "edges overlap");
        for x in 0..w {
            assert_eq!(covered[x as usize], 1);
            assert_eq!(covered[((h - 1) * w + x) as usize], 1);
        }
        // Too small a screen still gives sizes that make sense.
        for side in Side::ALL {
            let (_, _, ew, eh) = edge_place(side, 40, 30, 3.0);
            assert!(ew >= 0 && eh >= 0);
        }
    }

    #[test]
    fn a_large_target_is_framed_like_a_small_one() {
        let frame = |w: f32, h: f32| {
            let mut c = Canvas::new(1, 1);
            target(&mut c, w, h, 1.0);
            let m = TARGET_MARGIN as usize;
            (c.at(m - 3, c.height() / 2).a, c.at(c.width() / 2, m - 3).a)
        };
        let small = frame(80.0, 30.0);
        let large = frame(900.0, 600.0);
        for (a, b) in [(small.0, large.0), (small.1, large.1)] {
            assert!(a > 0.8 && (a - b).abs() < 0.1, "{a} {b}");
        }
    }
}
