use windows::core::{w, PCSTR};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowA, FindWindowExW, GetClassNameW, GetWindowRect, GetWindowThreadProcessId, IsWindow, IsWindowVisible,
    ShowWindowAsync, SW_HIDE,
};

/// Pure geometry filter for Windows 11 (22H2 / 23H2 / 24H2) hardware indicator pills
/// (`Volume`, `Brightness`, `Airplane mode`) hosted in `XamlExplorerHostIslandWindow`.
/// Ensures we never hide Task View, Alt+Tab, Snap Assist, or taskbar window thumbnails.
pub fn is_osd_island_rect(win: (i32, i32, i32, i32), mon: (i32, i32, i32, i32), dpi: f32) -> bool {
    let dpi = dpi.max(0.75);
    let (w, h) = (win.2 - win.0, win.3 - win.1);
    if w <= 0 || h <= 0 {
        return false;
    }
    let (w_dp, h_dp) = (w as f32 / dpi, h as f32 / dpi);
    // Hardware indicator pill is a compact wide horizontal capsule (~140..260 dp x 40..68 dp).
    // Taskbar previews (>130 dp tall) and Task View / Snap overlays (>400 dp) are excluded.
    if !(100.0..=340.0).contains(&w_dp) || !(24.0..=92.0).contains(&h_dp) || w_dp < h_dp * 2.0 {
        return false;
    }

    let win_cx = (win.0 + win.2) / 2;
    let mon_cx = (mon.0 + mon.2) / 2;
    let center_tol = (40.0 * dpi).round() as i32;
    let edge_band = (170.0 * dpi).round() as i32;

    let centered_x = (win_cx - mon_cx).abs() <= center_tol;
    let near_bottom = win.3 >= mon.3 - edge_band && win.3 <= mon.3 + (16.0 * dpi) as i32;
    let near_top = win.1 >= mon.1 - (16.0 * dpi) as i32 && win.1 <= mon.1 + edge_band;
    let top_left = win.0 >= mon.0 - (16.0 * dpi) as i32
        && win.0 <= mon.0 + (150.0 * dpi) as i32
        && near_top;

    (centered_x && (near_bottom || near_top)) || top_left
}

unsafe fn is_multitasking_thread(hwnd: HWND) -> bool {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{GetThreadDescription, OpenThread, THREAD_QUERY_LIMITED_INFORMATION};

    let tid = GetWindowThreadProcessId(hwnd, None);
    if tid == 0 {
        return false;
    }
    let Ok(th) = OpenThread(THREAD_QUERY_LIMITED_INFORMATION, false, tid) else {
        return false;
    };
    let is_mt = if let Ok(desc) = GetThreadDescription(th) {
        let s = unsafe { desc.to_string() }.unwrap_or_default();
        let _ = windows::Win32::Foundation::LocalFree(Some(windows::Win32::Foundation::HLOCAL(desc.0 as *mut _)));
        s.contains("MultitaskingView")
    } else {
        false
    };
    let _ = CloseHandle(th);
    is_mt
}

unsafe fn check_and_hide_xaml_island(h: HWND) -> bool {
    if h.0.is_null() || !IsWindow(Some(h)).as_bool() || !IsWindowVisible(h).as_bool() {
        return false;
    }
    let mut r = RECT::default();
    if GetWindowRect(h, &mut r).is_err() {
        return false;
    }
    let mon = MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST);
    let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
    if !GetMonitorInfoW(mon, &mut mi).as_bool() {
        return false;
    }
    let dpi = GetDpiForWindow(h).max(96) as f32 / 96.0;
    let win_t = (r.left, r.top, r.right, r.bottom);
    let mon_t = (mi.rcMonitor.left, mi.rcMonitor.top, mi.rcMonitor.right, mi.rcMonitor.bottom);
    if !is_osd_island_rect(win_t, mon_t, dpi) || is_multitasking_thread(h) {
        return false;
    }
    let _ = ShowWindowAsync(h, SW_HIDE);
    true
}

/// Immediately suppresses `hwnd` if it is a Windows native Volume/Brightness OSD window.
pub fn hide_if_native_osd(hwnd: isize) {
    if hwnd == 0 {
        return;
    }
    unsafe {
        let h = HWND(hwnd as *mut _);
        if !IsWindow(Some(h)).as_bool() || !IsWindowVisible(h).as_bool() {
            return;
        }
        let mut buf = [0u16; 64];
        let n = GetClassNameW(h, &mut buf);
        if n <= 0 {
            return;
        }
        let cls = String::from_utf16_lossy(&buf[..n as usize]);
        if cls == "NativeHWNDHost" {
            let _ = ShowWindowAsync(h, SW_HIDE);
        } else if cls == "XamlExplorerHostIslandWindow" {
            let _ = check_and_hide_xaml_island(h);
        }
    }
}

/// Finds and hides both legacy (`NativeHWNDHost`) and Windows 11 22H2+ (`XamlExplorerHostIslandWindow`)
/// native hardware indicator popups.
pub fn hide_native() {
    unsafe {
        if let Ok(h) = FindWindowA(PCSTR(c"NativeHWNDHost".as_ptr() as *const u8), PCSTR::null()) {
            if IsWindowVisible(h).as_bool() {
                let _ = ShowWindowAsync(h, SW_HIDE);
            }
        }
        let mut cur = HWND::default();
        for _ in 0..32 {
            let Ok(next) = FindWindowExW(None, Some(cur), w!("XamlExplorerHostIslandWindow"), None) else {
                break;
            };
            if next.0.is_null() {
                break;
            }
            let _ = check_and_hide_xaml_island(next);
            cur = next;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_bottom_center_top_center_and_top_left_osd_pills_only() {
        let mon = (0, 0, 1920, 1200);
        // Bottom-center Windows 11 brightness/volume pill at 125% DPI
        assert!(is_osd_island_rect((825, 1098, 1095, 1158), mon, 1.25));
        // Top-center Windows 11 24H2 indicator position
        assert!(is_osd_island_rect((825, 24, 1095, 84), mon, 1.25));
        // Top-left Windows 11 24H2 indicator position
        assert!(is_osd_island_rect((24, 24, 294, 84), mon, 1.25));

        // Rejects Taskbar window thumbnail preview (taller, square-ish)
        assert!(!is_osd_island_rect((820, 920, 1100, 1140), mon, 1.25));
        // Rejects Alt+Tab / Snap Assist / Task View overlays (large)
        assert!(!is_osd_island_rect((200, 200, 1720, 980), mon, 1.25));
        // Rejects off-center small popup
        assert!(!is_osd_island_rect((300, 1098, 560, 1158), mon, 1.25));
    }
}
