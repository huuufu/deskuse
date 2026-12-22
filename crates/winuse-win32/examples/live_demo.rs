//! The film at the top of the README: the live overlay over a sample application, drawn by the
//! code that draws it on the desktop. No desktop is touched. Raw RGB frames, 30 per second, go
//! to the standard output:
//!
//! ```text
//! cargo run -p winuse-win32 --release --example live_demo -- <pictures> <language> | ffmpeg ...
//! ```
//!
//! `assets/readme/src/live-demo/render.mjs` makes the pictures of the application, calls this
//! program, and encodes the film.

use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};

use image::RgbImage;
use winuse_common::{EngineState, LiveAction, LiveCue, Locale, PointerButton, Rect};
use winuse_win32::overlay::preview::Preview;

const FRAME_MS: f64 = 1_000.0 / 30.0;
/// The film ends with a soft change to its first picture, so that it can be repeated. A slower one
/// leaves traces: the encoder of WebP does not draw what changes by a few shades only.
const END_MS: f64 = 12_300.0;
const LOOP_MS: f64 = 200.0;

/// What the overlay says about the sample application, in its language.
struct Words {
    search: &'static str,
    export: &'static str,
    pdf: &'static str,
    here: &'static str,
    /// Characters of the text that is typed into the search field.
    typed: u32,
}

impl Words {
    fn of(language: &str) -> Self {
        match language {
            "zh-CN" => Self {
                search: "\u{641c}\u{7d22}\u{53d1}\u{7968}",
                export: "\u{5bfc}\u{51fa}",
                pdf: "PDF \u{6587}\u{6863}",
                here: "\u{8fd9}\u{4e00}\u{5f20}\u{903e}\u{671f}\u{6700}\u{4e45}",
                typed: 2,
            },
            "ja" => Self {
                search: "\u{8acb}\u{6c42}\u{66f8}\u{3092}\u{691c}\u{7d22}",
                export: "\u{66f8}\u{304d}\u{51fa}\u{3057}",
                pdf: "PDF \u{6587}\u{66f8}",
                here: "\u{671f}\u{9650}\u{304c}\u{6700}\u{3082}\u{53e4}\u{3044}\u{306e}\u{306f}\u{3053}\u{3061}\u{3089}\u{3067}\u{3059}",
                typed: 4,
            },
            _ => Self {
                search: "Search invoices",
                export: "Export",
                pdf: "PDF document",
                here: "This one is overdue the longest",
                typed: 7,
            },
        }
    }
}

/// Where things are in the sample application, in pixels of its pictures.
struct Places {
    scale: f64,
    all: HashMap<String, Rect>,
}

impl Places {
    /// `places.txt`: the scale, then one line for each place: a name and four edges.
    fn read(file: &Path) -> Self {
        let text = std::fs::read_to_string(file).expect("places.txt");
        let mut lines = text.lines();
        let scale: f64 = lines.next().and_then(|l| l.parse().ok()).expect("a scale");
        let edge = |v: Option<&str>| -> i32 {
            let v: f64 = v.and_then(|v| v.parse().ok()).expect("an edge");
            (v * scale).round() as i32
        };
        let all = lines
            .filter_map(|line| {
                let mut words = line.split_whitespace();
                let name = words.next()?.to_string();
                let mut next = || edge(words.next());
                Some((name, Rect::new(next(), next(), next(), next())))
            })
            .collect();
        Self { scale, all }
    }

    fn of(&self, name: &str) -> Rect {
        self.all[name]
    }

    fn at(&self, x: f64, y: f64) -> (f64, f64) {
        (x * self.scale, y * self.scale)
    }
}

/// 0 before `from`, 1 after `to`, and gently from one to the other.
fn between(t: f64, from: f64, to: f64) -> f64 {
    let t = ((t - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The cues, as the tools send them, with the time of each.
fn story(places: &Places, words: &Words) -> Vec<(f64, LiveCue)> {
    let aim = |action, place: Rect, name: &str| LiveCue::Aim {
        action,
        point: Some(place.center()),
        target: Some(place),
        name: Some(name.to_string()),
        behind: false,
    };
    let press = |place: Rect| LiveCue::Press {
        point: place.center(),
        button: PointerButton::Left,
        clicks: 1,
    };
    let state = |state, resumes_after_idle_sec| LiveCue::State {
        state,
        resumes_after_idle_sec,
    };
    let (search, export) = (places.of("search"), places.of("export"));
    let (pdf, open) = (places.of("pdf"), places.of("open"));
    vec![
        (400.0, state(EngineState::Busy, None)),
        (750.0, aim(LiveAction::Type, search, words.search)),
        (1_250.0, press(search)),
        (
            1_420.0,
            LiveCue::Typing {
                chars: words.typed as usize,
            },
        ),
        (2_450.0, aim(LiveAction::Click, export, words.export)),
        (2_950.0, press(export)),
        (3_450.0, aim(LiveAction::Click, pdf, words.pdf)),
        (3_900.0, press(pdf)),
        // The person takes the mouse, looks at something, and gives control back.
        (PAUSE.0, state(EngineState::UserYielded, Some(10))),
        (PAUSE.1, state(EngineState::Busy, None)),
        (
            8_800.0,
            LiveCue::Point {
                point: open.center(),
                target: Some(open),
                text: Some(words.here.to_string()),
                duration_ms: 2_300,
            },
        ),
        (11_400.0, state(EngineState::Ready, None)),
    ]
}

const PAUSE: (f64, f64) = (5_050.0, 8_350.0);

/// The picture of the application at this time.
fn application(t: f64, typed: u32) -> String {
    let letters = ((t - 1_440.0) / (665.0 / f64::from(typed))).floor() as i64 + 1;
    match t {
        t if t < 1_280.0 => "start".into(),
        t if t < 1_440.0 => "focus".into(),
        t if t < 2_600.0 => format!("type{}", letters.clamp(1, i64::from(typed))),
        t if t < 2_960.0 => "typed".into(),
        t if t < 3_040.0 => "down".into(),
        t if t < 3_720.0 => "menu".into(),
        t if t < 3_960.0 => "menu2".into(),
        t if t < 4_060.0 => "typed".into(),
        t if t < 6_250.0 => "toast".into(),
        _ => "selected".into(),
    }
}

/// Where the hand of the person has the mouse.
fn hand(t: f64, places: &Places) -> (f64, f64) {
    let (home, row) = (places.at(930.0, 640.0), places.at(560.0, 318.0));
    // The button "Resume" of the status pill.
    let resume = places.at(752.0, 33.0);
    let go = |a: (f64, f64), b: (f64, f64), k: f64| (a.0 + (b.0 - a.0) * k, a.1 + (b.1 - a.1) * k);
    match t {
        t if t < 6_450.0 => go(home, row, between(t, PAUSE.0, 6_150.0)),
        t if t < 8_500.0 => go(row, resume, between(t, 7_250.0, 8_150.0)),
        _ => go(resume, home, between(t, 8_600.0, 9_300.0)),
    }
}

/// The arrow of the person: white with a dark edge.
fn draw_arrow(image: &mut RgbImage, at: (f64, f64), scale: f64) {
    const SHAPE: [(f64, f64); 7] = [
        (0.0, 0.0),
        (0.0, 16.5),
        (3.9, 12.9),
        (6.4, 18.6),
        (9.0, 17.5),
        (6.5, 11.9),
        (11.8, 11.9),
    ];
    const EDGE: f64 = 1.1;
    const SAMPLES: i32 = 4;
    let sides = || (0..SHAPE.len()).map(|i| (SHAPE[i], SHAPE[(i + 1) % SHAPE.len()]));
    let inside = |x: f64, y: f64| {
        let crossed = sides().filter(|(a, b)| {
            (a.1 > y) != (b.1 > y) && x < (b.0 - a.0) * (y - a.1) / (b.1 - a.1) + a.0
        });
        crossed.count() % 2 == 1
    };
    let on_the_edge = |x: f64, y: f64| {
        sides().any(|(a, b)| {
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let along = ((x - a.0) * dx + (y - a.1) * dy) / (dx * dx + dy * dy);
            let along = along.clamp(0.0, 1.0);
            (x - a.0 - along * dx).hypot(y - a.1 - along * dy) <= EDGE
        })
    };
    let size = (22.0 * scale) as i32;
    let (width, height) = (image.width() as i32, image.height() as i32);
    for y in (at.1 as i32 - 3).max(0)..(at.1 as i32 + size).min(height) {
        for x in (at.0 as i32 - 3).max(0)..(at.0 as i32 + size).min(width) {
            let (mut white, mut dark) = (0.0, 0.0);
            for n in 0..SAMPLES * SAMPLES {
                let part = |i: i32| (f64::from(i) + 0.5) / f64::from(SAMPLES);
                let px = (f64::from(x) + part(n % SAMPLES) - at.0) / scale;
                let py = (f64::from(y) + part(n / SAMPLES) - at.1) / scale;
                let share = 1.0 / f64::from(SAMPLES * SAMPLES);
                if inside(px, py) {
                    white += share;
                } else if on_the_edge(px, py) {
                    dark += share;
                }
            }
            for c in &mut image.get_pixel_mut(x as u32, y as u32).0 {
                *c = (f64::from(*c) * (1.0 - white - dark) + 255.0 * white + 24.0 * dark) as u8;
            }
        }
    }
}

fn mix(image: &mut RgbImage, with: &RgbImage, share: f64) {
    for (a, b) in image.iter_mut().zip(with.iter()) {
        *a = (f64::from(*a) * (1.0 - share) + f64::from(*b) * share).round() as u8;
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [folder, language] = args.as_slice() else {
        eprintln!("usage: live_demo <folder with the pictures> <language>");
        std::process::exit(2);
    };
    let folder = PathBuf::from(folder);
    let Some(locale) = Locale::negotiate(language) else {
        eprintln!("{language} is not built in: --features winuse-common/locale-...");
        std::process::exit(2);
    };
    let words = Words::of(language);
    let places = Places::read(&folder.join("places.txt"));
    let mut pictures: HashMap<String, RgbImage> = HashMap::new();
    let mut picture = |name: &str| -> RgbImage {
        let load = || {
            let file = folder.join(format!("{name}.png"));
            image::open(&file).expect("a picture").to_rgb8()
        };
        pictures
            .entry(name.to_string())
            .or_insert_with(load)
            .clone()
    };

    let start = picture("start");
    let mut preview = Preview::new(start.width(), start.height(), places.scale as f32, locale);
    let mut cues = story(&places, &words).into_iter().peekable();
    let mut out = std::io::stdout().lock();
    let mut opening: Option<RgbImage> = None;
    let mut t = 0.0;
    while t < END_MS {
        let mouse = hand(t, &places);
        preview.mouse = (mouse.0 as i32, mouse.1 as i32);
        while let Some((_, cue)) = cues.next_if(|(at, _)| *at <= t) {
            preview.cue(&cue);
        }
        // The seconds count from the last movement of the mouse.
        let idle = (t - 6_450.0).max(0.0);
        let paused = (PAUSE.0..PAUSE.1).contains(&t);
        preview.resume_in = paused.then_some((10_000.0 - idle, 10_000.0));
        preview.run(FRAME_MS);

        let mut frame = picture(&application(t, words.typed));
        draw_arrow(&mut frame, mouse, places.scale * 1.15);
        preview.compose(&mut frame);
        let first = opening.get_or_insert_with(|| frame.clone());
        mix(
            &mut frame,
            first,
            between(t, END_MS - LOOP_MS, END_MS - FRAME_MS),
        );
        out.write_all(&frame).expect("a reader for the frames");
        t += FRAME_MS;
    }
}
