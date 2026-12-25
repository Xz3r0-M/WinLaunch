//! The launcher is an ordinary borderless window, not an exclusive or borderless
//! fullscreen surface. Keep monitor coordinates in physical pixels, even on the left.
use std::{mem::size_of, ptr};
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, POINT, RECT},
        Graphics::Gdi::{
            GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint,
            MonitorFromWindow,
        },
        System::Threading::GetCurrentThreadId,
        UI::WindowsAndMessaging::{
            EnumThreadWindows, GWL_STYLE, GetCursorPos, GetWindowLongPtrW, GetWindowRect,
            GetWindowTextW, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOOWNERZORDER, SWP_NOZORDER,
            SetWindowLongPtrW, SetWindowPos, WS_CAPTION, WS_MAXIMIZEBOX, WS_MINIMIZEBOX,
            WS_SYSMENU, WS_THICKFRAME,
        },
    },
    core::BOOL,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Bounds {
    x: i32,
    y: i32,
    width: i32,
    height: i32,
}
impl Bounds {
    fn from_rect(r: RECT) -> Option<Self> {
        let width = r.right.checked_sub(r.left)?;
        let height = r.bottom.checked_sub(r.top)?;
        (width > 0 && height > 0).then_some(Self {
            x: r.left,
            y: r.top,
            width,
            height,
        })
    }
}

// CPUI does not expose a public HWND. Only consider top-level windows belonging
// to this UI thread, never another instance or a foreground window in another app.
unsafe extern "system" fn find_main(hwnd: HWND, data: LPARAM) -> BOOL {
    let mut title = [0u16; 32];
    // SAFETY: hwnd is valid for this callback; the slice bounds the UTF-16 write.
    let n = unsafe { GetWindowTextW(hwnd, &mut title) };
    if n == 10 && title[..10].iter().copied().eq("WinLaunchR".encode_utf16()) {
        // SAFETY: data points to our stack slot throughout synchronous enumeration.
        unsafe { *(data.0 as *mut HWND) = hwnd };
        return BOOL(0);
    }
    BOOL(1)
}

pub fn main_window() -> Option<HWND> {
    let mut hwnd = HWND::default();
    // SAFETY: callback and stack slot outlive the call. Early stop returns false too.
    unsafe {
        let _ = EnumThreadWindows(
            GetCurrentThreadId(),
            Some(find_main),
            LPARAM(ptr::addr_of_mut!(hwnd) as isize),
        );
    }
    (!hwnd.0.is_null()).then_some(hwnd)
}

pub fn normalize_borderless(hwnd: HWND) {
    // CPUI requests decorations=false, but native frame bits can remain after creation.
    // Remove them explicitly and refresh the non-client area on the UI thread.
    // SAFETY: hwnd is our top-level window and all calls run on its UI thread.
    unsafe {
        let style = GetWindowLongPtrW(hwnd, GWL_STYLE);
        let remove =
            (WS_CAPTION.0 | WS_THICKFRAME.0 | WS_SYSMENU.0 | WS_MINIMIZEBOX.0 | WS_MAXIMIZEBOX.0)
                as isize;
        let next = style & !remove;
        if next != style {
            let _ = SetWindowLongPtrW(hwnd, GWL_STYLE, next);
            let _ = SetWindowPos(
                hwnd,
                None,
                0,
                0,
                0,
                0,
                SWP_FRAMECHANGED
                    | SWP_NOACTIVATE
                    | SWP_NOOWNERZORDER
                    | SWP_NOZORDER
                    | windows::Win32::UI::WindowsAndMessaging::SWP_NOMOVE
                    | windows::Win32::UI::WindowsAndMessaging::SWP_NOSIZE,
            );
        }
    }
}

/// Called on the UI thread at startup and activation, never from a polling loop.
pub fn fit_to_cursor() -> bool {
    let Some(hwnd) = main_window() else {
        return false;
    };
    normalize_borderless(hwnd);
    let mut cursor = POINT::default();
    // SAFETY: all out-pointers are initialized writable stack values. The window is
    // ours and the monitor is queried afresh in the window thread's DPI context.
    let monitor = unsafe {
        if GetCursorPos(&mut cursor).is_ok() {
            MonitorFromPoint(cursor, MONITOR_DEFAULTTONEAREST)
        } else {
            MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST)
        }
    };
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: info has the required size. Never substitute rcMonitor on failure.
    if !unsafe { GetMonitorInfoW(monitor, &mut info) }.as_bool() {
        return false;
    }
    let Some(area) = Bounds::from_rect(info.rcWork) else {
        return false;
    };
    // A cross-monitor move can synchronously trigger WM_DPICHANGED. Check the
    // resulting rectangle and correct it once; never resize continuously.
    for attempt in 0..=2 {
        let mut current = RECT::default();
        // SAFETY: valid UI-thread HWND and writable RECT; no Z-order or activation change.
        unsafe {
            if GetWindowRect(hwnd, &mut current).is_ok() && Bounds::from_rect(current) == Some(area)
            {
                return true;
            }
            if attempt == 2
                || SetWindowPos(
                    hwnd,
                    None,
                    area.x,
                    area.y,
                    area.width,
                    area.height,
                    SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOOWNERZORDER,
                )
                .is_err()
            {
                return false;
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn honors_taskbar_insets_on_any_edge_and_negative_origins() {
        for (l, t, r, b, width, height) in [
            (0, 0, 1920, 1032, 1920, 1032),
            (-1872, 0, 0, 1080, 1872, 1080),
            (-1920, -1032, 0, 0, 1920, 1032),
            (0, 0, 1872, 1080, 1872, 1080),
            (0, 48, 2560, 1440, 2560, 1392),
        ] {
            assert_eq!(
                Bounds::from_rect(RECT {
                    left: l,
                    top: t,
                    right: r,
                    bottom: b
                }),
                Some(Bounds {
                    x: l,
                    y: t,
                    width,
                    height
                })
            );
        }
    }
    #[test]
    fn rejects_invalid_work_area() {
        assert!(Bounds::from_rect(RECT::default()).is_none());
        assert!(
            Bounds::from_rect(RECT {
                left: i32::MIN,
                right: i32::MAX,
                top: 0,
                bottom: 1
            })
            .is_none()
        );
        assert!(
            Bounds::from_rect(RECT {
                left: 40,
                right: 10,
                top: 0,
                bottom: 200
            })
            .is_none()
        );
    }
}
