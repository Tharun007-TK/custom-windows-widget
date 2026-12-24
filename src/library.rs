//! The widget library: analog and flip clocks, day and week calendars, coin &
//! dice, photo frame, to-do list, notes and a GPU monitor. Each draws through
//! the tile's canvas and handles its own clicks and typing.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use chrono::{DateTime, Datelike, Duration as Days, Local, Timelike};
use eframe::egui::{self, pos2, vec2, Align2, Color32, Event, Key, Rect, Response, Sense, Shape, Stroke};

use crate::canvas::Canvas;
use crate::config::{Section, TileData, Todo};
use crate::icons;
use crate::metrics::{temp_to_heat, Snapshot};
use crate::ui::{self, bold, heavy, regular, Stage, Style, BLUE, GREEN, ORANGE, RED, TEXT, TEXT_2, TEXT_3, YELLOW};

const PURPLE: Color32 = Color32::from_rgb(191, 90, 242);
const NOTE_PAPER: Color32 = Color32::from_rgb(254, 236, 150);
const NOTE_INK: Color32 = Color32::from_rgb(48, 40, 18);
const NOTE_HEAD: Color32 = Color32::from_rgb(150, 112, 20);

/// Per-tile state that isn't saved: animations, typing, the loaded photo.
#[derive(Default)]
pub struct LibState {
    rng: u64,
    // coin & dice
    toss_start: Option<f64>,
    heads_up: bool,
    die: u8,
    die_shown: u8,
    die_tick: u64,
    heads: u32,
    tails: u32,
    rolls: u32,
    counted: bool,
    // typing (to-do input or note)
    pub focused: bool,
    caret: usize,
    draft: String,
    scroll: usize,
    scroll_acc: f32,
    // photo
    tex: Option<(String, egui::TextureHandle, [usize; 2])>,
    tex_failed: Option<String>,
    // flip clock
    flip_shown: Option<(String, String)>,
    flip: Option<(String, String, f64)>,
}

impl LibState {
    fn rand(&mut self, t: f64) -> u64 {
        if self.rng == 0 {
            self.rng = (t.to_bits() ^ 0x9E37_79B9_7F4A_7C15) | 1;
        }
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.rng = x;
        x
    }

    pub fn reset_tally(&mut self) {
        (self.heads, self.tails, self.rolls) = (0, 0, 0);
    }
}

/// What the tile wants from the widget after a frame.
#[derive(Default)]
pub struct Out {
    /// `data` changed: save it.
    pub changed: bool,
    /// Open the photo picker.
    pub pick_photo: bool,
    /// Draw again after this many seconds.
    pub repaint: Option<f64>,
}

impl Out {
    fn want(&mut self, secs: f64) {
        self.repaint = Some(self.repaint.map_or(secs, |r| r.min(secs)));
    }
}

pub struct Frame<'a> {
    pub canvas: &'a Canvas,
    pub section: Section,
    pub id: u32,
    pub snap: &'a Snapshot,
    pub now: DateTime<Local>,
    pub t: f64,
    pub stage: Stage,
    pub style: &'a Style,
    /// Previews in the Customize window: draw only, no clicks or typing.
    pub preview: bool,
}

/// True for the components this module draws.
pub fn handles(s: Section) -> bool {
    matches!(
        s,
        Section::ClockAnalog
            | Section::ClockFlip
            | Section::CalendarDay
            | Section::CalendarWeek
            | Section::Toss
            | Section::Photo
            | Section::Todo
            | Section::Notes
            | Section::Gpu
    )
}

pub fn tile(ui: &mut egui::Ui, f: &Frame, data: &mut TileData, st: &mut LibState) -> Out {
    let mut out = Out::default();
    let r = ui::card_rect(f.section);
    match f.section {
        Section::ClockAnalog => analog_clock(f, r, &mut out),
        Section::ClockFlip => flip_clock(f, r, st, &mut out),
        Section::CalendarDay => day_page(f, r, &mut out),
        Section::CalendarWeek => week_strip(f, r, &mut out),
        Section::Toss => toss(ui, f, r, data, st, &mut out),
        Section::Photo => photo(ui, f, r, data, st, &mut out),
        Section::Todo => todo(ui, f, r, data, st, &mut out),
        Section::Notes => notes(ui, f, r, data, st, &mut out),
        Section::Gpu => gpu(f, r, &mut out),
        _ => {}
    }
    out
}

fn hit(ui: &mut egui::Ui, f: &Frame, r: Rect, salt: &str, sense: Sense) -> Option<Response> {
    if f.preview {
        return None;
    }
    Some(ui.interact(f.canvas.screen_rect(r), ui.id().with((f.id, salt)), sense))
}

// ---- clocks -----------------------------------------------------------------

fn analog_clock(f: &Frame, r: Rect, out: &mut Out) {
    let light = f.style.clock_light;
    let fill = if light { ui::CARD_LIGHT } else { f.style.card };
    let Some((p, r)) = ui::card(f.canvas, r, fill, f.stage) else { return };
    let (ink, faint) = if light { (Color32::from_gray(20), Color32::from_gray(170)) } else { (TEXT, Color32::from_gray(90)) };
    let c = r.center();
    let rad = r.width().min(r.height()) / 2.0 - 12.0;
    for i in 0..60 {
        let a = i as f32 / 60.0 * TAU - FRAC_PI_2;
        let d = vec2(a.cos(), a.sin());
        let major = i % 5 == 0;
        let (len, w, col) = if major { (8.0, 2.0, ink) } else { (4.0, 1.0_f32, faint) };
        p.line_segment([c + d * (rad - len), c + d * rad], Stroke::new(w, col));
    }
    for (n, k) in [("12", 0.0), ("3", 0.25), ("6", 0.5), ("9", 0.75)] {
        let a = k * TAU - FRAC_PI_2;
        p.text(c + vec2(a.cos(), a.sin()) * (rad - 19.0), Align2::CENTER_CENTER, n, bold(12.0), ink);
    }
    let (h, m, s) = (f.now.hour() % 12, f.now.minute(), f.now.second());
    let hand = |turn: f32, len: f32, tail: f32, w: f32, col: Color32| {
        let a = turn * TAU - FRAC_PI_2;
        let d = vec2(a.cos(), a.sin());
        p.line_segment([c - d * tail, c + d * len], Stroke::new(w, col));
    };
    hand((h as f32 + m as f32 / 60.0) / 12.0, rad * 0.5, 6.0, 4.5, ink);
    hand((m as f32 + s as f32 / 60.0) / 60.0, rad * 0.76, 6.0, 3.0, ink);
    hand(s as f32 / 60.0, rad * 0.86, 14.0, 1.4, ORANGE);
    p.circle_filled(c, 4.0, ORANGE);
    p.circle_filled(c, 1.6, fill);
    out.want(next_second(f.now));
}

fn flip_clock(f: &Frame, r: Rect, st: &mut LibState, out: &mut Out) {
    let Some((p, r)) = ui::card(f.canvas, r, f.style.card, f.stage) else { return };
    let hh = f.now.format(if f.style.clock_24h { "%H" } else { "%-I" }).to_string();
    let mm = f.now.format("%M").to_string();
    if st.flip_shown.as_ref() != Some(&(hh.clone(), mm.clone())) {
        if let Some((oh, om)) = st.flip_shown.take() {
            st.flip = Some((oh, om, f.t));
        }
        st.flip_shown = Some((hh.clone(), mm.clone()));
    }
    let k = st.flip.as_ref().map_or(1.0, |(_, _, s)| ((f.t - s) / 0.6).clamp(0.0, 1.0) as f32);
    if k >= 1.0 {
        st.flip = None;
    } else {
        out.want(1.0 / 60.0);
    }

    let gap = 12.0;
    let pw = (r.width() - 28.0 - gap) / 2.0;
    let panel = |i: f32| Rect::from_min_size(pos2(r.left() + 14.0 + i * (pw + gap), r.top() + 14.0), vec2(pw, r.height() - 28.0));
    let fill = Color32::from_gray(44);
    let font = heavy(74.0);
    for (i, (new, old)) in [(&hh, st.flip.as_ref().map(|f| &f.0)), (&mm, st.flip.as_ref().map(|f| &f.1))].into_iter().enumerate() {
        let pr = panel(i as f32);
        let mid = pr.center().y;
        p.rect_filled(pr, 12.0, fill);
        let digits = |clip: Rect, text: &str| {
            p.with_clip_rect(clip).text(pr.center() + vec2(0.0, 2.0), Align2::CENTER_CENTER, text, font.clone(), TEXT);
        };
        let top = Rect::from_min_max(pr.min, pos2(pr.right(), mid));
        let bottom = Rect::from_min_max(pos2(pr.left(), mid), pr.max);
        match old.filter(|o| *o != new) {
            Some(old) => {
                // Top flap: the old digits fold down to the hinge, then the new
                // bottom half swings down over the old one.
                digits(top, new);
                if k < 0.5 {
                    let flap = Rect::from_min_max(pos2(pr.left(), pr.top() + (mid - pr.top()) * (k * 2.0)), pos2(pr.right(), mid));
                    p.rect_filled(flap, 0.0, Color32::from_gray(50));
                    digits(flap, old);
                    digits(bottom, old);
                } else {
                    digits(bottom, old);
                    let flap = Rect::from_min_max(pos2(pr.left(), mid), pos2(pr.right(), mid + (pr.bottom() - mid) * ((k - 0.5) * 2.0)));
                    p.rect_filled(flap, 0.0, fill);
                    digits(flap, new);
                }
            }
            None => digits(pr, new),
        }
        // The hinge.
        p.line_segment([pos2(pr.left(), mid), pos2(pr.right(), mid)], Stroke::new(2.0_f32, f.style.card));
    }
    let small = bold(10.0);
    if !f.style.clock_24h {
        let pr = panel(0.0);
        p.text(pr.left_bottom() + vec2(10.0, -8.0), Align2::LEFT_BOTTOM, f.now.format("%p").to_string(), small.clone(), TEXT_2);
    }
    let pr = panel(1.0);
    p.text(pr.right_bottom() + vec2(-10.0, -8.0), Align2::RIGHT_BOTTOM, f.now.format("%a").to_string().to_uppercase(), small, TEXT_2);
    out.want(next_second(f.now));
}

fn next_second(now: DateTime<Local>) -> f64 {
    1.0 - now.nanosecond().min(999_999_999) as f64 / 1e9 + 0.005
}

fn next_minute(now: DateTime<Local>) -> f64 {
    (60 - now.second()) as f64
}

// ---- calendars --------------------------------------------------------------

fn day_page(f: &Frame, r: Rect, out: &mut Out) {
    let Some((p, r)) = ui::card(f.canvas, r, ui::CARD_LIGHT, f.stage) else { return };
    let band = Rect::from_min_size(r.min, vec2(r.width(), 40.0));
    let round = ui::RADIUS as u8;
    p.rect_filled(band, egui::CornerRadius { nw: round, ne: round, sw: 0, se: 0 }, RED);
    p.text(band.center(), Align2::CENTER_CENTER, f.now.format("%B").to_string().to_uppercase(), bold(13.0), Color32::WHITE);
    p.text(pos2(r.center().x, r.top() + 86.0), Align2::CENTER_CENTER, f.now.day().to_string(), heavy(62.0), Color32::from_gray(18));
    p.text(pos2(r.center().x, r.bottom() - 34.0), Align2::CENTER_CENTER, f.now.format("%A").to_string(), bold(13.0), RED);
    let caption = format!("DAY {} · WEEK {}", f.now.ordinal(), f.now.iso_week().week());
    p.text(pos2(r.center().x, r.bottom() - 15.0), Align2::CENTER_CENTER, caption, bold(8.5), Color32::from_gray(150));
    out.want(next_minute(f.now));
}

fn week_strip(f: &Frame, r: Rect, out: &mut Out) {
    let Some((p, r)) = ui::card(f.canvas, r, f.style.card, f.stage) else { return };
    let x0 = r.left() + 14.0;
    let top = r.top() + 12.0;
    let g = ui::header(&p, pos2(x0, top), &icons::CALENDAR, RED, TEXT, f.stage, &format!("WEEK {}", f.now.iso_week().week()));
    let _ = g;
    p.text(pos2(r.right() - 14.0, top + 6.0), Align2::RIGHT_CENTER, f.now.format("%B %Y").to_string(), bold(11.0), TEXT);
    let monday = f.now.date_naive() - Days::days(f.now.weekday().num_days_from_monday() as i64);
    let col_w = (r.width() - 28.0) / 7.0;
    for i in 0..7 {
        let d = monday + Days::days(i);
        let cx = x0 + col_w * (i as f32 + 0.5);
        let letter = d.format("%a").to_string().chars().next().unwrap_or(' ').to_string();
        p.text(pos2(cx, top + 30.0), Align2::CENTER_CENTER, letter, bold(9.0), TEXT_3);
        let at = pos2(cx, top + 55.0);
        if d == f.now.date_naive() {
            p.circle_filled(at, 14.0, RED);
            p.text(at, Align2::CENTER_CENTER, d.day().to_string(), bold(14.0), Color32::WHITE);
        } else {
            let col = if i >= 5 { TEXT_2 } else { TEXT };
            p.text(at, Align2::CENTER_CENTER, d.day().to_string(), bold(14.0), col);
        }
    }
    out.want(next_minute(f.now));
}

// ---- coin & dice ------------------------------------------------------------

const COIN_S: f64 = 1.1;
const DICE_S: f64 = 0.8;

fn toss(ui: &mut egui::Ui, f: &Frame, r0: Rect, data: &mut TileData, st: &mut LibState, out: &mut Out) {
    let Some((p, r)) = ui::card(f.canvas, r0, f.style.card, f.stage) else { return };
    let x0 = r.left() + 14.0;
    let top = r.top() + 12.0;
    let title = if data.dice { "DICE" } else { "COIN TOSS" };
    ui::header(&p, pos2(x0, top), &icons::COIN, YELLOW, ORANGE, f.stage, title);
    let tally = if data.dice { format!("{} rolls", st.rolls) } else { format!("H {} · T {}", st.heads, st.tails) };
    p.text(pos2(r.right() - 14.0, top + 6.0), Align2::RIGHT_CENTER, tally, bold(9.0), TEXT_3);

    // Mode chips.
    let chip_w = 52.0;
    let chips = [(false, "Coin"), (true, "Dice")];
    for (i, (dice, label)) in chips.into_iter().enumerate() {
        let cr = Rect::from_min_size(pos2(r.center().x - chip_w - 3.0 + i as f32 * (chip_w + 6.0), r.bottom() - 30.0), vec2(chip_w, 20.0));
        let on = data.dice == dice;
        p.rect_filled(cr, 10.0, if on { Color32::from_gray(70) } else { Color32::from_gray(40) });
        p.text(cr.center(), Align2::CENTER_CENTER, label, bold(10.0), if on { TEXT } else { TEXT_2 });
        if let Some(h) = hit(ui, f, cr, label, Sense::click()) {
            if h.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if h.clicked() && !on {
                data.dice = dice;
                st.toss_start = None;
                out.changed = true;
            }
        }
    }

    // Main area: click to toss.
    let area = Rect::from_min_max(pos2(r.left() + 10.0, top + 20.0), pos2(r.right() - 10.0, r.bottom() - 36.0));
    if let Some(h) = hit(ui, f, area, "toss", Sense::click()) {
        if h.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if h.clicked() {
            let x = st.rand(f.t);
            if data.dice {
                st.die = (x % 6) as u8 + 1;
            } else {
                st.heads_up = x % 2 == 0;
            }
            st.toss_start = Some(f.t);
            st.counted = false;
        }
    }
    let dur = if data.dice { DICE_S } else { COIN_S };
    let k = st.toss_start.map_or(1.0, |s| ((f.t - s) / dur).clamp(0.0, 1.0) as f32);
    if k < 1.0 {
        out.want(1.0 / 60.0);
    } else if st.toss_start.is_some() && !st.counted {
        st.counted = true;
        if data.dice {
            st.rolls += 1;
        } else if st.heads_up {
            st.heads += 1;
        } else {
            st.tails += 1;
        }
    }
    let c = area.center() - vec2(0.0, 8.0);
    let tossed = st.toss_start.is_some();
    let caption = if data.dice {
        let face = if k < 1.0 {
            // Tumble through random faces, slowing down.
            // New face 12 times over the roll, further apart as it slows down.
            let tick = ((1.0 - (1.0 - k) * (1.0 - k)) * 12.0) as u64 + 1;
            if tick != st.die_tick {
                st.die_tick = tick;
                st.die_shown = (st.rand(f.t) % 6) as u8 + 1;
            }
            st.die_shown
        } else {
            st.die.max(1)
        };
        let jitter = if k < 1.0 { vec2(((k * 40.0).sin()) * 4.0, -(k * PI).sin() * 14.0) } else { vec2(0.0, 0.0) };
        die(&p, c + jitter, 27.0, face);
        if tossed && k >= 1.0 { format!("Rolled {}", st.die) } else { "Click to roll".into() }
    } else {
        // Spin the coin end over end (squash its width) while it hops.
        let angle = k * 6.0 * PI;
        let sx = angle.cos().abs().max(0.06);
        let showing = if angle.cos() >= 0.0 { st.heads_up || !tossed } else { !st.heads_up };
        let lift = -(k * PI).sin() * 22.0;
        coin(&p, c + vec2(0.0, lift), 30.0, sx, showing);
        if tossed && k >= 1.0 { if st.heads_up { "Heads".into() } else { "Tails".into() } } else { "Click to flip".into() }
    };
    p.text(pos2(c.x, area.bottom() - 4.0), Align2::CENTER_BOTTOM, caption, bold(11.0), if tossed && k >= 1.0 { TEXT } else { TEXT_3 });
}

fn coin(p: &Canvas, c: egui::Pos2, rad: f32, sx: f32, heads: bool) {
    let gold = Color32::from_rgb(242, 190, 40);
    let rim = Color32::from_rgb(196, 140, 20);
    p.add(Shape::ellipse_filled(c, vec2(rad * sx, rad), rim));
    p.add(Shape::ellipse_filled(c, vec2((rad - 3.5) * sx, rad - 3.5), gold));
    if sx > 0.45 {
        p.text(c, Align2::CENTER_CENTER, if heads { "H" } else { "T" }, heavy(26.0 * sx.min(1.0)), rim);
    }
}

fn die(p: &Canvas, c: egui::Pos2, half: f32, face: u8) {
    let r = Rect::from_center_size(c, vec2(half * 2.0, half * 2.0));
    p.rect_filled(r.translate(vec2(0.0, 2.0)), 11.0, Color32::from_black_alpha(80));
    p.rect_filled(r, 11.0, Color32::from_gray(245));
    let q = half * 0.52;
    let at = |dx: f32, dy: f32| c + vec2(dx * q, dy * q);
    let pips: &[(f32, f32)] = match face {
        1 => &[(0.0, 0.0)],
        2 => &[(-1.0, -1.0), (1.0, 1.0)],
        3 => &[(-1.0, -1.0), (0.0, 0.0), (1.0, 1.0)],
        4 => &[(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)],
        5 => &[(-1.0, -1.0), (1.0, -1.0), (0.0, 0.0), (-1.0, 1.0), (1.0, 1.0)],
        _ => &[(-1.0, -1.0), (1.0, -1.0), (-1.0, 0.0), (1.0, 0.0), (-1.0, 1.0), (1.0, 1.0)],
    };
    for &(dx, dy) in pips {
        p.circle_filled(at(dx, dy), half * 0.15, if face == 1 { RED } else { Color32::from_gray(25) });
    }
}

// ---- photo frame ------------------------------------------------------------

fn photo(ui: &mut egui::Ui, f: &Frame, r0: Rect, data: &mut TileData, st: &mut LibState, out: &mut Out) {
    // (Re)load the picture when it changed.
    let want = data.image.clone();
    if want.as_deref() != st.tex.as_ref().map(|t| t.0.as_str()) && want.as_deref() != st.tex_failed.as_deref() {
        st.tex = None;
        st.tex_failed = None;
        if let Some(path) = &want {
            match crate::pixelart::open_oriented(std::path::Path::new(path)) {
                Ok(img) => {
                    let img = if img.width().max(img.height()) > 1200 {
                        let k = 1200.0 / img.width().max(img.height()) as f32;
                        image::imageops::thumbnail(&img, (img.width() as f32 * k) as u32, (img.height() as f32 * k) as u32)
                    } else {
                        img
                    };
                    let size = [img.width() as usize, img.height() as usize];
                    let color = egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw());
                    let tex = ui.ctx().load_texture(format!("photo-{}", f.id), color, egui::TextureOptions::LINEAR);
                    st.tex = Some((path.clone(), tex, size));
                }
                Err(_) => st.tex_failed = Some(path.clone()),
            }
        }
    }

    let Some((p, r)) = ui::card(f.canvas, r0, Color32::from_gray(28), f.stage) else { return };
    match &st.tex {
        Some((_, tex, [w, h])) => {
            // Cover: fill the card, cropping the longer side.
            let (a, b) = (r.width() / r.height(), *w as f32 / *h as f32);
            let uv = if b > a {
                let u = a / b;
                Rect::from_min_max(pos2(0.5 - u / 2.0, 0.0), pos2(0.5 + u / 2.0, 1.0))
            } else {
                let v = b / a;
                Rect::from_min_max(pos2(0.0, 0.5 - v / 2.0), pos2(1.0, 0.5 + v / 2.0))
            };
            p.image(tex.id(), r, uv, ui::RADIUS);
            p.rect_stroke(r, ui::RADIUS, Stroke::new(1.0_f32, Color32::from_white_alpha(22)), egui::StrokeKind::Inside);
        }
        None => {
            let inner = r.shrink(12.0);
            p.rect_stroke(inner, 14.0, Stroke::new(1.5_f32, Color32::from_white_alpha(40)), egui::StrokeKind::Inside);
            let icon = icons::size(2.4);
            icons::draw(&p, &icons::PHOTO, pos2(r.center().x - icon / 2.0, r.center().y - 40.0), 2.4, TEXT_2, BLUE, f.stage.icon_age);
            let title = if st.tex_failed.is_some() { "Couldn't open that photo" } else { "Choose a photo" };
            p.text(r.center() + vec2(0.0, 6.0), Align2::CENTER_CENTER, title, bold(12.0), TEXT);
            p.text(r.center() + vec2(0.0, 24.0), Align2::CENTER_CENTER, "click here", regular(10.0), TEXT_2);
        }
    }
    if st.tex.is_none() {
        if let Some(h) = hit(ui, f, r, "pick", Sense::click()) {
            if h.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            out.pick_photo |= h.clicked();
        }
    }
}

// ---- typing -----------------------------------------------------------------

fn byte_at(s: &str, char_idx: usize) -> usize {
    s.char_indices().nth(char_idx).map_or(s.len(), |(b, _)| b)
}

/// Applies this frame's typing to `text`. Returns (changed, enter, escape).
fn type_into(ui: &egui::Ui, text: &mut String, caret: &mut usize, multiline: bool) -> (bool, bool, bool) {
    let (mut changed, mut enter, mut escape) = (false, false, false);
    let n = text.chars().count();
    *caret = (*caret).min(n);
    let events = ui.input(|i| i.events.clone());
    for e in events {
        match e {
            Event::Text(t) | Event::Paste(t) => {
                let t: String = if multiline { t.replace('\r', "") } else { t.replace(['\r', '\n'], " ") };
                let t: String = t.chars().filter(|c| !c.is_control() || *c == '\n').collect();
                if !t.is_empty() {
                    let b = byte_at(text, *caret);
                    text.insert_str(b, &t);
                    *caret += t.chars().count();
                    changed = true;
                }
            }
            Event::Key { key, pressed: true, modifiers, .. } => match key {
                Key::Backspace if *caret > 0 => {
                    let b = byte_at(text, *caret - 1);
                    text.remove(b);
                    *caret -= 1;
                    changed = true;
                }
                Key::Delete if *caret < text.chars().count() => {
                    let b = byte_at(text, *caret);
                    text.remove(b);
                    changed = true;
                }
                Key::ArrowLeft => *caret = caret.saturating_sub(1),
                Key::ArrowRight => *caret = (*caret + 1).min(text.chars().count()),
                Key::Home => *caret = 0,
                Key::End => *caret = text.chars().count(),
                Key::Enter if multiline && !modifiers.ctrl => {
                    let b = byte_at(text, *caret);
                    text.insert(b, '\n');
                    *caret += 1;
                    changed = true;
                }
                Key::Enter => enter = true,
                Key::Escape => escape = true,
                _ => {}
            },
            _ => {}
        }
    }
    (changed, enter, escape)
}

/// Drops focus when the user clicks elsewhere or switches to another window.
fn keep_focus(ui: &egui::Ui, st: &mut LibState, field: Option<&Response>) {
    let clicked_elsewhere = ui.input(|i| i.pointer.any_pressed()) && !field.is_some_and(|f| f.contains_pointer());
    if clicked_elsewhere || !ui.input(|i| i.focused) {
        st.focused = false;
    }
}

fn caret_visible(t: f64) -> bool {
    (t * 2.0) as i64 % 2 == 0
}

// ---- to-do list ---------------------------------------------------------------

const ROW_H: f32 = 22.0;

fn fit(p: &Canvas, text: &str, font: egui::FontId, max_w: f32) -> String {
    let width = |s: &str| p.layout(s.to_string(), font.clone(), TEXT, f32::INFINITY).size().x / p.scale();
    if width(text) <= max_w {
        return text.to_string();
    }
    let mut s: Vec<char> = text.chars().collect();
    while !s.is_empty() && width(&format!("{}…", s.iter().collect::<String>())) > max_w {
        s.pop();
    }
    format!("{}…", s.iter().collect::<String>())
}

fn todo(ui: &mut egui::Ui, f: &Frame, r0: Rect, data: &mut TileData, st: &mut LibState, out: &mut Out) {
    let Some((p, r)) = ui::card(f.canvas, r0, f.style.card, f.stage) else { return };
    let x0 = r.left() + 14.0;
    let top = r.top() + 12.0;
    ui::header(&p, pos2(x0, top), &icons::CHECKLIST, GREEN, TEXT, f.stage, "TO-DO");
    let left = data.todos.iter().filter(|t| !t.done).count();
    let count = if data.todos.is_empty() { String::new() } else { format!("{left} left") };
    p.text(pos2(r.right() - 14.0, top + 6.0), Align2::RIGHT_CENTER, count, bold(9.0), TEXT_3);

    let input = Rect::from_min_size(pos2(x0, r.bottom() - 36.0), vec2(r.width() - 28.0, 24.0));
    let list = Rect::from_min_max(pos2(x0, top + 22.0), pos2(r.right() - 14.0, input.top() - 4.0));
    let fits = ((list.height() / ROW_H).floor() as usize).max(1);
    let max_scroll = data.todos.len().saturating_sub(fits);

    if let Some(h) = hit(ui, f, list, "list", Sense::hover()) {
        if h.hovered() {
            st.scroll_acc -= ui.input(|i| i.raw_scroll_delta.y);
            while st.scroll_acc > 20.0 {
                st.scroll = (st.scroll + 1).min(max_scroll);
                st.scroll_acc -= 20.0;
            }
            while st.scroll_acc < -20.0 {
                st.scroll = st.scroll.saturating_sub(1);
                st.scroll_acc += 20.0;
            }
        }
    }
    st.scroll = st.scroll.min(max_scroll);

    if data.todos.is_empty() {
        p.text(list.center(), Align2::CENTER_CENTER, "No tasks yet", regular(11.0), TEXT_3);
    }
    let mut toggle = None;
    let mut delete = None;
    for (row, i) in (st.scroll..data.todos.len()).take(fits).enumerate() {
        let item = &data.todos[i];
        let rr = Rect::from_min_size(pos2(list.left(), list.top() + row as f32 * ROW_H), vec2(list.width(), ROW_H));
        let dot = pos2(rr.left() + 7.0, rr.center().y);
        let row_hit = hit(ui, f, rr, &format!("row{i}"), Sense::click());
        let hovered = row_hit.as_ref().is_some_and(|h| h.hovered());
        if hovered {
            p.rect_filled(rr.expand2(vec2(4.0, 0.0)), 6.0, Color32::from_white_alpha(8));
        }
        if item.done {
            p.circle_filled(dot, 7.0, GREEN);
            let s = Stroke::new(1.6_f32, Color32::WHITE);
            p.line_segment([dot + vec2(-3.2, 0.2), dot + vec2(-0.8, 2.6)], s);
            p.line_segment([dot + vec2(-0.8, 2.6), dot + vec2(3.4, -2.4)], s);
        } else {
            p.circle_stroke(dot, 6.5, Stroke::new(1.5_f32, if hovered { TEXT_2 } else { TEXT_3 }));
        }
        let font = regular(11.5);
        let max_w = rr.width() - 22.0 - if hovered { 18.0 } else { 0.0 };
        let shown = fit(&p, &item.text, font.clone(), max_w);
        let g = p.text(pos2(rr.left() + 20.0, rr.center().y), Align2::LEFT_CENTER, shown, font, if item.done { TEXT_3 } else { TEXT });
        if item.done {
            p.line_segment([pos2(g.left(), g.center().y), pos2(g.right(), g.center().y)], Stroke::new(1.0_f32, TEXT_3));
        }
        if let Some(h) = row_hit {
            if h.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            // The × to delete, on hover.
            let xr = Rect::from_center_size(pos2(rr.right() - 7.0, rr.center().y), vec2(16.0, 16.0));
            let x_hit = hit(ui, f, xr, &format!("del{i}"), Sense::click());
            if hovered || x_hit.as_ref().is_some_and(|x| x.hovered()) {
                let hot = x_hit.as_ref().is_some_and(|x| x.hovered());
                p.circle_filled(xr.center(), 7.0, if hot { RED } else { Color32::from_gray(60) });
                p.text(xr.center(), Align2::CENTER_CENTER, "×", bold(11.0), Color32::WHITE);
            }
            if x_hit.is_some_and(|x| x.clicked()) {
                delete = Some(i);
            } else if h.clicked() {
                toggle = Some(i);
            }
        }
    }
    if data.todos.len() > st.scroll + fits {
        let more = data.todos.len() - st.scroll - fits;
        p.text(pos2(list.right(), list.bottom() + 1.0), Align2::RIGHT_BOTTOM, format!("↓ {more} more"), bold(8.5), TEXT_3);
    }
    if let Some(i) = toggle {
        data.todos[i].done = !data.todos[i].done;
        out.changed = true;
    }
    if let Some(i) = delete {
        data.todos.remove(i);
        out.changed = true;
    }

    // Input row.
    let field = hit(ui, f, input, "input", Sense::click());
    if let Some(h) = &field {
        if h.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Text);
        }
        if h.clicked() {
            st.focused = true;
            st.caret = st.draft.chars().count();
        }
    }
    if st.focused && !f.preview {
        keep_focus(ui, st, field.as_ref());
    }
    p.rect_filled(input, 8.0, Color32::from_gray(if st.focused { 52 } else { 40 }));
    if st.focused {
        p.rect_stroke(input, 8.0, Stroke::new(1.2_f32, BLUE), egui::StrokeKind::Inside);
        let (_, enter, escape) = type_into(ui, &mut st.draft, &mut st.caret, false);
        if enter && !st.draft.trim().is_empty() {
            data.todos.push(Todo { text: st.draft.trim().to_string(), done: false });
            st.draft.clear();
            st.caret = 0;
            st.scroll = data.todos.len().saturating_sub(fits);
            out.changed = true;
        }
        if escape {
            st.focused = false;
        }
        let font = regular(11.5);
        let before: String = st.draft.chars().take(st.caret).collect();
        let shown = fit(&p, &st.draft, font.clone(), input.width() - 20.0);
        p.text(pos2(input.left() + 9.0, input.center().y), Align2::LEFT_CENTER, &shown, font.clone(), TEXT);
        if caret_visible(f.t) {
            let cx = input.left() + 9.0 + p.layout(before, font, TEXT, f32::INFINITY).size().x / p.scale();
            let cx = cx.min(input.right() - 8.0);
            p.line_segment([pos2(cx, input.top() + 5.0), pos2(cx, input.bottom() - 5.0)], Stroke::new(1.4_f32, BLUE));
        }
        out.want(0.5);
    } else {
        p.text(pos2(input.left() + 9.0, input.center().y), Align2::LEFT_CENTER, "+  Add a task", regular(11.5), TEXT_3);
    }
}

// ---- notes --------------------------------------------------------------------

fn notes(ui: &mut egui::Ui, f: &Frame, r0: Rect, data: &mut TileData, st: &mut LibState, out: &mut Out) {
    let Some((p, r)) = ui::card(f.canvas, r0, NOTE_PAPER, f.stage) else { return };
    let x0 = r.left() + 14.0;
    let top = r.top() + 12.0;
    icons::draw(&p, &icons::NOTE, pos2(x0, top), 1.6, NOTE_HEAD, NOTE_INK, f.stage.icon_age);
    p.text(pos2(x0 + icons::size(1.6) + 6.0, top + icons::size(1.6) / 2.0), Align2::LEFT_CENTER, "NOTES", bold(10.0), NOTE_HEAD);

    let area = Rect::from_min_max(pos2(x0, top + 22.0), pos2(r.right() - 14.0, r.bottom() - 10.0));
    let field = hit(ui, f, area, "note", Sense::click());
    let font = regular(12.0);
    let galley = p.layout(data.text.clone(), font.clone(), NOTE_INK, area.width());
    let s = p.scale();

    if let Some(h) = &field {
        if h.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Text);
        }
        if h.clicked() {
            st.focused = true;
            // Put the caret where the click was.
            st.caret = match h.interact_pointer_pos() {
                Some(pt) => {
                    let origin = f.canvas.screen_rect(Rect::from_min_size(area.min, vec2(0.0, 0.0))).min;
                    galley.cursor_from_pos(pt - origin).ccursor.index
                }
                None => data.text.chars().count(),
            };
        }
    }
    if st.focused && !f.preview {
        keep_focus(ui, st, field.as_ref());
    }
    let mut galley = galley;
    if st.focused {
        let (changed, enter, escape) = type_into(ui, &mut data.text, &mut st.caret, true);
        if changed {
            out.changed = true;
            galley = p.layout(data.text.clone(), font.clone(), NOTE_INK, area.width());
        }
        if escape || enter {
            st.focused = false; // Esc or Ctrl+Enter: done
        }
        out.want(0.5);
    }

    let clip = p.with_clip_rect(area.expand(2.0));
    if data.text.is_empty() && !st.focused {
        clip.text(area.min, Align2::LEFT_TOP, "Click to write a note…", font, Color32::from_rgb(150, 128, 70));
    } else {
        // Keep the caret's line in view.
        let caret_rect = galley.pos_from_ccursor(egui::text::CCursor::new(st.caret));
        let overflow = (caret_rect.max.y / s - area.height()).max(0.0);
        let origin = area.min - vec2(0.0, if st.focused { overflow } else { 0.0 });
        clip.galley(origin, galley.clone(), NOTE_INK);
        if st.focused && caret_visible(f.t) {
            let c = origin + caret_rect.min.to_vec2() / s;
            clip.line_segment([c, c + vec2(0.0, caret_rect.height() / s)], Stroke::new(1.4_f32, NOTE_HEAD));
        }
    }
    if st.focused {
        p.rect_stroke(r, ui::RADIUS, Stroke::new(1.5_f32, Color32::from_rgb(230, 170, 30)), egui::StrokeKind::Inside);
    }
}

// ---- GPU ----------------------------------------------------------------------

fn gpu(f: &Frame, r0: Rect, out: &mut Out) {
    let Some((p, r)) = ui::card(f.canvas, r0, f.style.card, f.stage) else { return };
    let s = f.snap;
    let col_w = r.width() / 3.0;
    let col = |i: f32| Rect::from_min_size(pos2(r.left() + col_w * i, r.top()), vec2(col_w, r.height()));
    for i in [1.0, 2.0] {
        let x = r.left() + col_w * i;
        p.line_segment([pos2(x, r.top() + 18.0), pos2(x, r.bottom() - 18.0)], Stroke::new(1.0_f32, Color32::from_white_alpha(16)));
    }
    let name = s.gpu_info.as_ref().map_or("GPU".to_string(), |g| short_gpu_name(&g.name));
    let ready = s.gpu.is_some();
    let util = s.gpu.map_or(0.0, |g| g.util / 100.0);
    ui::gauge(&p, col(0.0), f.stage, &icons::GPU, "GPU", util, &fit(&p, &name, regular(10.0), col_w - 12.0), PURPLE, ready);

    // Memory: dedicated VRAM when the card has it, otherwise shared system memory
    // (integrated GPUs; Windows lets them use up to half the RAM).
    let total_ded = s.gpu_info.as_ref().map_or(0, |g| g.dedicated_total);
    let (label, used, total) = match s.gpu {
        Some(g) if g.dedicated_used > 0 && total_ded > 0 => ("VIDEO MEMORY", g.dedicated_used, total_ded),
        Some(g) => ("SHARED MEMORY", g.shared_used, s.mem_total / 2),
        None => ("MEMORY", 0, 0),
    };
    let frac = if total > 0 { used as f32 / total as f32 } else { 0.0 };
    ui::gauge(&p, col(1.0), f.stage, &icons::RAM, label, frac, &format!("{} / {}", ui::gb(used), ui::gb(total)), BLUE, ready && total > 0);

    match s.gpu_temp {
        Some(t) => {
            let shown = if f.style.fahrenheit { format!("{:.0}°F", t * 9.0 / 5.0 + 32.0) } else { format!("{t:.0}°C") };
            ui::gauge(&p, col(2.0), f.stage, &icons::THERMO, "TEMPERATURE", temp_to_heat(t), &shown, ui::heat(temp_to_heat(t)), true);
        }
        None => {
            // No sensor: the last minute of GPU load instead.
            let c = col(2.0);
            icons::draw(&p, &icons::SIGNAL, pos2(c.left() + 11.0, c.top() + 11.0), 1.4, PURPLE, ui::dim(PURPLE, 0.55), f.stage.icon_age);
            let area = Rect::from_min_max(pos2(c.left() + 12.0, c.top() + 30.0), pos2(c.right() - 12.0, c.top() + 86.0));
            p.rect_filled(area, 6.0, Color32::from_white_alpha(6));
            ui::sparkline(&p, area, &s.gpu_hist, PURPLE, true);
            p.text(pos2(c.center().x, c.top() + 101.0), Align2::CENTER_CENTER, "LOAD · 60 S", bold(10.0), TEXT_2);
            p.text(pos2(c.center().x, c.top() + 116.0), Align2::CENTER_CENTER, "temp needs LHM", regular(10.0), TEXT_3);
        }
    }
    out.want(next_second(f.now));
}

fn short_gpu_name(name: &str) -> String {
    let mut n = name.replace("(R)", "").replace("(TM)", "").replace("NVIDIA ", "").replace("Graphics", "").replace("  ", " ");
    n = n.trim().to_string();
    n
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs one headless frame of a library tile at scale 1 with the given events.
    fn frame(ctx: &egui::Context, section: Section, data: &mut TileData, st: &mut LibState, t: f64, events: Vec<Event>) -> Out {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(400.0, 300.0))),
            time: Some(t),
            focused: true,
            events,
            ..Default::default()
        };
        let mut out = Out::default();
        let _ = ctx.run(input, |ctx| {
            egui::CentralPanel::default().frame(egui::Frame::default()).show(ctx, |ui| {
                let canvas = Canvas::new(ui.painter().clone(), pos2(0.0, 0.0), 1.0);
                let snap = Snapshot::default();
                let style = Style::from_look(&crate::config::Look::default());
                let f = Frame {
                    canvas: &canvas,
                    section,
                    id: 1,
                    snap: &snap,
                    now: Local::now(),
                    t,
                    stage: Stage::new(1.0e6, 0),
                    style: &style,
                    preview: false,
                };
                out = tile(ui, &f, data, st);
            });
        });
        out
    }

    fn click(at: egui::Pos2) -> Vec<Vec<Event>> {
        let press = |pressed| Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        vec![vec![Event::PointerMoved(at)], vec![press(true)], vec![press(false)]]
    }

    fn run(section: Section, data: &mut TileData, st: &mut LibState, steps: Vec<Vec<Event>>) -> bool {
        let ctx = egui::Context::default();
        crate::ui::install_fonts(&ctx);
        let mut changed = false;
        let mut t = 0.0;
        for _ in 0..2 {
            frame(&ctx, section, data, st, t, vec![]);
            t += 0.05;
        }
        for ev in steps {
            changed |= frame(&ctx, section, data, st, t, ev).changed;
            t += 0.05;
        }
        changed
    }

    #[test]
    fn notes_take_typing_after_a_click() {
        let (mut data, mut st) = (TileData::default(), LibState::default());
        let r = ui::card_rect(Section::Notes);
        let mut steps = click(r.center());
        steps.push(vec![Event::Text("Hi".into())]);
        steps.push(vec![Event::Key { key: Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }]);
        steps.push(vec![Event::Text("there".into())]);
        steps.push(vec![Event::Key { key: Key::Backspace, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }]);
        assert!(run(Section::Notes, &mut data, &mut st, steps));
        assert_eq!(data.text, "Hi\nther");
        assert!(st.focused);
    }

    #[test]
    fn todo_adds_and_ticks_items() {
        let (mut data, mut st) = (TileData::default(), LibState::default());
        let r = ui::card_rect(Section::Todo);
        let input = pos2(r.center().x, r.bottom() - 24.0);
        let mut steps = click(input);
        steps.push(vec![Event::Text("Buy milk".into())]);
        steps.push(vec![Event::Key { key: Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }]);
        // The first row sits under the header.
        steps.extend(click(pos2(r.left() + 40.0, r.top() + 34.0 + ROW_H / 2.0)));
        assert!(run(Section::Todo, &mut data, &mut st, steps));
        assert_eq!(data.todos.len(), 1);
        assert_eq!(data.todos[0].text, "Buy milk");
        assert!(data.todos[0].done, "clicking the row ticks it");
    }

    #[test]
    fn coin_click_starts_a_toss_and_counts_it() {
        let (mut data, mut st) = (TileData::default(), LibState::default());
        let r = ui::card_rect(Section::Toss);
        let mut steps = click(r.center() - vec2(0.0, 10.0));
        // Let the toss finish.
        for _ in 0..30 {
            steps.push(vec![]);
        }
        run(Section::Toss, &mut data, &mut st, steps);
        assert_eq!(st.heads + st.tails, 1);
    }

    #[test]
    fn helpers() {
        // type_into needs a Ui; test the byte/char helper it relies on.
        let s = "héllo";
        assert_eq!(byte_at(s, 2), 3);
        assert_eq!(byte_at(s, 99), s.len());
        assert_eq!(short_gpu_name("Intel(R) HD Graphics 520"), "Intel HD 520");
    }
}
