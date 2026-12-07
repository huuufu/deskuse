use image::{Rgb, RgbImage};
use winuse_common::{ElementNode, Rect};

/// Compact 5x7 bitmap digits '0'-'9' for zero-dependency sub-millisecond SoM badge rendering.
const DIGIT_5X7: [[u8; 7]; 10] = [
    [
        0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110,
    ], // 0
    [
        0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110,
    ], // 1
    [
        0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111,
    ], // 2
    [
        0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110,
    ], // 3
    [
        0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010,
    ], // 4
    [
        0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110,
    ], // 5
    [
        0b01110, 0b10000, 0b11110, 0b10001, 0b10001, 0b10001, 0b01110,
    ], // 6
    [
        0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000,
    ], // 7
    [
        0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110,
    ], // 8
    [
        0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00010, 0b01100,
    ], // 9
];

const PALETTE: [Rgb<u8>; 6] = [
    Rgb([239, 68, 68]),  // red
    Rgb([37, 99, 235]),  // blue
    Rgb([16, 185, 129]), // emerald
    Rgb([217, 119, 6]),  // amber
    Rgb([147, 51, 234]), // purple
    Rgb([8, 145, 178]),  // cyan
];

/// Render numbered Set-of-Mark (SoM) bounding boxes and non-overlapping badges directly in-place (< 1ms).
pub fn draw_som_overlay(img: &mut RgbImage, elements: &[ElementNode], draw_grid: bool) {
    let (w, h) = img.dimensions();
    if draw_grid {
        draw_subtle_grid(img, 100);
    }

    let mut placed_badges: Vec<Rect> = Vec::with_capacity(elements.len());

    for (idx, el) in elements.iter().enumerate() {
        let r = el.image_rect;
        if !r.is_valid() {
            continue;
        }
        let color = PALETTE[idx % PALETTE.len()];
        draw_rect_outline(img, r, color, 2);

        let label = el.element_id.to_string();
        let badge_w = (label.len() as i32) * 6 + 6;
        let badge_h = 13i32;

        // Try top-left inside, then top-left above, then top-right inside to avoid badge collisions.
        let candidates = [
            Rect::new(
                r.left,
                (r.top - badge_h).max(0),
                r.left + badge_w,
                (r.top - badge_h).max(0) + badge_h,
            ),
            Rect::new(r.left, r.top, r.left + badge_w, r.top + badge_h),
            Rect::new(
                (r.right - badge_w).max(0),
                r.top,
                r.right.max(badge_w),
                r.top + badge_h,
            ),
        ];

        let mut chosen = candidates[0];
        for cand in candidates {
            let clamped = clamp_rect(cand, w as i32, h as i32);
            if !placed_badges.iter().any(|b| b.intersects(&clamped)) {
                chosen = clamped;
                break;
            }
        }
        chosen = clamp_rect(chosen, w as i32, h as i32);
        placed_badges.push(chosen);

        fill_rect(img, chosen, color);
        draw_digits(
            img,
            chosen.left + 3,
            chosen.top + 3,
            &label,
            Rgb([255, 255, 255]),
        );
    }
}

/// Crop a magnified approval preview around a target point/rect with red highlight box.
pub fn make_approval_crop(img: &RgbImage, target: Rect) -> RgbImage {
    let (w, h) = img.dimensions();
    let (cx, cy) = target.center();
    let half_w = (target.width().max(160) / 2 + 120).min(300);
    let half_h = (target.height().max(90) / 2 + 80).min(200);
    let x0 = (cx - half_w).clamp(0, w as i32) as u32;
    let y0 = (cy - half_h).clamp(0, h as i32) as u32;
    let x1 = (cx + half_w).clamp(0, w as i32) as u32;
    let y1 = (cy + half_h).clamp(0, h as i32) as u32;
    let cw = (x1.saturating_sub(x0)).max(1);
    let ch = (y1.saturating_sub(y0)).max(1);

    let mut crop = image::imageops::crop_imm(img, x0, y0, cw, ch).to_image();
    let rel = Rect::new(
        target.left - x0 as i32,
        target.top - y0 as i32,
        target.right - x0 as i32,
        target.bottom - y0 as i32,
    );
    draw_rect_outline(&mut crop, rel, Rgb([239, 68, 68]), 3);
    crop
}

fn clamp_rect(r: Rect, max_w: i32, max_h: i32) -> Rect {
    let rw = r.width();
    let rh = r.height();
    let left = r.left.clamp(0, (max_w - rw).max(0));
    let top = r.top.clamp(0, (max_h - rh).max(0));
    Rect::new(left, top, (left + rw).min(max_w), (top + rh).min(max_h))
}

fn fill_rect(img: &mut RgbImage, r: Rect, color: Rgb<u8>) {
    let (w, h) = img.dimensions();
    let x0 = r.left.clamp(0, w as i32) as u32;
    let y0 = r.top.clamp(0, h as i32) as u32;
    let x1 = r.right.clamp(0, w as i32) as u32;
    let y1 = r.bottom.clamp(0, h as i32) as u32;
    for y in y0..y1 {
        for x in x0..x1 {
            img.put_pixel(x, y, color);
        }
    }
}

pub fn draw_rect_outline(img: &mut RgbImage, r: Rect, color: Rgb<u8>, thickness: u32) {
    let (w, h) = img.dimensions();
    let x0 = r.left.clamp(0, w as i32) as u32;
    let y0 = r.top.clamp(0, h as i32) as u32;
    let x1 = r.right.clamp(0, w as i32) as u32;
    let y1 = r.bottom.clamp(0, h as i32) as u32;
    if x1 <= x0 || y1 <= y0 {
        return;
    }
    let t = thickness.max(1);
    for y in y0..y1.min(y0 + t) {
        for x in x0..x1 {
            img.put_pixel(x, y, color);
        }
    }
    for y in y1.saturating_sub(t).max(y0)..y1 {
        for x in x0..x1 {
            img.put_pixel(x, y, color);
        }
    }
    for y in y0..y1 {
        for x in x0..x1.min(x0 + t) {
            img.put_pixel(x, y, color);
        }
        for x in x1.saturating_sub(t).max(x0)..x1 {
            img.put_pixel(x, y, color);
        }
    }
}

fn draw_digits(img: &mut RgbImage, start_x: i32, start_y: i32, text: &str, color: Rgb<u8>) {
    let (w, h) = img.dimensions();
    let mut cursor_x = start_x;
    for ch in text.chars() {
        if let Some(d) = ch.to_digit(10) {
            let glyph = DIGIT_5X7[d as usize];
            for (row_idx, bits) in glyph.iter().enumerate() {
                let py = start_y + row_idx as i32;
                if py < 0 || py >= h as i32 {
                    continue;
                }
                for col in 0..5 {
                    if (bits & (1 << (4 - col))) != 0 {
                        let px = cursor_x + col;
                        if px >= 0 && px < w as i32 {
                            img.put_pixel(px as u32, py as u32, color);
                        }
                    }
                }
            }
        }
        cursor_x += 6;
    }
}

fn draw_subtle_grid(img: &mut RgbImage, step: u32) {
    let (w, h) = img.dimensions();
    for x in (step..w).step_by(step as usize) {
        for y in (0..h).step_by(2) {
            let p = img.get_pixel_mut(x, y);
            p[0] = ((p[0] as u16 + 180) / 2) as u8;
            p[1] = ((p[1] as u16 + 210) / 2) as u8;
            p[2] = ((p[2] as u16 + 255) / 2) as u8;
        }
    }
    for y in (step..h).step_by(step as usize) {
        for x in (0..w).step_by(2) {
            let p = img.get_pixel_mut(x, y);
            p[0] = ((p[0] as u16 + 180) / 2) as u8;
            p[1] = ((p[1] as u16 + 210) / 2) as u8;
            p[2] = ((p[2] as u16 + 255) / 2) as u8;
        }
    }
}
