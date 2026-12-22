//! Draws the overlay into a picture instead of onto the desktop: for the images in the
//! documentation, and to look at a change without operating a PC.

use std::collections::BTreeMap;

use image::RgbImage;
use winuse_common::{LiveCue, Locale, Rect};

use super::canvas::Canvas;
use super::scene::{Options, Scene};
use super::stage::{Extras, Part, Screen, Stage, Surfaces};

struct Picture {
    bgra: Vec<u8>,
    width: usize,
    x: i32,
    y: i32,
    alpha: f32,
}

#[derive(Default)]
struct Pictures(BTreeMap<Part, Picture>);

impl Surfaces for Pictures {
    fn show(&mut self, part: Part, canvas: &Canvas, x: i32, y: i32, alpha: f32) {
        let mut bgra = vec![0u8; canvas.width() * canvas.height() * 4];
        canvas.write_bgra(&mut bgra, canvas.width() * 4);
        self.0.insert(
            part,
            Picture {
                bgra,
                width: canvas.width(),
                x,
                y,
                alpha,
            },
        );
    }

    fn place(&mut self, part: Part, x: i32, y: i32, alpha: f32) {
        if let Some(p) = self.0.get_mut(&part) {
            (p.x, p.y, p.alpha) = (x, y, alpha);
        }
    }

    fn hide(&mut self, part: Part) {
        self.0.remove(&part);
    }
}

/// A desktop of one screen that exists only in memory.
pub struct Preview {
    scene: Scene,
    stage: Stage,
    pictures: Pictures,
    now: f64,
    /// Where the person's mouse pointer is.
    pub mouse: (i32, i32),
    /// Time until control returns to the AI, and the whole wait, in milliseconds.
    pub resume_in: Option<(f64, f64)>,
}

impl Preview {
    pub fn new(width: u32, height: u32, scale: f32, locale: Locale) -> Self {
        let rect = Rect::new(0, 0, width as i32, height as i32);
        let screen = Screen {
            rect,
            work: rect,
            scale,
        };
        Self {
            scene: Scene::new(Options::default()),
            stage: Stage::new(vec![screen], locale, false),
            pictures: Pictures::default(),
            now: 0.0,
            mouse: (width as i32 / 2, height as i32 / 2),
            resume_in: None,
        }
    }

    pub fn cue(&mut self, cue: &LiveCue) {
        let mouse = (self.mouse.0 as f32, self.mouse.1 as f32);
        self.scene.handle(cue, self.now, mouse);
    }

    /// Let `ms` milliseconds pass at 60 frames per second.
    pub fn run(&mut self, ms: f64) {
        let end = self.now + ms;
        let extras = Extras {
            hotkey: true,
            ..Extras::default()
        };
        loop {
            let frame = self.scene.frame(self.now, self.resume_in);
            self.stage
                .draw(&frame, extras, self.now, &mut self.pictures);
            if self.now >= end {
                return;
            }
            self.now = (self.now + 1_000.0 / 60.0).min(end);
        }
    }

    /// Put the overlay of this moment over `image`, as Windows does it.
    pub fn compose(&self, image: &mut RgbImage) {
        let (w, h) = (image.width() as i32, image.height() as i32);
        for p in self.pictures.0.values() {
            for (row, line) in p.bgra.chunks_exact(p.width * 4).enumerate() {
                let y = p.y + row as i32;
                if y < 0 || y >= h {
                    continue;
                }
                for (col, px) in line.as_chunks::<4>().0.iter().enumerate() {
                    let x = p.x + col as i32;
                    if x < 0 || x >= w || px[3] == 0 {
                        continue;
                    }
                    let under = image.get_pixel_mut(x as u32, y as u32);
                    let keep = 1.0 - px[3] as f32 / 255.0 * p.alpha;
                    for (dst, src) in under.0.iter_mut().zip([px[2], px[1], px[0]]) {
                        let v = src as f32 * p.alpha + *dst as f32 * keep;
                        *dst = v.round().clamp(0.0, 255.0) as u8;
                    }
                }
            }
        }
    }
}
