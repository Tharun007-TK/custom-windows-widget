// No console window in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod canvas;
mod config;
mod editor;
mod gpu;
mod gallery;
mod icons;
mod install;
mod library;
mod metrics;
mod pixelart;
mod platform;
mod settings;
mod temps;
mod ui;
mod widget;
mod winpos;

/// Entry points:
/// - no arguments: run the widgets (installed copy), or show Setup (downloaded exe)
/// - `--widget`: the widget tiles (whichever exe this is)
/// - `--settings [components|library|appearance|pixels|general|draw] [image…]`: the Customize window
///   (image files start pixel-art uploads)
/// - `--setup`: the Setup window
/// - `--install`: install silently (start at login + Start Menu) and start
fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let arg = |i: usize| args.get(i).map(String::as_str);
    match arg(0) {
        Some("--widget") => widget::run(),
        Some("--settings") => settings::run(arg(1)),
        Some("--setup") => install::run_setup(),
        Some("--install") => {
            let opts = install::Options { start_at_login: true, shortcut: true };
            match install::install(&opts) {
                Ok(exe) => {
                    let _ = std::process::Command::new(&exe).current_dir(install::install_dir()).spawn();
                    Ok(())
                }
                Err(e) => {
                    eprintln!("{e}");
                    std::process::exit(1);
                }
            }
        }
        _ if install::running_installed() || std::env::var_os("MACWIDGET_PORTABLE").is_some() => {
            widget::run()
        }
        _ => install::run_setup(),
    }
}
