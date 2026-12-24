//! Window placement in physical screen pixels via Win32.
//!
//! eframe's own position saving mixes up units once the egui zoom factor isn't
//! 1.0 (the widget drifted on every restart), so the widget saves and restores
//! its own anchor: the window's right edge and top, in physical pixels.

/// (left, top, right, bottom) of the window in physical pixels.
#[cfg(windows)]
pub fn rect(hwnd: isize) -> Option<(i32, i32, i32, i32)> {
    use windows_sys::Win32::Foundation::{HWND, RECT};
    use windows_sys::Win32::UI::WindowsAndMessaging::GetWindowRect;
    let mut r: RECT = unsafe { std::mem::zeroed() };
    (unsafe { GetWindowRect(hwnd as HWND, &mut r) } != 0).then_some((r.left, r.top, r.right, r.bottom))
}

/// Moves the window (size unchanged) so its right edge is at `right` and its top
/// at `top`, kept inside the primary screen.
#[cfg(windows)]
pub fn place_right_top(hwnd: isize, right: i32, top: i32) {
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetSystemMetrics, SetWindowPos, SM_CXSCREEN, SM_CYSCREEN, SWP_NOACTIVATE, SWP_NOSIZE,
        SWP_NOZORDER,
    };
    let Some((l, t, r, b)) = rect(hwnd) else { return };
    let (w, h) = (r - l, b - t);
    let (sw, sh) = unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
    let x = (right - w).clamp(0, (sw - w).max(0));
    let y = top.clamp(0, (sh - h).max(0));
    unsafe {
        SetWindowPos(hwnd as HWND, std::ptr::null_mut(), x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
    }
}

/// Default anchor: top-right corner of the primary screen with a small margin.
#[cfg(windows)]
pub fn default_anchor(pixels_per_point: f32) -> (i32, i32) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN};
    let margin = (24.0 * pixels_per_point).round() as i32;
    let sw = unsafe { GetSystemMetrics(SM_CXSCREEN) };
    (sw - margin, margin)
}

#[cfg(not(windows))]
pub fn rect(_hwnd: isize) -> Option<(i32, i32, i32, i32)> {
    None
}
#[cfg(not(windows))]
pub fn place_right_top(_hwnd: isize, _right: i32, _top: i32) {}
#[cfg(not(windows))]
pub fn default_anchor(_ppp: f32) -> (i32, i32) {
    (0, 0)
}
