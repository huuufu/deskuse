//! The DeskUse mark as the icon in the notification area. It says who is in control, in the
//! colours of the overlay: amber only while the AI is.

use super::canvas::{cover, round_rect, Area, Canvas};
use super::pill::mark;
use super::theme::{AMBER, DANGER, MUTED, SLATE, WHITE};

/// What the icon says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sign {
    Ready,
    /// The AI is in control.
    Working,
    /// The person is in control until they give it back.
    Paused,
    /// Emergency stop.
    Stopped,
}

impl Sign {
    pub const ALL: [Self; 4] = [Self::Ready, Self::Working, Self::Paused, Self::Stopped];
}

/// The icon with `side` pixels, in straight (not premultiplied) BGRA as icons have it.
pub fn icon_pixels(sign: Sign, side: usize) -> Vec<u8> {
    let mut canvas = Canvas::new(side, side);
    draw(&mut canvas, sign, side as f32);
    canvas.straight_bgra()
}

fn draw(c: &mut Canvas, sign: Sign, side: f32) {
    let frame = match sign {
        Sign::Working => AMBER,
        _ => MUTED,
    };
    mark(c, 0.0, 0.0, side, 1.0, frame);
    // Both can be told from a dark and from a light taskbar.
    let fill = match sign {
        Sign::Ready | Sign::Working => return,
        Sign::Paused => SLATE,
        Sign::Stopped => DANGER,
    };
    // A badge in the lower right corner, with a gap around it so that it stands apart.
    let unit = side / 16.0;
    let (x0, y0, r) = (11.4 * unit, 11.4 * unit, 4.6 * unit);
    let all = Area::around(side / 2.0, side / 2.0, side / 2.0, side / 2.0);
    c.erase(all, |x, y| cover((x - x0).hypot(y - y0) - r - 1.1 * unit));
    c.paint(all, |x, y| {
        let disc = cover((x - x0).hypot(y - y0) - r);
        let shape = match sign {
            Sign::Paused => round_rect(
                (x - x0).abs(),
                y - y0,
                1.35 * unit,
                0.0,
                0.65 * unit,
                2.1 * unit,
                0.2 * unit,
            ),
            _ => round_rect(x, y, x0, y0, 1.8 * unit, 1.8 * unit, 0.4 * unit),
        };
        WHITE.fade(cover(shape)).over(fill).fade(disc)
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The colour of a corner of the frame, and that of the badge.
    #[test]
    fn the_icon_is_amber_only_while_the_ai_is_in_control() {
        for side in [16, 20, 24, 32, 48] {
            let pixel = |sign, x: f32, y: f32| {
                let at = |v: f32| (v / 16.0 * side as f32) as usize;
                let n = (at(y) * side + at(x)) * 4;
                let all = icon_pixels(sign, side);
                [all[n + 2], all[n + 1], all[n], all[n + 3]]
            };
            for sign in Sign::ALL {
                let [r, g, b, a] = pixel(sign, 1.0, 12.4);
                assert_eq!(a, 255, "{sign:?} {side}");
                let amber = r > 200 && g > 120 && b < 60;
                assert_eq!(amber, sign == Sign::Working, "{sign:?} {side}: {r} {g} {b}");
            }
            let [r, g, b, _] = pixel(Sign::Stopped, 8.6, 11.4);
            assert!(r > 180 && g < 90 && b < 90, "{side}: {r} {g} {b}");
            let [r, g, b, _] = pixel(Sign::Paused, 8.4, 11.4);
            assert!(b > g && g > r && r < 140, "{side}: {r} {g} {b}");
        }
    }
}
