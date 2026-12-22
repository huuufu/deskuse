//! The dark pill that carries text: the label at the pointer and the status at the top of
//! the screen. Its content is a row of pieces.

use std::rc::Rc;

use super::canvas::{cover, glow, polygon, round_rect, segment, smoothstep, Area, Canvas, Rgba};
use super::motion::Spring;
use super::text::TextMask;
use super::theme::{AMBER, AMBER_LIGHT, DANGER, INK, INK_RAISED, MUTED, PAPER, SLATE, WHITE};

/// Room around a pill for its shadow and light.
pub(crate) const PILL_MARGIN: f32 = 30.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Button {
    Resume,
    Stop,
}

/// One thing in a pill, from left to right.
pub(crate) enum Piece {
    /// The DeskUse mark in its small-size drawing.
    Mark,
    /// The dot that says "live"; the number is the phase of its pulse.
    Live(f32),
    /// Two bars in a ring. With a part of the waiting time left, the ring runs out.
    Pause(Option<f32>),
    /// A question mark: the person has to answer.
    Ask(f32),
    StopSign,
    Text {
        mask: Rc<TextMask>,
        size: f32,
        color: Rgba,
    },
    Key {
        mask: Rc<TextMask>,
        size: f32,
    },
    /// A thin line between two groups.
    Rule,
    Button {
        button: Button,
        mask: Rc<TextMask>,
        size: f32,
        hot: bool,
    },
    Gap(f32),
}

const SIGN: f32 = 20.0;

impl Piece {
    fn width(&self, s: f32) -> f32 {
        match self {
            Piece::Mark | Piece::Pause(_) | Piece::Ask(_) | Piece::StopSign => SIGN * s,
            Piece::Live(_) => 9.0 * s,
            Piece::Text { mask, .. } => mask.width as f32,
            Piece::Key { mask, .. } => (mask.width as f32 + 11.0 * s).max(21.0 * s),
            Piece::Rule => 1.0 * s,
            Piece::Button { mask, .. } => mask.width as f32 + 24.0 * s,
            Piece::Gap(g) => g * s,
        }
    }
}

/// How a pill looks apart from its content.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Look {
    pub height: f32,
    pub padding: f32,
    /// Colour of the border and of the light around the pill.
    pub accent: Rgba,
    /// Strength of that light.
    pub light: f32,
}

/// Width of a pill with these pieces, without its margin, in whole pixels.
pub(crate) fn width(pieces: &[Piece], look: &Look, s: f32) -> f32 {
    let inner: f32 = pieces.iter().map(|p| p.width(s)).sum();
    (inner + 2.0 * look.padding * s).ceil()
}

/// Draw a pill that is `width` pixels wide at the moment. `content` is the strength of the
/// pieces. Returns where the buttons are, relative to the canvas.
pub(crate) fn pill(
    c: &mut Canvas,
    pieces: &[Piece],
    look: &Look,
    width: f32,
    content: f32,
    s: f32,
) -> Vec<(Button, Area)> {
    let margin = (PILL_MARGIN * s).ceil();
    let height = (look.height * s).round();
    let width = width.round().max(height);
    c.reset(
        (width + 2.0 * margin) as usize,
        (height + 2.0 * margin) as usize,
    );
    let (cx, cy) = (margin + width / 2.0, margin + height / 2.0);
    let (hw, hh) = (width / 2.0, height / 2.0);
    let all = Area {
        left: 0.0,
        top: 0.0,
        right: c.width() as f32,
        bottom: c.height() as f32,
    };
    let drop = 5.0 * s;
    c.paint(all, |x, y| {
        let d = round_rect(x, y, cx, cy, hw, hh, hh);
        let inside = cover(d);
        let shade = round_rect(x, y - drop, cx, cy, hw, hh, hh);
        // Black and amber on top of each other turn brown on a white page: the shadow is a
        // bluish one, and it is weaker where the light is strong.
        let strength = look.light * glow(d.max(0.0), 24.0 * s) * (1.0 - inside);
        let shadow =
            INK.fade(0.34 * smoothstep(15.0 * s, -7.0 * s, shade) * (1.0 - 1.6 * strength));
        let around = look.accent.fade(strength).over(shadow);
        if inside <= 0.0 {
            return around;
        }
        let t = ((y - margin) / height).clamp(0.0, 1.0);
        let fill = INK_RAISED.mix(INK, (t * 1.7).min(1.0)).fade(0.965);
        // A border that is brighter on top, as if lit from above, and a fine shine under it.
        let border = cover((d + 0.5 * s).abs() - 0.5 * s) * (0.78 - 0.36 * t);
        let shine = 0.10 * cover((d + 1.5 * s).abs() - 0.5 * s) * (1.0 - t).powi(2);
        let body = look.accent.fade(border).over(WHITE.fade(shine)).over(fill);
        body.fade(inside).over(around)
    });

    let mut buttons = Vec::new();
    if content <= 0.0 {
        return buttons;
    }
    c.clip_columns(margin + 2.0 * s, margin + width - 2.0 * s);
    let mut x = margin + look.padding * s;
    for piece in pieces {
        let w = piece.width(s);
        if let Some(found) = draw_piece(c, piece, x, cy, w, content, s) {
            buttons.push(found);
        }
        x += w;
    }
    buttons
}

fn draw_piece(
    c: &mut Canvas,
    piece: &Piece,
    x: f32,
    cy: f32,
    w: f32,
    strength: f32,
    s: f32,
) -> Option<(Button, Area)> {
    let cx = x + w / 2.0;
    match piece {
        Piece::Mark => mark(c, x, cy - w / 2.0, w, strength, AMBER),
        Piece::Live(phase) => {
            let r = 3.4 * s;
            let ring = r + 6.5 * s * (1.0 - phase);
            c.paint(Area::around(cx, cy, 12.0 * s, 12.0 * s), |px, py| {
                let d = (px - cx).hypot(py - cy);
                let dot = cover(d - r);
                let wave = 0.55 * phase * cover((d - ring).abs() - 0.7 * s);
                AMBER_LIGHT
                    .mix(AMBER, d / r)
                    .fade(strength * (dot + wave + 0.35 * glow(d, 9.0 * s)).min(1.0))
            });
        }
        Piece::Pause(left) => {
            let r = 8.4 * s;
            c.paint(Area::around(cx, cy, 12.0 * s, 12.0 * s), |px, py| {
                let (dx, dy) = (px - cx, py - cy);
                let d = dx.hypot(dy);
                let ring = cover((d - r).abs() - 0.95 * s);
                let bars = cover(round_rect(
                    dx.abs(),
                    dy,
                    2.3 * s,
                    0.0,
                    1.1 * s,
                    3.6 * s,
                    0.6 * s,
                ));
                // Clockwise from the top.
                let turn = (dx.atan2(-dy) / std::f32::consts::TAU).rem_euclid(1.0);
                let lit = left.is_none_or(|part| turn <= part);
                let ring = if lit {
                    PAPER.fade(ring)
                } else {
                    SLATE.fade(0.7 * ring)
                };
                PAPER.fade(bars).over(ring).fade(strength)
            });
        }
        Piece::Ask(phase) => {
            let r = 9.0 * s;
            c.paint(Area::around(cx, cy, 14.0 * s, 14.0 * s), |px, py| {
                let d = (px - cx).hypot(py - cy);
                let disc = cover(d - r);
                let light = 0.5 * phase * glow((d - r).max(0.0), 5.0 * s) * (1.0 - disc);
                // An exclamation mark: a bar and a dot, dark on amber.
                let bar = segment(px, py, (cx, cy - 4.2 * s), (cx, cy + 0.6 * s)) - 1.15 * s;
                let dot = (px - cx).hypot(py - (cy + 4.1 * s)) - 1.3 * s;
                let sign = cover(bar.min(dot));
                INK.fade(sign * disc)
                    .over(AMBER.fade(disc + light))
                    .fade(strength)
            });
        }
        Piece::StopSign => {
            let r = 9.0 * s;
            c.paint(Area::around(cx, cy, 11.0 * s, 11.0 * s), |px, py| {
                let disc = cover((px - cx).hypot(py - cy) - r);
                let square = cover(round_rect(px, py, cx, cy, 3.1 * s, 3.1 * s, 0.9 * s));
                WHITE.fade(square).over(DANGER.fade(disc)).fade(strength)
            });
        }
        Piece::Text { mask, size, color } => {
            let top = mask.top_for_center(cy, size * s);
            c.mask(
                x.round() as i32,
                top,
                mask.width,
                &mask.coverage,
                color.fade(strength),
            );
        }
        Piece::Key { mask, size } => {
            let (hw, hh) = (w / 2.0, 10.0 * s);
            c.paint(Area::around(cx, cy, hw, hh + s), |px, py| {
                let d = round_rect(px, py, cx, cy, hw, hh, 5.0 * s);
                let inside = cover(d);
                let line = cover((d + 0.5 * s).abs() - 0.5 * s);
                let low = smoothstep(cy + hh - 3.0 * s, cy + hh, py);
                WHITE
                    .fade((0.10 + 0.17 * line + 0.10 * low * line) * inside)
                    .fade(strength)
            });
            let top = mask.top_for_center(cy, size * s);
            let left = (cx - mask.width as f32 / 2.0).round() as i32;
            c.mask(
                left,
                top,
                mask.width,
                &mask.coverage,
                PAPER.fade(0.92 * strength),
            );
        }
        Piece::Rule => {
            c.paint(Area::around(cx, cy, 1.0 * s, 9.0 * s), |px, _| {
                WHITE.fade(0.16 * strength * cover((px - cx).abs() - 0.5 * s))
            });
        }
        Piece::Button {
            button,
            mask,
            size,
            hot,
        } => {
            let (hw, hh) = (w / 2.0, 13.0 * s);
            let (fill, ink) = match button {
                Button::Resume => (if *hot { WHITE } else { PAPER.mix(MUTED, 0.12) }, INK),
                Button::Stop => (
                    WHITE.fade(if *hot { 0.22 } else { 0.10 }),
                    if *hot { WHITE } else { PAPER },
                ),
            };
            let outlined = *button == Button::Stop;
            c.paint(Area::around(cx, cy, hw, hh), |px, py| {
                let d = round_rect(px, py, cx, cy, hw, hh, hh);
                let line = if outlined {
                    WHITE.fade(0.20 * cover((d + 0.5 * s).abs() - 0.5 * s))
                } else {
                    WHITE.fade(0.0)
                };
                line.over(fill).fade(cover(d) * strength)
            });
            let top = mask.top_for_center(cy, size * s);
            let left = (cx - mask.width as f32 / 2.0).round() as i32;
            c.mask(left, top, mask.width, &mask.coverage, ink.fade(strength));
            return Some((*button, Area::around(cx, cy, hw, hh)));
        }
        Piece::Gap(_) => {}
    }
    None
}

/// The DeskUse mark as in `assets/brand/favicon.svg` (the drawing for 16 to 24 pixels), in a
/// box of `side` pixels.
pub(crate) fn mark(
    c: &mut Canvas,
    left: f32,
    top: f32,
    side: f32,
    strength: f32,
    frame_color: Rgba,
) {
    const POINTER: [(f32, f32); 6] = [
        (2.0, 2.0),
        (10.0, 4.5),
        (10.0, 6.0),
        (7.0, 7.0),
        (6.0, 10.0),
        (4.5, 10.0),
    ];
    let unit = side / 16.0;
    let area = Area {
        left,
        top,
        right: left + side,
        bottom: top + side,
    };
    c.paint(area, |px, py| {
        let (x, y) = ((px - left) / unit, (py - top) / unit);
        let tile = round_rect(x, y, 8.0, 8.0, 8.0, 8.0, 3.5);
        let hole = round_rect(x, y, 8.0, 8.0, 6.0, 6.0, 1.5);
        // The frame is open towards the pointer.
        let open = (10.0 - x).min(10.0 - y);
        let frame = tile.max(-hole).max(open);
        PAPER
            .fade(cover(polygon(x, y, &POINTER) * unit))
            .over(frame_color.fade(cover(frame * unit)))
            .over(INK.fade(cover(tile * unit)))
            .fade(strength)
    });
}

/// Lets a pill change its width smoothly when its content changes, and the new content
/// appear while it does.
#[derive(Debug, Default)]
pub(crate) struct Morph {
    width: Spring,
    since: f64,
    last: f64,
    key: String,
    scale: f32,
}

impl Morph {
    /// The width and the strength of the content at `now`. `key` names the content.
    pub fn step(&mut self, key: &str, goal: f32, scale: f32, calm: bool, now: f64) -> (f32, f32) {
        let first = self.key.is_empty();
        let fresh = first || self.scale != scale || calm;
        if self.key != key {
            self.key = key.to_string();
            // A pill that just appears fades in as a whole; its words do not do it again.
            self.since = if first { f64::MIN } else { now };
        }
        if fresh {
            self.width = Spring::at(goal);
            self.scale = scale;
        } else {
            let dt = (now - self.last).clamp(0.0, 100.0) as f32;
            self.width.step(goal, 240.0, dt);
            if (self.width.value - goal).abs() < 0.4 && self.width.velocity.abs() < 0.01 {
                self.width = Spring::at(goal);
            }
        }
        self.last = now;
        let content = if calm {
            1.0
        } else {
            smoothstep(0.0, 170.0, (now - self.since) as f32).max(0.05)
        };
        (self.width.value, content)
    }

    pub fn moving(&self, now: f64) -> bool {
        self.width.velocity != 0.0 || now - self.since < 170.0
    }

    /// The pill is gone: the next one starts at its own width.
    pub fn forget(&mut self) {
        self.key.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOOK: Look = Look {
        height: 38.0,
        padding: 12.0,
        accent: AMBER,
        light: 0.3,
    };

    fn text(width: usize) -> Rc<TextMask> {
        Rc::new(TextMask {
            width,
            coverage: vec![255; width * 16],
            baseline: 12,
        })
    }

    #[test]
    fn a_pill_is_as_wide_as_its_pieces_and_reports_its_buttons() {
        let pieces = [
            Piece::Mark,
            Piece::Gap(8.0),
            Piece::Button {
                button: Button::Resume,
                mask: text(40),
                size: 12.0,
                hot: false,
            },
            Piece::Gap(6.0),
            Piece::Button {
                button: Button::Stop,
                mask: text(30),
                size: 12.0,
                hot: true,
            },
        ];
        for s in [1.0, 1.5, 2.0] {
            let w = width(&pieces, &LOOK, s);
            let expected =
                24.0 * s + 20.0 * s + 8.0 * s + (40.0 + 24.0 * s) + 6.0 * s + (30.0 + 24.0 * s);
            assert_eq!(w, expected.ceil());
            let mut c = Canvas::new(1, 1);
            let buttons = pill(&mut c, &pieces, &LOOK, w, 1.0, s);
            assert_eq!(buttons.len(), 2);
            assert_eq!(buttons[0].0, Button::Resume);
            let (a, b) = (buttons[0].1, buttons[1].1);
            assert!(a.right < b.left);
            assert!(b.right <= c.width() as f32 - PILL_MARGIN * s);
        }
    }

    #[test]
    fn content_stays_inside_a_pill_that_is_still_growing() {
        let pieces = [Piece::Text {
            mask: text(300),
            size: 13.0,
            color: PAPER,
        }];
        let mut c = Canvas::new(1, 1);
        pill(&mut c, &pieces, &LOOK, 100.0, 1.0, 1.0);
        let right = PILL_MARGIN as usize + 100;
        for y in 0..c.height() {
            for x in right..c.width() {
                assert!(c.at(x, y).b < 0.2, "text at {x},{y}");
            }
        }
    }

    #[test]
    fn a_pill_grows_to_its_new_width_and_rests() {
        let mut m = Morph::default();
        assert_eq!(m.step("a", 100.0, 1.0, false, 0.0).0, 100.0);
        let mut now = 0.0;
        let mut last = 100.0;
        for _ in 0..40 {
            now += 16.0;
            let (w, _) = m.step("b", 220.0, 1.0, false, now);
            assert!(w >= last && w <= 220.0);
            last = w;
        }
        assert_eq!(last, 220.0);
        assert!(!m.moving(now));
        // Another screen with another scale factor: no morph between the two sizes.
        assert_eq!(m.step("b", 440.0, 2.0, false, now).0, 440.0);
        m.forget();
        assert_eq!(m.step("c", 90.0, 2.0, false, now + 1.0).0, 90.0);
        assert_eq!(m.step("d", 300.0, 2.0, true, now + 2.0), (300.0, 1.0));
    }
}
