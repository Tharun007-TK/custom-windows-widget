// No console window in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod gallery;
mod icons;
mod metrics;
mod pixelart;
mod temps;
mod ui;
mod winpos;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use chrono::{Local, Timelike};
use eframe::egui;
use metrics::Snapshot;

const APP_NAME: &str = "MacWidget";

fn main() -> eframe::Result {
    let (rgba, side) = icons::app_icon_rgba(4);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(APP_NAME)
            .with_app_id(APP_NAME)
            .with_icon(egui::IconData { rgba, width: side, height: side })
            .with_inner_size([ui::WIDTH, ui::HEIGHT])
            .with_position(default_position())
            .with_decorations(false)
            .with_transparent(true)
            .with_resizable(false)
            .with_taskbar(false)
            .with_window_level(egui::WindowLevel::AlwaysOnBottom),
        // Position is saved by the widget itself (see winpos.rs); eframe's copy drifts with zoom.
        persist_window: false,
        ..Default::default()
    };

    eframe::run_native(
        APP_NAME,
        options,
        Box::new(|cc| Ok(Box::new(WidgetApp::new(cc)))),
    )
}

/// Rough top-right spot for the very first frame; the exact anchor is applied right after.
fn default_position() -> [f32; 2] {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN};
        let screen_w = unsafe { GetSystemMetrics(SM_CXSCREEN) };
        if screen_w > 0 {
            return [screen_w as f32 - ui::WIDTH - 24.0, 24.0];
        }
    }
    [24.0, 24.0]
}

struct WidgetApp {
    shared: Arc<Mutex<Snapshot>>,
    gallery: gallery::Gallery,
    locked: bool,
    /// egui time (seconds) when the intro animation last started.
    intro_started: f64,
    /// One-time window setup (size, desktop pinning) done on the first frame.
    window_ready: bool,
    /// Our native window handle, once known (Windows only).
    hwnd: Option<isize>,
    /// Whole-widget scale (1.0 = original design size).
    scale: f32,
    /// Set when the scale changed and the window must be resized to match.
    resize_pending: bool,
    /// Saved (right edge, top) in physical pixels.
    anchor: Option<(i32, i32)>,
    /// Anchor to apply once the window has reached its new size, with a deadline.
    pending_anchor: Option<(i32, i32, f64)>,
}

/// Size choices offered in the right-click menu.
const SIZES: [(&str, f32); 3] = [("Compact (70%)", 0.7), ("Small (80%)", 0.8), ("Regular (100%)", 1.0)];
const DEFAULT_SCALE: f32 = 0.8;

impl WidgetApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        ui::install_fonts(&cc.egui_ctx);
        cc.egui_ctx.set_visuals(egui::Visuals::dark());

        let locked = cc
            .storage
            .and_then(|s| s.get_string("locked"))
            .is_some_and(|v| v == "true");
        let scale = cc
            .storage
            .and_then(|s| s.get_string("scale"))
            .and_then(|v| v.parse::<f32>().ok())
            .filter(|v| SIZES.iter().any(|(_, s)| (s - v).abs() < 0.01))
            .unwrap_or(DEFAULT_SCALE);
        cc.egui_ctx.set_zoom_factor(scale);
        let anchor = cc.storage.and_then(|s| s.get_string("anchor")).and_then(|v| {
            let (r, t) = v.split_once(',')?;
            Some((r.trim().parse().ok()?, t.trim().parse().ok()?))
        });
        let now = cc.egui_ctx.input(|i| i.time);

        Self {
            shared: metrics::spawn_sampler(cc.egui_ctx.clone()),
            gallery: gallery::Gallery::new(now, pixels_dir()),
            locked,
            intro_started: now,
            window_ready: false,
            hwnd: None,
            scale,
            resize_pending: true,
            anchor,
            pending_anchor: None,
        }
    }

    /// Zooms every card (text, shapes, pixel art) together and resizes the window to fit.
    fn apply_scale(&self, ctx: &egui::Context) {
        ctx.set_zoom_factor(self.scale);
        // Viewport commands are in egui points, which already include the zoom.
        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(ui::WIDTH, ui::HEIGHT)));
    }

    /// Current (right edge, top) in physical pixels.
    fn current_anchor(&self) -> Option<(i32, i32)> {
        let (_, t, r, _) = winpos::rect(self.hwnd?)?;
        Some((r, t))
    }

    /// Places the window at its anchor once the resize has landed (or after 1 s).
    fn settle_anchor(&mut self, ctx: &egui::Context, now: f64) {
        let (Some(hwnd), Some((right, top, deadline))) = (self.hwnd, self.pending_anchor) else { return };
        let ppp = ctx.native_pixels_per_point().unwrap_or(1.0);
        let expected_w = (ui::WIDTH * self.scale * ppp).round() as i32;
        let resized = winpos::rect(hwnd).is_some_and(|(l, _, r, _)| (r - l - expected_w).abs() <= 2);
        if resized || now > deadline {
            winpos::place_right_top(hwnd, right, top);
            self.pending_anchor = None;
        } else {
            ctx.request_repaint_after(Duration::from_millis(16));
        }
    }
    fn menu(&mut self, ui: &mut egui::Ui) {
        let now = ui.input(|i| i.time);
        if ui.button("Next pixel art").clicked() {
            self.gallery.next(now);
            ui.close_menu();
        }
        if ui.button("Open pixel art folder").clicked() {
            let dir = pixels_dir();
            let _ = std::fs::create_dir_all(&dir);
            let _ = std::process::Command::new("explorer").arg(&dir).spawn();
            ui.close_menu();
        }
        if ui.button("Replay animation").clicked() {
            self.intro_started = now;
            ui.close_menu();
        }
        ui.menu_button("Size", |ui| {
            for (label, s) in SIZES {
                if ui.radio((self.scale - s).abs() < 0.01, label).clicked() {
                    self.scale = s;
                    self.resize_pending = true;
                    // Keep the top-right corner where it is while the size changes.
                    let now = ui.input(|i| i.time);
                    self.pending_anchor = self.current_anchor().map(|(r, t)| (r, t, now + 1.0));
                    ui.close_menu();
                }
            }
        });
        ui.checkbox(&mut self.locked, "Lock position");
        ui.separator();
        if ui.button("Quit widget").clicked() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}

/// Folder the user drops their own pixel art into: `pixels` next to the exe.
fn pixels_dir() -> std::path::PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("pixels")))
        .unwrap_or_else(|| "pixels".into())
}

/// Keeps the widget visible when peeking at or showing the desktop:
/// - excluded from Aero Peek (hovering the taskbar's show-desktop corner);
/// - owned by the desktop window (Progman), so Win+D / Show desktop leaves it alone.
#[cfg(windows)]
fn pin_to_desktop(frame: &eframe::Frame) -> Option<isize> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_EXCLUDED_FROM_PEEK};
    use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowW, SetWindowLongPtrW, GWLP_HWNDPARENT};

    let handle = frame.window_handle().ok()?;
    let RawWindowHandle::Win32(win) = handle.as_raw() else { return None };
    let hwnd = win.hwnd.get() as HWND;
    let class: Vec<u16> = "Progman\0".encode_utf16().collect();
    unsafe {
        let on: i32 = 1;
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_EXCLUDED_FROM_PEEK as u32,
            &on as *const i32 as *const core::ffi::c_void,
            std::mem::size_of::<i32>() as u32,
        );
        let progman = FindWindowW(class.as_ptr(), std::ptr::null());
        if !progman.is_null() {
            SetWindowLongPtrW(hwnd, GWLP_HWNDPARENT, progman as isize);
        }
    }
    Some(hwnd as isize)
}

#[cfg(not(windows))]
fn pin_to_desktop(_frame: &eframe::Frame) -> Option<isize> {
    None
}

/// True when the active window completely covers the widget, so animating it
/// would only burn CPU for frames nobody can see.
#[cfg(windows)]
fn is_covered(own: isize) -> bool {
    use windows_sys::Win32::Foundation::{HWND, RECT};
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetClassNameW, GetForegroundWindow, GetWindowRect, IsIconic};

    unsafe {
        let fg = GetForegroundWindow();
        if fg.is_null() || fg as isize == own || IsIconic(fg) != 0 {
            return false;
        }
        let mut buf = [0u16; 32];
        let n = GetClassNameW(fg, buf.as_mut_ptr(), buf.len() as i32).max(0) as usize;
        let class = String::from_utf16_lossy(&buf[..n]);
        if class == "Progman" || class == "WorkerW" || class == "Shell_TrayWnd" {
            return false; // the desktop or taskbar is active
        }
        let (mut a, mut b): (RECT, RECT) = (std::mem::zeroed(), std::mem::zeroed());
        if GetWindowRect(fg, &mut a) == 0 || GetWindowRect(own as HWND, &mut b) == 0 {
            return false;
        }
        a.left <= b.left && a.top <= b.top && a.right >= b.right && a.bottom >= b.bottom
    }
}

#[cfg(not(windows))]
fn is_covered(_own: isize) -> bool {
    false
}

impl eframe::App for WidgetApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0; 4] // fully transparent window background
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        storage.set_string("locked", self.locked.to_string());
        storage.set_string("scale", self.scale.to_string());
        if self.pending_anchor.is_none() {
            if let Some((r, t)) = self.current_anchor() {
                storage.set_string("anchor", format!("{r},{t}"));
            }
        }
    }

    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        if !self.window_ready {
            // The saved window size predates newer cards; always use the current layout.

            self.hwnd = if std::env::var_os("MACWIDGET_NO_PIN").is_some() { None } else { pin_to_desktop(frame) };
            self.window_ready = true;
            let ppp = ctx.native_pixels_per_point().unwrap_or(1.0);
            let (r, t) = self.anchor.unwrap_or_else(|| winpos::default_anchor(ppp));
            self.pending_anchor = Some((r, t, ctx.input(|i| i.time) + 1.0));
        }
        if self.resize_pending {
            self.apply_scale(ctx);
            self.resize_pending = false;
        }
        self.settle_anchor(ctx, ctx.input(|i| i.time));

        let snap = self.shared.lock().map(|s| s.clone()).unwrap_or_default();
        let now = Local::now();
        let now_t = ctx.input(|i| i.time);
        let intro_t = (now_t - self.intro_started) as f32;
        self.gallery.update(now_t);

        // Gauges update once a second. (Gliding between samples looked nice but kept
        // the GPU drawing at full frame rate for half of every second: ~12% CPU.)
        let smoothed = ui::Smoothed {
            cpu: snap.cpu / 100.0,
            mem: snap.mem_frac(),
            disk: snap.disk_frac(),
        };

        egui::CentralPanel::default()
            .frame(egui::Frame::default())
            .show(ctx, |ui| {
                let rect = ui.max_rect();
                let resp = ui.interact(rect, ui.id().with("bg"), egui::Sense::click_and_drag());
                if !self.locked && resp.drag_started_by(egui::PointerButton::Primary) {
                    ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                }

                // Pixel-art stage sits on top of the background so it gets hover and clicks.
                let stage = ui::pixel_stage(rect);
                let stage_resp = ui.interact(stage, ui.id().with("pixels"), egui::Sense::click());
                let hovered = stage_resp.hovered();
                if hovered {
                    ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if stage_resp.clicked() {
                    let at = stage_resp.interact_pointer_pos().unwrap_or(stage.center());
                    self.gallery.click(now_t, at);
                }
                let input = ui::PixelInput {
                    now: now_t,
                    hover: if hovered { ctx.pointer_hover_pos() } else { None },
                    hover_k: ctx.animate_bool_with_time(egui::Id::new("pixel-hover"), hovered, 0.25),
                    hovered,
                };

                ui::draw(ui.painter(), rect, &snap, now, intro_t, &smoothed, &self.gallery, &input);

                resp.context_menu(|ui| self.menu(ui));
                stage_resp.context_menu(|ui| self.menu(ui));
            });

        if intro_t < ui::INTRO_LENGTH {
            ctx.request_repaint(); // animate every frame during the intro only
        } else {
            // Wake for the next clock second or the next pixel-art frame, whichever is sooner.
            let ms_left = 1000 - (now.nanosecond() / 1_000_000).min(999);
            let clock = Duration::from_millis(ms_left as u64 + 5);
            // MACWIDGET_ALWAYS_ANIMATE keeps animating while covered (used to record the README GIF).
            let covered = std::env::var_os("MACWIDGET_ALWAYS_ANIMATE").is_none() && self.hwnd.is_some_and(is_covered);
            if covered {
                ctx.request_repaint_after(clock); // art time still advances; just not drawn
            } else {
                let art = Duration::from_secs_f64(self.gallery.repaint_in(now_t));
                ctx.request_repaint_after(clock.min(art));
            }
        }
    }
}

