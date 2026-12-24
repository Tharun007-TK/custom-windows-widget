//! 9×9 pixel-art icons and the "build pixel by pixel" animation.
//! `#` = primary colour, `o` = secondary colour, `.` = empty.

use eframe::egui::{vec2, Color32, Pos2, Rect};

use crate::canvas::Canvas as Painter;

pub type Icon = [&'static str; 9];

pub const CLOCK: Icon = [
    "..#####..",
    ".#.....#.",
    "#...o...#",
    "#...o...#",
    "#...ooo.#",
    "#.......#",
    "#.......#",
    ".#.....#.",
    "..#####..",
];

pub const CALENDAR: Icon = [
    ".#.....#.",
    "#########",
    "#########",
    "#.......#",
    "#.#.#.#.#",
    "#.......#",
    "#.#.#.o.#",
    "#.......#",
    "#########",
];

pub const CPU: Icon = [
    "..#.#.#..",
    ".#######.",
    "##.....##",
    ".#.ooo.#.",
    "##.ooo.##",
    ".#.ooo.#.",
    "##.....##",
    ".#######.",
    "..#.#.#..",
];

pub const RAM: Icon = [
    ".........",
    ".........",
    "#########",
    "#o#o#o#o#",
    "#o#o#o#o#",
    "#########",
    "#.#.#.#.#",
    ".........",
    ".........",
];

pub const DISK: Icon = [
    ".........",
    ".#######.",
    "#.......#",
    "#.......#",
    "#########",
    "#.......#",
    "#....oo.#",
    ".#######.",
    ".........",
];

pub const SIGNAL: Icon = [
    ".......o.",
    ".......o.",
    ".....o.o.",
    ".....o.o.",
    "...#.o.o.",
    "...#.o.o.",
    ".#.#.o.o.",
    ".#.#.o.o.",
    ".#.#.o.o.",
];

pub const THERMO: Icon = [
    "...###...",
    "...#.#...",
    "...#o#...",
    "...#o#...",
    "...#o#...",
    "..#ooo#..",
    ".#ooooo#.",
    ".#ooooo#.",
    "..#####..",
];

pub const CHECKLIST: Icon = [
    "#########",
    "#.......#",
    "#......o#",
    "#.....o.#",
    "#o...o..#",
    "#.o.o...#",
    "#..o....#",
    "#.......#",
    "#########",
];

pub const NOTE: Icon = [
    "######...",
    "#....##..",
    "#.oo.#o#.",
    "#....####",
    "#.oooo..#",
    "#.......#",
    "#.oooo..#",
    "#.......#",
    "#########",
];

pub const COIN: Icon = [
    "..#####..",
    ".#.....#.",
    "#..ooo..#",
    "#.o...o.#",
    "#.o...o.#",
    "#.o...o.#",
    "#..ooo..#",
    ".#.....#.",
    "..#####..",
];

pub const PHOTO: Icon = [
    "#########",
    "#.......#",
    "#.oo....#",
    "#.oo....#",
    "#....#..#",
    "#...###.#",
    "#..#####.",
    "#.######.",
    "#########",
];

pub const GPU: Icon = [
    "#########",
    "#.......#",
    "#.ooo.#.#",
    "#.ooo...#",
    "#.ooo.#.#",
    "#.......#",
    "#########",
    ".#.#.#.#.",
    ".........",
];

pub const SPARKLE: Icon = [
    ".........",
    "....o....",
    "....#....",
    "...###...",
    "o#######o",
    "...###...",
    "....#....",
    "....o....",
    ".........",
];

/// Seconds for one icon to finish building, and for one pixel to pop in.
pub const BUILD: f32 = 0.45;
pub const POP: f32 = 0.16;

/// Draws `icon` with its top-left at `origin`, `px` points per pixel.
/// `age` is seconds since this icon started building: pixels sweep in
/// diagonally, each popping slightly larger than full size and flashing
/// white before settling into its colour. Any `age` ≥ BUILD + POP draws it complete.
pub fn draw(p: &Painter, icon: &Icon, origin: Pos2, px: f32, primary: Color32, secondary: Color32, age: f32) {
    if age <= 0.0 {
        return;
    }
    let mut lit: Vec<(usize, usize, char)> = Vec::with_capacity(81);
    for (y, row) in icon.iter().enumerate() {
        for (x, ch) in row.chars().enumerate() {
            if ch != '.' {
                lit.push((x, y, ch));
            }
        }
    }
    lit.sort_by_key(|&(x, y, _)| (x + y, x));

    let n = lit.len().max(1) as f32;
    for (j, &(x, y, ch)) in lit.iter().enumerate() {
        let local = age - BUILD * j as f32 / n;
        if local <= 0.0 {
            continue;
        }
        let k = (local / POP).min(1.0);
        let scale = ease_out_back(k);
        let base = if ch == '#' { primary } else { secondary };
        let color = mix(Color32::WHITE, base, k);
        let center = origin + vec2((x as f32 + 0.5) * px, (y as f32 + 0.5) * px);
        // 0.86 leaves a hairline between pixels so it reads as pixel art.
        let size = px * 0.86 * scale;
        p.rect_filled(Rect::from_center_size(center, vec2(size, size)), px * 0.15, color);
    }
}

pub fn size(px: f32) -> f32 {
    px * 9.0
}

fn ease_out_back(x: f32) -> f32 {
    let c1 = 1.70158;
    let c3 = c1 + 1.0;
    1.0 + c3 * (x - 1.0).powi(3) + c1 * (x - 1.0).powi(2)
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round().clamp(0.0, 255.0) as u8;
    Color32::from_rgb(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()))
}

/// RGBA pixels for the window/taskbar icon: the CPU chip at `scale`× on a dark tile.
pub fn app_icon_rgba(scale: usize) -> (Vec<u8>, u32) {
    let side = 9 * scale + 2 * scale; // one pixel of margin each side
    let mut out = vec![0u8; side * side * 4];
    let bg = [28u8, 28, 30, 255];
    let fg = [48u8, 209, 88, 255];
    let fg2 = [10u8, 132, 255, 255];
    for py in 0..side {
        for px in 0..side {
            let i = (py * side + px) * 4;
            out[i..i + 4].copy_from_slice(&bg);
            let (gx, gy) = (px / scale, py / scale);
            if (1..=9).contains(&gx) && (1..=9).contains(&gy) {
                match CPU[gy - 1].as_bytes()[gx - 1] {
                    b'#' => out[i..i + 4].copy_from_slice(&fg),
                    b'o' => out[i..i + 4].copy_from_slice(&fg2),
                    _ => {}
                }
            }
        }
    }
    (out, side as u32)
}

/// Paints the app icon (CPU chip on a dark rounded tile) into `rect`.
pub fn paint_app_icon(p: &Painter, rect: Rect) {
    p.rect_filled(rect, rect.width() * 0.22, Color32::from_rgb(28, 28, 30));
    let px = rect.width() / 11.0;
    for (y, row) in CPU.iter().enumerate() {
        for (x, ch) in row.bytes().enumerate() {
            let col = match ch {
                b'#' => Color32::from_rgb(48, 209, 88),
                b'o' => Color32::from_rgb(10, 132, 255),
                _ => continue,
            };
            let min = rect.min + vec2((x + 1) as f32 * px, (y + 1) as f32 * px);
            p.rect_filled(Rect::from_min_size(min, vec2(px, px)), 0.0, col);
        }
    }
}
