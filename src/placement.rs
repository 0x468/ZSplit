// Windows virtual desktop coordinates can be negative. Keep the title bar
// reachable when the minimum window size exceeds the monitor work area.
fn center(start: i32, end: i32, extent: i32) -> i32 {
    start + (end - start - extent).max(0) / 2
}

#[cfg(windows)]
pub fn place(ui: &cpui::Ui<'_>, install: bool) -> bool {
    use cpui::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::{
        Foundation::{POINT, RECT},
        Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint},
        UI::WindowsAndMessaging::{
            GWL_STYLE, GetCursorPos, GetWindowLongW, GetWindowRect, SWP_FRAMECHANGED,
            SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SetWindowLongW, SetWindowPos,
            WS_MAXIMIZEBOX,
        },
    };
    let Ok(handle) = ui.window_handle() else {
        return false;
    };
    let RawWindowHandle::Win32(win) = handle.as_raw() else {
        return false;
    };
    let hwnd = win.hwnd.get() as *mut std::ffi::c_void;
    let mut cursor = POINT::default();
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: the current UI thread owns the borrowed live HWND. All output
    // buffers are local and correctly sized. No handles survive this call.
    unsafe {
        if install
            && windows_sys::Win32::UI::Shell::SetWindowSubclass(hwnd, Some(fixed_window), 1, 0) == 0
        {
            return false;
        }
        // winit tracks the maximize button separately from border resizing.
        let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
        if style & WS_MAXIMIZEBOX != 0 {
            SetWindowLongW(hwnd, GWL_STYLE, (style & !WS_MAXIMIZEBOX) as i32);
            SetWindowPos(
                hwnd,
                std::ptr::null_mut(),
                0,
                0,
                0,
                0,
                SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOZORDER,
            );
        }
        if GetCursorPos(&mut cursor) == 0 {
            return false;
        }
        let monitor = MonitorFromPoint(cursor, MONITOR_DEFAULTTONEAREST);
        if monitor.is_null() || GetMonitorInfoW(monitor, &mut info) == 0 {
            return false;
        }
        let work = info.rcWork;
        // Moving across DPI boundaries can resize the frame synchronously.
        // Re-read its actual outer dimensions once, without forcing a size.
        for _ in 0..2 {
            let mut frame = RECT::default();
            if GetWindowRect(hwnd, &mut frame) == 0 {
                return false;
            }
            let x = center(work.left, work.right, frame.right - frame.left);
            let y = center(work.top, work.bottom, frame.bottom - frame.top);
            if (x, y) == (frame.left, frame.top) {
                break;
            }
            if SetWindowPos(
                hwnd,
                std::ptr::null_mut(),
                x,
                y,
                0,
                0,
                SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
            ) == 0
            {
                break;
            }
        }
    }
    true
}
#[test]
fn monitor_coordinates() {
    assert_eq!(center(-1920, 0, 640), -1280);
    assert_eq!(center(1920, 4480, 960), 2720);
    assert_eq!(center(40, 1080, 680), 220);
    assert_eq!(center(-768, -40, 900), -768);
}

// winit can rewrite GWL_STYLE after showing the window. Keep its other flags
// intact, including WS_MINIMIZEBOX and the ability to restore from minimized.
#[cfg(windows)]
unsafe extern "system" fn fixed_window(
    hwnd: windows_sys::Win32::Foundation::HWND,
    msg: u32,
    wp: usize,
    lp: isize,
    id: usize,
    _: usize,
) -> isize {
    use windows_sys::Win32::UI::{
        Shell::{DefSubclassProc, RemoveWindowSubclass},
        WindowsAndMessaging::*,
    };
    // SAFETY: installed only on our UI thread. Windows supplies a writable
    // STYLESTRUCT for WM_STYLECHANGING, valid until we return.
    unsafe {
        match msg {
            WM_SYSCOMMAND if (wp & 0xfff0) == SC_MAXIMIZE as usize => return 0,
            WM_STYLECHANGING if wp as i32 == GWL_STYLE && lp != 0 => {
                (*(lp as *mut STYLESTRUCT)).styleNew &= !WS_MAXIMIZEBOX;
            }
            WM_NCDESTROY => {
                RemoveWindowSubclass(hwnd, Some(fixed_window), id);
            }
            _ => {}
        }
        DefSubclassProc(hwnd, msg, wp, lp)
    }
}
