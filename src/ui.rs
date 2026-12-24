//! All drawing. Everything is painted by hand with egui's painter so the cards
//! look like macOS widgets rather than standard UI controls.

use std::collections::VecDeque;
use std::f32::consts::{FRAC_PI_2, TAU};
use std::sync::Arc;

use chrono::{DateTime, Datelike, Local, NaiveDate, Timelike};
use eframe::egui::{
    self, pos2, vec2, Align2, Color32, FontFamily, FontId, Mesh, Painter, Pos2, Rect, Shape,
    Stroke, StrokeKind,
};

use crate::gallery::Gallery;
use crate::icons::{self, Icon};
use crate::metrics::{temp_to_heat, Snapshot, HISTORY};

// ---- layout -----------------------------------------------------------------

const PAD: f32 = 8.0; // window edge to cards (leaves room for the shadow)
const GAP: f32 = 10.0; // between cards
const RADIUS: f32 = 22.0;

const ROW_TOP: f32 = 164.0; // clock + calendar
const ROW_GAUGES: f32 = 130.0;
const ROW_TELEMETRY: f32 = 128.0;
const ROW_THERMAL: f32 = 92.0;
const ROW_PIXEL: f32 = 150.0;

pub const WIDTH: f32 = 372.0;
pub const HEIGHT: f32 =
    PAD * 2.0 + ROW_TOP + ROW_GAUGES + ROW_TELEMETRY + ROW_THERMAL + ROW_PIXEL + GAP * 4.0;

/// Points per icon pixel in card headers.
const ICON_PX: f32 = 1.6;

// ---- intro timeline (seconds since launch / replay) -------------------------

const CARD_START: f32 = 0.15;
const CARD_STAGGER: f32 = 0.08;
const CARD_DUR: f32 = 0.5;
const ICON_START: f32 = 0.85;
const ICON_STAGGER: f32 = 0.32;
const CARD_COUNT: usize = 8;
pub const INTRO_LENGTH: f32 =
    ICON_START + ICON_STAGGER * (CARD_COUNT - 1) as f32 + icons::BUILD + icons::POP + 0.05;

// ---- palette (Apple system colours, dark appearance) -----------------------

const CARD: Color32 = Color32::from_rgb(28, 28, 30);
const CARD_LIGHT: Color32 = Color32::from_rgb(250, 250, 250);
const TEXT: Color32 = Color32::from_rgb(245, 245, 247);
const TEXT_2: Color32 = Color32::from_rgb(152, 152, 157);
const TEXT_3: Color32 = Color32::from_rgb(99, 99, 102);
const RED: Color32 = Color32::from_rgb(255, 69, 58);
const ORANGE: Color32 = Color32::from_rgb(255, 159, 10);
const YELLOW: Color32 = Color32::from_rgb(255, 214, 10);
const GREEN: Color32 = Color32::from_rgb(48, 209, 88);
const BLUE: Color32 = Color32::from_rgb(10, 132, 255);
const TEAL: Color32 = Color32::from_rgb(100, 210, 255);

// ---- fonts ------------------------------------------------------------------

fn regular(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}
fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}
fn heavy(size: f32) -> FontId {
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

/// Values that glide between samples instead of jumping once a second.
pub struct Smoothed {
    pub cpu: f32,
    pub mem: f32,
    pub disk: f32,
}

/// One card's place in the intro: how far it has slid in (0..1), and how long
/// its pixel icon has been building.
#[derive(Clone, Copy)]
struct Stage {
    shown: f32,
    icon_age: f32,
}

impl Stage {
    fn new(t: f32, index: usize) -> Self {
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

fn pixel_card_rect(full: Rect) -> Rect {
    let inner = full.shrink(PAD);
    let top = inner.top() + ROW_TOP + ROW_GAUGES + ROW_TELEMETRY + ROW_THERMAL + GAP * 4.0;
    Rect::from_min_size(pos2(inner.left(), top), vec2(inner.width(), ROW_PIXEL))
}

/// The area of the pixel-art card where art is drawn and the mouse interacts.
pub fn pixel_stage(full: Rect) -> Rect {
    let r = pixel_card_rect(full);
    Rect::from_min_max(pos2(r.left() + 14.0, r.top() + 34.0), pos2(r.right() - 14.0, r.bottom() - 12.0))
}

pub fn draw(
    p: &Painter,
    full: Rect,
    s: &Snapshot,
    now: DateTime<Local>,
    intro_t: f32,
    v: &Smoothed,
    gallery: &Gallery,
    input: &PixelInput,
) {
    let inner = full.shrink(PAD);
    let half = (inner.width() - GAP) / 2.0;
    let third = (inner.width() - GAP * 2.0) / 3.0;
    let stage = |i| Stage::new(intro_t, i);

    let mut y = inner.top();
    clock_card(p, Rect::from_min_size(pos2(inner.left(), y), vec2(half, ROW_TOP)), now, stage(0));
    calendar_card(
        p,
        Rect::from_min_size(pos2(inner.left() + half + GAP, y), vec2(half, ROW_TOP)),
        now,
        stage(1),
    );

    y += ROW_TOP + GAP;
    let gauge_rect =
        |i: f32| Rect::from_min_size(pos2(inner.left() + i * (third + GAP), y), vec2(third, ROW_GAUGES));

    let ghz = if s.cpu_mhz > 0 { format!("{:.2} GHz", s.cpu_mhz as f32 / 1000.0) } else { "—".into() };
    gauge_card(p, gauge_rect(0.0), stage(2), &icons::CPU, "CPU", v.cpu, &ghz, GREEN, s.ready);
    gauge_card(
        p,
        gauge_rect(1.0),
        stage(3),
        &icons::RAM,
        "MEMORY",
        v.mem,
        &format!("{} / {}", gb(s.mem_used), gb(s.mem_total)),
        BLUE,
        s.ready,
    );
    gauge_card(
        p,
        gauge_rect(2.0),
        stage(4),
        &icons::DISK,
        &format!("DISK {}", s.disk_label),
        v.disk,
        &format!("{} / {}", gb(s.disk_used), gb(s.disk_total)),
        ORANGE,
        s.ready && s.disk_total > 0,
    );

    y += ROW_GAUGES + GAP;
    telemetry_card(
        p,
        Rect::from_min_size(pos2(inner.left(), y), vec2(inner.width(), ROW_TELEMETRY)),
        s,
        stage(5),
    );

    y += ROW_TELEMETRY + GAP;
    thermal_card(
        p,
        Rect::from_min_size(pos2(inner.left(), y), vec2(inner.width(), ROW_THERMAL)),
        s,
        stage(6),
    );

    pixel_card(p, full, gallery, input, stage(7));
}

// ---- cards ------------------------------------------------------------------

/// Paints the card shell faded and slid by its intro stage. Returns a painter
/// carrying the same fade, and the card's final rect, or None while hidden.
fn card(p: &Painter, r: Rect, fill: Color32, st: Stage) -> Option<(Painter, Rect)> {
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
fn header(p: &Painter, at: Pos2, icon: &Icon, primary: Color32, secondary: Color32, st: Stage, title: &str) -> f32 {
    icons::draw(p, icon, at, ICON_PX, primary, secondary, st.icon_age);
    let tx = at.x + icons::size(ICON_PX) + 6.0;
    let g = p.text(pos2(tx, at.y + icons::size(ICON_PX) / 2.0), Align2::LEFT_CENTER, title, bold(10.0), TEXT_2);
    g.right()
}

fn clock_card(p: &Painter, r: Rect, now: DateTime<Local>, st: Stage) {
    let Some((p, r)) = card(p, r, CARD_LIGHT, st) else { return };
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
            (2.0, Color32::from_gray(30))
        } else {
            (1.1_f32, Color32::from_gray(175))
        };
        p.line_segment([outer - dir * len, outer], Stroke::new(w, col));
    }

    let icon_w = icons::size(ICON_PX);
    icons::draw(&p, &icons::CLOCK, pos2(c.x - icon_w / 2.0, r.top() + 27.0), ICON_PX, Color32::from_gray(30), ORANGE, st.icon_age);

    let time = now.format("%-I:%M").to_string();
    p.text(c + vec2(0.0, 2.0), Align2::CENTER_CENTER, time, heavy(44.0), Color32::from_gray(10));
    p.text(
        c + vec2(0.0, 36.0),
        Align2::CENTER_CENTER,
        now.format("%p").to_string(),
        bold(12.0),
        Color32::from_gray(120),
    );
}

fn calendar_card(p: &Painter, r: Rect, now: DateTime<Local>, st: Stage) {
    let Some((p, r)) = card(p, r, CARD, st) else { return };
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
) {
    let Some((p, r)) = card(p, r, CARD, st) else { return };
    let frac = frac.clamp(0.0, 1.0);
    let color = if frac > 0.9 { RED } else { color };
    let c = pos2(r.center().x, r.top() + 56.0);
    let radius = 30.0;
    let width = 7.0_f32;

    icons::draw(&p, icon, pos2(r.left() + 11.0, r.top() + 11.0), 1.4, color, dim(color, 0.55), st.icon_age);

    p.circle_stroke(c, radius, Stroke::new(width, dim(color, 0.22)));
    if ready {
        // The ring sweeps in together with the card during the intro.
        arc(&p, c, radius, -FRAC_PI_2, frac * st.shown * TAU, Stroke::new(width, color));
    }

    let pct = if ready { format!("{:.0}%", frac * 100.0) } else { "…".into() };
    p.text(c, Align2::CENTER_CENTER, pct, bold(16.0), TEXT);
    p.text(pos2(c.x, r.top() + 101.0), Align2::CENTER_CENTER, label, bold(10.0), TEXT_2);
    p.text(pos2(c.x, r.top() + 116.0), Align2::CENTER_CENTER, detail, regular(10.0), TEXT_3);
}

fn telemetry_card(p: &Painter, r: Rect, s: &Snapshot, st: Stage) {
    let Some((p, r)) = card(p, r, CARD, st) else { return };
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

fn thermal_card(p: &Painter, r: Rect, s: &Snapshot, st: Stage) {
    let Some((p, r)) = card(p, r, CARD, st) else { return };
    let x0 = r.left() + 14.0;
    let x1 = r.right() - 14.0;
    let top = r.top() + 11.0;

    let heat_now = s.heat_hist.back().copied().unwrap_or(0.0);
    let title = if s.temp_c.is_some() { "THERMAL · CPU PACKAGE" } else { "THERMAL · LOAD HEAT" };
    header(&p, pos2(x0, top), &icons::THERMO, TEXT_2, heat(heat_now), st, title);
    let mid = top + icons::size(ICON_PX) / 2.0;
    match s.temp_c {
        Some(t) => {
            p.text(pos2(x1, mid), Align2::RIGHT_CENTER, format!("{t:.0}°C"), bold(15.0), heat(temp_to_heat(t)));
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
    for (i, v) in s.heat_hist.iter().enumerate() {
        let x = row2.left() + (start + i) as f32 * bw;
        let bar = Rect::from_min_max(pos2(x, row2.top()), pos2(x + bw + 0.5, row2.bottom()));
        p.rect_filled(bar, 0.0, heat(*v));
    }
    // Re-round the strip ends by painting card-coloured corners back over them.
    p.rect_stroke(row2.expand(2.0), 7.0, Stroke::new(4.0_f32, CARD), StrokeKind::Inside);
}

fn pixel_card(p: &Painter, full: Rect, gallery: &Gallery, input: &PixelInput, st: Stage) {
    let Some((p, r)) = card(p, pixel_card_rect(full), CARD, st) else { return };
    let x0 = r.left() + 14.0;
    let x1 = r.right() - 14.0;
    let top = r.top() + 11.0;

    header(&p, pos2(x0, top), &icons::SPARKLE, YELLOW, TEAL, st, "PIXEL ART");
    let (name, anim) = gallery.caption();
    let mid = top + icons::size(ICON_PX) / 2.0;
    let g = p.text(pos2(x1, mid), Align2::RIGHT_CENTER, anim, regular(9.5), TEXT_3);
    p.text(pos2(g.left() - 6.0, mid), Align2::RIGHT_CENTER, name, bold(10.0), TEXT_2);

    // Stage: faint dot grid like a pixel canvas, then the art, clipped to the card.
    let stage = pixel_stage(full).translate(r.min - pixel_card_rect(full).min);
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

fn arc(p: &Painter, c: Pos2, radius: f32, start: f32, sweep: f32, stroke: Stroke) {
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

fn sparkline(p: &Painter, area: Rect, data: &VecDeque<f32>, color: Color32, fill: bool) {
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
fn dim(c: Color32, t: f32) -> Color32 {
    lerp(CARD, c, t)
}

fn lerp(a: Color32, b: Color32, t: f32) -> Color32 {
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()))
}

/// 0 = cool blue → teal → green → yellow → orange → 1 = hot red.
fn heat(t: f32) -> Color32 {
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

fn gb(bytes: u64) -> String {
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
