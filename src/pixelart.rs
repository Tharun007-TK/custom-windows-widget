//! Pixel art sources: a built-in set of original pieces, plus any images the
//! user drops into the `pixels` folder next to the exe (PNG, GIF, JPG, BMP, WebP).

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use eframe::egui::Color32;

/// Images dropped into the folder are reduced to at most this many cells on their longer side.
pub const MAX_CELLS: u32 = 48;

pub struct Art {
    pub name: String,
    pub w: usize,
    pub h: usize,
    /// Only the filled cells: (x, y, colour).
    pub pixels: Vec<(u16, u16, Color32)>,
}

fn from_rows(name: &str, rows: &[&str], palette: &[(char, Color32)]) -> Art {
    let w = rows.iter().map(|r| r.chars().count()).max().unwrap_or(0);
    let mut pixels = Vec::new();
    for (y, row) in rows.iter().enumerate() {
        for (x, ch) in row.chars().enumerate() {
            if let Some((_, c)) = palette.iter().find(|(k, _)| *k == ch) {
                pixels.push((x as u16, y as u16, *c));
            }
        }
    }
    Art { name: name.into(), w, h: rows.len(), pixels }
}

const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

pub fn builtin() -> Vec<Art> {
    vec![
        from_rows(
            "Heart",
            &[
                "..RRRR....RRRR..",
                ".RRWWRR..RRRRRR.",
                "RRWWRRRRRRRRRRRR",
                "RRWRRRRRRRRRRRRR",
                "RRRRRRRRRRRRRRRR",
                "RRRRRRRRRRRRRRDR",
                ".RRRRRRRRRRRRDR.",
                "..RRRRRRRRRRDR..",
                "...RRRRRRRRDR...",
                "....RRRRRRDR....",
                ".....RRRRDR.....",
                "......RRDR......",
                ".......RR.......",
            ],
            &[('R', rgb(255, 69, 58)), ('D', rgb(178, 34, 34)), ('W', rgb(255, 214, 214))],
        ),
        from_rows(
            "Coffee",
            &[
                ".....S..S.......",
                "....S..S........",
                ".....S..S.......",
                "....S..S........",
                "................",
                "..WWWWWWWWWW....",
                "..WBBBBBBBBW....",
                "..WWWWWWWWWWWW..",
                "..WWWWWWWWWW..W.",
                "..WWWWWWWWWW..W.",
                "..WWWWWWWWWWWW..",
                "..WWWWWWWWWW....",
                "...WWWWWWWW.....",
                ".PPPPPPPPPPPPP..",
                "..PPPPPPPPPPP...",
            ],
            &[
                ('S', rgb(142, 142, 147)),
                ('W', rgb(242, 242, 247)),
                ('B', rgb(120, 72, 40)),
                ('P', rgb(100, 210, 255)),
            ],
        ),
        from_rows(
            "Cat",
            &[
                ".OO..........OO.",
                ".OPO........OPO.",
                ".OPPOOOOOOOOPPO.",
                ".OOOOOOOOOOOOOO.",
                "OOOOOOOOOOOOOOOO",
                "OOOGGOOOOOOGGOOO",
                "OOOGKOOOOOOGKOOO",
                "OOOOOOOOOOOOOOOO",
                "OOOOOOOPPOOOOOOO",
                "WOOOOOOOOOOOOOOW",
                ".OOOOOKOOKOOOOO.",
                ".WOOOOOKKOOOOOW.",
                "..OOOOOOOOOOOO..",
                "...OOOOOOOOOO...",
            ],
            &[
                ('O', rgb(255, 159, 10)),
                ('P', rgb(255, 150, 170)),
                ('G', rgb(48, 209, 88)),
                ('K', rgb(30, 30, 30)),
                ('W', rgb(242, 242, 247)),
            ],
        ),
        from_rows(
            "Rocket",
            &[
                ".......WW.......",
                "......WWWW......",
                "......WWWW......",
                ".....WWWWWW.....",
                ".....WBBBBW.....",
                ".....WBCCBW.....",
                ".....WBBBBW.....",
                ".....WWWWWW.....",
                ".....WWWWWW.....",
                "....RWWWWWWR....",
                "...RRWWWWWWRR...",
                "...RR.WWWW.RR...",
                ".......OO.......",
                "......OYYO......",
                ".......YY.......",
                ".......O........",
            ],
            &[
                ('W', rgb(229, 229, 234)),
                ('B', rgb(10, 132, 255)),
                ('C', rgb(100, 210, 255)),
                ('R', rgb(255, 69, 58)),
                ('O', rgb(255, 159, 10)),
                ('Y', rgb(255, 214, 10)),
            ],
        ),
        from_rows(
            "Cactus",
            &[
                ".......FF.......",
                "......GGGG......",
                "......GGGG......",
                "..GG..GgGG......",
                "..GG..GGGG..GG..",
                "..Gg..GGGG..GG..",
                "..GGGGGGgG..gG..",
                "...GGGGGGGGGGG..",
                "......GGGGGG....",
                "......GgGG......",
                "......GGGG......",
                "....TTTTTTTT....",
                "....TTTTTTTT....",
                ".....tttttt.....",
                ".....tttttt.....",
                "......tttt......",
            ],
            &[
                ('F', rgb(255, 55, 95)),
                ('G', rgb(48, 209, 88)),
                ('g', rgb(26, 140, 60)),
                ('T', rgb(214, 110, 70)),
                ('t', rgb(160, 75, 45)),
            ],
        ),
        from_rows(
            "Sun",
            &[
                ".......Y........",
                "...Y...Y...Y....",
                "....Y.....Y.....",
                "......OOOO......",
                ".....OYYYYO.....",
                "YY..OYYWYYYO..YY",
                "....OYWYYYYO....",
                "....OYYYYYYO....",
                ".....OYYYYO.....",
                "......OOOO......",
                "....Y.....Y.....",
                "...Y...Y...Y....",
                ".......Y........",
            ],
            &[('Y', rgb(255, 214, 10)), ('O', rgb(255, 159, 10)), ('W', rgb(255, 245, 200))],
        ),
        from_rows(
            "Bolt",
            &[
                ".........YYYY...",
                "........YYYY....",
                ".......YYYY.....",
                "......YYYW......",
                ".....YYYW.......",
                "....YYYYYYYYY...",
                "...YYYYYYYYY....",
                ".......YYYY.....",
                "......YYYY......",
                ".....YYYY.......",
                "....YYY.........",
                "...YY...........",
                "..Y.............",
            ],
            &[('Y', rgb(255, 214, 10)), ('W', rgb(255, 250, 220))],
        ),
        from_rows(
            "Mushroom",
            &[
                ".....MMMMMM.....",
                "...MMWWMMMMMM...",
                "..MMWWWMMMMWWM..",
                ".MMMMMMMMMWWWMM.",
                ".MMMMWWMMMMMMMM.",
                "MMMMWWWWMMMMMMMM",
                "MMMMMWWMMMMMWWMM",
                ".MMMMMMMMMMMMMM.",
                "....SSSSSSSS....",
                "....SSKSSKSS....",
                "....SSSSSSSS....",
                ".....SSSSSS.....",
            ],
            &[('M', rgb(191, 90, 242)), ('W', rgb(242, 242, 247)), ('S', rgb(255, 230, 200)), ('K', rgb(40, 40, 40))],
        ),
        from_rows(
            "Floppy",
            &[
                "BBBBBBBBBBBBBB..",
                "BB.GGGGGGGG.BBB.",
                "BB.GGGGGG.G.BBBB",
                "BB.GGGGGG.G.BBBB",
                "BB.GGGGGGGG.BBBB",
                "BBBBBBBBBBBBBBBB",
                "BBBBBBBBBBBBBBBB",
                "BBB.WWWWWWWW.BBB",
                "BBB.WRRRRRRW.BBB",
                "BBB.WWWWWWWW.BBB",
                "BBB.WWWWWWWW.BBB",
                "BBBBBBBBBBBBBBBB",
            ],
            &[
                ('B', rgb(10, 132, 255)),
                ('G', rgb(174, 174, 178)),
                ('W', rgb(242, 242, 247)),
                ('R', rgb(255, 69, 58)),
            ],
        ),
    ]
}

// ---- user images ------------------------------------------------------------

/// Watches `dir` on a background thread and hands over freshly decoded art
/// whenever the folder's contents change.
pub fn watch_folder(dir: PathBuf) -> Arc<Mutex<Option<Vec<Art>>>> {
    let slot = Arc::new(Mutex::new(None));
    let out = Arc::clone(&slot);
    let _ = std::thread::Builder::new().name("pixels".into()).spawn(move || {
        let mut last_sig = None;
        loop {
            let sig = signature(&dir);
            if Some(&sig) != last_sig.as_ref() {
                let arts = load_folder(&dir);
                if let Ok(mut s) = out.lock() {
                    *s = Some(arts);
                }
                last_sig = Some(sig);
            }
            std::thread::sleep(Duration::from_secs(10));
        }
    });
    slot
}

pub fn image_files(dir: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| matches!(e.to_ascii_lowercase().as_str(), "png" | "gif" | "jpg" | "jpeg" | "bmp" | "webp"))
        })
        .collect();
    files.sort();
    files
}

fn signature(dir: &Path) -> Vec<(PathBuf, u64, Option<SystemTime>)> {
    image_files(dir)
        .into_iter()
        .map(|p| {
            let m = std::fs::metadata(&p).ok();
            let len = m.as_ref().map_or(0, |m| m.len());
            let modified = m.and_then(|m| m.modified().ok());
            (p, len, modified)
        })
        .collect()
}

fn load_folder(dir: &Path) -> Vec<Art> {
    image_files(dir)
        .iter()
        .filter_map(|p| {
            load_file(p)
        })
        .collect()
}

/// Loads one image file as pixel art with the default settings.
/// Opens an image the way photo viewers show it: phones often store a
/// landscape photo as portrait pixels plus an EXIF "rotate when shown" tag.
pub fn open_oriented(p: &Path) -> image::ImageResult<image::RgbaImage> {
    use image::ImageDecoder;
    let mut decoder = image::ImageReader::open(p)?.with_guessed_format()?.into_decoder()?;
    let orientation = decoder.orientation().unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut img = image::DynamicImage::from_decoder(decoder)?;
    img.apply_orientation(orientation);
    Ok(img.to_rgba8())
}

/// Landscape / portrait choice for uploaded images.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Orientation {
    /// Wide, the shape of the pixel-art tile's board, so the art fills all of it.
    Board,
    /// As the picture is.
    Original,
    Landscape,
    Portrait,
    Square,
}

/// How to reach a chosen orientation.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fit {
    /// Turn the picture a quarter turn when it's the wrong way round.
    Rotate,
    /// Keep the middle of the picture (landscape 3:2, portrait 2:3, square 1:1).
    Crop,
}

/// Rotates or crops `img` to the chosen orientation.
pub fn orient(img: &image::RgbaImage, o: Orientation, fit: Fit) -> image::RgbaImage {
    if o == Orientation::Board {
        // Turn a tall picture first if asked, then keep the middle at the board's shape.
        let img = if fit == Fit::Rotate && img.height() > img.width() { image::imageops::rotate90(img) } else { img.clone() };
        return crop_to(&img, BOARD_RATIO);
    }
    let ratio = match o {
        Orientation::Board | Orientation::Original => return img.clone(),
        Orientation::Landscape => 1.5,
        Orientation::Portrait => 1.0 / 1.5,
        Orientation::Square => 1.0,
    };
    if fit == Fit::Rotate && o != Orientation::Square {
        let (w, h) = img.dimensions();
        let wrong = (o == Orientation::Landscape && h > w) || (o == Orientation::Portrait && w > h);
        return if wrong { image::imageops::rotate90(img) } else { img.clone() };
    }
    crop_to(img, ratio)
}

/// Width ÷ height of the pixel-art tile's board (see `ui::pixel_stage`).
pub const BOARD_RATIO: f32 = 328.0 / 104.0;

/// Keeps the middle of `img` at the given width ÷ height.
fn crop_to(img: &image::RgbaImage, ratio: f32) -> image::RgbaImage {
    let (w, h) = img.dimensions();
    let (cw, ch) = if (w as f32 / h as f32) > ratio {
        (((h as f32) * ratio).round() as u32, h)
    } else {
        (w, ((w as f32) / ratio).round() as u32)
    };
    let (cw, ch) = (cw.clamp(1, w), ch.clamp(1, h));
    image::imageops::crop_imm(img, (w - cw) / 2, (h - ch) / 2, cw, ch).to_image()
}

pub fn load_file(p: &Path) -> Option<Art> {
    let img = open_oriented(p).ok()?;
    let name = p.file_stem()?.to_string_lossy().to_string();
    convert(&img, name, MAX_CELLS, true)
}

/// Pixel art as a PNG at one image pixel per art pixel (transparent background).
pub fn to_image(art: &Art) -> image::RgbaImage {
    let mut img = image::RgbaImage::new(art.w.max(1) as u32, art.h.max(1) as u32);
    for &(x, y, c) in &art.pixels {
        img.put_pixel(x as u32, y as u32, image::Rgba([c.r(), c.g(), c.b(), 255]));
    }
    img
}

fn gcd(a: u32, b: u32) -> u32 {
    if b == 0 { a } else { gcd(b, a % b) }
}

/// Size of one "art pixel" in an upscaled image: the GCD of all colour run lengths.
fn block_size(img: &image::RgbaImage) -> u32 {
    fn runs(g: &mut u32, len: u32, along: impl Fn(u32) -> [u8; 4]) {
        let mut run = 1;
        for i in 1..len {
            if along(i) == along(i - 1) {
                run += 1;
            } else {
                *g = gcd(*g, run);
                run = 1;
            }
        }
    }
    let (w, h) = img.dimensions();
    let mut g = 0;
    for y in (0..h).step_by((h / 48).max(1) as usize) {
        runs(&mut g, w, |x| img.get_pixel(x, y).0);
        if g == 1 {
            return 1;
        }
    }
    for x in (0..w).step_by((w / 48).max(1) as usize) {
        runs(&mut g, h, |y| img.get_pixel(x, y).0);
        if g == 1 {
            return 1;
        }
    }
    g.max(1)
}

/// Turns any image into pixel art: finds the real pixel grid of upscaled pixel
/// art, reduces to at most `max_cells` on the longer side, and (optionally)
/// treats a solid background colour as empty.
pub fn convert(img: &image::RgbaImage, name: String, max_cells: u32, remove_bg: bool) -> Option<Art> {
    let (w, h) = img.dimensions();
    if w == 0 || h == 0 {
        return None;
    }
    let block = block_size(img);
    let (gw, gh) = (w / block, h / block);
    let step = (gw.max(gh) as f32 / max_cells.max(1) as f32).max(1.0);
    let cols = ((gw as f32 / step).round() as u32).max(1);
    let rows = ((gh as f32 / step).round() as u32).max(1);

    // A solid background (all four corners the same opaque colour) is treated as empty.
    let corners = [img.get_pixel(0, 0), img.get_pixel(w - 1, 0), img.get_pixel(0, h - 1), img.get_pixel(w - 1, h - 1)];
    let bg = (remove_bg && corners.iter().all(|c| *c == corners[0]) && corners[0].0[3] > 200).then_some(corners[0].0);

    let mut pixels = Vec::new();
    for cy in 0..rows {
        for cx in 0..cols {
            let sx = (((cx as f32 + 0.5) * step * block as f32) as u32).min(w - 1);
            let sy = (((cy as f32 + 0.5) * step * block as f32) as u32).min(h - 1);
            let [r, g, b, a] = img.get_pixel(sx, sy).0;
            let near_bg = bg.is_some_and(|bg| {
                bg.iter().zip([r, g, b]).all(|(x, y)| (*x as i16 - y as i16).abs() < 12)
            });
            if a >= 128 && !near_bg {
                pixels.push((cx as u16, cy as u16, Color32::from_rgb(r, g, b)));
            }
        }
    }
    (!pixels.is_empty()).then(|| Art { name, w: cols as usize, h: rows as usize, pixels })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orientation_rotate_and_crop() {
        let tall = image::RgbaImage::new(20, 40);
        assert_eq!(orient(&tall, Orientation::Landscape, Fit::Rotate).dimensions(), (40, 20));
        assert_eq!(orient(&tall, Orientation::Portrait, Fit::Rotate).dimensions(), (20, 40));
        assert_eq!(orient(&tall, Orientation::Landscape, Fit::Crop).dimensions(), (20, 13));
        assert_eq!(orient(&tall, Orientation::Square, Fit::Crop).dimensions(), (20, 20));
        assert_eq!(orient(&tall, Orientation::Original, Fit::Crop).dimensions(), (20, 40));
        // Board: turned to 40×20, then the middle kept at ~3.15:1.
        assert_eq!(orient(&tall, Orientation::Board, Fit::Rotate).dimensions(), (40, 13));
        assert_eq!(orient(&tall, Orientation::Board, Fit::Crop).dimensions(), (20, 6));
    }

    #[test]
    fn upload_round_trip() {
        // A 4×4-cell picture scaled up 10×, on a plain white background.
        let mut img = image::RgbaImage::from_pixel(40, 40, image::Rgba([255, 255, 255, 255]));
        for y in 10..30 {
            for x in 10..30 {
                img.put_pixel(x, y, image::Rgba([255, 0, 0, 255]));
            }
        }
        let art = convert(&img, "red".into(), 32, true).expect("art");
        assert_eq!((art.w, art.h), (4, 4));
        assert_eq!(art.pixels.len(), 4, "background removed, 2×2 red block kept");

        let dir = std::env::temp_dir().join("macwidget-test");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("red.png");
        to_image(&art).save(&path).unwrap();
        let back = load_file(&path).expect("reload");
        assert_eq!(back.pixels.len(), 4);
        let _ = std::fs::remove_file(&path);
    }
}

#[cfg(test)]
mod exif_tests {
    /// Run with MACWIDGET_EXIF_SAMPLE=<jpeg tagged "rotate 90°", stored W×H>; expects H×W.
    #[test]
    #[ignore]
    fn exif_rotation_is_applied() {
        let path = std::env::var("MACWIDGET_EXIF_SAMPLE").expect("set MACWIDGET_EXIF_SAMPLE");
        let raw = image::open(&path).unwrap();
        let shown = super::open_oriented(std::path::Path::new(&path)).unwrap();
        assert_eq!(shown.dimensions(), (raw.height(), raw.width()));
    }
}
