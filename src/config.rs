//! Layout and look, saved as %APPDATA%\MacWidget\layout.json.
//!
//! Every component (clock, calendar, each gauge, telemetry, thermal, pixel art)
//! is its own tile on the desktop with its own position and size. The widget
//! process and the Customize window both read and write this file; each picks up
//! the other's changes within a second.

use std::path::PathBuf;
use std::time::SystemTime;

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, Serialize, Deserialize)]
pub enum Section {
    Clock,
    Calendar,
    /// CPU, memory and disk rings in one card.
    Usage,
    /// Separate CPU / memory / disk tiles from early 1.0 builds; merged into `Usage` on load.
    Cpu,
    Memory,
    Disk,
    Telemetry,
    Thermal,
    PixelArt,
    // ---- library ----
    ClockAnalog,
    ClockFlip,
    CalendarDay,
    CalendarWeek,
    Toss,
    Photo,
    Todo,
    Notes,
    Gpu,
}

impl Section {
    /// The original bento set (what a fresh install shows).
    pub const BENTO: [Section; 6] = [
        Section::Clock,
        Section::Calendar,
        Section::Usage,
        Section::Telemetry,
        Section::Thermal,
        Section::PixelArt,
    ];

    /// Everything that can be added, grouped for menus and the library.
    pub const LIBRARY: [(&'static str, &'static [Section]); 5] = [
        ("Clocks", &[Section::Clock, Section::ClockAnalog, Section::ClockFlip]),
        ("Calendars", &[Section::Calendar, Section::CalendarDay, Section::CalendarWeek]),
        ("System", &[Section::Usage, Section::Telemetry, Section::Thermal, Section::Gpu]),
        ("Productivity", &[Section::Todo, Section::Notes]),
        ("Fun & photos", &[Section::PixelArt, Section::Photo, Section::Toss]),
    ];

    /// Whether this component can be used on this PC (the GPU monitor needs a GPU).
    pub fn available(self) -> bool {
        self != Section::Gpu || crate::gpu::available()
    }

    pub fn description(self) -> &'static str {
        match self {
            Section::Clock => "Digital time with a ticking edge dial",
            Section::ClockAnalog => "Round clock face with hour, minute and second hands",
            Section::ClockFlip => "Big flip-card hours and minutes",
            Section::Calendar => "The whole month with today circled",
            Section::CalendarDay => "Tear-off page: today's date, big",
            Section::CalendarWeek => "This week at a glance, with the week number",
            Section::Usage => "CPU, memory and disk rings",
            Section::Telemetry => "Network speed, uptime, processes, 60 s history",
            Section::Thermal => "CPU temperature, per-core heat, heat timeline",
            Section::Gpu => "GPU load, video memory and temperature",
            Section::Todo => "A checklist you type straight into",
            Section::Notes => "A sticky note you type straight into",
            Section::PixelArt => "Animated pixel art, one at a time",
            Section::Photo => "Keeps a photo of your choice on the desktop",
            Section::Toss => "Flip a coin or roll a die",
            Section::Cpu | Section::Memory | Section::Disk => "",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Section::Clock => "Clock",
            Section::Calendar => "Calendar (month)",
            Section::ClockAnalog => "Analog clock",
            Section::ClockFlip => "Flip clock",
            Section::CalendarDay => "Calendar (day)",
            Section::CalendarWeek => "Calendar (week)",
            Section::Toss => "Coin & dice",
            Section::Photo => "Photo frame",
            Section::Todo => "To-do list",
            Section::Notes => "Notes",
            Section::Gpu => "GPU monitor",
            Section::Usage => "CPU · Memory · Disk",
            Section::Cpu => "CPU",
            Section::Memory => "Memory",
            Section::Disk => "Disk",
            Section::Telemetry => "Telemetry",
            Section::Thermal => "Thermal strip",
            Section::PixelArt => "Pixel art",
        }
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Tile {
    pub id: u32,
    pub section: Section,
    #[serde(default = "yes")]
    pub visible: bool,
    /// 1.0 = design size.
    #[serde(default = "default_scale")]
    pub scale: f32,
    /// Window top-left in physical pixels; None = place automatically.
    #[serde(default)]
    pub pos: Option<(i32, i32)>,
    /// What the user put in it (notes, to-dos, photo…). Owned by the widget.
    #[serde(default)]
    pub data: TileData,
}

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TileData {
    /// Photo frame: the picture's path.
    pub image: Option<String>,
    /// Notes text.
    pub text: String,
    pub todos: Vec<Todo>,
    /// Coin & dice: dice mode instead of the coin.
    pub dice: bool,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Todo {
    pub text: String,
    #[serde(default)]
    pub done: bool,
}

fn yes() -> bool {
    true
}
fn default_scale() -> f32 {
    0.8
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    /// Opacity of the dark cards (glass look below 1.0).
    pub card_opacity: f32,
    pub clock_24h: bool,
    /// White clock face (true) or dark (false).
    pub clock_light: bool,
    pub fahrenheit: bool,
    /// Play the slide-in / pixel-icon intro when the widget opens.
    pub intro: bool,
    /// Seconds each pixel art stays on screen.
    pub pixel_hold_s: f32,
    /// Include the built-in pixel art alongside your own.
    pub builtin_art: bool,
    /// No moving or resizing.
    pub locked: bool,
    /// Tiles snap to each other's edges when dropped close by.
    pub snap: bool,
}

impl Default for Look {
    fn default() -> Self {
        Self {
            card_opacity: 1.0,
            clock_24h: false,
            clock_light: true,
            fahrenheit: false,
            intro: true,
            pixel_hold_s: 8.0,
            builtin_art: true,
            locked: false,
            snap: true,
        }
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Layout {
    pub tiles: Vec<Tile>,
    pub look: Look,
}

impl Default for Layout {
    fn default() -> Self {
        let tiles = Section::BENTO
            .iter()
            .enumerate()
            .map(|(i, &section)| Tile { id: i as u32 + 1, section, visible: true, scale: 0.8, pos: None, data: TileData::default() })
            .collect();
        Self { tiles, look: Look::default() }
    }
}

impl Layout {
    pub fn next_id(&self) -> u32 {
        self.tiles.iter().map(|t| t.id).max().unwrap_or(0) + 1
    }

    pub fn add(&mut self, section: Section, scale: f32) -> u32 {
        let id = self.next_id();
        self.tiles.push(Tile { id, section, visible: true, scale, pos: None, data: TileData::default() });
        id
    }

    pub fn tile(&self, id: u32) -> Option<&Tile> {
        self.tiles.iter().find(|t| t.id == id)
    }

    pub fn tile_mut(&mut self, id: u32) -> Option<&mut Tile> {
        self.tiles.iter_mut().find(|t| t.id == id)
    }

    /// Repairs hand-edited files: unique ids, values in range. Separate CPU /
    /// memory / disk tiles become one combined tile where the first one was.
    pub fn normalize(&mut self) {
        let old = |s: Section| matches!(s, Section::Cpu | Section::Memory | Section::Disk);
        if let Some(first) = self.tiles.iter().position(|t| old(t.section)) {
            let visible = self.tiles.iter().any(|t| old(t.section) && t.visible);
            self.tiles[first].section = Section::Usage;
            self.tiles[first].visible = visible;
            let mut i = 0;
            self.tiles.retain(|t| {
                i += 1;
                i - 1 == first || !old(t.section)
            });
        }
        let mut seen = Vec::new();
        let mut next = self.next_id();
        for t in &mut self.tiles {
            if seen.contains(&t.id) || t.id == 0 {
                t.id = next;
                next += 1;
            }
            seen.push(t.id);
            t.scale = t.scale.clamp(MIN_SCALE, MAX_SCALE);
        }
        let l = &mut self.look;
        l.card_opacity = l.card_opacity.clamp(0.3, 1.0);
        l.pixel_hold_s = l.pixel_hold_s.clamp(2.0, 30.0);
    }
}

pub const MIN_SCALE: f32 = 0.5;
pub const MAX_SCALE: f32 = 2.0;

pub fn data_dir() -> PathBuf {
    std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("MacWidget")
}

pub fn path() -> PathBuf {
    data_dir().join("layout.json")
}

pub fn modified() -> Option<SystemTime> {
    std::fs::metadata(path()).and_then(|m| m.modified()).ok()
}

pub fn load() -> Option<Layout> {
    let text = std::fs::read_to_string(path()).ok()?;
    let mut l: Layout = serde_json::from_str(&text).ok()?;
    l.normalize();
    Some(l)
}

/// The saved layout, or the default one (carrying over v0.3's size) on first run.
pub fn load_or_default() -> Layout {
    load().unwrap_or_else(|| {
        let mut l = Layout::default();
        if let Some(scale) = v03_scale() {
            for t in &mut l.tiles {
                t.scale = scale.clamp(MIN_SCALE, MAX_SCALE);
            }
        }
        let _ = save(&l);
        l
    })
}

/// v0.3 kept its size in eframe's app.ron.
fn v03_scale() -> Option<f32> {
    let text = std::fs::read_to_string(data_dir().join("data").join("app.ron")).ok()?;
    let rest = &text[text.find("\"scale\"")? + 7..];
    let start = rest.find('"')? + 1;
    let end = start + rest[start..].find('"')?;
    rest[start..end].parse().ok()
}

/// Writes atomically (temp file + rename) so a reader never sees half a file.
pub fn save(l: &Layout) -> std::io::Result<()> {
    std::fs::create_dir_all(data_dir())?;
    let tmp = data_dir().join("layout.json.tmp");
    std::fs::write(&tmp, serde_json::to_string_pretty(l)?)?;
    std::fs::rename(&tmp, path())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn separate_gauges_merge_into_one_tile() {
        let mut l = Layout::default();
        l.tiles.retain(|t| t.section != Section::Usage);
        let at = l.tiles.len();
        for (i, s) in [Section::Cpu, Section::Memory, Section::Disk].into_iter().enumerate() {
            l.tiles.push(Tile { id: 50 + i as u32, section: s, visible: true, scale: 0.9, pos: Some((10 * i as i32, 0)), data: TileData::default() });
        }
        l.normalize();
        let usage: Vec<&Tile> = l.tiles.iter().filter(|t| t.section == Section::Usage).collect();
        assert_eq!(usage.len(), 1);
        assert_eq!(usage[0].pos, Some((0, 0)));
        assert_eq!(l.tiles[at].section, Section::Usage);
        assert!(!l.tiles.iter().any(|t| matches!(t.section, Section::Cpu | Section::Memory | Section::Disk)));
    }
}
