use std::collections::{HashMap, HashSet};
use windows::core::{w, BOOL, HSTRING};
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, RECT, WPARAM};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Registry::{
    RegCloseKey, RegEnumKeyExW, RegGetValueW, RegOpenKeyExW, HKEY, HKEY_CURRENT_USER, KEY_READ, RRF_RT_REG_SZ,
};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, TerminateProcess, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE,
};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetWindowRect, GetWindowThreadProcessId, IsIconic, IsWindowVisible, PostMessageW,
    SetForegroundWindow, ShowWindow, SW_RESTORE, SW_SHOW, SW_SHOWNORMAL, WM_CLOSE,
};

#[derive(Clone, Debug)]
pub struct TrayItem {
    pub name: String,
    pub exe: String,
    pub pid: u32,
}

#[derive(Clone)]
struct ProcInfo {
    pid: u32,
    exe: String,
    exe_low: String,
    file_low: String,
}

fn running_processes() -> Vec<ProcInfo> {
    let mut out = Vec::new();
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return out;
        };
        let mut pe = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        if Process32FirstW(snap, &mut pe).is_ok() {
            loop {
                let pid = pe.th32ProcessID;
                if pid > 4 {
                    if let Ok(proc_h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
                        let mut buf = [0u16; 520];
                        let mut len = buf.len() as u32;
                        if QueryFullProcessImageNameW(proc_h, PROCESS_NAME_WIN32, windows::core::PWSTR(buf.as_mut_ptr()), &mut len).is_ok()
                            && len > 0
                        {
                            let exe = String::from_utf16_lossy(&buf[..len as usize]);
                            let exe_low = exe.to_lowercase();
                            let file_low = exe_low.rsplit(['\\', '/']).next().unwrap_or("").to_string();
                            out.push(ProcInfo { pid, exe, exe_low, file_low });
                        }
                        let _ = CloseHandle(proc_h);
                    }
                }
                if Process32NextW(snap, &mut pe).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snap);
    }
    out
}

fn reg_sz(key: HKEY, name: &str) -> Option<String> {
    let mut bytes = 0u32;
    let wname = HSTRING::from(name);
    let r = unsafe { RegGetValueW(key, None, &wname, RRF_RT_REG_SZ, None, None, Some(&mut bytes)) };
    if r.is_err() || bytes < 2 {
        return None;
    }
    let mut buf = vec![0u16; (bytes as usize + 1) / 2];
    let r2 = unsafe {
        RegGetValueW(key, None, &wname, RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr() as *mut _), Some(&mut bytes))
    };
    if r2.is_err() {
        return None;
    }
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    let s = String::from_utf16_lossy(&buf[..end]).trim().to_string();
    if s.is_empty() { None } else { Some(s) }
}

pub fn normalize_tray_exe(raw: &str) -> String {
    let mut s = raw.trim().trim_matches('"').to_string();
    let lower = s.to_ascii_lowercase();
    let known: [(&str, &str); 4] = [
        ("{6d809377-6af0-444b-8957-a3773f02200e}", "ProgramFiles"),
        ("{7c5a40ef-a0fb-4bfc-874a-c0f2e0b9fa8e}", "ProgramFiles(x86)"),
        ("{1ac14e77-02e7-4e5d-b744-2eb1ae5198b7}", "SystemRoot"),
        ("{f38bf404-1d43-42f2-9305-67de0b28fc23}", "SystemRoot"),
    ];
    for (guid, env_name) in known {
        if lower.starts_with(guid) {
            if let Ok(val) = std::env::var(env_name) {
                let tail = &s[guid.len()..];
                s = if env_name == "SystemRoot" && guid.starts_with("{1ac14e77") {
                    format!("{val}\\System32{tail}")
                } else {
                    format!("{val}{tail}")
                };
            }
            break;
        }
    }
    if s.to_ascii_lowercase().starts_with("%systemroot%") {
        if let Ok(val) = std::env::var("SystemRoot") {
            s = format!("{val}{}", &s["%systemroot%".len()..]);
        }
    }
    s
}

pub fn friendly_tray_name(tooltip: Option<&str>, exe_path: &str) -> String {
    if let Some(t) = tooltip {
        let first_line = t.lines().next().unwrap_or("").trim();
        if !first_line.is_empty() {
            return first_line.to_string();
        }
    }
    let file = exe_path.rsplit(['\\', '/']).next().unwrap_or(exe_path);
    file.strip_suffix(".exe")
        .or_else(|| file.strip_suffix(".EXE"))
        .unwrap_or(file)
        .to_string()
}

pub fn list() -> Vec<TrayItem> {
    let procs = running_processes();
    let mut by_exe: HashMap<String, &ProcInfo> = HashMap::new();
    let mut by_file: HashMap<String, &ProcInfo> = HashMap::new();
    for p in &procs {
        by_exe.entry(p.exe_low.clone()).or_insert(p);
        by_file.entry(p.file_low.clone()).or_insert(p);
    }

    let mut items: Vec<TrayItem> = Vec::new();
    let mut seen_exe: HashSet<String> = HashSet::new();

    unsafe {
        let mut root = HKEY::default();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            w!(r"Control Panel\NotifyIconSettings"),
            Some(0),
            KEY_READ,
            &mut root,
        )
        .is_ok()
        {
            let mut idx = 0u32;
            loop {
                let mut name_buf = [0u16; 128];
                let mut name_len = name_buf.len() as u32;
                let r = RegEnumKeyExW(root, idx, Some(windows::core::PWSTR(name_buf.as_mut_ptr())), &mut name_len, None, None, None, None);
                idx += 1;
                if r.is_err() {
                    break;
                }
                let sub_name = String::from_utf16_lossy(&name_buf[..name_len as usize]);
                let mut sub_key = HKEY::default();
                if RegOpenKeyExW(root, &HSTRING::from(sub_name.as_str()), Some(0), KEY_READ, &mut sub_key).is_ok() {
                    if let Some(raw_exe) = reg_sz(sub_key, "ExecutablePath") {
                        let norm = normalize_tray_exe(&raw_exe);
                        let norm_low = norm.to_lowercase();
                        let file_low = norm_low.rsplit(['\\', '/']).next().unwrap_or("").to_string();
                        if let Some(proc_info) = by_exe.get(&norm_low).or_else(|| by_file.get(&file_low)) {
                            if !proc_info.file_low.eq_ignore_ascii_case("breezeos-guard.exe")
                                && seen_exe.insert(proc_info.exe_low.clone())
                            {
                                let tip = reg_sz(sub_key, "InitialTooltip");
                                let name = friendly_tray_name(tip.as_deref(), &proc_info.exe);
                                items.push(TrayItem {
                                    name,
                                    exe: proc_info.exe.clone(),
                                    pid: proc_info.pid,
                                });
                            }
                        }
                    }
                    let _ = RegCloseKey(sub_key);
                }
            }
            let _ = RegCloseKey(root);
        }
    }

    items.sort_by_key(|a| a.name.to_lowercase());
    items
}

fn find_main_window_of_pid(pid: u32) -> Option<isize> {
    struct Ctx {
        pid: u32,
        best_visible: Option<isize>,
        best_any: Option<isize>,
    }
    unsafe extern "system" fn each(hwnd: HWND, lp: LPARAM) -> BOOL {
        let ctx = &mut *(lp.0 as *mut Ctx);
        let mut p = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut p));
        if p == ctx.pid {
            let mut r = RECT::default();
            if GetWindowRect(hwnd, &mut r).is_ok() && (r.right - r.left) >= 120 && (r.bottom - r.top) >= 80 {
                if IsWindowVisible(hwnd).as_bool() {
                    ctx.best_visible.get_or_insert(hwnd.0 as isize);
                } else {
                    ctx.best_any.get_or_insert(hwnd.0 as isize);
                }
            }
        }
        BOOL(1)
    }
    let mut ctx = Ctx { pid, best_visible: None, best_any: None };
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&mut ctx as *mut Ctx as isize));
    }
    ctx.best_visible.or(ctx.best_any)
}

pub fn activate(item: &TrayItem) {
    if let Some(h) = find_main_window_of_pid(item.pid) {
        unsafe {
            let hwnd = HWND(h as *mut _);
            if !IsWindowVisible(hwnd).as_bool() {
                let _ = ShowWindow(hwnd, SW_SHOW);
            }
            if IsIconic(hwnd).as_bool() {
                let _ = ShowWindow(hwnd, SW_RESTORE);
            }
            let _ = SetForegroundWindow(hwnd);
            return;
        }
    }
    // Single-instance tray apps (e.g. Zalo, Discord, Vikey) surface their main window when re-invoked
    let exe = item.exe.clone();
    std::thread::spawn(move || unsafe {
        let _ = ShellExecuteW(None, w!("open"), &HSTRING::from(exe.as_str()), None, None, SW_SHOWNORMAL);
    });
}

pub fn open_folder(item: &TrayItem) {
    let arg = format!("/select,\"{}\"", item.exe);
    std::thread::spawn(move || unsafe {
        let _ = ShellExecuteW(None, w!("open"), w!("explorer.exe"), &HSTRING::from(arg.as_str()), None, SW_SHOWNORMAL);
    });
}

pub fn quit_app(item: &TrayItem) {
    let pid = item.pid;
    let mut closed_any = false;
    unsafe {
        let mut ctx = (pid, Vec::<isize>::new());
        unsafe extern "system" fn each(hwnd: HWND, lp: LPARAM) -> BOOL {
            let (target_pid, list) = &mut *(lp.0 as *mut (u32, Vec<isize>));
            let mut p = 0u32;
            GetWindowThreadProcessId(hwnd, Some(&mut p));
            if p == *target_pid {
                list.push(hwnd.0 as isize);
            }
            BOOL(1)
        }
        let _ = EnumWindows(Some(each), LPARAM(&mut ctx as *mut (u32, Vec<isize>) as isize));
        for h in ctx.1 {
            if PostMessageW(Some(HWND(h as *mut _)), WM_CLOSE, WPARAM(0), LPARAM(0)).is_ok() {
                closed_any = true;
            }
        }
        if !closed_any {
            if let Ok(proc_h) = OpenProcess(PROCESS_TERMINATE, false, pid) {
                let _ = TerminateProcess(proc_h, 0);
                let _ = CloseHandle(proc_h);
            }
        }
    }
}

fn find_overflow_hwnd() -> Option<HWND> {
    unsafe {
        use windows::Win32::UI::WindowsAndMessaging::FindWindowW;
        FindWindowW(w!("TopLevelWindowForOverflowXamlIsland"), None)
            .ok()
            .filter(|h| !h.0.is_null())
            .or_else(|| FindWindowW(w!("NotifyIconOverflowWindow"), None).ok().filter(|h| !h.0.is_null()))
    }
}

pub fn has_native_overflow() -> bool {
    find_overflow_hwnd().is_some()
}

pub fn close_native_overflow() {
    if let Some(ov) = find_overflow_hwnd() {
        unsafe {
            if IsWindowVisible(ov).as_bool() {
                let _ = ShowWindow(ov, windows::Win32::UI::WindowsAndMessaging::SW_HIDE);
            }
        }
    }
}

fn invoke_chevron(tray_hwnd: HWND) -> bool {
    use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
    use windows::Win32::UI::Accessibility::{
        CUIAutomation, IUIAutomation, IUIAutomationInvokePattern, TreeScope_Descendants, UIA_InvokePatternId,
    };
    use windows::Win32::UI::WindowsAndMessaging::FindWindowExW;
    use windows_core::Interface;

    unsafe {
        let bridge = FindWindowExW(
            Some(tray_hwnd),
            None,
            w!("Windows.UI.Composition.DesktopWindowContentBridge"),
            None,
        )
        .unwrap_or(tray_hwnd);
        let Ok(uia) = CoCreateInstance::<_, IUIAutomation>(&CUIAutomation, None, CLSCTX_INPROC_SERVER) else {
            return false;
        };
        let Ok(root) = uia.ElementFromHandle(bridge) else {
            return false;
        };
        let Ok(cond) = uia.CreateTrueCondition() else {
            return false;
        };
        let Ok(arr) = root.FindAll(TreeScope_Descendants, &cond) else {
            return false;
        };
        let n = arr.Length().unwrap_or(0);
        for i in 0..n {
            if let Ok(el) = arr.GetElement(i) {
                let aid = el.CurrentAutomationId().map(|b| b.to_string()).unwrap_or_default();
                let cls = el.CurrentClassName().map(|b| b.to_string()).unwrap_or_default();
                // First SystemTrayIcon + SystemTray.NormalButton in Shell_TrayWnd is always "Show Hidden Icons"
                if aid == "SystemTrayIcon" && cls == "SystemTray.NormalButton" {
                    if let Ok(pat) = el.GetCurrentPattern(UIA_InvokePatternId) {
                        if let Ok(inv) = pat.cast::<IUIAutomationInvokePattern>() {
                            return inv.Invoke().is_ok();
                        }
                    }
                }
            }
        }
        false
    }
}

pub fn toggle_native_overflow(area: nacre_core::display::Area, anchor_cx: i32, anchor_y: i32) -> bool {
    let Some(ov) = find_overflow_hwnd() else {
        return false;
    };
    let ov_raw = ov.0 as isize;
    unsafe {
        use windows::Win32::UI::WindowsAndMessaging::{
            SetWindowPos, HWND_TOPMOST, SWP_ASYNCWINDOWPOS, SWP_NOSIZE, SW_HIDE,
        };
        if IsWindowVisible(ov).as_bool() {
            let mut r = RECT::default();
            if GetWindowRect(ov, &mut r).is_ok() {
                let (ow, oh) = (r.right - r.left, r.bottom - r.top);
                if area.contains(r.left + ow / 2, r.top + oh / 2) {
                    let _ = ShowWindow(ov, SW_HIDE);
                    return true;
                }
                let nx = (anchor_cx - ow / 2).clamp(area.x + 8, (area.right() - ow - 8).max(area.x + 8));
                let ny = anchor_y + 6;
                let _ = SetWindowPos(ov, Some(HWND_TOPMOST), nx, ny, 0, 0, SWP_NOSIZE | SWP_ASYNCWINDOWPOS);
                let _ = SetForegroundWindow(ov);
                return true;
            }
        }
    }

    std::thread::spawn(move || {
        use std::time::Duration;
        use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};
        use windows::Win32::UI::WindowsAndMessaging::{
            SetWindowPos, HWND_TOPMOST, SWP_ASYNCWINDOWPOS, SWP_NOSIZE,
        };

        let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).is_ok() };
        let prim_area = crate::monitors::list()
            .into_iter()
            .find(|m| m.primary)
            .map(|m| m.area)
            .unwrap_or(area);
        let invoked = crate::shell::taskbar::with_tray_ready_on_area(prim_area, invoke_chevron).unwrap_or(false);
        let ov_h = HWND(ov_raw as *mut _);
        if !invoked {
            unsafe {
                let _ = ShowWindow(ov_h, SW_SHOW);
            }
        }
        for _ in 0..45 {
            if unsafe { IsWindowVisible(ov_h).as_bool() } {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        // Pin overflow flyout directly underneath Breeze Bar's ^ icon on the clicked monitor
        for _ in 0..18 {
            unsafe {
                if !IsWindowVisible(ov_h).as_bool() {
                    break;
                }
                let mut r = RECT::default();
                if GetWindowRect(ov_h, &mut r).is_ok() {
                    let (ow, oh) = (r.right - r.left, r.bottom - r.top);
                    if ow > 20 && oh > 20 {
                        let nx = (anchor_cx - ow / 2).clamp(area.x + 8, (area.right() - ow - 8).max(area.x + 8));
                        let ny = anchor_y + 6;
                        if (r.left - nx).abs() > 2 || (r.top - ny).abs() > 2 {
                            let _ = SetWindowPos(ov_h, Some(HWND_TOPMOST), nx, ny, 0, 0, SWP_NOSIZE | SWP_ASYNCWINDOWPOS);
                        }
                    }
                }
                let _ = SetForegroundWindow(ov_h);
            }
            std::thread::sleep(Duration::from_millis(14));
        }
        if com {
            unsafe { CoUninitialize() };
        }
    });
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn friendly_name_prefers_tooltip_first_line_then_exe_stem() {
        assert_eq!(friendly_tray_name(Some("Vikey\nVietnamese IME"), r"C:\Apps\Vikey.exe"), "Vikey");
        assert_eq!(friendly_tray_name(Some("   "), r"C:\Apps\Zalo.exe"), "Zalo");
        assert_eq!(friendly_tray_name(None, r"C:\Apps\Discord.exe"), "Discord");
    }

    #[test]
    fn normalizes_known_folder_and_env_paths() {
        let p = normalize_tray_exe(r"%SystemRoot%\System32\SecurityHealthSystray.exe");
        assert!(!p.contains("%SystemRoot%"));
        assert!(p.ends_with("SecurityHealthSystray.exe"));
    }
}
