//! Turns a frame of the scene into pictures for small windows: what goes where, how large,
//! and which of them really changed since the last frame.

use std::collections::BTreeMap;

use winuse_common::{Locale, Rect};

use super::canvas::{Area, Canvas};
use super::motion::Spring;
use super::paint::{self, Side};
use super::pill::{self, Button, Look, Morph, Piece};
use super::scene::{Frame, LabelText, LabelView, Mode, PointerView, StatusView, TargetView};
use super::text::{interface_font, TextPainter, Weight};
use super::theme::{AMBER, DANGER_LIGHT, MUTED, PAPER, SLATE};
use super::wording;

/// One picture on the screen. The order is the order in which they lie on top of each other.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Part {
    Edge(u8, Side),
    Target,
    Press(u8),
    Pointer,
    Label,
    Status,
}

/// Where the pictures go: windows on the desktop, or an image in a test.
pub(crate) trait Surfaces {
    /// New pixels at a new place.
    fn show(&mut self, part: Part, canvas: &Canvas, x: i32, y: i32, alpha: f32);
    /// The same pixels at another place, or stronger or weaker.
    fn place(&mut self, part: Part, x: i32, y: i32, alpha: f32);
    fn hide(&mut self, part: Part);
}

/// One monitor.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Screen {
    pub rect: Rect,
    /// Without the taskbar.
    pub work: Rect,
    pub scale: f32,
}

/// What changes on the pill from outside the scene.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(crate) struct Extras {
    /// The emergency-stop hotkey works: name it in the pill.
    pub hotkey: bool,
    /// The button under the mouse.
    pub hot: Option<Button>,
    /// Other DeskUse pills above this one (another server on the same desktop).
    pub above: u32,
}

struct Shown {
    key: Key,
    x: i32,
    y: i32,
    alpha: f32,
}

/// What a picture was made from. The same key means the same pixels.
#[derive(Debug, Clone, PartialEq)]
enum Key {
    Edge(i32, i32, f32),
    Target(i32, i32, f32),
    Pointer(Box<PointerView>, f32),
    Pill(String, f32, i32, i32),
    /// Always new.
    Press,
}

pub(crate) struct Stage {
    screens: Vec<Screen>,
    locale: Locale,
    calm: bool,
    text: TextPainter,
    canvas: Canvas,
    shown: BTreeMap<Part, Shown>,
    label: Morph,
    status: Morph,
    /// Where the label sits relative to the pointer.
    beside: Option<(Spring, Spring)>,
    last: f64,
    buttons: Vec<(Button, Rect)>,
    status_screen: usize,
}

impl Stage {
    pub fn new(screens: Vec<Screen>, locale: Locale, calm: bool) -> Self {
        Self {
            screens,
            locale,
            calm,
            text: TextPainter::new(),
            canvas: Canvas::new(1, 1),
            shown: BTreeMap::new(),
            label: Morph::default(),
            status: Morph::default(),
            beside: None,
            last: 0.0,
            buttons: Vec::new(),
            status_screen: 0,
        }
    }

    /// The monitors or the language changed: everything is drawn again.
    pub fn set_screens(&mut self, screens: Vec<Screen>, out: &mut dyn Surfaces) {
        if self.screens != screens {
            for (part, _) in std::mem::take(&mut self.shown) {
                out.hide(part);
            }
            self.screens = screens;
            self.status_screen = 0;
        }
    }

    pub fn set_locale(&mut self, locale: Locale) {
        self.locale = locale;
    }

    pub fn set_calm(&mut self, calm: bool) {
        self.calm = calm;
    }

    /// The windows were given back: what is shown next is drawn again.
    pub fn forget(&mut self) {
        self.shown.clear();
        self.buttons.clear();
        self.canvas = Canvas::new(1, 1);
    }

    pub fn pill_shown(&self) -> bool {
        self.shown.contains_key(&Part::Status)
    }

    /// The buttons that are on the screen, in screen pixels.
    pub fn buttons(&self) -> &[(Button, Rect)] {
        &self.buttons
    }

    /// Draw `frame`. True while something of its own still moves (a pill that changes its
    /// width), so the next frame is needed soon.
    pub fn draw(
        &mut self,
        frame: &Frame,
        extras: Extras,
        now: f64,
        out: &mut dyn Surfaces,
    ) -> bool {
        self.edges(frame.edges, out);
        self.target(frame.target.as_ref(), out);
        for (slot, press) in frame.presses.iter().enumerate() {
            let part = Part::Press(slot as u8);
            let Some(view) = press else {
                self.gone(part, out);
                continue;
            };
            let s = self.scale_at((view.x, view.y));
            paint::press(&mut self.canvas, view, s);
            let half = (self.canvas.width() / 2) as i32;
            let (x, y) = (view.x.floor() as i32 - half, view.y.floor() as i32 - half);
            self.show(part, Key::Press, x, y, 1.0, out);
        }
        self.pointer(frame.pointer.as_ref(), out);
        let label = self.label(frame.label.as_ref(), now, out);
        let status = self.status(frame, extras, now, out);
        self.last = now;
        label || status
    }

    fn screen_at(&self, p: (f32, f32)) -> Option<usize> {
        let (x, y) = (p.0 as i32, p.1 as i32);
        self.screens.iter().position(|s| {
            x >= s.rect.left && x < s.rect.right && y >= s.rect.top && y < s.rect.bottom
        })
    }

    fn scale_at(&self, p: (f32, f32)) -> f32 {
        let index = self.screen_at(p).unwrap_or(0);
        self.screens.get(index).map_or(1.0, |s| s.scale)
    }

    /// Hand the canvas over if its content or its place is new.
    fn show(&mut self, part: Part, key: Key, x: i32, y: i32, alpha: f32, out: &mut dyn Surfaces) {
        out.show(part, &self.canvas, x, y, alpha);
        self.shown.insert(part, Shown { key, x, y, alpha });
    }

    /// True when `part` already shows these pixels; moves and fades it if needed.
    fn kept(
        &mut self,
        part: Part,
        key: &Key,
        x: i32,
        y: i32,
        alpha: f32,
        out: &mut dyn Surfaces,
    ) -> bool {
        match self.shown.get_mut(&part) {
            Some(shown) if shown.key == *key => {
                if shown.x != x || shown.y != y || (shown.alpha - alpha).abs() > 0.002 {
                    (shown.x, shown.y, shown.alpha) = (x, y, alpha);
                    out.place(part, x, y, alpha);
                }
                true
            }
            _ => false,
        }
    }

    fn gone(&mut self, part: Part, out: &mut dyn Surfaces) {
        if self.shown.remove(&part).is_some() {
            out.hide(part);
        }
    }

    fn edges(&mut self, strength: f32, out: &mut dyn Surfaces) {
        for index in 0..self.screens.len().min(16) {
            let screen = self.screens[index];
            let (w, h) = (screen.rect.width(), screen.rect.height());
            for side in Side::ALL {
                let part = Part::Edge(index as u8, side);
                if strength <= 0.004 {
                    self.gone(part, out);
                    continue;
                }
                let (dx, dy, _, _) = paint::edge_place(side, w, h, screen.scale);
                let (x, y) = (screen.rect.left + dx, screen.rect.top + dy);
                let key = Key::Edge(w, h, screen.scale);
                if !self.kept(part, &key, x, y, strength, out) {
                    paint::edge(&mut self.canvas, side, w, h, screen.scale);
                    self.show(part, key, x, y, strength, out);
                }
            }
        }
    }

    fn target(&mut self, view: Option<&TargetView>, out: &mut dyn Surfaces) {
        // A frame around something as large as a window says nothing about a target.
        let view = view.filter(|v| {
            let screen = self.screens.first().map_or(0, |s| s.rect.area());
            v.rect.area() * 3 < screen
        });
        let Some(view) = view else {
            self.gone(Part::Target, out);
            return;
        };
        let (cx, cy) = view.rect.center();
        let s = self.scale_at((cx as f32, cy as f32));
        let (w, h) = (view.rect.width(), view.rect.height());
        let margin = (paint::TARGET_MARGIN * s).ceil() as i32;
        let (x, y) = (view.rect.left - margin, view.rect.top - margin);
        let key = Key::Target(w, h, s);
        if !self.kept(Part::Target, &key, x, y, view.alpha, out) {
            paint::target(&mut self.canvas, w as f32, h as f32, s);
            self.show(Part::Target, key, x, y, view.alpha, out);
        }
    }

    fn pointer(&mut self, view: Option<&PointerView>, out: &mut dyn Surfaces) {
        let Some(view) = view else {
            self.gone(Part::Pointer, out);
            return;
        };
        let s = self.scale_at((view.x, view.y));
        let half = (paint::square(paint::POINTER_HALF, s) / 2) as i32;
        let (x, y) = (view.x.floor() as i32 - half, view.y.floor() as i32 - half);
        // Only what the picture depends on; steps nobody can see are left out.
        let mut look = view.clone();
        look.x = view.x.rem_euclid(1.0);
        look.y = view.y.rem_euclid(1.0);
        look.alpha = 1.0;
        look.halo = (view.halo * 50.0).round() / 50.0;
        look.size = (view.size * 200.0).round() / 200.0;
        if view.vx.hypot(view.vy) < 0.02 {
            (look.vx, look.vy) = (0.0, 0.0);
            look.x = look.x.round().min(0.99);
            look.y = look.y.round().min(0.99);
        }
        let key = Key::Pointer(Box::new(look.clone()), s);
        if !self.kept(Part::Pointer, &key, x, y, view.alpha, out) {
            paint::pointer(&mut self.canvas, &look, s);
            self.show(Part::Pointer, key, x, y, view.alpha, out);
        }
    }

    fn label(&mut self, view: Option<&LabelView>, now: f64, out: &mut dyn Surfaces) -> bool {
        let Some(view) = view else {
            self.gone(Part::Label, out);
            self.label.forget();
            self.beside = None;
            return false;
        };
        let at = (view.x, view.y);
        let s = self.scale_at(at);
        let face = interface_font(self.locale.tag());
        let pulse = (view.pulse * 24.0).round() / 24.0;
        let (pieces, padding, name) = match (&view.text, wording::label(self.locale, &view.text)) {
            (LabelText::Keys(chord), _) => (self.keys(chord, face, s), 7.0, chord.clone()),
            (_, Some(words)) => {
                let mask = self
                    .text
                    .line(face, words, 12.5 * s, Weight::Semibold, 420.0 * s);
                let pieces = vec![
                    Piece::Live(pulse),
                    Piece::Gap(8.0),
                    Piece::Text {
                        mask,
                        size: 12.5,
                        color: PAPER,
                    },
                ];
                (pieces, 11.0, words.to_string())
            }
            _ => return false,
        };
        let look = Look {
            height: 30.0,
            padding,
            accent: AMBER,
            light: 0.30,
        };
        let goal = pill::width(&pieces, &look, s);
        let (width, content) = self.label.step(&name, goal, s, self.calm, now);

        // Below and to the right of the pointer; on the other side near the screen's edge.
        let margin = (pill::PILL_MARGIN * s).ceil();
        let screen = self
            .screen_at(at)
            .map(|i| self.screens[i].rect)
            .unwrap_or_default();
        let mut offset = (20.0 * s, 25.0 * s);
        if view.x + offset.0 + goal + 8.0 * s > screen.right as f32 {
            offset.0 = -(goal + 12.0 * s);
        }
        if view.y + offset.1 + 38.0 * s > screen.bottom as f32 {
            offset.1 = -(30.0 + 12.0) * s;
        }
        let dt = (now - self.last).clamp(0.0, 100.0) as f32;
        let beside = self
            .beside
            .get_or_insert((Spring::at(offset.0), Spring::at(offset.1)));
        let settle = if self.calm { 0.0 } else { 220.0 };
        beside.0.step(offset.0, settle, dt);
        beside.1.step(offset.1, settle, dt);
        let sliding = (beside.0.value - offset.0).hypot(beside.1.value - offset.1) > 0.5;
        let x = (view.x + beside.0.value - margin).round() as i32;
        let y = (view.y + beside.1.value - margin).round() as i32;

        let key = Key::Pill(name, width.round(), (pulse * 24.0) as i32, percent(content));
        if !self.kept(Part::Label, &key, x, y, view.alpha, out) {
            pill::pill(&mut self.canvas, &pieces, &look, width, content, s);
            self.show(Part::Label, key, x, y, view.alpha, out);
        }
        sliding || self.label.moving(now)
    }

    /// The keys of a chord ("Ctrl + F") as key caps.
    fn keys(&mut self, chord: &str, face: &'static str, s: f32) -> Vec<Piece> {
        let mut pieces = Vec::new();
        for name in chord.split(" + ").filter(|k| !k.is_empty()) {
            if !pieces.is_empty() {
                pieces.push(Piece::Gap(4.0));
            }
            let mask = self
                .text
                .line(face, name, 11.5 * s, Weight::Semibold, 160.0 * s);
            pieces.push(Piece::Key { mask, size: 11.5 });
        }
        pieces
    }

    fn status(&mut self, frame: &Frame, extras: Extras, now: f64, out: &mut dyn Surfaces) -> bool {
        let Some(view) = &frame.status else {
            self.gone(Part::Status, out);
            self.status.forget();
            self.buttons.clear();
            return false;
        };
        if let Some(index) = frame.focus.and_then(|p| self.screen_at(p)) {
            self.status_screen = index;
        }
        let Some(screen) = self.screens.get(self.status_screen).copied() else {
            return false;
        };
        let s = screen.scale;
        let (pieces, look, name) = self.status_pieces(view, extras, &screen);
        let goal = pill::width(&pieces, &look, s);
        let (width, content) = self.status.step(&name, goal, s, self.calm, now);

        let margin = (pill::PILL_MARGIN * s).ceil();
        let step = extras.above as f32 * (look.height + 8.0);
        let slide = 10.0 * (1.0 - view.alpha);
        let middle = (screen.rect.left + screen.rect.right) as f32 / 2.0;
        let x = (middle - width.round() / 2.0 - margin).round() as i32;
        let y = (screen.work.top as f32 + (12.0 + step - slide) * s - margin).round() as i32;

        let detail = (view.pulse * 24.0).round() as i32
            + view
                .countdown
                .map_or(0, |(_, part)| 100 * (1 + (part * 240.0) as i32));
        let hot = extras.hot.map_or(0, |b| 1 + b as i32);
        let key = Key::Pill(name, width.round(), detail * 4 + hot, percent(content));
        if !self.kept(Part::Status, &key, x, y, view.alpha, out) {
            let found = pill::pill(&mut self.canvas, &pieces, &look, width, content, s);
            self.buttons.clear();
            self.buttons
                .extend(found.into_iter().map(|(b, a)| (b, on_screen(a, x, y))));
            self.show(Part::Status, key, x, y, view.alpha, out);
        }
        self.status.moving(now)
    }

    fn status_pieces(
        &mut self,
        view: &StatusView,
        extras: Extras,
        screen: &Screen,
    ) -> (Vec<Piece>, Look, String) {
        let s = screen.scale;
        let face = interface_font(self.locale.tag());
        let room = (screen.rect.width() as f32 * 0.4).min(460.0 * s);
        let line = wording::status(self.locale, view);
        let idle = view.mode == Mode::Working && view.activity == super::scene::Activity::Thinking;
        let text = Piece::Text {
            mask: self
                .text
                .line(face, &line, 13.0 * s, Weight::Semibold, room),
            size: 13.0,
            color: if idle { PAPER.mix(MUTED, 0.55) } else { PAPER },
        };
        let mut name = line;
        let mut pieces = match view.mode {
            Mode::Working => vec![Piece::Mark],
            Mode::Approval => vec![Piece::Ask(view.pulse)],
            Mode::Paused | Mode::HandedOver => {
                vec![Piece::Pause(view.countdown.map(|(_, part)| part))]
            }
            Mode::Stopped => vec![Piece::StopSign],
        };
        pieces.push(Piece::Gap(9.0));
        pieces.push(text);

        let words = |text: &str, stage: &mut Self| Piece::Text {
            mask: stage.text.line(face, text, 12.0 * s, Weight::Regular, room),
            size: 12.0,
            color: MUTED,
        };
        let (accent, light) = match view.mode {
            Mode::Working | Mode::Approval => {
                if extras.hotkey {
                    pieces.extend([Piece::Gap(12.0), Piece::Rule, Piece::Gap(10.0)]);
                    pieces.extend(self.keys("Ctrl + Alt + F12", face, s));
                    pieces.push(Piece::Gap(7.0));
                    let stop = self.locale.t("overlay.stop");
                    pieces.push(words(stop, self));
                }
                (AMBER, 0.26)
            }
            Mode::Paused | Mode::HandedOver | Mode::Stopped => {
                if let Some((sec, _)) = view.countdown {
                    let left = self
                        .locale
                        .tf("overlay.status.resumes_in", &[("sec", &sec)]);
                    pieces.push(Piece::Gap(8.0));
                    pieces.push(words(&left, self));
                    name.push_str(&left);
                }
                pieces.push(Piece::Gap(14.0));
                pieces.push(self.button(Button::Resume, "overlay.resume", extras, face, s));
                if view.mode != Mode::Stopped {
                    pieces.push(Piece::Gap(6.0));
                    pieces.push(self.button(Button::Stop, "overlay.stop", extras, face, s));
                }
                if view.mode == Mode::Stopped {
                    (DANGER_LIGHT, 0.22)
                } else {
                    (SLATE, 0.0)
                }
            }
        };
        // Buttons end closer to the round end of the pill than text does.
        let with_buttons = !matches!(view.mode, Mode::Working | Mode::Approval);
        let look = Look {
            height: 40.0,
            padding: if with_buttons { 9.0 } else { 14.0 },
            accent,
            light,
        };
        (pieces, look, name)
    }

    fn button(
        &mut self,
        button: Button,
        key: &'static str,
        extras: Extras,
        face: &'static str,
        s: f32,
    ) -> Piece {
        let words = self.locale.t(key);
        Piece::Button {
            button,
            mask: self
                .text
                .line(face, words, 12.0 * s, Weight::Semibold, 200.0 * s),
            size: 12.0,
            hot: extras.hot == Some(button),
        }
    }
}

fn percent(v: f32) -> i32 {
    (v * 100.0).round() as i32
}

fn on_screen(area: Area, x: i32, y: i32) -> Rect {
    Rect::new(
        x + area.left.floor() as i32,
        y + area.top.floor() as i32,
        x + area.right.ceil() as i32,
        y + area.bottom.ceil() as i32,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::overlay::scene::{Options, Scene};
    use winuse_common::{EngineState, LiveAction, LiveCue, PointerButton};

    #[derive(Default)]
    struct Counted {
        shown: BTreeMap<Part, (i32, i32, usize, usize)>,
        pixels: usize,
        moves: usize,
    }

    impl Surfaces for Counted {
        fn show(&mut self, part: Part, c: &Canvas, x: i32, y: i32, _alpha: f32) {
            self.shown.insert(part, (x, y, c.width(), c.height()));
            self.pixels += 1;
        }
        fn place(&mut self, part: Part, x: i32, y: i32, _alpha: f32) {
            let entry = self.shown.get_mut(&part).expect("shown before it is moved");
            (entry.0, entry.1) = (x, y);
            self.moves += 1;
        }
        fn hide(&mut self, part: Part) {
            assert!(self.shown.remove(&part).is_some(), "hidden twice: {part:?}");
        }
    }

    fn screens() -> Vec<Screen> {
        vec![
            Screen {
                rect: Rect::new(0, 0, 1920, 1080),
                work: Rect::new(0, 0, 1920, 1032),
                scale: 1.0,
            },
            Screen {
                rect: Rect::new(-2560, -200, 0, 1240),
                work: Rect::new(-2560, -200, 0, 1240),
                scale: 1.5,
            },
        ]
    }

    fn click(x: i32, y: i32) -> [LiveCue; 2] {
        [
            LiveCue::Aim {
                action: LiveAction::Click,
                point: Some((x, y)),
                target: Some(Rect::new(x - 40, y - 12, x + 40, y + 12)),
                name: Some("Save".into()),
            },
            LiveCue::Press {
                point: (x, y),
                button: PointerButton::Left,
                clicks: 1,
                moves_pointer: true,
            },
        ]
    }

    fn play(
        scene: &mut Scene,
        stage: &mut Stage,
        out: &mut Counted,
        from: f64,
        to: f64,
        extras: Extras,
    ) {
        let mut now = from;
        while now < to {
            let frame = scene.frame(now, None);
            stage.draw(&frame, extras, now, out);
            now += 16.0;
        }
    }

    #[test]
    fn a_click_is_drawn_where_it_happens_and_cleaned_up_afterwards() {
        let mut scene = Scene::new(Options::default());
        let mut stage = Stage::new(screens(), Locale::EN, false);
        let mut out = Counted::default();
        for cue in click(1000, 600) {
            scene.handle(&cue, 0.0, (900.0, 500.0));
        }
        play(
            &mut scene,
            &mut stage,
            &mut out,
            0.0,
            200.0,
            Extras::default(),
        );
        let (x, y, w, _) = out.shown[&Part::Pointer];
        assert_eq!((x + w as i32 / 2, y + w as i32 / 2), (1000, 600));
        let (x, y, _, _) = out.shown[&Part::Target];
        assert_eq!((x, y), (960 - 24, 588 - 24));
        assert_eq!(
            out.shown
                .keys()
                .filter(|p| matches!(p, Part::Edge(..)))
                .count(),
            8,
            "both screens are lit"
        );
        // The pill is centred on the screen the AI works on.
        let (x, _, w, _) = out.shown[&Part::Status];
        assert!((x + w as i32 / 2 - 960).abs() <= 1);

        let done = LiveCue::Done {
            action: LiveAction::Click,
            ok: true,
        };
        scene.handle(&done, 200.0, (0.0, 0.0));
        play(
            &mut scene,
            &mut stage,
            &mut out,
            200.0,
            14_000.0,
            Extras::default(),
        );
        assert!(out.shown.is_empty(), "{:?}", out.shown.keys());
    }

    /// Redrawing costs processor time, so a picture that does not change is not made again.
    #[test]
    fn a_picture_that_did_not_change_is_not_drawn_again() {
        let mut scene = Scene::new(Options {
            calm: true,
            ..Options::default()
        });
        let mut stage = Stage::new(screens(), Locale::EN, true);
        let mut out = Counted::default();
        for cue in click(1000, 600) {
            scene.handle(&cue, 0.0, (900.0, 500.0));
        }
        play(
            &mut scene,
            &mut stage,
            &mut out,
            0.0,
            700.0,
            Extras::default(),
        );
        let before = out.pixels;
        play(
            &mut scene,
            &mut stage,
            &mut out,
            700.0,
            1_400.0,
            Extras::default(),
        );
        assert_eq!(out.pixels, before);
    }

    #[test]
    fn the_second_screen_uses_its_own_scale_and_gets_the_pill() {
        let mut scene = Scene::new(Options::default());
        let mut stage = Stage::new(screens(), Locale::EN, false);
        let mut out = Counted::default();
        for cue in click(-1200, 300) {
            scene.handle(&cue, 0.0, (-1000.0, 300.0));
        }
        play(
            &mut scene,
            &mut stage,
            &mut out,
            0.0,
            300.0,
            Extras::default(),
        );
        let (_, _, w, _) = out.shown[&Part::Pointer];
        assert_eq!(w, paint::square(paint::POINTER_HALF, 1.5));
        let (x, y, w, _) = out.shown[&Part::Status];
        assert!((x + w as i32 / 2 + 1280).abs() <= 1, "{x} {w}");
        assert!((-260..-150).contains(&y));
    }

    #[test]
    fn the_label_stays_on_the_screen() {
        for (px, py) in [(1910, 1070), (1915, 20), (5, 1075), (5, 5)] {
            let mut scene = Scene::new(Options::default());
            let mut stage = Stage::new(screens(), Locale::EN, false);
            let mut out = Counted::default();
            for cue in click(px, py) {
                scene.handle(&cue, 0.0, (px as f32, py as f32));
            }
            play(
                &mut scene,
                &mut stage,
                &mut out,
                0.0,
                500.0,
                Extras::default(),
            );
            let (x, y, w, h) = out.shown[&Part::Label];
            let m = pill::PILL_MARGIN as i32;
            assert!(x + m >= 0 && x + w as i32 - m <= 1920, "{px},{py}: {x} {w}");
            assert!(y + m >= 0 && y + h as i32 - m <= 1080, "{px},{py}: {y} {h}");
        }
    }

    #[test]
    fn a_pause_offers_buttons_and_working_does_not() {
        let mut scene = Scene::new(Options::default());
        let mut stage = Stage::new(screens(), Locale::EN, false);
        let mut out = Counted::default();
        for cue in click(1000, 600) {
            scene.handle(&cue, 0.0, (900.0, 500.0));
        }
        let hint = Extras {
            hotkey: true,
            ..Extras::default()
        };
        play(&mut scene, &mut stage, &mut out, 0.0, 400.0, hint);
        assert!(stage.buttons().is_empty());
        let yielded = LiveCue::State {
            state: EngineState::UserYielded,
            resumes_after_idle_sec: None,
        };
        scene.handle(&yielded, 400.0, (0.0, 0.0));
        play(&mut scene, &mut stage, &mut out, 400.0, 1_400.0, hint);
        let names: Vec<Button> = stage.buttons().iter().map(|b| b.0).collect();
        assert_eq!(names, [Button::Resume, Button::Stop]);
        let (x, y, w, h) = out.shown[&Part::Status];
        for (_, r) in stage.buttons() {
            assert!(r.left > x && r.right < x + w as i32);
            assert!(r.top > y && r.bottom < y + h as i32);
            assert!(r.width() > 40 && r.height() >= 26);
        }
        // Two servers on one desktop: the second pill goes below the first.
        let lower = Extras { above: 1, ..hint };
        play(&mut scene, &mut stage, &mut out, 1_400.0, 1_500.0, lower);
        assert_eq!(out.shown[&Part::Status].1, y + 48);
    }

    #[test]
    fn a_target_as_large_as_a_window_gets_no_frame() {
        let mut stage = Stage::new(screens(), Locale::EN, false);
        let mut out = Counted::default();
        let view = |w: i32, h: i32| TargetView {
            rect: Rect::new(100, 100, 100 + w, 100 + h),
            alpha: 1.0,
        };
        stage.target(Some(&view(300, 40)), &mut out);
        assert!(out.shown.contains_key(&Part::Target));
        stage.target(Some(&view(1700, 900)), &mut out);
        assert!(!out.shown.contains_key(&Part::Target));
    }
}
