use crate::icons::Bitmap;
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver};
use std::time::{Duration, Instant};
use windows::core::HSTRING;
use windows::Foundation::Size;
use windows::Storage::Streams::{DataReader, IRandomAccessStreamReference};
use windows::UI::Notifications::Management::{UserNotificationListener, UserNotificationListenerAccessStatus};
use windows::UI::Notifications::{KnownNotificationBindings, NotificationKinds, UserNotification};
use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows::Win32::Storage::FileSystem::{
    FindCloseChangeNotification, FindFirstChangeNotificationW, FindNextChangeNotification,
    FILE_NOTIFY_CHANGE_FILE_NAME, FILE_NOTIFY_CHANGE_LAST_WRITE, FILE_NOTIFY_CHANGE_SIZE,
};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
use windows::Win32::System::Threading::{CreateEventW, SetEvent, WaitForMultipleObjects, WaitForSingleObject};
use windows_core::Interface;

#[derive(Clone)]
pub struct NoticeItem {
    pub id: u32,
    pub app: String,
    pub aumid: String,
    pub title: String,
    pub body: String,
    pub icon: Option<Bitmap>,
}

struct StopEvent(isize);

impl Drop for StopEvent {
    fn drop(&mut self) {
        if self.0 != 0 {
            unsafe {
                let h = HANDLE(self.0 as *mut _);
                let _ = SetEvent(h);
                let _ = CloseHandle(h);
            }
        }
    }
}

pub struct Watcher {
    _stop: StopEvent,
    pub items: Receiver<NoticeItem>,
}

fn clean_piece(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut prev_ws = false;
    for ch in s.chars() {
        if ch == '\r' || ch == '\n' {
            if !out.is_empty() && !out.ends_with(" · ") {
                out.truncate(out.trim_end().len());
                if !out.is_empty() {
                    out.push_str(" · ");
                }
            }
            prev_ws = true;
        } else if ch.is_control() {
            continue;
        } else if ch.is_whitespace() {
            if !prev_ws && !out.is_empty() {
                out.push(' ');
            }
            prev_ws = true;
        } else {
            out.push(ch);
            prev_ws = false;
        }
    }
    out.trim().trim_matches('·').trim().to_string()
}

pub fn humanize_aumid(aumid: &str) -> String {
    let base = aumid.split('!').next().unwrap_or(aumid);
    let base = base.split('_').next().unwrap_or(base);
    let tail = base.rsplit('.').next().unwrap_or(base).trim();
    if tail.is_empty() {
        "Windows".to_string()
    } else {
        tail.to_string()
    }
}

/// Normalizes raw `UserNotification` app name, AUMID, and `ToastGeneric` text elements into
/// clean `(app, title, body)` strings ready for the Breeze Notch notification banner.
pub fn format_toast_fields(app_name: &str, aumid: &str, raw_texts: &[String]) -> Option<(String, String, String)> {
    let app_trim = clean_piece(app_name);
    let app = if !app_trim.is_empty() {
        app_trim
    } else if !aumid.trim().is_empty() {
        humanize_aumid(aumid.trim())
    } else {
        "Windows".to_string()
    };

    if app.eq_ignore_ascii_case("breezeos") || aumid.to_ascii_lowercase().contains("breezeos") {
        return None;
    }

    let texts: Vec<String> = raw_texts.iter().map(|t| clean_piece(t)).filter(|t| !t.is_empty()).collect();
    match texts.as_slice() {
        [] => None,
        [only] => Some((app, only.clone(), String::new())),
        [first, rest @ ..] => {
            let body = rest.join(" · ");
            Some((app, first.clone(), body))
        }
    }
}

fn read_stream_bytes(r: IRandomAccessStreamReference) -> Option<Vec<u8>> {
    let stream = r.OpenReadAsync().ok()?.join().ok()?;
    let reader = DataReader::CreateDataReader(&stream).ok()?;
    let mut all = Vec::new();
    loop {
        let n = reader.LoadAsync(65536).ok()?.join().ok()?;
        if n == 0 {
            break;
        }
        let mut chunk = vec![0u8; n as usize];
        reader.ReadBytes(&mut chunk).ok()?;
        all.extend_from_slice(&chunk);
        if all.len() > 2 * 1024 * 1024 {
            return None;
        }
    }
    (!all.is_empty()).then_some(all)
}

fn load_notif_icon(n: &UserNotification, aumid: &str, px: u32) -> Option<Bitmap> {
    if let Ok(info) = n.AppInfo() {
        if let Ok(disp) = info.DisplayInfo() {
            if let Ok(logo) = disp.GetLogo(Size { Width: px as f32, Height: px as f32 }) {
                if let Ok(r) = logo.cast::<IRandomAccessStreamReference>() {
                    if let Some(bytes) = read_stream_bytes(r) {
                        if let Some(bmp) = crate::wic::decode_square(&bytes, px) {
                            return Some(bmp);
                        }
                    }
                }
            }
        }
    }
    if !aumid.is_empty() {
        if let Some(bmp) = crate::icons::load(&format!("shell:AppsFolder\\{aumid}"), px as i32) {
            return Some(bmp);
        }
        if aumid.to_ascii_lowercase().ends_with(".exe") {
            if let Some(exe) = crate::wins::enumerate::exe_path_of_running(aumid) {
                if let Some(bmp) = crate::icons::load(&exe, px as i32) {
                    return Some(bmp);
                }
            }
        }
    }
    None
}

fn extract_texts(n: &UserNotification) -> Vec<String> {
    let mut out = Vec::new();
    let Ok(notif) = n.Notification() else { return out };
    let Ok(vis) = notif.Visual() else { return out };
    let Ok(binding_name) = KnownNotificationBindings::ToastGeneric() else { return out };
    let Ok(binding) = vis.GetBinding(&binding_name) else { return out };
    let Ok(elems) = binding.GetTextElements() else { return out };
    let count = elems.Size().unwrap_or(0).min(6);
    for i in 0..count {
        if let Ok(el) = elems.GetAt(i) {
            if let Ok(t) = el.Text() {
                let s = t.to_string();
                if !s.trim().is_empty() {
                    out.push(s);
                }
            }
        }
    }
    out
}

fn notifications_dir() -> Option<PathBuf> {
    let local = std::env::var_os("LOCALAPPDATA")?;
    let p = PathBuf::from(local).join("Microsoft\\Windows\\Notifications");
    p.is_dir().then_some(p)
}

pub fn spawn(notify: impl Fn() + Send + 'static) -> Watcher {
    let (tx, rx) = channel();
    let stop_raw = unsafe {
        CreateEventW(None, true, false, None)
            .ok()
            .and_then(|ev| {
                let mut worker_ev = HANDLE::default();
                let proc = windows::Win32::System::Threading::GetCurrentProcess();
                windows::Win32::Foundation::DuplicateHandle(
                    proc,
                    ev,
                    proc,
                    &mut worker_ev,
                    0,
                    false,
                    windows::Win32::Foundation::DUPLICATE_SAME_ACCESS,
                )
                .ok()?;
                Some((ev.0 as isize, worker_ev.0 as isize))
            })
    };

    let Some((owner_ev, worker_ev)) = stop_raw else {
        return Watcher { _stop: StopEvent(0), items: rx };
    };

    let _ = std::thread::Builder::new().name("breezeos-notifs".into()).spawn(move || unsafe {
        let stop_h = HANDLE(worker_ev as *mut _);
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);

        let Ok(listener) = UserNotificationListener::Current() else {
            crate::log::line("notifs", "UserNotificationListener unavailable");
            let _ = CloseHandle(stop_h);
            return;
        };
        let access = listener
            .RequestAccessAsync()
            .ok()
            .and_then(|op| op.join().ok())
            .unwrap_or(UserNotificationListenerAccessStatus(0));
        if access != UserNotificationListenerAccessStatus::Allowed {
            crate::log::line("notifs", &format!("notification access not allowed: {}", access.0));
            let _ = CloseHandle(stop_h);
            return;
        }

        let mut seen: HashSet<u32> = HashSet::new();
        let mut history: VecDeque<u32> = VecDeque::with_capacity(256);
        let mut icon_cache: HashMap<String, Option<Bitmap>> = HashMap::new();
        let mut last_sig: Option<(String, String, String, Instant)> = None;

        // Baseline snapshot: mark all pre-existing Action Center notifications as already seen
        // so BreezeOS never replays stale notifications on startup.
        if let Ok(op) = listener.GetNotificationsAsync(NotificationKinds::Toast) {
            if let Ok(list) = op.join() {
                let n = list.Size().unwrap_or(0);
                for i in 0..n {
                    if let Ok(item) = list.GetAt(i) {
                        if let Ok(id) = item.Id() {
                            seen.insert(id);
                            history.push_back(id);
                        }
                    }
                }
            }
        }
        crate::log::line("notifs", &format!("active (baseline={} notifications)", seen.len()));

        let dir_handle = notifications_dir().and_then(|dir| {
            let wide = HSTRING::from(dir.as_os_str());
            FindFirstChangeNotificationW(
                &wide,
                false,
                FILE_NOTIFY_CHANGE_LAST_WRITE | FILE_NOTIFY_CHANGE_SIZE | FILE_NOTIFY_CHANGE_FILE_NAME,
            )
            .ok()
        });

        loop {
            let wait_res = match dir_handle {
                Some(dh) => WaitForMultipleObjects(&[stop_h, dh], false, 2_200),
                None => WaitForSingleObject(stop_h, 2_000),
            };

            if wait_res == WAIT_OBJECT_0 {
                break;
            }
            if dir_handle.is_some() && wait_res.0 == WAIT_OBJECT_0.0 + 1 {
                if let Some(dh) = dir_handle {
                    let _ = FindNextChangeNotification(dh);
                }
                // Brief coalesce so WpnUserService finishes committing the toast payload
                if WaitForSingleObject(stop_h, 75) == WAIT_OBJECT_0 {
                    break;
                }
            }

            let Ok(op) = listener.GetNotificationsAsync(NotificationKinds::Toast) else {
                continue;
            };
            let Ok(list) = op.join() else {
                continue;
            };

            let count = list.Size().unwrap_or(0);
            let mut live_ids = HashSet::with_capacity(count as usize);
            let mut emitted = false;

            for i in 0..count {
                let Ok(un) = list.GetAt(i) else { continue };
                let Ok(id) = un.Id() else { continue };
                live_ids.insert(id);
                if seen.contains(&id) || history.contains(&id) {
                    continue;
                }
                seen.insert(id);
                if history.len() >= 256 {
                    history.pop_front();
                }
                history.push_back(id);

                let (app_raw, aumid) = match un.AppInfo() {
                    Ok(ai) => {
                        let name = ai
                            .DisplayInfo()
                            .and_then(|d| d.DisplayName())
                            .map(|h| h.to_string())
                            .unwrap_or_default();
                        let aumid = ai.AppUserModelId().map(|h| h.to_string()).unwrap_or_default();
                        (name, aumid)
                    }
                    Err(_) => (String::new(), String::new()),
                };
                let raw_texts = extract_texts(&un);
                let Some((app, title, body)) = format_toast_fields(&app_raw, &aumid, &raw_texts) else {
                    continue;
                };

                if let Some((pa, pt, pb, at)) = &last_sig {
                    if at.elapsed() < Duration::from_millis(1_200) && pa == &app && pt == &title && pb == &body {
                        continue;
                    }
                }
                last_sig = Some((app.clone(), title.clone(), body.clone(), Instant::now()));

                let cache_key = if !aumid.is_empty() { aumid.clone() } else { app.clone() };
                let icon = if let Some(cached) = icon_cache.get(&cache_key) {
                    cached.clone()
                } else {
                    let loaded = load_notif_icon(&un, &aumid, 48);
                    if icon_cache.len() >= 48 {
                        icon_cache.clear();
                    }
                    icon_cache.insert(cache_key.clone(), loaded.clone());
                    loaded
                };

                if tx
                    .send(NoticeItem {
                        id,
                        app,
                        aumid: cache_key,
                        title,
                        body,
                        icon,
                    })
                    .is_err()
                {
                    break;
                }
                emitted = true;
            }

            seen.retain(|id| live_ids.contains(id));
            if emitted {
                notify();
            }
        }

        if let Some(dh) = dir_handle {
            let _ = FindCloseChangeNotification(dh);
        }
        let _ = CloseHandle(stop_h);
    });

    Watcher {
        _stop: StopEvent(owner_ev),
        items: rx,
    }
}

fn is_notif_host(exe: &str) -> bool {
    exe.rsplit(['\\', '/'])
        .next()
        .is_some_and(|n| n.eq_ignore_ascii_case("ShellExperienceHost.exe") || n.eq_ignore_ascii_case("ShellHost.exe"))
}

fn flyout_core_windows() -> Vec<(isize, i32, i32, i32, i32)> {
    use windows::Win32::Foundation::{HWND, LPARAM, RECT};
    use windows_core::BOOL;
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetClassNameW, GetWindowRect, GetWindowThreadProcessId, IsWindowVisible,
    };

    unsafe extern "system" fn each(hwnd: HWND, lp: LPARAM) -> BOOL {
        if !IsWindowVisible(hwnd).as_bool() {
            return BOOL(1);
        }
        let mut buf = [0u16; 64];
        let n = GetClassNameW(hwnd, &mut buf);
        let cls = String::from_utf16_lossy(&buf[..n.max(0) as usize]);
        if cls == "Windows.UI.Core.CoreWindow" {
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            if pid != 0 && crate::wins::enumerate::exe_path_of_pid(pid).is_some_and(|p| is_notif_host(&p)) {
                let mut r = RECT::default();
                if GetWindowRect(hwnd, &mut r).is_ok() {
                    let (w, h) = (r.right - r.left, r.bottom - r.top);
                    if w >= 240 && h >= 240 {
                        let out = &mut *(lp.0 as *mut Vec<(isize, i32, i32, i32, i32)>);
                        out.push((hwnd.0 as isize, r.left, r.top, w, h));
                    }
                }
            }
        }
        BOOL(1)
    }

    let mut out = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&mut out as *mut Vec<_> as isize));
    }
    out
}

pub fn open_notification_center_on(area: nacre_core::display::Area, bar_h: i32) {
    let before = flyout_core_windows();
    if let Some(&(hwnd, x, y, cw, ch)) = before.iter().max_by_key(|&&(_, _, _, w, h)| w * h) {
        if !area.contains(x + cw / 2, y + ch / 2) {
            let nx = (area.right() - cw - 12).max(area.x + 8);
            let ny = (area.bottom() - ch - 12).max(area.y + bar_h + 4);
            unsafe {
                use windows::Win32::Foundation::HWND;
                use windows::Win32::UI::WindowsAndMessaging::{
                    SetWindowPos, HWND_TOPMOST, SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE, SWP_NOSIZE,
                };
                let _ = SetWindowPos(
                    HWND(hwnd as *mut _),
                    Some(HWND_TOPMOST),
                    nx,
                    ny,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS,
                );
            }
            return;
        }
    }

    let before_ids: Vec<isize> = before.into_iter().map(|(h, ..)| h).collect();
    crate::keys::chord(&[crate::keys::WIN, 0x4E]);
    std::thread::spawn(move || {
        use windows::Win32::Foundation::HWND;
        use windows::Win32::UI::WindowsAndMessaging::{
            GetWindowRect, IsWindowVisible, SetWindowPos, HWND_TOPMOST, SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE, SWP_NOSIZE,
        };
        let mut locked_hwnd: Option<isize> = None;
        for _ in 0..60 {
            std::thread::sleep(Duration::from_millis(15));
            let now = flyout_core_windows();
            if let Some(&(hwnd, ..)) = now.iter().find(|(h, ..)| !before_ids.contains(h)) {
                locked_hwnd = Some(hwnd);
                break;
            }
        }
        let Some(hwnd_raw) = locked_hwnd else { return };
        let hwnd = HWND(hwnd_raw as *mut _);
        for _ in 0..22 {
            unsafe {
                if !IsWindowVisible(hwnd).as_bool() {
                    break;
                }
                let mut r = windows::Win32::Foundation::RECT::default();
                if GetWindowRect(hwnd, &mut r).is_ok() {
                    let (cw, ch) = (r.right - r.left, r.bottom - r.top);
                    if cw >= 240 && ch >= 240 && !area.contains(r.left + cw / 2, r.top + ch / 2) {
                        let nx = (area.right() - cw - 12).max(area.x + 8);
                        let ny = (area.bottom() - ch - 12).max(area.y + bar_h + 4);
                        let _ = SetWindowPos(
                            hwnd,
                            Some(HWND_TOPMOST),
                            nx,
                            ny,
                            0,
                            0,
                            SWP_NOSIZE | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS,
                        );
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(15));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_multiline_toast_and_filters_self() {
        let texts = vec![
            "Shopee".to_string(),
            "LÊN DEAL -50%\nFreeship 0Đ\nChốt đơn ngay".to_string(),
        ];
        let (app, title, body) = format_toast_fields("Phone Link", "Microsoft.YourPhone_8wekyb3d8bbwe!App", &texts).unwrap();
        assert_eq!(app, "Phone Link");
        assert_eq!(title, "Shopee");
        assert_eq!(body, "LÊN DEAL -50% · Freeship 0Đ · Chốt đơn ngay");

        // Single-line toast
        let (app2, title2, body2) = format_toast_fields("", "Microsoft.ScreenSketch_8wekyb3d8bbwe!App", &["Screenshot copied".to_string()]).unwrap();
        assert_eq!(app2, "ScreenSketch");
        assert_eq!(title2, "Screenshot copied");
        assert_eq!(body2, "");

        // Self-notifications from BreezeOS are ignored to prevent feedback loops
        assert!(format_toast_fields("BreezeOS", "BreezeOS", &["Reminder".to_string()]).is_none());
    }
}
