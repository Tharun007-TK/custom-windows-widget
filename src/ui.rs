//! All drawing. Everything is painted by hand with egui's painter so the cards
//! look like macOS widgets rather than standard UI controls.

use std::collections::VecDeque;
use std::f32::consts::{FRAC_PI_2, TAU};
use std::sync::Arc;

use chrono::{DateTime, Datelike, Local, NaiveDate, Timelike};
use eframe::egui::{
    self, pos2, vec2, Align2, Color32, FontFamily, FontId, Mesh, Pos2, Rect, Shape, Stroke,
    StrokeKind, Vec2,
};

use crate::canvas::Canvas as Painter;
use crate::config::{Look, Section};
use crate::gallery::Gallery;
use crate::icons::{self, Icon};
use crate::metrics::{temp_to_heat, Snapshot, HISTORY};

// ---- layout -----------------------------------------------------------------

/// Transparent margin around each card inside its window (room for the shadow).
/// Two tiles whose windows touch show a 10-point gap between their cards.
pub const PAD: f32 = 5.0;
const GAP: f32 = 10.0;
pub(crate) const RADIUS: f32 = 22.0;

/// A card's design size in points (at scale 1.0).
pub fn card_size(s: Section) -> Vec2 {
    // Full-width cards match the original bento: 356 wide; halves and thirds
    // fit side by side with a 10-point gap.
    const FULL: f32 = 356.0;
    match s {
        Section::Clock | Section::Calendar => vec2((FULL - GAP) / 2.0, 164.0),
        Section::Usage => vec2(FULL, 130.0),
        Section::Cpu | Section::Memory | Section::Disk => vec2((FULL - GAP * 2.0) / 3.0, 130.0),
        Section::Telemetry => vec2(FULL, 128.0),
        Section::Thermal => vec2(FULL, 92.0),
        Section::PixelArt => vec2(FULL, 150.0),
        Section::ClockAnalog | Section::CalendarDay | Section::Toss | Section::Photo | Section::Notes => {
            vec2((FULL - GAP) / 2.0, 164.0)
        }
        Section::ClockFlip | Section::Gpu => vec2(FULL, 130.0),
        Section::CalendarWeek => vec2(FULL, 96.0),
        Section::Todo => vec2((FULL - GAP) / 2.0, 220.0),
    }
}

/// A tile window's design size: the card plus its margin.
pub fn window_size(s: Section) -> Vec2 {
    card_size(s) + vec2(PAD * 2.0, PAD * 2.0)
}

/// The card's rect inside its tile window, in design coordinates.
pub fn card_rect(s: Section) -> Rect {
    Rect::from_min_size(pos2(PAD, PAD), card_size(s))
}

/// Look-and-feel options taken from the settings.
#[derive(Clone, Copy)]
pub struct Style {
    /// Dark card fill, including the chosen opacity.
    pub card: Color32,
    pub clock_light: bool,
    pub clock_24h: bool,
    pub fahrenheit: bool,
}

impl Style {
    pub fn from_look(look: &Look) -> Self {
        let a = (look.card_opacity.clamp(0.0, 1.0) * 255.0).round() as u8;
        Self {
            card: Color32::from_rgba_unmultiplied(CARD.r(), CARD.g(), CARD.b(), a),
            clock_light: look.clock_light,
            clock_24h: look.clock_24h,
            fahrenheit: look.fahrenheit,
        }
    }
}

/// Points per icon pixel in card headers.
const ICON_PX: f32 = 1.6;

// ---- intro timeline (seconds since launch / replay) -------------------------

const CARD_START: f32 = 0.15;
const CARD_STAGGER: f32 = 0.08;
const CARD_DUR: f32 = 0.5;
const ICON_START: f32 = 0.85;
const ICON_STAGGER: f32 = 0.32;
/// Seconds the intro runs for a layout with `cards` cards.
pub fn intro_length(cards: usize) -> f32 {
    ICON_START + ICON_STAGGER * cards.saturating_sub(1) as f32 + icons::BUILD + icons::POP + 0.05
}



// ---- palette (Apple system colours, dark appearance) -----------------------

pub(crate) const CARD: Color32 = Color32::from_rgb(28, 28, 30);
pub(crate) const CARD_LIGHT: Color32 = Color32::from_rgb(250, 250, 250);
pub(crate) const TEXT: Color32 = Color32::from_rgb(245, 245, 247);
pub(crate) const TEXT_2: Color32 = Color32::from_rgb(152, 152, 157);
pub(crate) const TEXT_3: Color32 = Color32::from_rgb(99, 99, 102);
pub(crate) const RED: Color32 = Color32::from_rgb(255, 69, 58);
pub(crate) const ORANGE: Color32 = Color32::from_rgb(255, 159, 10);
pub(crate) const YELLOW: Color32 = Color32::from_rgb(255, 214, 10);
pub(crate) const GREEN: Color32 = Color32::from_rgb(48, 209, 88);
pub(crate) const BLUE: Color32 = Color32::from_rgb(10, 132, 255);
pub(crate) const TEAL: Color32 = Color32::from_rgb(100, 210, 255);

// ---- fonts ------------------------------------------------------------------

pub(crate) fn regular(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}
pub(crate) fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}
pub(crate) fn heavy(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("heavy".into()))
}

/// Uses Segoe UI from the Windows font folder when present (closest built-in
/// match to SF Pro). Falls back to egui's bundled fonts anywhere else.
pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let dir = std::path::Path::new(r"C:\Windows\Fonts");
    let mut load = |key: &str, files: &[&str]| -> bool {
        match files.iter().find_map(|f| std::fs::read(dir.join(f)).ok()) {
            Some(bytes) => {
                fonts
                    .font_data
                    .insert(key.into(), Arc::new(egui::FontData::from_owned(bytes)));
                true
            }
            None => false,
        }
    };

    let has_regular = load("ui", &["segoeui.ttf"]);
    let has_bold = load("ui-bold", &["seguisb.ttf", "segoeuib.ttf"]);
    let has_heavy = load("ui-heavy", &["seguibl.ttf", "segoeuib.ttf"]);

    let base = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();

    let family = |first: Option<&str>| -> Vec<String> {
        first.map(String::from).into_iter().chain(base.iter().cloned()).collect()
    };

    let regular_family = family(has_regular.then_some("ui"));
    let bold_family = family(if has_bold { Some("ui-bold") } else { has_regular.then_some("ui") });
    let heavy_family = family(if has_heavy {
        Some("ui-heavy")
    } else if has_bold {
        Some("ui-bold")
    } else {
        None
    });

    fonts.families.insert(FontFamily::Proportional, regular_family);
    fonts.families.insert(FontFamily::Name("bold".into()), bold_family);
    fonts.families.insert(FontFamily::Name("heavy".into()), heavy_family);
    ctx.set_fonts(fonts);
}

// ---- entry point ------------------------------------------------------------

/// One card's place in the intro: how far it has slid in (0..1), and how long
/// its pixel icon has been building.
#[derive(Clone, Copy)]
pub(crate) struct Stage {
    pub(crate) shown: f32,
    pub(crate) icon_age: f32,
}

impl Stage {
    pub(crate) fn new(t: f32, index: usize) -> Self {
        let i = index as f32;
        let k = ((t - CARD_START - CARD_STAGGER * i) / CARD_DUR).clamp(0.0, 1.0);
        Self {
            shown: 1.0 - (1.0 - k).powi(3), // ease-out cubic
            icon_age: t - ICON_START - ICON_STAGGER * i,
        }
    }
}

/// Mouse state for the pixel-art card.
pub struct PixelInput {
    pub now: f64,
    pub hover: Option<Pos2>,
    /// 0..1, eases in/out as the cursor enters/leaves the stage.
    pub hover_k: f32,
    pub hovered: bool,
}

/// The area of the pixel-art card (given its card rect) where art is drawn and the mouse interacts.
pub fn pixel_stage(card: Rect) -> Rect {
    Rect::from_min_max(pos2(card.left() + 14.0, card.top() + 34.0), pos2(card.right() - 14.0, card.bottom() - 12.0))
}

/// Draws one tile's card. `index` is the tile's place in the intro sequence.
#[allow(clippy::too_many_arguments)]
pub fn draw_tile(
    p: &Painter,
    section: Section,
    s: &Snapshot,
    now: DateTime<Local>,
    intro_t: f32,
    index: usize,
    gallery: Option<&Gallery>,
    input: &PixelInput,
    style: &Style,
) {
    let r = card_rect(section);
    let st = Stage::new(intro_t, index);
    match section {
        Section::Clock => clock_card(p, r, now, st, style),
        Section::Calendar => calendar_card(p, r, now, st, style),
        Section::Usage => usage_card(p, r, s, st, style),
        Section::Cpu => {
            let ghz = if s.cpu_mhz > 0 { format!("{:.2} GHz", s.cpu_mhz as f32 / 1000.0) } else { "—".into() };
            gauge_card(p, r, st, &icons::CPU, "CPU", s.cpu / 100.0, &ghz, GREEN, s.ready, style);
        }
        Section::Memory => gauge_card(
            p,
            r,
            st,
            &icons::RAM,
            "MEMORY",
            s.mem_frac(),
            &format!("{} / {}", gb(s.mem_used), gb(s.mem_total)),
            BLUE,
            s.ready,
            style,
        ),
        Section::Disk => gauge_card(
            p,
            r,
            st,
            &icons::DISK,
            &format!("DISK {}", s.disk_label),
            s.disk_frac(),
            &format!("{} / {}", gb(s.disk_used), gb(s.disk_total)),
            ORANGE,
            s.ready && s.disk_total > 0,
            style,
        ),
        Section::Telemetry => telemetry_card(p, r, s, st, style),
        Section::Thermal => thermal_card(p, r, s, st, style),
        Section::PixelArt => {
            if let Some(g) = gallery {
                pixel_card(p, r, g, input, st, style);
            }
        }
        // Interactive library tiles are drawn by `library::tile`.
        _ => {}
    }
}

// ---- cards ------------------------------------------------------------------

/// Paints the card shell faded and slid by its intro stage. Returns a painter
/// carrying the same fade, and the card's final rect, or None while hidden.
pub(crate) fn card(p: &Painter, r: Rect, fill: Color32, st: Stage) -> Option<(Painter, Rect)> {
    if st.shown <= 0.0 {
        return None;
    }
    let mut q = p.clone();
    q.set_opacity(st.shown);
    let r = r.translate(vec2(0.0, (1.0 - st.shown) * 18.0));

    // Soft two-layer shadow, then the card, then a hairline edge like macOS.
    q.rect_filled(r.translate(vec2(0.0, 3.0)).expand(2.0), RADIUS + 2.0, Color32::from_black_alpha(40));
    q.rect_filled(r.translate(vec2(0.0, 1.0)), RADIUS, Color32::from_black_alpha(70));
    q.rect_filled(r, RADIUS, fill);
    q.rect_stroke(r, RADIUS, Stroke::new(1.0_f32, Color32::from_white_alpha(18)), StrokeKind::Inside);
    Some((q, r))
}

/// Header icon followed by a small-caps title. Returns the title's right edge.
pub(crate) fn header(p: &Painter, at: Pos2, icon: &Icon, primary: Color32, secondary: Color32, st: Stage, title: &str) -> f32 {
    icons::draw(p, icon, at, ICON_PX, primary, secondary, st.icon_age);
    let tx = at.x + icons::size(ICON_PX) + 6.0;
    let g = p.text(pos2(tx, at.y + icons::size(ICON_PX) / 2.0), Align2::LEFT_CENTER, title, bold(10.0), TEXT_2);
    g.right()
}

fn clock_card(p: &Painter, r: Rect, now: DateTime<Local>, st: Stage, style: &Style) {
    let light = style.clock_light;
    let fill = if light { CARD_LIGHT } else { style.card };
    let Some((p, r)) = card(p, r, fill, st) else { return };
    let (ink, major_tick, minor_tick, faint) = if light {
        (Color32::from_gray(10), Color32::from_gray(30), Color32::from_gray(175), Color32::from_gray(120))
    } else {
        (TEXT, Color32::from_gray(220), Color32::from_gray(90), TEXT_2)
    };
    let c = r.center();

    // 60 ticks running around the card edge; the current second is lit orange.
    let edge = r.shrink(11.0);
    let (hw, hh) = (edge.width() / 2.0, edge.height() / 2.0);
    let sec = now.second() as usize;
    for i in 0..60 {
        let a = i as f32 / 60.0 * TAU - FRAC_PI_2;
        let dir = vec2(a.cos(), a.sin());
        let t = (hw / dir.x.abs().max(1e-4)).min(hh / dir.y.abs().max(1e-4));
        let outer = c + dir * t;
        let major = i % 5 == 0;
        let len = if major { 9.0 } else { 5.0 };
        let (w, col) = if i == sec {
            (2.2, ORANGE)
        } else if major {
            (2.0, major_tick)
        } else {
            (1.1_f32, minor_tick)
        };
        p.line_segment([outer - dir * len, outer], Stroke::new(w, col));
    }

    let icon_w = icons::size(ICON_PX);
    icons::draw(&p, &icons::CLOCK, pos2(c.x - icon_w / 2.0, r.top() + 27.0), ICON_PX, major_tick, ORANGE, st.icon_age);

    let time = now.format(if style.clock_24h { "%H:%M" } else { "%-I:%M" }).to_string();
    p.text(c + vec2(0.0, 2.0), Align2::CENTER_CENTER, time, heavy(44.0), ink);
    let sub = if style.clock_24h { now.format("%a").to_string().to_uppercase() } else { now.format("%p").to_string() };
    p.text(c + vec2(0.0, 36.0), Align2::CENTER_CENTER, sub, bold(12.0), faint);
}

fn calendar_card(p: &Painter, r: Rect, now: DateTime<Local>, st: Stage, style: &Style) {
    let Some((p, r)) = card(p, r, style.card, st) else { return };
    let x0 = r.left() + 14.0;
    let top = r.top() + 13.0;

    p.text(pos2(x0, top), Align2::LEFT_TOP, now.format("%A").to_string().to_uppercase(), bold(11.0), RED);
    p.text(pos2(x0, top + 14.0), Align2::LEFT_TOP, now.format("%B %Y").to_string(), bold(14.0), TEXT);
    let icon_w = icons::size(ICON_PX);
    icons::draw(&p, &icons::CALENDAR, pos2(r.right() - 14.0 - icon_w, top + 1.0), ICON_PX, RED, TEXT, st.icon_age);

    let (year, month, today) = (now.year(), now.month(), now.day());
    let first = NaiveDate::from_ymd_opt(year, month, 1).expect("valid date");
    let (ny, nm) = if month == 12 { (year + 1, 1) } else { (year, month + 1) };
    let days_in_month = NaiveDate::from_ymd_opt(ny, nm, 1)
        .and_then(|d| d.pred_opt())
        .map_or(30, |d| d.day());
    let offset = first.weekday().num_days_from_sunday();

    let cell_w = (r.width() - 24.0) / 7.0;
    let row_h = 15.5;
    let grid_top = top + 40.0;
    let cell = |col: u32, row: u32| {
        pos2(r.left() + 12.0 + cell_w * (col as f32 + 0.5), grid_top + row_h * (row as f32 + 0.5))
    };

    for (i, d) in ["S", "M", "T", "W", "T", "F", "S"].iter().enumerate() {
        p.text(cell(i as u32, 0), Align2::CENTER_CENTER, *d, bold(9.0), TEXT_3);
    }
    for day in 1..=days_in_month {
        let idx = offset + day - 1;
        let pos = cell(idx % 7, idx / 7 + 1);
        let weekend = idx % 7 == 0 || idx % 7 == 6;
        if day == today {
            p.circle_filled(pos, 8.0, RED);
            p.text(pos, Align2::CENTER_CENTER, day.to_string(), bold(10.0), Color32::WHITE);
        } else {
            let col = if weekend { TEXT_2 } else { TEXT };
            p.text(pos, Align2::CENTER_CENTER, day.to_string(), regular(10.0), col);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn gauge_card(
    p: &Painter,
    r: Rect,
    st: Stage,
    icon: &Icon,
    label: &str,
    frac: f32,
    detail: &str,
    color: Color32,
    ready: bool,
    style: &Style,
) {
    let Some((p, r)) = card(p, r, style.card, st) else { return };
    gauge(&p, r, st, icon, label, frac, detail, color, ready);
}

/// One ring with its icon and captions, laid out in `r` (a gauge-sized column).
#[allow(clippy::too_many_arguments)]
pub(crate) fn gauge(p: &Painter, r: Rect, st: Stage, icon: &Icon, label: &str, frac: f32, detail: &str, color: Color32, ready: bool) {
    let frac = frac.clamp(0.0, 1.0);
    let color = if frac > 0.9 { RED } else { color };
    let c = pos2(r.center().x, r.top() + 56.0);
    let radius = 30.0;
    let width = 7.0_f32;

    icons::draw(p, icon, pos2(r.left() + 11.0, r.top() + 11.0), 1.4, color, dim(color, 0.55), st.icon_age);

    p.circle_stroke(c, radius, Stroke::new(width, dim(color, 0.22)));
    if ready {
        // The ring sweeps in together with the card during the intro.
        arc(p, c, radius, -FRAC_PI_2, frac * st.shown * TAU, Stroke::new(width, color));
    }

    let pct = if ready { format!("{:.0}%", frac * 100.0) } else { "…".into() };
    p.text(c, Align2::CENTER_CENTER, pct, bold(16.0), TEXT);
    p.text(pos2(c.x, r.top() + 101.0), Align2::CENTER_CENTER, label, bold(10.0), TEXT_2);
    p.text(pos2(c.x, r.top() + 116.0), Align2::CENTER_CENTER, detail, regular(10.0), TEXT_3);
}

/// CPU, memory and disk rings side by side in one card, with hairline dividers.
fn usage_card(p: &Painter, r: Rect, s: &Snapshot, st: Stage, style: &Style) {
    let Some((p, r)) = card(p, r, style.card, st) else { return };
    let col_w = r.width() / 3.0;
    let col = |i: f32| Rect::from_min_size(pos2(r.left() + col_w * i, r.top()), vec2(col_w, r.height()));
    for i in [1.0, 2.0] {
        let x = r.left() + col_w * i;
        p.line_segment([pos2(x, r.top() + 18.0), pos2(x, r.bottom() - 18.0)], Stroke::new(1.0_f32, Color32::from_white_alpha(16)));
    }
    let ghz = if s.cpu_mhz > 0 { format!("{:.2} GHz", s.cpu_mhz as f32 / 1000.0) } else { "—".into() };
    gauge(&p, col(0.0), st, &icons::CPU, "CPU", s.cpu / 100.0, &ghz, GREEN, s.ready);
    gauge(
        &p,
        col(1.0),
        st,
        &icons::RAM,
        "MEMORY",
        s.mem_frac(),
        &format!("{} / {}", gb(s.mem_used), gb(s.mem_total)),
        BLUE,
        s.ready,
    );
    gauge(
        &p,
        col(2.0),
        st,
        &icons::DISK,
        &format!("DISK {}", s.disk_label),
        s.disk_frac(),
        &format!("{} / {}", gb(s.disk_used), gb(s.disk_total)),
        ORANGE,
        s.ready && s.disk_total > 0,
    );
}

fn telemetry_card(p: &Painter, r: Rect, s: &Snapshot, st: Stage, style: &Style) {
    let Some((p, r)) = card(p, r, style.card, st) else { return };
    let x0 = r.left() + 14.0;
    let top = r.top() + 12.0;

    let live = if s.ready { GREEN } else { TEXT_3 };
    header(&p, pos2(x0, top), &icons::SIGNAL, dim(live, 0.6), live, st, "TELEMETRY");

    let mut lx = r.right() - 14.0;
    for (name, col) in [("RAM", BLUE), ("CPU", GREEN)] {
        let g = p.text(pos2(lx, top + 1.0), Align2::RIGHT_TOP, name, bold(9.0), TEXT_2);
        p.circle_filled(pos2(g.left() - 6.0, g.center().y), 3.0, col);
        lx = g.left() - 16.0;
    }

    // Four stat columns.
    let stats = [
        ("↓ DOWN", rate(s.net_down)),
        ("↑ UP", rate(s.net_up)),
        ("UPTIME", uptime(s.uptime_s)),
        ("PROCESSES", if s.processes > 0 { s.processes.to_string() } else { "—".into() }),
    ];
    let col_w = (r.width() - 28.0) / 4.0;
    for (i, (cap, val)) in stats.iter().enumerate() {
        let x = x0 + col_w * i as f32;
        p.text(pos2(x, top + 21.0), Align2::LEFT_TOP, val, bold(14.0), TEXT);
        p.text(pos2(x, top + 40.0), Align2::LEFT_TOP, *cap, bold(8.5), TEXT_3);
    }

    // 60-second history.
    let area = Rect::from_min_max(pos2(x0, top + 59.0), pos2(r.right() - 14.0, r.bottom() - 12.0));
    for k in 1..4 {
        let gy = area.bottom() - area.height() * k as f32 / 4.0;
        p.line_segment([pos2(area.left(), gy), pos2(area.right(), gy)], Stroke::new(1.0_f32, Color32::from_white_alpha(10)));
    }
    sparkline(&p, area, &s.mem_hist, BLUE, false);
    sparkline(&p, area, &s.cpu_hist, GREEN, true);
}

fn thermal_card(p: &Painter, r: Rect, s: &Snapshot, st: Stage, style: &Style) {
    let Some((p, r)) = card(p, r, style.card, st) else { return };
    let x0 = r.left() + 14.0;
    let x1 = r.right() - 14.0;
    let top = r.top() + 11.0;

    let heat_now = s.heat_hist.back().copied().unwrap_or(0.0);
    let title = if s.temp_c.is_some() { "THERMAL · CPU PACKAGE" } else { "THERMAL · LOAD HEAT" };
    header(&p, pos2(x0, top), &icons::THERMO, TEXT_2, heat(heat_now), st, title);
    let mid = top + icons::size(ICON_PX) / 2.0;
    match s.temp_c {
        Some(t) => {
            let shown = if style.fahrenheit { format!("{:.0}°F", t * 9.0 / 5.0 + 32.0) } else { format!("{t:.0}°C") };
            p.text(pos2(x1, mid), Align2::RIGHT_CENTER, shown, bold(15.0), heat(temp_to_heat(t)));
        }
        None => {
            p.text(pos2(x1, mid), Align2::RIGHT_CENTER, &s.temp_note, regular(9.5), TEXT_3);
        }
    }

    // Row 1: one cell per logical core, coloured by its current load.
    let n = s.per_core.len().max(1);
    let gap = if n > 24 { 1.5 } else { 3.0 };
    let cw = ((x1 - x0) - gap * (n as f32 - 1.0)) / n as f32;
    let row1 = top + 22.0;
    for i in 0..n {
        let load = s.per_core.get(i).copied().unwrap_or(0.0) / 100.0;
        let cell = Rect::from_min_size(pos2(x0 + i as f32 * (cw + gap), row1), vec2(cw, 14.0));
        p.rect_filled(cell, 3.0, if s.ready { heat(load) } else { Color32::from_white_alpha(12) });
    }

    // Row 2: the last 60 seconds as a continuous heat strip (newest on the right).
    let row2 = Rect::from_min_max(pos2(x0, row1 + 21.0), pos2(x1, r.bottom() - 13.0));
    p.rect_filled(row2, 5.0, Color32::from_white_alpha(8));
    let bw = row2.width() / HISTORY as f32;
    let start = HISTORY - s.heat_hist.len();
    let n = s.heat_hist.len();
    for (i, v) in s.heat_hist.iter().enumerate() {
        let x = row2.left() + (start + i) as f32 * bw;
        let bar = Rect::from_min_max(pos2(x, row2.top()), pos2((x + bw + 0.5).min(row2.right()), row2.bottom()));
        // Only the strip's outer ends are rounded.
        let left = if start + i == 0 { 5 } else { 0 };
        let right = if i + 1 == n { 5 } else { 0 };
        let radius = egui::CornerRadius { nw: left, sw: left, ne: right, se: right };
        p.rect_filled(bar, radius, heat(*v));
    }
}

fn pixel_card(p: &Painter, card_rect: Rect, gallery: &Gallery, input: &PixelInput, st: Stage, style: &Style) {
    let Some((p, r)) = card(p, card_rect, style.card, st) else { return };
    let x0 = r.left() + 14.0;
    let x1 = r.right() - 14.0;
    let top = r.top() + 11.0;

    header(&p, pos2(x0, top), &icons::SPARKLE, YELLOW, TEAL, st, "PIXEL ART");
    let (name, anim) = gallery.caption();
    let mid = top + icons::size(ICON_PX) / 2.0;
    let g = p.text(pos2(x1, mid), Align2::RIGHT_CENTER, anim, regular(9.5), TEXT_3);
    p.text(pos2(g.left() - 6.0, mid), Align2::RIGHT_CENTER, name, bold(10.0), TEXT_2);

    // Stage: faint dot grid like a pixel canvas, then the art, clipped to the card.
    let stage = pixel_stage(r);
    let art_p = p.with_clip_rect(r.shrink(3.0));
    let grid = Color32::from_white_alpha(if input.hovered { 16 } else { 9 });
    let mut gy = stage.top() + 4.0;
    while gy < stage.bottom() {
        let mut gx = stage.left() + 4.0;
        while gx < stage.right() {
            art_p.rect_filled(Rect::from_center_size(pos2(gx, gy), vec2(1.5, 1.5)), 0.0, grid);
            gx += 12.0;
        }
        gy += 12.0;
    }
    gallery.paint(&art_p, stage, input.now, input.hover, input.hover_k);

    if input.hovered {
        p.text(pos2(x1, r.bottom() - 7.0), Align2::RIGHT_BOTTOM, "click → next", regular(9.0), TEXT_3);
    }
}

// ---- drawing helpers --------------------------------------------------------

pub(crate) fn arc(p: &Painter, c: Pos2, radius: f32, start: f32, sweep: f32, stroke: Stroke) {
    if sweep <= 0.001 {
        return;
    }
    let n = ((sweep * radius / 2.5).ceil() as usize).max(2);
    let pts: Vec<Pos2> = (0..=n)
        .map(|i| {
            let a = start + sweep * i as f32 / n as f32;
            c + vec2(a.cos(), a.sin()) * radius
        })
        .collect();
    // Round caps.
    p.circle_filled(pts[0], stroke.width / 2.0, stroke.color);
    p.circle_filled(pts[n], stroke.width / 2.0, stroke.color);
    p.add(Shape::line(pts, stroke));
}

pub(crate) fn sparkline(p: &Painter, area: Rect, data: &VecDeque<f32>, color: Color32, fill: bool) {
    if data.len() < 2 {
        return;
    }
    let step = area.width() / (HISTORY - 1) as f32;
    let x_start = area.right() - step * (data.len() - 1) as f32;
    let pts: Vec<Pos2> = data
        .iter()
        .enumerate()
        .map(|(i, v)| pos2(x_start + step * i as f32, area.bottom() - v.clamp(0.0, 1.0) * area.height()))
        .collect();

    if fill {
        // Vertical gradient under the line, fading to nothing at the baseline.
        let mut mesh = Mesh::default();
        let top_col = color.gamma_multiply(0.35);
        for pt in &pts {
            mesh.colored_vertex(*pt, top_col);
            mesh.colored_vertex(pos2(pt.x, area.bottom()), Color32::TRANSPARENT);
        }
        for i in 0..(pts.len() as u32 - 1) {
            let k = i * 2;
            mesh.add_triangle(k, k + 1, k + 2);
            mesh.add_triangle(k + 1, k + 3, k + 2);
        }
        p.add(Shape::mesh(mesh));
    }
    p.add(Shape::line(pts, Stroke::new(1.6_f32, color)));
}

/// Opaque colour mixed toward the card background (avoids alpha overdraw seams).
pub(crate) fn dim(c: Color32, t: f32) -> Color32 {
    lerp(CARD, c, t)
}

pub(crate) fn lerp(a: Color32, b: Color32, t: f32) -> Color32 {
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()))
}

/// 0 = cool blue → teal → green → yellow → orange → 1 = hot red.
pub(crate) fn heat(t: f32) -> Color32 {
    const STOPS: [(f32, Color32); 6] =
        [(0.0, BLUE), (0.2, TEAL), (0.4, GREEN), (0.6, YELLOW), (0.8, ORANGE), (1.0, RED)];
    let t = t.clamp(0.0, 1.0);
    for w in STOPS.windows(2) {
        let ((t0, c0), (t1, c1)) = (w[0], w[1]);
        if t <= t1 {
            return lerp(c0, c1, (t - t0) / (t1 - t0));
        }
    }
    RED
}

// ---- formatting -------------------------------------------------------------

pub(crate) fn gb(bytes: u64) -> String {
    let g = bytes as f64 / 1024f64.powi(3);
    if g >= 100.0 {
        format!("{g:.0}G")
    } else {
        format!("{g:.1}G")
    }
}

fn rate(bps: f64) -> String {
    const K: f64 = 1024.0;
    if bps >= K * K {
        format!("{:.1} MB/s", bps / (K * K))
    } else if bps >= K {
        format!("{:.0} KB/s", bps / K)
    } else {
        format!("{bps:.0} B/s")
    }
}

fn uptime(s: u64) -> String {
    let (d, h, m) = (s / 86_400, (s % 86_400) / 3_600, (s % 3_600) / 60);
    if d > 0 {
        format!("{d}d {h}h")
    } else if h > 0 {
        format!("{h}h {m}m")
    } else {
        format!("{m}m")
    }
}
