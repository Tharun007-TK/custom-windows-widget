//! The Customize window: which components are on the desktop, their order,
//! sizes and look, pixel-art uploads, and app options. Changes are saved to the
//! layout file at once; the widget picks them up within a second.

use std::path::PathBuf;
use std::time::SystemTime;

use eframe::egui::{self, vec2, Color32, RichText, Stroke};

use crate::config::{self, Layout, Section, MAX_SCALE, MIN_SCALE};
use crate::pixelart::{self, Art};
use crate::{icons, install, platform, widget};

pub const TITLE: &str = "Mac Widget — Customize";

const BLUE: Color32 = Color32::from_rgb(10, 132, 255);
const RED: Color32 = Color32::from_rgb(255, 69, 58);
const GREEN: Color32 = Color32::from_rgb(48, 209, 88);
const PANEL: Color32 = Color32::from_rgb(30, 30, 32);
const GROUP: Color32 = Color32::from_rgb(44, 44, 46);

/// Opens the Customize window, or brings the open one forward.
pub fn open() {
    match platform::find_window(TITLE) {
        Some(h) => platform::focus_window(h),
        None => {
            let _ = platform::spawn_self(&["--settings"]);
        }
    }
}

/// Opens the Customize window on a tab (or focuses it if it's already open).
pub fn open_tab(tab: &str) {
    match platform::find_window(TITLE) {
        Some(h) => platform::focus_window(h),
        None => {
            let _ = platform::spawn_self(&["--settings", tab]);
        }
    }
}

pub fn run(tab: Option<&str>) -> eframe::Result {
    if let Some(h) = platform::find_window(TITLE) {
        platform::focus_window(h);
        return Ok(());
    }
    let tab_name = tab.map(str::to_string);
    let tab = match tab {
        Some("appearance") => Tab::Appearance,
        Some("pixels") => Tab::PixelArt,
        Some("general") => Tab::General,
        Some("library") => Tab::Library,
        _ => Tab::Components,
    };
    let (rgba, side) = icons::app_icon_rgba(4);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(TITLE)
            .with_app_id("MacWidget")
            .with_icon(egui::IconData { rgba, width: side, height: side })
            .with_inner_size([760.0, 580.0])
            .with_min_inner_size([620.0, 440.0]),
        ..Default::default()
    };
    eframe::run_native(
        TITLE,
        options,
        Box::new(move |cc| {
            apply_theme(&cc.egui_ctx);
            let mut app = SettingsApp::new();
            app.tab = tab;
            if tab_name.as_deref() == Some("draw") {
                app.tab = Tab::PixelArt;
                app.drawing = Some(crate::editor::Drawing::new(16, 16));
            }
            // `--settings pixels <image>…`: start uploads for these files.
            for f in std::env::args().skip(3).map(PathBuf::from).filter(|f| f.is_file()) {
                app.tab = Tab::PixelArt;
                match Import::new(&f) {
                    Ok(i) => app.imports.push(i),
                    Err(e) => app.status = Some((e, RED)),
                }
            }
            Ok(Box::new(app))
        }),
    )
}

// ---- shared look for the app's normal windows ---------------------------------

pub fn apply_theme(ctx: &egui::Context) {
    crate::ui::install_fonts(ctx);
    let mut v = egui::Visuals::dark();
    v.panel_fill = PANEL;
    v.window_fill = PANEL;
    v.extreme_bg_color = Color32::from_rgb(22, 22, 24);
    v.selection.bg_fill = BLUE;
    v.selection.stroke = Stroke::new(1.0_f32, Color32::WHITE);
    v.hyperlink_color = Color32::from_rgb(100, 170, 255);
    let r = egui::CornerRadius::same(7);
    for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
        w.corner_radius = r;
    }
    v.widgets.inactive.weak_bg_fill = Color32::from_rgb(58, 58, 60);
    v.widgets.inactive.bg_fill = Color32::from_rgb(58, 58, 60);
    v.widgets.hovered.weak_bg_fill = Color32::from_rgb(72, 72, 74);
    v.widgets.hovered.bg_fill = Color32::from_rgb(72, 72, 74);
    // Always dark, whatever the Windows app theme is.
    ctx.set_theme(egui::ThemePreference::Dark);
    ctx.set_visuals_of(egui::Theme::Dark, v);
    ctx.style_mut_of(egui::Theme::Dark, |s| {
        s.spacing.item_spacing = vec2(8.0, 7.0);
        s.spacing.button_padding = vec2(10.0, 4.0);
        s.spacing.slider_width = 220.0;
        s.text_styles.insert(egui::TextStyle::Body, egui::FontId::proportional(14.0));
        s.text_styles.insert(egui::TextStyle::Button, egui::FontId::proportional(14.0));
        s.text_styles.insert(egui::TextStyle::Small, egui::FontId::proportional(11.5));
    });
}

/// A rounded grey box, like a macOS settings group.
pub fn group<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    egui::Frame::new()
        .fill(GROUP)
        .corner_radius(10)
        .inner_margin(egui::Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

pub fn primary_button(text: &str) -> egui::Button<'_> {
    egui::Button::new(RichText::new(text).color(Color32::WHITE).strong()).fill(BLUE)
}

fn heading(ui: &mut egui::Ui, text: &str) {
    ui.add_space(4.0);
    ui.label(RichText::new(text).size(20.0).strong());
    ui.add_space(4.0);
}

fn caption(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text).small().color(Color32::from_gray(150)));
}

/// Draws pixel art centred in `rect`, as large as fits.
fn paint_art(p: &egui::Painter, rect: egui::Rect, art: &Art) {
    if art.w == 0 || art.h == 0 {
        return;
    }
    // Whole screen pixels when the art is small enough, so it stays crisp; finer
    // art (up to 96 wide) gets fractional cells so it still fills the preview.
    let fit = (rect.width() / art.w as f32).min(rect.height() / art.h as f32);
    let cell = if fit >= 2.0 { fit.floor() } else { fit.max(0.25) };
    let size = vec2(cell * art.w as f32, cell * art.h as f32);
    let origin = rect.center() - size / 2.0;
    for &(x, y, c) in &art.pixels {
        let min = origin + vec2(x as f32 * cell, y as f32 * cell);
        p.rect_filled(egui::Rect::from_min_size(min, vec2(cell, cell)), 0.0, c);
    }
}

// ---- app --------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Components,
    Library,
    Appearance,
    PixelArt,
    General,
}

/// An uploaded image being turned into pixel art.
struct Import {
    source: image::RgbaImage,
    name: String,
    cells: u32,
    remove_bg: bool,
    orientation: pixelart::Orientation,
    fit: pixelart::Fit,
    art: Option<Art>,
}

impl Import {
    fn new(path: &std::path::Path) -> Result<Self, String> {
        let img = pixelart::open_oriented(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let name = path.file_stem().map_or("art".into(), |s| s.to_string_lossy().to_string());
        let mut imp = Self {
            source: img,
            name,
            cells: 72,
            remove_bg: true,
            orientation: pixelart::Orientation::Board,
            fit: pixelart::Fit::Rotate,
            art: None,
        };
        imp.rebuild();
        Ok(imp)
    }

    fn rebuild(&mut self) {
        let img = pixelart::orient(&self.source, self.orientation, self.fit);
        self.art = pixelart::convert(&img, self.name.clone(), self.cells, self.remove_bg);
    }
}

struct UserArt {
    path: PathBuf,
    art: Art,
}

struct SettingsApp {
    layout: Layout,
    /// Layout file time as last read or written here.
    mtime: Option<SystemTime>,
    tab: Tab,
    imports: Vec<Import>,
    user_arts: Vec<UserArt>,
    run_at_login: bool,
    lhm: Option<PathBuf>,
    status: Option<(String, Color32)>,
    last_poll: f64,
    confirm_uninstall: bool,
    /// A slider is being dragged: don't reload under the user's hand.
    editing: bool,
    /// Hand-drawn pixel art in progress.
    drawing: Option<crate::editor::Drawing>,
    /// Library previews: sample stats and a pixel-art gallery.
    preview_gallery: Option<crate::gallery::Gallery>,
    preview_state: std::collections::HashMap<Section, crate::library::LibState>,
}

impl SettingsApp {
    fn new() -> Self {
        let layout = config::load_or_default();
        let mut app = Self {
            mtime: config::modified(),
            layout,
            tab: Tab::Components,
            imports: Vec::new(),
            user_arts: Vec::new(),
            run_at_login: platform::run_at_login_enabled(),
            lhm: install::find_lhm(),
            status: None,
            last_poll: 0.0,
            confirm_uninstall: false,
            editing: false,
            drawing: None,
            preview_gallery: None,
            preview_state: Default::default(),
        };
        app.scan_arts();
        app
    }

    fn scan_arts(&mut self) {
        self.user_arts = pixelart::image_files(&widget::pixels_dir())
            .into_iter()
            .filter_map(|path| Some(UserArt { art: pixelart::load_file(&path)?, path }))
            .collect();
    }

    /// Saves, keeping the positions the widget wrote (it owns where tiles are)
    /// unless `arrange` asks for a fresh bento layout.
    fn save(&mut self, arrange: bool) {
        self.layout.normalize();
        let mut out = self.layout.clone();
        let disk = config::load();
        for t in &mut out.tiles {
            let on_disk = disk.as_ref().and_then(|d| d.tile(t.id));
            t.pos = if arrange { None } else { on_disk.and_then(|d| d.pos) };
            // Notes, to-dos and photos are typed into the widget: the widget owns them.
            if let Some(d) = on_disk {
                t.data = d.data.clone();
            }
        }
        match config::save(&out) {
            Ok(()) => {
                self.mtime = config::modified();
                self.layout = out;
            }
            Err(e) => self.status = Some((format!("Couldn't save: {e}"), RED)),
        }
    }

    /// Picks up changes the widget made (dragging, corner resize, menu).
    fn poll(&mut self, now: f64) {
        if now - self.last_poll < 1.0 || self.editing {
            return;
        }
        self.last_poll = now;
        let m = config::modified();
        if m != self.mtime {
            self.mtime = m;
            if let Some(l) = config::load() {
                self.layout = l;
            }
        }
    }

    fn nav(&mut self, ui: &mut egui::Ui) {
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(30.0, 30.0), egui::Sense::hover());
            icons::paint_app_icon(&crate::canvas::Canvas::new(ui.painter().clone(), egui::Pos2::ZERO, 1.0), rect);
            ui.label(RichText::new("Mac Widget").size(16.0).strong());
        });
        ui.add_space(12.0);
        for (t, label) in [
            (Tab::Components, "Components"),
            (Tab::Library, "Library"),
            (Tab::Appearance, "Appearance"),
            (Tab::PixelArt, "Pixel art"),
            (Tab::General, "General"),
        ] {
            let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), egui::Sense::click());
            let fill = if self.tab == t { BLUE } else if resp.hovered() { Color32::from_gray(50) } else { Color32::TRANSPARENT };
            ui.painter().rect_filled(rect, 7.0, fill);
            ui.painter().text(rect.left_center() + vec2(12.0, 0.0), egui::Align2::LEFT_CENTER, label, egui::FontId::proportional(14.5), Color32::WHITE);
            if resp.clicked() {
                self.tab = t;
            }
        }
        ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
            ui.add_space(8.0);
            ui.label(RichText::new(format!("Version {}", install::VERSION)).small().color(Color32::from_gray(120)));
            if platform::find_window(widget::ROOT_TITLE).is_none() && ui.button("Start widget").clicked() {
                let _ = platform::spawn_self(&["--widget"]);
            }
        });
    }

    /// Pre-made components with a live preview each. Returns changed.
    fn library_tab(&mut self, ui: &mut egui::Ui, now: f64) -> bool {
        let mut changed = false;
        heading(ui, "Library");
        caption(ui, "Pre-made components. Add as many as you like: each one becomes its own tile on the desktop, which you can move and resize like the others.");
        ui.add_space(4.0);
        let snap = crate::metrics::Snapshot::demo();
        let gallery = self.preview_gallery.get_or_insert_with(|| crate::gallery::Gallery::new(now, widget::pixels_dir()));
        gallery.update(now);
        let style = crate::ui::Style::from_look(&self.layout.look);
        let local = chrono::Local::now();

        const CARD_W: f32 = 220.0;
        const PREVIEW_H: f32 = 128.0;
        for (group, sections) in Section::LIBRARY {
            ui.add_space(10.0);
            ui.label(RichText::new(group).size(14.0).strong().color(Color32::from_gray(200)));
            ui.add_space(4.0);
            let cols = (((ui.available_width() + 10.0) / (CARD_W + 10.0)).floor() as usize).max(1);
            let card_w = (ui.available_width() - 10.0 * (cols - 1) as f32) / cols as f32;
            for row in sections.chunks(cols) {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing = vec2(10.0, 10.0);
                    for &section in row {
                        let available = section.available();
                        egui::Frame::new().fill(GROUP).corner_radius(10).inner_margin(10).show(ui, |ui| {
                            ui.set_width(card_w - 20.0);
                            ui.set_min_height(PREVIEW_H + 96.0);
                            ui.vertical(|ui| {
                                // Live preview, scaled to fit.
                                let (rect, _) = ui.allocate_exact_size(vec2(card_w - 20.0, PREVIEW_H), egui::Sense::hover());
                                ui.painter().rect_filled(rect, 8.0, Color32::from_rgb(40, 52, 78));
                                let card = crate::ui::card_size(section);
                                let k = ((rect.width() - 16.0) / card.x).min((rect.height() - 16.0) / card.y);
                                let origin = rect.center() - crate::ui::window_size(section) * k / 2.0;
                                let canvas = crate::canvas::Canvas::new(ui.painter().with_clip_rect(rect), origin, k);
                                let input = crate::ui::PixelInput { now, hover: None, hover_k: 0.0, hovered: false };
                                crate::ui::draw_tile(&canvas, section, &snap, local, 1.0e6, 0, Some(gallery), &input, &style);
                                if crate::library::handles(section) {
                                    let frame = crate::library::Frame {
                                        canvas: &canvas,
                                        section,
                                        id: 0,
                                        snap: &snap,
                                        now: local,
                                        t: now,
                                        stage: crate::ui::Stage::new(1.0e6, 0),
                                        style: &style,
                                        preview: true,
                                    };
                                    let mut data = sample_data(section);
                                    let st = self.preview_state.entry(section).or_default();
                                    crate::library::tile(ui, &frame, &mut data, st);
                                }
                                ui.add_space(6.0);
                                ui.label(RichText::new(section.label()).size(14.0).strong());
                                ui.add(egui::Label::new(RichText::new(section.description()).small().color(Color32::from_gray(150))).wrap());
                                ui.add_space(4.0);
                                ui.horizontal(|ui| {
                                    if available {
                                        if ui.add(primary_button("Add to desktop")).clicked() {
                                            let scale = self.layout.tiles.first().map_or(0.8, |t| t.scale);
                                            self.layout.add(section, scale);
                                            self.status = Some((format!("Added {} to the desktop.", section.label()), GREEN));
                                            changed = true;
                                        }
                                    } else {
                                        ui.add_enabled(false, egui::Button::new("No GPU found"));
                                    }
                                    let shown = self.layout.tiles.iter().filter(|t| t.section == section && t.visible).count();
                                    if shown > 0 {
                                        ui.label(RichText::new(format!("{shown} on desktop")).small().color(Color32::from_gray(140)));
                                    }
                                });
                            });
                        });
                    }
                });
                ui.add_space(10.0);
            }
        }
        changed
    }

    /// Returns (changed, arrange).
    fn components_tab(&mut self, ui: &mut egui::Ui) -> (bool, bool) {
        let (mut changed, mut arrange) = (false, false);
        heading(ui, "Components");
        caption(ui, "Each component is its own tile on the desktop: drag it anywhere, and drag any of its corners to resize it. Tiles snap together when dropped close to each other.");
        ui.add_space(6.0);

        let n = self.layout.tiles.len();
        let mut move_op: Option<(usize, usize)> = None;
        let mut remove: Option<usize> = None;
        let dragging = egui::DragAndDrop::has_payload_of_type::<usize>(ui.ctx());
        let released = ui.input(|i| i.pointer.any_released());
        let mut editing = false;

        group(ui, |ui| {
            if n == 0 {
                caption(ui, "No components. Add one below.");
            }
            for i in 0..n {
                let row = ui.horizontal(|ui| {
                    ui.set_min_height(30.0);
                    ui.dnd_drag_source(egui::Id::new(("tile-drag", i)), i, |ui| {
                        ui.label(RichText::new("☰").size(16.0).color(Color32::from_gray(150)));
                    })
                    .response
                    .on_hover_cursor(egui::CursorIcon::Grab);
                    let t = &mut self.layout.tiles[i];
                    let label = RichText::new(t.section.label()).size(14.5);
                    ui.allocate_ui_with_layout(vec2(140.0, 22.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.set_min_width(140.0);
                        changed |= ui.checkbox(&mut t.visible, label).changed();
                    });
                    ui.spacing_mut().slider_width = 150.0;
                    let mut pct = (t.scale * 100.0).round();
                    let r = ui.add_enabled(
                        t.visible,
                        egui::Slider::new(&mut pct, MIN_SCALE * 100.0..=MAX_SCALE * 100.0).step_by(5.0).fixed_decimals(0).suffix("%"),
                    );
                    if r.changed() {
                        t.scale = pct / 100.0;
                    }
                    editing |= r.dragged();
                    changed |= r.drag_stopped() || (r.changed() && !r.dragged());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("×").on_hover_text("Remove this component").clicked() {
                            remove = Some(i);
                        }
                        if ui.add_enabled(i + 1 < n, egui::Button::new("⏷").small()).on_hover_text("Move down").clicked() {
                            move_op = Some((i, i + 1));
                        }
                        if ui.add_enabled(i > 0, egui::Button::new("⏶").small()).on_hover_text("Move up").clicked() {
                            move_op = Some((i, i - 1));
                        }
                    });
                });
                let rect = row.response.rect;
                if dragging && ui.rect_contains_pointer(rect) {
                    let above = ui.ctx().pointer_hover_pos().is_some_and(|p| p.y < rect.center().y);
                    let y = if above { rect.top() - 3.0 } else { rect.bottom() + 3.0 };
                    ui.painter().hline(rect.x_range(), y, Stroke::new(2.0_f32, BLUE));
                    if released {
                        if let Some(from) = egui::DragAndDrop::take_payload::<usize>(ui.ctx()) {
                            let mut to = if above { i } else { i + 1 };
                            if *from < to {
                                to -= 1;
                            }
                            move_op = Some((*from, to));
                        }
                    }
                }
                if i + 1 < n {
                    ui.separator();
                }
            }
        });
        self.editing = editing;
        if let Some((from, to)) = move_op {
            if from != to && from < n && to < n {
                let t = self.layout.tiles.remove(from);
                self.layout.tiles.insert(to, t);
                changed = true;
            }
        }
        if let Some(i) = remove {
            self.layout.tiles.remove(i);
            changed = true;
        }

        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            ui.menu_button("+  Add component", |ui| {
                for (group, sections) in Section::LIBRARY {
                    ui.menu_button(group, |ui| {
                        for &s in sections.iter().filter(|s| s.available()) {
                            if ui.button(s.label()).clicked() {
                                let scale = self.layout.tiles.first().map_or(0.8, |t| t.scale);
                                self.layout.add(s, scale);
                                changed = true;
                                ui.close_menu();
                            }
                        }
                    });
                }
                ui.separator();
                if ui.button("Browse the library…").clicked() {
                    self.tab = Tab::Library;
                    ui.close_menu();
                }
            });
            if ui.button("Arrange as bento grid").on_hover_text("Lay the shown tiles out again in list order, top-right").clicked() {
                arrange = true;
            }
            ui.menu_button("Set all sizes", |ui| {
                for pct in [60, 70, 80, 100, 125, 150] {
                    if ui.button(format!("{pct}%")).clicked() {
                        for t in &mut self.layout.tiles {
                            t.scale = pct as f32 / 100.0;
                        }
                        arrange = true;
                        ui.close_menu();
                    }
                }
            });
        });
        ui.add_space(4.0);
        caption(ui, "Add the same component more than once if you like, e.g. a second pixel-art tile. The list order is used by “Arrange”.");
        (changed || arrange, arrange)
    }

    fn appearance_tab(&mut self, ui: &mut egui::Ui) -> bool {
        let mut changed = false;
        heading(ui, "Appearance");
        let look = &mut self.layout.look;
        let mut editing = false;
        group(ui, |ui| {
            egui::Grid::new("appearance").num_columns(2).spacing([18.0, 12.0]).show(ui, |ui| {
                ui.label("Card opacity");
                let mut op = (look.card_opacity * 100.0).round();
                let r = ui.add(egui::Slider::new(&mut op, 30.0..=100.0).step_by(5.0).fixed_decimals(0).suffix("%"));
                if r.changed() {
                    look.card_opacity = op / 100.0;
                }
                editing |= r.dragged();
                changed |= r.changed();
                ui.end_row();

                ui.label("Clock face");
                ui.horizontal(|ui| {
                    changed |= ui.radio_value(&mut look.clock_light, true, "Light").changed();
                    changed |= ui.radio_value(&mut look.clock_light, false, "Dark").changed();
                });
                ui.end_row();

                ui.label("Time format");
                ui.horizontal(|ui| {
                    changed |= ui.radio_value(&mut look.clock_24h, false, "12-hour").changed();
                    changed |= ui.radio_value(&mut look.clock_24h, true, "24-hour").changed();
                });
                ui.end_row();

                ui.label("Temperature");
                ui.horizontal(|ui| {
                    changed |= ui.radio_value(&mut look.fahrenheit, false, "°C").changed();
                    changed |= ui.radio_value(&mut look.fahrenheit, true, "°F").changed();
                });
                ui.end_row();

                ui.label("Opening animation");
                changed |= ui.checkbox(&mut look.intro, "Cards slide in and icons build up").changed();
                ui.end_row();

                ui.label("Snapping");
                changed |= ui.checkbox(&mut look.snap, "Snap tiles to each other when dropped").changed();
                ui.end_row();

                ui.label("Lock");
                changed |= ui.checkbox(&mut look.locked, "Lock positions and sizes").changed();
                ui.end_row();
            });
        });
        self.editing = editing;
        changed
    }

    fn pixel_tab(&mut self, ui: &mut egui::Ui) -> bool {
        let mut changed = false;
        heading(ui, "Pixel art");
        {
            let cfg = &mut self.layout.look;
            group(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label("Show each art for");
                    let r = ui.add(egui::Slider::new(&mut cfg.pixel_hold_s, 2.0..=30.0).step_by(1.0).fixed_decimals(0).suffix(" s"));
                    changed |= r.drag_stopped() || (r.changed() && !r.dragged());
                });
                changed |= ui.checkbox(&mut cfg.builtin_art, "Include the built-in art (heart, cat, rocket…)").changed();
            });
        }

        ui.add_space(10.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Create from images").strong());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.add(primary_button("Upload images…")).clicked() {
                    if let Some(files) = rfd::FileDialog::new()
                        .set_title("Choose images to turn into pixel art")
                        .add_filter("Images", &["png", "jpg", "jpeg", "gif", "bmp", "webp"])
                        .pick_files()
                    {
                        for f in files {
                            match Import::new(&f) {
                                Ok(i) => self.imports.push(i),
                                Err(e) => self.status = Some((e, RED)),
                            }
                        }
                    }
                }
            });
        });
        caption(ui, "Any picture works: it's reduced to a grid of pixels. Small, simple images with a plain background look best.");

        let mut done: Option<(usize, bool)> = None;
        for (k, imp) in self.imports.iter_mut().enumerate() {
            ui.add_space(6.0);
            group(ui, |ui| {
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(vec2(170.0, 150.0), egui::Sense::hover());
                    ui.painter().rect_filled(rect, 8.0, Color32::from_rgb(28, 28, 30));
                    match &imp.art {
                        Some(art) => paint_art(ui.painter(), rect.shrink(10.0), art),
                        None => {
                            ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, "Nothing left —\ntry without\nbackground removal", egui::FontId::proportional(12.0), Color32::GRAY);
                        }
                    }
                    ui.vertical(|ui| {
                        // Wrap the option rows inside the card instead of widening the page.
                        ui.set_max_width(ui.available_width());
                        let mut rebuild = false;
                        ui.horizontal(|ui| {
                            ui.label("Name");
                            rebuild |= ui.add(egui::TextEdit::singleline(&mut imp.name).desired_width(180.0)).changed();
                        });
                        ui.horizontal(|ui| {
                            ui.label("Detail");
                            rebuild |= ui.add(egui::Slider::new(&mut imp.cells, 8..=96).suffix(" px")).changed();
                        });
                        ui.horizontal_wrapped(|ui| {
                            use pixelart::Orientation as O;
                            ui.label("Shape");
                            for (o, label) in [(O::Board, "Fill the board"), (O::Original, "Original"), (O::Landscape, "Landscape"), (O::Portrait, "Portrait"), (O::Square, "Square")] {
                                rebuild |= ui.selectable_value(&mut imp.orientation, o, label).changed();
                            }
                        });
                        if imp.orientation != pixelart::Orientation::Original {
                            ui.horizontal_wrapped(|ui| {
                                use pixelart::Fit as F;
                                ui.label("Fit");
                                if imp.orientation != pixelart::Orientation::Square {
                                    rebuild |= ui.selectable_value(&mut imp.fit, F::Rotate, "Turn the picture").changed();
                                }
                                rebuild |= ui.selectable_value(&mut imp.fit, F::Crop, "Crop the middle").changed();
                            });
                            if imp.orientation == pixelart::Orientation::Square && imp.fit == pixelart::Fit::Rotate {
                                imp.fit = pixelart::Fit::Crop;
                                rebuild = true;
                            }
                        }
                        rebuild |= ui.checkbox(&mut imp.remove_bg, "Remove plain background").changed();
                        if rebuild {
                            imp.rebuild();
                        }
                        if let Some(a) = &imp.art {
                            caption(ui, &format!("{} × {} pixels", a.w, a.h));
                        }
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            if ui.add_enabled(imp.art.is_some(), primary_button("Add to gallery")).clicked() {
                                done = Some((k, true));
                            }
                            if ui.button("Discard").clicked() {
                                done = Some((k, false));
                            }
                        });
                    });
                });
            });
        }
        if let Some((k, keep)) = done {
            let imp = self.imports.remove(k);
            if keep {
                if let Some(art) = &imp.art {
                    match save_art(art, &imp.name) {
                        Ok(path) => {
                            self.status = Some((format!("Added “{}”. It will appear on the widget shortly.", imp.name), GREEN));
                            let _ = path;
                            self.scan_arts();
                        }
                        Err(e) => self.status = Some((format!("Couldn't save: {e}"), RED)),
                    }
                }
            }
        }

        // ---- draw your own ----
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Draw your own").strong());
            if self.drawing.is_none() {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add(primary_button("New drawing")).clicked() {
                        self.drawing = Some(crate::editor::Drawing::new(16, 16));
                    }
                });
            }
        });
        if self.drawing.is_none() {
            caption(ui, "Paint pixel by pixel with a pen, eraser, fill and mirror. Click one of your arts below to edit it.");
        }
        let mut finished = None;
        if let Some(d) = &mut self.drawing {
            group(ui, |ui| {
                finished = Some(d.ui(ui));
            });
        }
        match finished {
            Some(crate::editor::Outcome::Save) => {
                let d = self.drawing.take().unwrap();
                if let Some(art) = d.to_art() {
                    let result = match &d.path {
                        Some(path) => pixelart::to_image(&art).save(path).map(|_| path.clone()).map_err(|e| e.to_string()),
                        None => save_art(&art, &d.name),
                    };
                    self.status = Some(match result {
                        Ok(_) => (format!("Saved “{}”. It will appear on the widget shortly.", d.name), GREEN),
                        Err(e) => (format!("Couldn't save: {e}"), RED),
                    });
                    self.scan_arts();
                }
            }
            Some(crate::editor::Outcome::Cancel) => self.drawing = None,
            _ => {}
        }

        ui.add_space(12.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("Your pixel art ({})", self.user_arts.len())).strong());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Open folder").clicked() {
                    let dir = widget::pixels_dir();
                    let _ = std::fs::create_dir_all(&dir);
                    let _ = std::process::Command::new("explorer").arg(&dir).spawn();
                }
                if ui.button("Refresh").clicked() {
                    self.scan_arts();
                }
            });
        });
        if self.user_arts.is_empty() {
            caption(ui, "None yet. Upload images above, or drop PNG/GIF/JPG files into the folder.");
        }
        let mut delete = None;
        let mut edit = None;
        ui.horizontal_wrapped(|ui| {
            for (k, ua) in self.user_arts.iter().enumerate() {
                ui.vertical(|ui| {
                    ui.set_width(96.0);
                    let (rect, resp) = ui.allocate_exact_size(vec2(96.0, 80.0), egui::Sense::click());
                    ui.painter().rect_filled(rect, 8.0, GROUP);
                    paint_art(ui.painter(), rect.shrink(8.0), &ua.art);
                    // The × is registered every frame (after the card, so it's on top);
                    // hovering the × must not hide it, or the click would fall through
                    // to the card and open the editor.
                    let x = egui::Rect::from_min_size(rect.right_top() + vec2(-22.0, 4.0), vec2(18.0, 18.0));
                    let xr = ui.interact(x, egui::Id::new(("del-art", k)), egui::Sense::click());
                    let over_card = ui.rect_contains_pointer(rect);
                    if over_card {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        ui.painter().circle_filled(x.center(), 9.0, if xr.hovered() { RED } else { Color32::from_gray(80) });
                        ui.painter().text(x.center(), egui::Align2::CENTER_CENTER, "×", egui::FontId::proportional(14.0), Color32::WHITE);
                    }
                    if xr.on_hover_text("Delete this image").clicked() {
                        delete = Some(k);
                    } else if resp.on_hover_text("Click to edit").clicked() {
                        edit = Some(k);
                    }
                    ui.add(egui::Label::new(RichText::new(&ua.art.name).small()).truncate());
                });
            }
        });
        if let Some(k) = edit {
            let ua = &self.user_arts[k];
            self.drawing = Some(crate::editor::Drawing::from_art(&ua.art, ua.path.clone()));
        }
        if let Some(k) = delete {
            let path = self.user_arts[k].path.clone();
            match std::fs::remove_file(&path) {
                Ok(()) => self.scan_arts(),
                Err(e) => self.status = Some((format!("Couldn't delete: {e}"), RED)),
            }
        }
        changed
    }

    fn general_tab(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        heading(ui, "General");
        let installed = install::running_installed() || install::installed_exe().exists();

        group(ui, |ui| {
            ui.label(RichText::new("Startup").strong());
            let exe = if installed { install::installed_exe() } else { std::env::current_exe().unwrap_or_default() };
            if ui.checkbox(&mut self.run_at_login, "Start Mac Widget when I sign in").changed() {
                if let Err(e) = platform::set_run_at_login(&exe, self.run_at_login) {
                    self.status = Some((e.to_string(), RED));
                }
            }
            caption(ui, "Your tiles come back at sign-in, where you left them.");
        });

        ui.add_space(8.0);
        group(ui, |ui| {
            ui.label(RichText::new("CPU temperature").strong());
            match &self.lhm {
                Some(lhm) => {
                    caption(ui, "Read from LibreHardwareMonitor. Set it to start hidden at sign-in (asks for admin once):");
                    if ui.button("Set up LibreHardwareMonitor autostart").clicked() {
                        self.status = Some(match install::setup_lhm(lhm) {
                            Ok(()) => ("LibreHardwareMonitor setup started.".into(), GREEN),
                            Err(e) => (e, RED),
                        });
                    }
                }
                None => {
                    caption(ui, "Install LibreHardwareMonitor to see the real CPU temperature (otherwise the thermal strip shows CPU load):");
                    ui.hyperlink_to("Get LibreHardwareMonitor", "https://github.com/LibreHardwareMonitor/LibreHardwareMonitor/releases");
                    if ui.small_button("Check again").clicked() {
                        self.lhm = install::find_lhm();
                    }
                }
            }
        });

        ui.add_space(8.0);
        group(ui, |ui| {
            ui.label(RichText::new("About").strong());
            ui.label(format!("Mac Widget {}", install::VERSION));
            ui.hyperlink_to("Releases & source on GitHub", format!("{}/releases", install::REPO_URL));
        });

        if installed {
            ui.add_space(8.0);
            group(ui, |ui| {
                ui.label(RichText::new("Uninstall").strong());
                caption(ui, "Removes the app, its Start Menu entry and sign-in entry. Your settings and pixel art are kept.");
                if !self.confirm_uninstall {
                    if ui.button("Uninstall Mac Widget…").clicked() {
                        self.confirm_uninstall = true;
                    }
                } else {
                    ui.horizontal(|ui| {
                        if ui.add(egui::Button::new(RichText::new("Uninstall now").color(Color32::WHITE)).fill(RED)).clicked() {
                            install::uninstall();
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                        if ui.button("Cancel").clicked() {
                            self.confirm_uninstall = false;
                        }
                    });
                }
            });
        }
    }

}

/// Saves pixel art as a PNG in the pixel-art folder under a unique, file-safe name.
fn save_art(art: &Art, name: &str) -> Result<PathBuf, String> {
    let dir = widget::pixels_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let mut base: String = name
        .chars()
        .map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' || c == '_' { c } else { '_' })
        .collect::<String>()
        .trim()
        .to_string();
    if base.is_empty() {
        base = "pixel-art".into();
    }
    let mut path = dir.join(format!("{base}.png"));
    let mut n = 2;
    while path.exists() {
        path = dir.join(format!("{base} {n}.png"));
        n += 1;
    }
    pixelart::to_image(art).save(&path).map_err(|e| e.to_string())?;
    Ok(path)
}

impl eframe::App for SettingsApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let now = ctx.input(|i| i.time);
        self.poll(now);
        ctx.request_repaint_after(std::time::Duration::from_secs(1));

        egui::SidePanel::left("nav")
            .resizable(false)
            .exact_width(180.0)
            .frame(egui::Frame::new().fill(Color32::from_rgb(24, 24, 26)).inner_margin(egui::Margin::symmetric(10, 6)))
            .show(ctx, |ui| self.nav(ui));

        if let Some((msg, col)) = self.status.clone() {
            egui::TopBottomPanel::bottom("status").show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.colored_label(col, msg);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("×").clicked() {
                            self.status = None;
                        }
                    });
                });
            });
        }

        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(PANEL).inner_margin(egui::Margin::symmetric(20, 12)))
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    let (changed, arrange) = match self.tab {
                        Tab::Components => self.components_tab(ui),
                        Tab::Library => (self.library_tab(ui, now), false),
                        Tab::Appearance => (self.appearance_tab(ui), false),
                        Tab::PixelArt => (self.pixel_tab(ui), false),
                        Tab::General => {
                            self.general_tab(ui, ctx);
                            (false, false)
                        }
                    };
                    if changed {
                        self.save(arrange);
                    }
                    ui.add_space(12.0);
                });
            });
    }
}

/// Example contents for library previews.
fn sample_data(section: Section) -> config::TileData {
    match section {
        Section::Todo => config::TileData {
            todos: vec![
                config::Todo { text: "Water the plants".into(), done: true },
                config::Todo { text: "Reply to emails".into(), done: false },
                config::Todo { text: "Back up photos".into(), done: false },
            ],
            ..Default::default()
        },
        Section::Notes => config::TileData { text: "Ideas for the weekend:\n- hike the ridge trail\n- try the new ramen place".into(), ..Default::default() },
        _ => config::TileData::default(),
    }
}
