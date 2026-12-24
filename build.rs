//! Generates the pixel-art app icon (.ico) and embeds it, with version info, in the .exe.

use std::io::Write;
use std::path::PathBuf;

/// Same CPU chip as `src/icons.rs` (`#` green, `o` blue) on a dark rounded tile.
const ART: [&str; 9] = [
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

fn pixels(size: usize) -> Vec<[u8; 4]> {
    let cell = size as f32 / 11.0;
    let radius = size as f32 * 0.22;
    let mut out = vec![[0u8; 4]; size * size];
    for y in 0..size {
        for x in 0..size {
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            // Rounded-square mask.
            let cx = fx.clamp(radius, size as f32 - radius);
            let cy = fy.clamp(radius, size as f32 - radius);
            if (fx - cx).powi(2) + (fy - cy).powi(2) > radius * radius {
                continue;
            }
            let mut px = [30, 28, 28, 255]; // BGRA, #1C1C1E
            let (gx, gy) = ((fx / cell) as isize - 1, (fy / cell) as isize - 1);
            if (0..9).contains(&gx) && (0..9).contains(&gy) {
                match ART[gy as usize].as_bytes()[gx as usize] {
                    b'#' => px = [88, 209, 48, 255],
                    b'o' => px = [255, 132, 10, 255],
                    _ => {}
                }
            }
            out[y * size + x] = px;
        }
    }
    out
}

/// A multi-size .ico with 32-bit BMP entries.
fn ico(sizes: &[usize]) -> Vec<u8> {
    let images: Vec<Vec<u8>> = sizes
        .iter()
        .map(|&s| {
            let mut b = Vec::new();
            let mask_row = (s.div_ceil(32)) * 4;
            b.extend(40u32.to_le_bytes());
            b.extend((s as i32).to_le_bytes());
            b.extend((s as i32 * 2).to_le_bytes()); // colour + mask height
            b.extend(1u16.to_le_bytes());
            b.extend(32u16.to_le_bytes());
            b.extend([0u8; 24]);
            let px = pixels(s);
            for y in (0..s).rev() {
                for x in 0..s {
                    b.extend(px[y * s + x]);
                }
            }
            b.extend(vec![0u8; mask_row * s]); // alpha channel does the masking
            b
        })
        .collect();

    let mut out = Vec::new();
    out.extend([0u8, 0, 1, 0]);
    out.extend((sizes.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * sizes.len();
    for (&s, img) in sizes.iter().zip(&images) {
        let dim = if s >= 256 { 0 } else { s as u8 };
        out.extend([dim, dim, 0, 0]);
        out.extend(1u16.to_le_bytes());
        out.extend(32u16.to_le_bytes());
        out.extend((img.len() as u32).to_le_bytes());
        out.extend((offset as u32).to_le_bytes());
        offset += img.len();
    }
    for img in images {
        out.extend(img);
    }
    out
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let ico_path = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("app.ico");
    std::fs::File::create(&ico_path)
        .and_then(|mut f| f.write_all(&ico(&[16, 24, 32, 48, 64, 256])))
        .expect("write icon");

    let mut res = winresource::WindowsResource::new();
    res.set_icon(ico_path.to_str().unwrap())
        .set("ProductName", "Mac Widget")
        .set("FileDescription", "Mac Widget - desktop system monitor");
    res.compile().expect("embed Windows resources (needs windres from MinGW on PATH)");
}
