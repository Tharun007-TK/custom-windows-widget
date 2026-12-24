//! Windows-specific helpers. Each has a no-op fallback elsewhere so the crate
//! still type-checks off Windows.

use std::path::Path;
use std::process::Command;

/// Hidden console for helper commands (reg.exe, powershell).
#[cfg(windows)]
fn quiet(cmd: &mut Command) -> &mut Command {
    use std::os::windows::process::CommandExt;
    cmd.creation_flags(0x0800_0000) // CREATE_NO_WINDOW
}
#[cfg(not(windows))]
fn quiet(cmd: &mut Command) -> &mut Command {
    cmd
}

#[cfg(windows)]
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Native window handle of an eframe window.
pub fn hwnd_of(frame: &eframe::Frame) -> Option<isize> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let handle = frame.window_handle().ok()?;
    match handle.as_raw() {
        RawWindowHandle::Win32(w) => Some(w.hwnd.get()),
        _ => None,
    }
}

/// Keeps the widget visible when peeking at or showing the desktop:
/// excluded from Aero Peek, and owned by the desktop window (Progman) so
/// Win+D / Show desktop leaves it alone.
#[cfg(windows)]
pub fn pin_to_desktop(hwnd: isize) {
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_EXCLUDED_FROM_PEEK};
    use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowW, SetWindowLongPtrW, GWLP_HWNDPARENT};
    let class = wide("Progman");
    unsafe {
        let on: i32 = 1;
        DwmSetWindowAttribute(
            hwnd as HWND,
            DWMWA_EXCLUDED_FROM_PEEK as u32,
            &on as *const i32 as *const core::ffi::c_void,
            std::mem::size_of::<i32>() as u32,
        );
        let progman = FindWindowW(class.as_ptr(), std::ptr::null());
        if !progman.is_null() {
            SetWindowLongPtrW(hwnd as HWND, GWLP_HWNDPARENT, progman as isize);
        }
    }
}
#[cfg(not(windows))]
pub fn pin_to_desktop(_hwnd: isize) {}

/// Per-pixel transparency through DWM (what winit does for its first window;
/// extra egui windows on Windows come out with a black background without it).
#[cfg(windows)]
pub fn make_transparent(hwnd: isize) {
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::Graphics::Dwm::{DwmEnableBlurBehindWindow, DWM_BB_BLURREGION, DWM_BB_ENABLE, DWM_BLURBEHIND};
    use windows_sys::Win32::Graphics::Gdi::{CreateRectRgn, DeleteObject};
    unsafe {
        let region = CreateRectRgn(0, 0, -1, -1); // empty: no actual blur, just alpha
        let bb = DWM_BLURBEHIND { dwFlags: DWM_BB_ENABLE | DWM_BB_BLURREGION, fEnable: 1, hRgnBlur: region, fTransitionOnMaximized: 0 };
        DwmEnableBlurBehindWindow(hwnd as HWND, &bb);
        DeleteObject(region);
    }
}
#[cfg(not(windows))]
pub fn make_transparent(_hwnd: isize) {}

/// True when the active window completely covers `own`, so animating it would
/// only burn CPU for frames nobody can see.
#[cfg(windows)]
pub fn is_covered(own: isize) -> bool {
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
pub fn is_covered(_own: isize) -> bool {
    false
}

/// Mouse position in physical screen pixels.
#[cfg(windows)]
pub fn cursor_pos() -> Option<(i32, i32)> {
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos;
    let mut p = POINT { x: 0, y: 0 };
    (unsafe { GetCursorPos(&mut p) } != 0).then_some((p.x, p.y))
}
#[cfg(not(windows))]
pub fn cursor_pos() -> Option<(i32, i32)> {
    None
}

#[cfg(windows)]
pub fn find_window(title: &str) -> Option<isize> {
    use windows_sys::Win32::UI::WindowsAndMessaging::FindWindowW;
    let t = wide(title);
    let h = unsafe { FindWindowW(std::ptr::null(), t.as_ptr()) };
    (!h.is_null()).then_some(h as isize)
}
#[cfg(not(windows))]
pub fn find_window(_title: &str) -> Option<isize> {
    None
}

#[cfg(windows)]
pub fn focus_window(hwnd: isize) {
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::UI::WindowsAndMessaging::{SetForegroundWindow, ShowWindow, SW_RESTORE};
    unsafe {
        ShowWindow(hwnd as HWND, SW_RESTORE);
        SetForegroundWindow(hwnd as HWND);
    }
}
#[cfg(not(windows))]
pub fn focus_window(_hwnd: isize) {}

/// Asks a window to close itself (so it can save its state).
#[cfg(windows)]
pub fn close_window(hwnd: isize) {
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_CLOSE};
    unsafe {
        PostMessageW(hwnd as HWND, WM_CLOSE, 0, 0);
    }
}
#[cfg(not(windows))]
pub fn close_window(_hwnd: isize) {}

// ---- start at login ---------------------------------------------------------

const RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_VALUE: &str = "MacWidget";

pub fn run_at_login_enabled() -> bool {
    quiet(Command::new("reg").args(["query", RUN_KEY, "/v", RUN_VALUE]))
        .output()
        .is_ok_and(|o| o.status.success())
}

pub fn set_run_at_login(exe: &Path, enabled: bool) -> std::io::Result<()> {
    let status = if enabled {
        let data = format!("\"{}\"", exe.display());
        quiet(Command::new("reg").args(["add", RUN_KEY, "/v", RUN_VALUE, "/t", "REG_SZ", "/d", &data, "/f"])).status()?
    } else {
        quiet(Command::new("reg").args(["delete", RUN_KEY, "/v", RUN_VALUE, "/f"])).status()?
    };
    if status.success() || !enabled {
        Ok(())
    } else {
        Err(std::io::Error::other("reg.exe failed"))
    }
}

// ---- Start Menu shortcut ----------------------------------------------------

pub fn start_menu_shortcut() -> Option<std::path::PathBuf> {
    let appdata = std::env::var_os("APPDATA")?;
    Some(std::path::PathBuf::from(appdata).join(r"Microsoft\Windows\Start Menu\Programs\Mac Widget.lnk"))
}

pub fn create_shortcut(exe: &Path) -> std::io::Result<()> {
    let lnk = start_menu_shortcut().ok_or_else(|| std::io::Error::other("no APPDATA"))?;
    let q = |p: &Path| p.display().to_string().replace('\'', "''");
    let dir = exe.parent().unwrap_or(exe);
    let script = format!(
        "$s=(New-Object -ComObject WScript.Shell).CreateShortcut('{}');$s.TargetPath='{}';$s.WorkingDirectory='{}';$s.Description='macOS-style desktop widget';$s.Save()",
        q(&lnk),
        q(exe),
        q(dir)
    );
    let status = quiet(Command::new("powershell").args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &script])).status()?;
    if status.success() { Ok(()) } else { Err(std::io::Error::other("could not create shortcut")) }
}

// ---- elevation --------------------------------------------------------------

/// Runs a program elevated (UAC prompt). Returns false if it couldn't start or the user declined.
#[cfg(windows)]
pub fn run_elevated(program: &str, args: &str) -> bool {
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    let (verb, file, params) = (wide("runas"), wide(program), wide(args));
    let r = unsafe {
        ShellExecuteW(std::ptr::null_mut(), verb.as_ptr(), file.as_ptr(), params.as_ptr(), std::ptr::null(), SW_SHOWNORMAL)
    };
    r as isize > 32
}
#[cfg(not(windows))]
pub fn run_elevated(_program: &str, _args: &str) -> bool {
    false
}

/// Starts this exe again with `args`, detached.
pub fn spawn_self(args: &[&str]) -> std::io::Result<()> {
    let exe = std::env::current_exe()?;
    Command::new(exe).args(args).spawn().map(|_| ())
}

/// True while the left mouse button is held (e.g. the user is still dragging a tile).
#[cfg(windows)]
pub fn mouse_down() -> bool {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON};
    unsafe { (GetAsyncKeyState(VK_LBUTTON as i32) as u16 & 0x8000) != 0 }
}
#[cfg(not(windows))]
pub fn mouse_down() -> bool {
    false
}
