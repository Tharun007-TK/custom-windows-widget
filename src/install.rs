//! Self-install: the release exe installs itself for the current user (no admin),
//! with a small setup window. Also LibreHardwareMonitor autostart and uninstall.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use eframe::egui;

use crate::{icons, platform, settings, widget};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const REPO_URL: &str = "https://github.com/Tharun007-TK/custom-windows-widget";
const SETUP_LHM_PS1: &str = include_str!("../setup-lhm.ps1");

pub fn install_dir() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("Programs")
        .join("MacWidget")
}

pub fn installed_exe() -> PathBuf {
    install_dir().join("MacWidget.exe")
}

fn same_path(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => a.to_string_lossy().eq_ignore_ascii_case(&b.to_string_lossy()),
    }
}

/// True when this process is the installed copy.
pub fn running_installed() -> bool {
    std::env::current_exe().is_ok_and(|exe| same_path(&exe, &installed_exe()))
}

/// Closes every running widget and the settings window, waiting up to `wait` for them to exit.
fn close_running(wait: Duration) {
    let titles = [widget::ROOT_TITLE, settings::TITLE];
    for t in &titles {
        if let Some(h) = platform::find_window(t) {
            platform::close_window(h);
        }
    }
    let start = Instant::now();
    while start.elapsed() < wait && titles.iter().any(|t| platform::find_window(t).is_some()) {
        std::thread::sleep(Duration::from_millis(100));
    }
}

pub struct Options {
    pub start_at_login: bool,
    pub shortcut: bool,
}

/// Copies this exe into place and registers it. Returns the installed exe path.
pub fn install(opts: &Options) -> Result<PathBuf, String> {
    let src = std::env::current_exe().map_err(|e| e.to_string())?;
    let dst = installed_exe();
    std::fs::create_dir_all(install_dir()).map_err(|e| format!("Couldn't create {}: {e}", install_dir().display()))?;
    std::fs::create_dir_all(widget_pixels_dir()).ok();

    if !same_path(&src, &dst) {
        close_running(Duration::from_secs(4));
        let mut last_err = None;
        for _ in 0..20 {
            match std::fs::copy(&src, &dst) {
                Ok(_) => {
                    last_err = None;
                    break;
                }
                Err(e) => {
                    last_err = Some(e);
                    std::thread::sleep(Duration::from_millis(250));
                }
            }
        }
        if let Some(e) = last_err {
            return Err(format!("Couldn't replace the installed copy (is Mac Widget still running?): {e}"));
        }
    }
    platform::set_run_at_login(&dst, opts.start_at_login).map_err(|e| format!("Start at login: {e}"))?;
    if opts.shortcut {
        platform::create_shortcut(&dst).map_err(|e| format!("Start Menu shortcut: {e}"))?;
    }
    Ok(dst)
}

fn widget_pixels_dir() -> PathBuf {
    install_dir().join("pixels")
}

/// Removes the exe, its startup entry and its shortcut. Settings and pixel art are kept.
pub fn uninstall() {
    close_running(Duration::from_secs(3));
    let _ = platform::set_run_at_login(&installed_exe(), false);
    if let Some(lnk) = platform::start_menu_shortcut() {
        let _ = std::fs::remove_file(lnk);
    }
    // This exe can't delete itself while running: a hidden cmd does it a moment after we exit.
    let exe = installed_exe();
    let script = format!(
        "ping -n 3 127.0.0.1 >nul & del /f /q \"{}\" & rmdir \"{}\"",
        exe.display(),
        install_dir().display()
    );
    let mut cmd = std::process::Command::new("cmd");
    cmd.args(["/c", &script]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let _ = cmd.spawn();
}

// ---- LibreHardwareMonitor (CPU temperature) --------------------------------

pub fn find_lhm() -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        let pkgs = PathBuf::from(local).join(r"Microsoft\WinGet\Packages");
        if let Ok(rd) = std::fs::read_dir(pkgs) {
            for e in rd.flatten() {
                if e.file_name().to_string_lossy().starts_with("LibreHardwareMonitor") {
                    candidates.push(e.path().join("LibreHardwareMonitor.exe"));
                }
            }
        }
    }
    for var in ["ProgramFiles", "ProgramFiles(x86)"] {
        if let Some(pf) = std::env::var_os(var) {
            candidates.push(PathBuf::from(pf).join(r"LibreHardwareMonitor\LibreHardwareMonitor.exe"));
        }
    }
    candidates.into_iter().find(|p| p.exists())
}

/// Makes LibreHardwareMonitor start hidden at login with admin rights (one UAC prompt).
pub fn setup_lhm(lhm: &Path) -> Result<(), String> {
    let script = std::env::temp_dir().join("macwidget-setup-lhm.ps1");
    std::fs::write(&script, SETUP_LHM_PS1).map_err(|e| e.to_string())?;
    let user = format!(
        "{}\\{}",
        std::env::var("USERDOMAIN").unwrap_or_default(),
        std::env::var("USERNAME").unwrap_or_default()
    );
    let args = format!(
        "-NoProfile -ExecutionPolicy Bypass -File \"{}\" -LhmExe \"{}\" -UserName \"{}\"",
        script.display(),
        lhm.display(),
        user
    );
    if platform::run_elevated("powershell", &args) {
        Ok(())
    } else {
        Err("Setup was cancelled.".into())
    }
}

// ---- setup window -------------------------------------------------------------

pub fn run_setup() -> eframe::Result {
    let (rgba, side) = icons::app_icon_rgba(4);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Mac Widget Setup")
            .with_app_id("MacWidget")
            .with_icon(egui::IconData { rgba, width: side, height: side })
            .with_inner_size([460.0, 330.0])
            .with_resizable(false),
        ..Default::default()
    };
    eframe::run_native(
        "Mac Widget Setup",
        options,
        Box::new(|cc| {
            settings::apply_theme(&cc.egui_ctx);
            Ok(Box::new(Setup {
                opts: Options { start_at_login: true, shortcut: true },
                existing: installed_version_present(),
                error: None,
            }))
        }),
    )
}

fn installed_version_present() -> bool {
    installed_exe().exists()
}

struct Setup {
    opts: Options,
    existing: bool,
    error: Option<String>,
}

impl eframe::App for Setup {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                let (rect, _) = ui.allocate_exact_size(egui::vec2(48.0, 48.0), egui::Sense::hover());
                let canvas = crate::canvas::Canvas::new(ui.painter().clone(), egui::Pos2::ZERO, 1.0);
                icons::paint_app_icon(&canvas, rect);
                ui.add_space(8.0);
                ui.vertical(|ui| {
                    ui.label(egui::RichText::new("Mac Widget").size(22.0).strong());
                    ui.label(egui::RichText::new(format!("Version {VERSION}")).weak());
                });
            });
            ui.add_space(12.0);
            ui.label("A macOS-style desktop widget: clock, calendar, CPU, memory, disk, telemetry, thermal strip and animated pixel art.");
            ui.add_space(14.0);
            settings::group(ui, |ui| {
                ui.checkbox(&mut self.opts.start_at_login, "Start when I sign in to Windows");
                ui.checkbox(&mut self.opts.shortcut, "Add to the Start Menu");
            });
            ui.add_space(6.0);
            ui.label(
                egui::RichText::new(format!("Installs for you only (no admin) to {}", install_dir().display()))
                    .small()
                    .weak(),
            );
            if let Some(e) = &self.error {
                ui.add_space(6.0);
                ui.colored_label(egui::Color32::from_rgb(255, 69, 58), e);
            }
            ui.with_layout(egui::Layout::bottom_up(egui::Align::Max), |ui| {
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let label = if self.existing { "Update & start" } else { "Install & start" };
                        if ui.add(settings::primary_button(label)).clicked() {
                            match install(&self.opts) {
                                Ok(exe) => {
                                    let _ = std::process::Command::new(&exe).current_dir(install_dir()).spawn();
                                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                                }
                                Err(e) => self.error = Some(e),
                            }
                        }
                        if ui.button("Run without installing").clicked() {
                            let _ = platform::spawn_self(&["--widget"]);
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                    });
                });
            });
        });
    }
}
