//! Window placement in physical screen pixels via Win32.
//!
//! eframe's own positions are in points and drift with rounding once the DPI
//! scale isn't 1.0, so tiles are placed and remembered in physical pixels.

/// (left, top, right, bottom) of the window in physical pixels.
#[cfg(windows)]
pub fn rect(hwnd: isize) -> Option<(i32, i32, i32, i32)> {
    use windows_sys::Win32::Foundation::{HWND, RECT};
    use windows_sys::Win32::UI::WindowsAndMessaging::GetWindowRect;
    let mut r: RECT = unsafe { std::mem::zeroed() };
    (unsafe { GetWindowRect(hwnd as HWND, &mut r) } != 0).then_some((r.left, r.top, r.right, r.bottom))
}

/// Moves the window (size unchanged) so its top-left is at (x, y).
#[cfg(windows)]
pub fn place(hwnd: isize, x: i32, y: i32) {
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::UI::WindowsAndMessaging::{SetWindowPos, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER};
    unsafe {
        SetWindowPos(hwnd as HWND, std::ptr::null_mut(), x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
    }
}

/// Resizes the window (top-left unchanged) to exactly w×h physical pixels.
#[cfg(windows)]
pub fn resize(hwnd: isize, w: i32, h: i32) {
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::UI::WindowsAndMessaging::{SetWindowPos, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOZORDER};
    unsafe {
        SetWindowPos(hwnd as HWND, std::ptr::null_mut(), 0, 0, w, h, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE);
    }
}

/// Moves and resizes the window in one step (physical pixels).
#[cfg(windows)]
pub fn set_rect(hwnd: isize, x: i32, y: i32, w: i32, h: i32) {
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::UI::WindowsAndMessaging::{SetWindowPos, SWP_NOACTIVATE, SWP_NOZORDER};
    unsafe {
        SetWindowPos(hwnd as HWND, std::ptr::null_mut(), x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
    }
}

/// The desktop area not covered by the taskbar: (left, top, right, bottom).
#[cfg(windows)]
pub fn work_area() -> (i32, i32, i32, i32) {
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetSystemMetrics, SystemParametersInfoW, SM_CXSCREEN, SM_CYSCREEN, SPI_GETWORKAREA,
    };
    let mut r: RECT = unsafe { std::mem::zeroed() };
    let ok = unsafe { SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut r as *mut RECT as *mut core::ffi::c_void, 0) } != 0;
    if ok && r.right > r.left {
        (r.left, r.top, r.right, r.bottom)
    } else {
        unsafe { (0, 0, GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) }
    }
}

#[cfg(not(windows))]
pub fn rect(_hwnd: isize) -> Option<(i32, i32, i32, i32)> {
    None
}
#[cfg(not(windows))]
pub fn place(_hwnd: isize, _x: i32, _y: i32) {}
#[cfg(not(windows))]
pub fn set_rect(_hwnd: isize, _x: i32, _y: i32, _w: i32, _h: i32) {}
#[cfg(not(windows))]
pub fn resize(_hwnd: isize, _w: i32, _h: i32) {}
#[cfg(not(windows))]
pub fn work_area() -> (i32, i32, i32, i32) {
    (0, 0, 1920, 1080)
}

/// Pulls a dropped tile flush against nearby tiles: edges within `reach` pixels
/// either touch (side by side) or line up (same left/right/top/bottom).
/// `me` and `others` are (left, top, right, bottom). Returns the new top-left.
pub fn snap(me: (i32, i32, i32, i32), others: &[(i32, i32, i32, i32)], reach: i32) -> (i32, i32) {
    let (l, t, r, b) = me;
    let near = |a0: i32, a1: i32, b0: i32, b1: i32| a0 < b1 + reach && b0 < a1 + reach;
    let mut best_x: Option<i32> = None;
    let mut best_y: Option<i32> = None;
    let consider = |best: &mut Option<i32>, d: i32| {
        if d.abs() <= reach && best.is_none_or(|b| d.abs() < b.abs()) {
            *best = Some(d);
        }
    };
    for &(ol, ot, or, ob) in others {
        if near(t, b, ot, ob) {
            consider(&mut best_x, or - l); // my left to its right
            consider(&mut best_x, ol - r); // my right to its left
            consider(&mut best_x, ol - l); // lefts aligned
            consider(&mut best_x, or - r); // rights aligned
        }
        if near(l, r, ol, or) {
            consider(&mut best_y, ob - t); // my top to its bottom
            consider(&mut best_y, ot - b); // my bottom to its top
            consider(&mut best_y, ot - t); // tops aligned
            consider(&mut best_y, ob - b); // bottoms aligned
        }
    }
    (l + best_x.unwrap_or(0), t + best_y.unwrap_or(0))
}

#[cfg(test)]
mod tests {
    use super::snap;

    #[test]
    fn snaps_beside_a_neighbour() {
        // 100×100 tile dropped 7 px right of a neighbour's right edge, 5 px lower.
        let other = (0, 0, 100, 100);
        assert_eq!(snap((107, 5, 207, 105), &[other], 18), (100, 0));
    }

    #[test]
    fn snaps_below_and_aligns_left() {
        let other = (50, 50, 150, 150);
        assert_eq!(snap((60, 162, 160, 262), &[other], 18), (50, 150));
    }

    #[test]
    fn leaves_far_tiles_alone() {
        let other = (0, 0, 100, 100);
        assert_eq!(snap((300, 300, 400, 400), &[other], 18), (300, 300));
    }
}
