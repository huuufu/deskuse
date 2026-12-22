//! Writes pictures of the live overlay to a folder, without touching the desktop:
//!
//! ```text
//! cargo run -p winuse-win32 --example overlay_preview -- <folder> [language] [scale] [background.png]
//! ```

use std::path::PathBuf;

use image::{Rgb, RgbImage};
use winuse_common::{EngineState, LiveAction, LiveCue, Locale, PointerButton, Rect};
use winuse_win32::overlay::preview::Preview;

fn aim(action: LiveAction, p: (i32, i32), half: (i32, i32), name: &str) -> LiveCue {
    LiveCue::Aim {
        action,
        point: Some(p),
        target: Some(Rect::new(
            p.0 - half.0,
            p.1 - half.1,
            p.0 + half.0,
            p.1 + half.1,
        )),
        name: Some(name.to_string()),
        behind: false,
    }
}

fn press(p: (i32, i32), button: PointerButton, clicks: u32) -> LiveCue {
    LiveCue::Press {
        point: p,
        button,
        clicks,
    }
}

fn state(state: EngineState) -> LiveCue {
    LiveCue::State {
        state,
        resumes_after_idle_sec: None,
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(folder) = args.first().map(PathBuf::from) else {
        eprintln!("usage: overlay_preview <folder> [language] [scale] [background.png]");
        std::process::exit(2);
    };
    let language = args.get(1).map_or("en", String::as_str);
    let locale = Locale::negotiate(language).unwrap_or(Locale::EN);
    let scale: f32 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(1.0);
    let picture = args
        .get(3)
        .map(|p| image::open(p).expect("background").to_rgb8());
    std::fs::create_dir_all(&folder).expect("folder");

    let (w, h) = picture
        .as_ref()
        .map_or((960, 540), |p| (p.width(), p.height()));
    let background = |dark: bool| {
        picture.clone().unwrap_or_else(|| {
            RgbImage::from_fn(w, h, |_, y| {
                let t = y as f32 / h as f32;
                let mix = |a: f32, b: f32| (a + (b - a) * t) as u8;
                if dark {
                    Rgb([mix(24.0, 9.0), mix(35.0, 13.0), mix(60.0, 22.0)])
                } else {
                    Rgb([mix(255.0, 236.0), mix(255.0, 240.0), mix(255.0, 246.0)])
                }
            })
        })
    };
    let at = ((w as f32 * 0.52) as i32, (h as f32 * 0.55) as i32);
    let half = ((44.0 * scale) as i32, (15.0 * scale) as i32);
    let start = ((w as f32 * 0.16) as i32, (h as f32 * 0.24) as i32);

    type Step = (&'static str, Box<dyn Fn(&mut Preview)>);
    let steps: Vec<Step> = vec![
        (
            "1-flying",
            Box::new(move |p| {
                p.cue(&aim(LiveAction::Click, at, half, "Save"));
                p.run(46.0);
            }),
        ),
        (
            "2-aimed",
            Box::new(move |p| {
                p.cue(&aim(LiveAction::Click, at, half, "Save"));
                p.run(500.0);
            }),
        ),
        (
            "3-click",
            Box::new(move |p| {
                p.cue(&aim(LiveAction::Click, at, half, "Save"));
                p.run(500.0);
                p.cue(&press(at, PointerButton::Left, 1));
                p.run(90.0);
            }),
        ),
        (
            "4-right-click",
            Box::new(move |p| {
                p.cue(&press(at, PointerButton::Right, 1));
                p.run(170.0);
            }),
        ),
        (
            "5-typing",
            Box::new(move |p| {
                p.cue(&aim(LiveAction::Type, at, (half.0 * 3, half.1), "Search"));
                p.run(300.0);
                p.cue(&LiveCue::Typing { chars: 12 });
                p.run(300.0);
            }),
        ),
        (
            "6-keys",
            Box::new(move |p| {
                p.cue(&press(at, PointerButton::Left, 1));
                p.run(500.0);
                p.cue(&LiveCue::Keys {
                    chord: "Ctrl + Shift + T".into(),
                });
                p.run(420.0);
            }),
        ),
        (
            "7-scroll",
            Box::new(move |p| {
                p.cue(&aim(LiveAction::Scroll, at, half, ""));
                p.run(400.0);
                p.cue(&LiveCue::Scroll {
                    point: Some(at),
                    dx: 0,
                    dy: 1,
                });
                p.run(210.0);
            }),
        ),
        (
            "8-drag",
            Box::new(move |p| {
                p.cue(&LiveCue::Drag {
                    path: vec![start, at],
                    duration_ms: 400,
                });
                p.run(250.0);
            }),
        ),
        (
            "9-paused",
            Box::new(move |p| {
                p.cue(&aim(LiveAction::Click, at, half, "Save"));
                p.run(300.0);
                p.cue(&state(EngineState::UserYielded));
                p.resume_in = Some((6_400.0, 10_000.0));
                p.run(800.0);
            }),
        ),
        (
            "10-approval",
            Box::new(move |p| {
                p.cue(&aim(LiveAction::Click, at, half, "Send"));
                p.cue(&LiveCue::Approval { waiting: true });
                p.run(1_600.0);
            }),
        ),
        (
            "11-stopped",
            Box::new(move |p| {
                p.cue(&state(EngineState::EmergencyStopped));
                p.run(800.0);
            }),
        ),
        (
            "12-looking",
            Box::new(move |p| {
                p.cue(&LiveCue::Aim {
                    action: LiveAction::Look,
                    point: None,
                    target: None,
                    name: None,
                    behind: false,
                });
                p.run(500.0);
            }),
        ),
    ];
    for (name, play) in &steps {
        for dark in [true, false] {
            if picture.is_some() && !dark {
                continue;
            }
            let mut preview = Preview::new(w, h, scale, locale);
            preview.mouse = start;
            play(&mut preview);
            let mut image = background(dark);
            preview.compose(&mut image);
            let tone = if dark { "dark" } else { "light" };
            let file = folder.join(format!("{name}-{tone}.png"));
            image.save(&file).expect("write the picture");
        }
    }
    println!("{} pictures in {}", steps.len(), folder.display());
}
