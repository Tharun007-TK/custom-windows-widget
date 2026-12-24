//! The desktop widget: every component is its own small window ("tile") that
//! can be dragged anywhere and resized from its corner. All tiles live in one
//! process and share one metrics sampler. The root window is a 1×1 invisible
//! host that owns the tiles and watches the layout file.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use chrono::{Local, Timelike};
use eframe::egui::{self, pos2, vec2, ViewportBuilder, ViewportId};

use crate::canvas::Canvas;
use crate::config::{self, Layout, Section, MAX_SCALE, MIN_SCALE};
use crate::metrics::{self, Snapshot};
use crate::{gallery, icons, platform, settings, ui, winpos};

pub const ROOT_TITLE: &str = "MacWidget";
/// Quick sizes in the right-click menu (the corner grip allows anything in between).
const SIZES: [(&str, f32); 5] = [("60%", 0.6), ("80%", 0.8), ("100%", 1.0), ("125%", 1.25), ("150%", 1.5)];
/// Size of the invisible resize hot-spot at each corner, in points.
const GRIP: f32 = 16.0;
/// How close (physical px) a dropped tile must be to snap to a neighbour.
const SNAP_REACH: i32 = 18;

pub fn tile_title(id: u32) -> String {
    format!("MacWidget · {id}")
}

/// Folder for the user's own pixel art: `pixels` next to the exe.
pub fn pixels_dir() -> std::path::PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("pixels")))
        .unwrap_or_else(|| "pixels".into())
}

pub fn run() -> eframe::Result {
    // Already running? Starting the app again opens Customize instead of a duplicate.
    if platform::find_window(ROOT_TITLE).is_some() {
        settings::open();
        return Ok(());
    }
    let layout = config::load_or_default();
    let (rgba, side) = icons::app_icon_rgba(4);
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_title(ROOT_TITLE)
            .with_app_id("MacWidget")
            .with_icon(egui::IconData { rgba, width: side, height: side })
            .with_inner_size([1.0, 1.0])
            .with_position([0.0, 0.0])
            .with_decorations(false)
            .with_transparent(true)
            .with_resizable(false)
            .with_taskbar(false)
            .with_mouse_passthrough(true)
            .with_window_level(egui::WindowLevel::AlwaysOnBottom),
        // Each tile swaps its own buffers; waiting for vsync on every one would stall the rest.
        vsync: false,
        ..Default::default()
    };
    eframe::run_native(ROOT_TITLE, options, Box::new(move |cc| Ok(Box::new(Host::new(cc, layout)))))
}

fn px_size(section: Section, scale: f32, ppp: f32) -> (i32, i32) {
    let s = ui::window_size(section) * scale * ppp;
    (s.x.round() as i32, s.y.round() as i32)
}

/// Gives every visible tile without a position one. If none has a position,
/// lays them all out as a bento grid in the top-right corner, in list order.
fn place_unpositioned(l: &mut Layout, ppp: f32) -> bool {
    let unplaced: Vec<usize> = (0..l.tiles.len()).filter(|&i| l.tiles[i].visible && l.tiles[i].pos.is_none()).collect();
    if unplaced.is_empty() {
        return false;
    }
    let (wl, wt, wr, _) = winpos::work_area();
    let margin = (16.0 * ppp).round() as i32;
    let placed: Vec<(i32, i32, i32, i32)> = l
        .tiles
        .iter()
        .filter(|t| t.visible)
        .filter_map(|t| {
            let (x, y) = t.pos?;
            let (w, h) = px_size(t.section, t.scale, ppp);
            Some((x, y, x + w, y + h))
        })
        .collect();

    if placed.is_empty() {
        // Bento flow: rows as wide as one full-width card, right-aligned.
        let max_scale = unplaced.iter().map(|&i| l.tiles[i].scale).fold(MIN_SCALE, f32::max);
        let row_w = px_size(Section::Telemetry, max_scale, ppp).0;
        let left = (wr - margin - row_w).max(wl);
        let (mut x, mut y, mut row_h) = (0, wt + margin, 0);
        for &i in &unplaced {
            let (w, h) = px_size(l.tiles[i].section, l.tiles[i].scale, ppp);
            if x > 0 && x + w > row_w + 2 {
                y += row_h;
                x = 0;
                row_h = 0;
            }
            l.tiles[i].pos = Some((left + x, y));
            x += w;
            row_h = row_h.max(h);
        }
    } else {
        // New tiles go in a column just left of everything already placed.
        let min_left = placed.iter().map(|r| r.0).min().unwrap_or(wr);
        let top = placed.iter().map(|r| r.1).min().unwrap_or(wt + margin);
        let mut y = top;
        for &i in &unplaced {
            let (w, h) = px_size(l.tiles[i].section, l.tiles[i].scale, ppp);
            l.tiles[i].pos = Some(((min_left - w).max(wl), y));
            y += h;
        }
    }
    true
}

/// A corner drag. The corner opposite the grabbed one stays put. While dragging,
/// the window is enlarged once to the largest size and the card is drawn at the
/// live size inside it; the window takes its final size on release. (Resizing
/// the window on every mouse move flashed white lines.)
#[derive(Clone, Copy)]
struct Resize {
    s0: f32,
    /// The fixed corner, physical px.
    anchor: (i32, i32),
    /// Direction from the anchor to the grabbed corner (+1 right/down, -1 left/up).
    dir: (i32, i32),
    /// Cursor at the start, physical px.
    start: (i32, i32),
    /// Top-left of the enlarged window, physical px.
    stage: (i32, i32),
}

impl Resize {
    fn scale_at(&self, cursor: (i32, i32)) -> f32 {
        let along = |c: i32, a: i32, d: i32| ((c - a) * d) as f32;
        let kx = along(cursor.0, self.anchor.0, self.dir.0) / along(self.start.0, self.anchor.0, self.dir.0).max(1.0);
        let ky = along(cursor.1, self.anchor.1, self.dir.1) / along(self.start.1, self.anchor.1, self.dir.1).max(1.0);
        ((self.s0 * kx.max(ky)).clamp(MIN_SCALE, MAX_SCALE) * 100.0).round() / 100.0
    }

    /// Tile top-left (physical px) for a tile of size (w, h).
    fn top_left(&self, w: i32, h: i32) -> (i32, i32) {
        let x = if self.dir.0 > 0 { self.anchor.0 } else { self.anchor.0 - w };
        let y = if self.dir.1 > 0 { self.anchor.1 } else { self.anchor.1 - h };
        (x, y)
    }
}

#[derive(Default)]
struct TileRt {
    hwnd: Option<isize>,
    /// Scale the window was last sized for.
    applied_scale: f32,
    /// The user is dragging this tile (we started an OS window drag).
    dragging: bool,
    /// Keep redrawing every frame until this time, after the window changed
    /// size, so no frame drawn for the old size stays on screen.
    settle_until: f64,
    /// Corner drag in progress.
    resize: Option<Resize>,
}

struct Shared {
    layout: Layout,
    mtime: Option<SystemTime>,
    snap: Arc<Mutex<Snapshot>>,
    galleries: HashMap<u32, gallery::Gallery>,
    rt: HashMap<u32, TileRt>,
    intro_started: f64,
    quit: bool,
}

impl Shared {
    /// Applies a change made here to the file too, merged with whatever the
    /// Customize window saved since we last read it.
    fn update_layout(&mut self, f: impl Fn(&mut Layout)) {
        let mut disk = config::load().unwrap_or_else(|| self.layout.clone());
        f(&mut disk);
        if config::save(&disk).is_ok() {
            self.mtime = config::modified();
        }
        self.layout = disk;
    }

    fn resizing(&self) -> bool {
        self.rt.values().any(|r| r.resize.is_some())
    }
}

struct Host {
    shared: Arc<Mutex<Shared>>,
    root_pinned: bool,
}

impl Host {
    fn new(cc: &eframe::CreationContext<'_>, layout: Layout) -> Self {
        ui::install_fonts(&cc.egui_ctx);
        cc.egui_ctx.set_theme(egui::ThemePreference::Dark); // right-click menus too
        let now = cc.egui_ctx.input(|i| i.time);
        let shared = Shared {
            mtime: config::modified(),
            snap: metrics::spawn_sampler(cc.egui_ctx.clone()),
            galleries: HashMap::new(),
            rt: HashMap::new(),
            intro_started: if layout.look.intro { now } else { -1.0e6 },
            layout,
            quit: false,
        };
        Self { shared: Arc::new(Mutex::new(shared)), root_pinned: false }
    }
}

impl eframe::App for Host {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0; 4] // fully transparent windows
    }

    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        if !self.root_pinned {
            self.root_pinned = true;
            if let Some(h) = platform::hwnd_of(frame) {
                platform::pin_to_desktop(h); // keep the invisible host out of Win+D too
                winpos::resize(h, 1, 1);
            }
        }
        let ppp = ctx.native_pixels_per_point().unwrap_or(1.0);
        let mut sh = self.shared.lock().unwrap();
        if sh.quit {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        // Pick up changes saved by the Customize window.
        let m = config::modified();
        if m != sh.mtime && !sh.resizing() {
            sh.mtime = m;
            if let Some(l) = config::load() {
                sh.layout = l;
            }
        }
        let mut l = sh.layout.clone();
        if place_unpositioned(&mut l, ppp) {
            let positions: Vec<(u32, Option<(i32, i32)>)> = l.tiles.iter().map(|t| (t.id, t.pos)).collect();
            sh.update_layout(|d| {
                for (id, pos) in &positions {
                    if let Some(t) = d.tile_mut(*id) {
                        if t.pos.is_none() {
                            t.pos = *pos;
                        }
                    }
                }
            });
        }

        let now = ctx.input(|i| i.time);
        let visible: Vec<config::Tile> = sh.layout.tiles.iter().filter(|t| t.visible).cloned().collect();
        let look = sh.layout.look.clone();
        for t in &visible {
            if t.section == Section::PixelArt {
                sh.galleries
                    .entry(t.id)
                    .or_insert_with(|| gallery::Gallery::new(now, pixels_dir()))
                    .set_options(look.pixel_hold_s, look.builtin_art);
            }
        }
        let ids: Vec<u32> = visible.iter().map(|t| t.id).collect();
        sh.rt.retain(|id, _| ids.contains(id));
        drop(sh);

        for (index, t) in visible.iter().enumerate() {
            let size = ui::window_size(t.section) * t.scale;
            let pos = t.pos.map_or(pos2(0.0, 0.0), |(x, y)| pos2(x as f32 / ppp, y as f32 / ppp));
            // The builder only matters when the window is created; later moves and
            // resizes go through Win32 and viewport commands.
            let builder = ViewportBuilder::default()
                .with_title(tile_title(t.id))
                .with_app_id("MacWidget")
                .with_inner_size(size)
                .with_position(pos)
                .with_decorations(false)
                .with_transparent(true)
                .with_resizable(false)
                .with_taskbar(false)
                .with_window_level(egui::WindowLevel::AlwaysOnBottom);
            let shared = Arc::clone(&self.shared);
            let (id, count) = (t.id, visible.len());
            ctx.show_viewport_deferred(ViewportId::from_hash_of(("tile", id)), builder, move |ctx, _class| {
                tile_pass(ctx, &shared, id, index, count);
            });
        }
        ctx.request_repaint_after(Duration::from_millis(700));
    }
}

/// One frame of one tile.
fn tile_pass(ctx: &egui::Context, shared: &Arc<Mutex<Shared>>, id: u32, index: usize, count: usize) {
    let mut guard = shared.lock().unwrap();
    let sh = &mut *guard;
    let Some(tile) = sh.layout.tile(id).cloned() else { return };
    let look = sh.layout.look.clone();
    let now_t = ctx.input(|i| i.time);
    let ppp = ctx.native_pixels_per_point().unwrap_or(1.0);

    // Alt+F4 on a tile hides that component.
    if ctx.input(|i| i.viewport().close_requested()) {
        ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        sh.update_layout(|l| {
            if let Some(t) = l.tile_mut(id) {
                t.visible = false;
            }
        });
        return;
    }

    let rt = sh.rt.entry(id).or_default();
    if rt.hwnd.is_none() {
        rt.hwnd = platform::find_window(&tile_title(id));
        if let Some(h) = rt.hwnd {
            platform::make_transparent(h);
            if std::env::var_os("MACWIDGET_NO_PIN").is_none() {
                platform::pin_to_desktop(h);
            }
        }
    }
    let hwnd = rt.hwnd;
    let scale = tile.scale;
    // Size in exact physical pixels through Win32: egui's size command can be
    // clamped to Windows' minimum window size while the window is being created.
    let (want_w, want_h) = px_size(tile.section, scale, ppp);
    if rt.resize.is_some() {
        // the window stays enlarged until the corner drag ends
    } else if let Some((l, t, r, b)) = hwnd.and_then(winpos::rect) {
        if (r - l - want_w).abs() > 1 || (b - t - want_h).abs() > 1 {
            winpos::resize(hwnd.unwrap(), want_w, want_h);
            rt.settle_until = now_t + 0.6;
        }
    } else if (rt.applied_scale - scale).abs() > 1e-4 {
        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(ui::window_size(tile.section) * scale));
    }
    rt.applied_scale = scale;

    // ---- position: follow the layout, or learn from the user's drag ----------
    // Tiles have no title bar, so the only way they move is a drag we started
    // (StartDrag). Anything else that differs from the layout gets put back.
    let mut watching = rt.dragging;
    let mut save_pos = None;
    if let (Some(h), Some((l, t, r, b))) = (hwnd, hwnd.and_then(winpos::rect)) {
        let cur = (l, t);
        if rt.dragging {
            if platform::mouse_down() {
                // still being dragged
            } else {
                rt.dragging = false;
                watching = false;
                let mut target = cur;
                if look.snap {
                    let others = sh_others(&sh.rt, id);
                    target = winpos::snap((l, t, r, b), &others, SNAP_REACH);
                    if target != cur {
                        winpos::place(h, target.0, target.1);
                    }
                }
                if Some(target) != tile.pos {
                    save_pos = Some(target);
                }
            }
        } else if let Some((x, y)) = tile.pos {
            if (x, y) != cur && rt.resize.is_none() {
                winpos::place(h, x, y);
            }
        }
    }
    if let Some(p) = save_pos {
        sh.update_layout(|l| {
            if let Some(t) = l.tile_mut(id) {
                t.pos = Some(p);
            }
        });
    }

    let snap = sh.snap.lock().map(|s| s.clone()).unwrap_or_default();
    let now = Local::now();
    let intro_t = (now_t - sh.intro_started) as f32;
    let style = ui::Style::from_look(&look);
    if let Some(g) = sh.galleries.get_mut(&id) {
        g.update(now_t);
    }

    // ---- corner drag in progress: follow the cursor, finish on release ---------
    let mut live: Option<(f32, (i32, i32), (i32, i32))> = None;
    let mut final_scale = None;
    let rt = sh.rt.get_mut(&id).unwrap();
    if let (Some(rz), Some(h)) = (rt.resize, hwnd) {
        let cursor = platform::cursor_pos().unwrap_or(rz.start);
        let s = rz.scale_at(cursor);
        let (w, hh) = px_size(tile.section, s, ppp);
        let tl = rz.top_left(w, hh);
        if platform::mouse_down() {
            live = Some((s, tl, rz.stage));
        } else {
            rt.resize = None;
            winpos::set_rect(h, tl.0, tl.1, w, hh);
            rt.applied_scale = s;
            rt.settle_until = now_t + 0.6;
            final_scale = Some(s);
            sh.update_layout(|l| {
                if let Some(t) = l.tile_mut(id) {
                    t.scale = s;
                    t.pos = Some(tl);
                }
            });
        }
    }
    let resizing_now = live.is_some();
    let mut start_resize: Option<((i32, i32), egui::CursorIcon)> = None;

    let mut menu_action = None;
    egui::CentralPanel::default().frame(egui::Frame::default()).show(ctx, |ui| {
        let full = ui.max_rect();
        // During a corner drag the card is drawn at the live size inside the enlarged window.
        let origin = match live {
            Some((_, (x, y), stage)) => full.min + vec2((x - stage.0) as f32 / ppp, (y - stage.1) as f32 / ppp),
            None => full.min,
        };
        let draw_scale = live.map_or(final_scale.unwrap_or(scale), |(s, _, _)| s);
        let canvas = Canvas::new(ui.painter().clone(), origin, draw_scale);
        let card = canvas.screen_rect(ui::card_rect(tile.section));

        let bg = ui.interact(card, ui.id().with("bg"), egui::Sense::click_and_drag());
        if !look.locked && !resizing_now && bg.drag_started_by(egui::PointerButton::Primary) {
            ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
            if let Some(rt) = sh.rt.get_mut(&id) {
                rt.dragging = true;
            }
        }

        // Pixel-art stage: hover and click.
        let mut input = ui::PixelInput { now: now_t, hover: None, hover_k: 0.0, hovered: false };
        let mut stage_resp = None;
        if tile.section == Section::PixelArt {
            let stage = ui::pixel_stage(ui::card_rect(tile.section));
            let resp = ui.interact(canvas.screen_rect(stage), ui.id().with("pixels"), egui::Sense::click());
            let hovered = resp.hovered();
            if hovered {
                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if resp.clicked() {
                if let (Some(g), Some(p)) = (sh.galleries.get_mut(&id), resp.interact_pointer_pos()) {
                    g.click(now_t, canvas.to_design(p));
                }
            }
            input = ui::PixelInput {
                now: now_t,
                hover: if hovered { ctx.pointer_hover_pos().map(|p| canvas.to_design(p)) } else { None },
                hover_k: ctx.animate_bool_with_time(egui::Id::new(("pixel-hover", id)), hovered, 0.25),
                hovered,
            };
            stage_resp = Some(resp);
        }

        ui::draw_tile(&canvas, tile.section, &snap, now, intro_t, index, sh.galleries.get(&id), &input, &style);

        // Corners: drag any of them to resize this tile (the opposite corner stays put).
        if !look.locked && !resizing_now {
            let corners = [
                (card.left_top(), (-1, -1), egui::CursorIcon::ResizeNwSe),
                (card.right_top(), (1, -1), egui::CursorIcon::ResizeNeSw),
                (card.left_bottom(), (-1, 1), egui::CursorIcon::ResizeNeSw),
                (card.right_bottom(), (1, 1), egui::CursorIcon::ResizeNwSe),
            ];
            for (k, (corner, dir, cursor)) in corners.into_iter().enumerate() {
                let hot = egui::Rect::from_center_size(corner, vec2(GRIP, GRIP));
                let g = ui.interact(hot, ui.id().with(("corner", k)), egui::Sense::drag());
                if g.hovered() || g.dragged() {
                    ctx.set_cursor_icon(cursor);
                }
                if g.drag_started() {
                    start_resize = Some((dir, cursor));
                }
            }
        }

        let menu = |ui: &mut egui::Ui| tile_menu(ui, &tile, &look, &mut menu_action);
        bg.context_menu(menu);
        if let Some(r) = stage_resp {
            r.context_menu(|ui| tile_menu(ui, &tile, &look, &mut menu_action));
        }
    });

    if let Some(a) = menu_action {
        apply_action(ctx, sh, id, a, now_t);
    }
    if let (Some((dir, _)), Some(h), Some((l, t, r, b)), Some(cursor)) =
        (start_resize, hwnd, hwnd.and_then(winpos::rect), platform::cursor_pos())
    {
        let anchor = (if dir.0 > 0 { l } else { r }, if dir.1 > 0 { t } else { b });
        let (mw, mh) = px_size(tile.section, MAX_SCALE, ppp);
        let stage = (if dir.0 > 0 { anchor.0 } else { anchor.0 - mw }, if dir.1 > 0 { anchor.1 } else { anchor.1 - mh });
        winpos::set_rect(h, stage.0, stage.1, mw, mh);
        sh.rt.get_mut(&id).unwrap().resize = Some(Resize { s0: scale, anchor, dir, start: cursor, stage });
    }
    let settling = sh.rt.get(&id).is_some_and(|r| now_t < r.settle_until);
    let resizing = resizing_now || start_resize.is_some() || settling;

    // ---- when to draw next ---------------------------------------------------
    let intro_running = intro_t < ui::intro_length(count);
    if intro_running || resizing {
        ctx.request_repaint();
        return;
    }
    if watching {
        ctx.request_repaint_after(Duration::from_millis(60));
        return;
    }
    let ms_left = 1000 - (now.nanosecond() / 1_000_000).min(999);
    let second = Duration::from_millis(ms_left as u64 + 5);
    let next = match tile.section {
        Section::Calendar => Duration::from_secs(60 - now.second() as u64).max(Duration::from_secs(1)),
        Section::PixelArt => {
            // MACWIDGET_ALWAYS_ANIMATE keeps animating while covered (used to record the README GIF).
            let covered = std::env::var_os("MACWIDGET_ALWAYS_ANIMATE").is_none() && hwnd.is_some_and(platform::is_covered);
            match sh.galleries.get(&id) {
                Some(g) if !covered => second.min(Duration::from_secs_f64(g.repaint_in(now_t))),
                _ => second,
            }
        }
        _ => second,
    };
    ctx.request_repaint_after(next);
}

/// Screen rects of every other tile, for snapping.
fn sh_others(rt: &HashMap<u32, TileRt>, me: u32) -> Vec<(i32, i32, i32, i32)> {
    rt.iter().filter(|(id, _)| **id != me).filter_map(|(_, r)| winpos::rect(r.hwnd?)).collect()
}

enum MenuAction {
    Customize,
    Add(Section),
    SetScale(f32),
    Hide,
    NextArt,
    Arrange,
    Replay,
    Lock(bool),
    Quit,
}

fn tile_menu(ui: &mut egui::Ui, tile: &config::Tile, look: &config::Look, out: &mut Option<MenuAction>) {
    let mut pick = |ui: &mut egui::Ui, a: MenuAction| {
        *out = Some(a);
        ui.close_menu();
    };
    if ui.button("Customize…").clicked() {
        pick(ui, MenuAction::Customize);
    }
    ui.menu_button("Add component", |ui| {
        for s in Section::ALL {
            if ui.button(s.label()).clicked() {
                pick(ui, MenuAction::Add(s));
            }
        }
    });
    ui.separator();
    if tile.section == Section::PixelArt && ui.button("Next pixel art").clicked() {
        pick(ui, MenuAction::NextArt);
    }
    ui.menu_button(format!("Size ({:.0}%)", tile.scale * 100.0), |ui| {
        for (label, s) in SIZES {
            if ui.radio((tile.scale - s).abs() < 0.01, label).clicked() {
                pick(ui, MenuAction::SetScale(s));
            }
        }
    });
    if ui.button(format!("Hide {}", tile.section.label())).clicked() {
        pick(ui, MenuAction::Hide);
    }
    ui.separator();
    if ui.button("Arrange as bento grid").clicked() {
        pick(ui, MenuAction::Arrange);
    }
    if ui.button("Replay animation").clicked() {
        pick(ui, MenuAction::Replay);
    }
    let mut locked = look.locked;
    if ui.checkbox(&mut locked, "Lock positions & sizes").changed() {
        pick(ui, MenuAction::Lock(locked));
    }
    ui.separator();
    if ui.button("Quit Mac Widget").clicked() {
        pick(ui, MenuAction::Quit);
    }
}

fn apply_action(ctx: &egui::Context, sh: &mut Shared, id: u32, a: MenuAction, now: f64) {
    match a {
        MenuAction::Customize => settings::open(),
        MenuAction::Add(section) => {
            let scale = sh.layout.tile(id).map_or(0.8, |t| t.scale);
            sh.update_layout(|l| {
                l.add(section, scale);
            });
        }
        MenuAction::SetScale(s) => sh.update_layout(|l| {
            if let Some(t) = l.tile_mut(id) {
                t.scale = s;
            }
        }),
        MenuAction::Hide => sh.update_layout(|l| {
            if let Some(t) = l.tile_mut(id) {
                t.visible = false;
            }
        }),
        MenuAction::NextArt => {
            if let Some(g) = sh.galleries.get_mut(&id) {
                g.next(now);
            }
        }
        MenuAction::Arrange => {
            sh.update_layout(|l| {
                for t in &mut l.tiles {
                    t.pos = None;
                }
            });
        }
        MenuAction::Replay => {
            sh.intro_started = now;
            for tid in sh.rt.keys() {
                ctx.request_repaint_of(ViewportId::from_hash_of(("tile", *tid)));
            }
        }
        MenuAction::Lock(v) => sh.update_layout(|l| l.look.locked = v),
        MenuAction::Quit => sh.quit = true,
    }
    ctx.request_repaint_of(ViewportId::ROOT);
}

#[cfg(test)]
mod tests {
    use super::Resize;

    #[test]
    fn dragging_top_left_corner_keeps_bottom_right() {
        // 200×100 tile at (100,100)-(300,200); grab top-left, anchor bottom-right.
        let rz = Resize { s0: 1.0, anchor: (300, 200), dir: (-1, -1), start: (102, 102), stage: (0, 0) };
        let s = rz.scale_at((2, 52)); // pulled 100 px left and 50 up
        assert!((s - 1.5).abs() < 0.02, "{s}");
        assert_eq!(rz.top_left(300, 150), (0, 50));
    }

    #[test]
    fn dragging_bottom_right_shrinks_from_top_left() {
        let rz = Resize { s0: 1.0, anchor: (100, 100), dir: (1, 1), start: (298, 198), stage: (100, 100) };
        let s = rz.scale_at((198, 148));
        assert!((s - 0.5).abs() < 0.02, "{s}");
        assert_eq!(rz.top_left(100, 50), (100, 100));
    }

    #[test]
    fn scale_is_clamped() {
        let rz = Resize { s0: 1.0, anchor: (0, 0), dir: (1, 1), start: (100, 100), stage: (0, 0) };
        assert_eq!(rz.scale_at((-50, -50)), super::MIN_SCALE);
        assert_eq!(rz.scale_at((5000, 5000)), super::MAX_SCALE);
    }
}
