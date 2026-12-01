use std::collections::{HashMap, HashSet};
use std::time::Duration;
use windows::core::{w, BOOL, HSTRING};
use windows::Win32::Foundation::{CloseHandle, COLORREF, HWND, LPARAM, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_TRANSITIONS_FORCEDISABLED};
use windows::Win32::Graphics::Gdi::{CreateRectRgn, SetWindowRgn};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Registry::{
    RegCloseKey, RegEnumKeyExW, RegGetValueW, RegOpenKeyExW, HKEY, HKEY_CURRENT_USER, KEY_READ,
    RRF_RT_REG_SZ,
};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, TerminateProcess, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE,
};
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomationElement, IUIAutomationInvokePattern,
    IUIAutomationScrollItemPattern, TreeScope_Descendants, UIA_InvokePatternId,
    UIA_ScrollItemPatternId,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_MOUSE, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, MOUSEINPUT,
};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, FindWindowExW, FindWindowW, GetClassNameW, GetCursorPos, GetWindowLongW,
    GetWindowRect, GetWindowThreadProcessId, IsIconic, IsWindowVisible, PostMessageW, SetCursorPos,
    SetForegroundWindow, SetLayeredWindowAttributes, SetWindowLongW, SetWindowPos, ShowWindow,
    GWL_EXSTYLE, HWND_TOPMOST, LWA_ALPHA, SWP_NOMOVE, SWP_NOSIZE, SW_HIDE, SW_RESTORE, SW_SHOW,
    SW_SHOWNORMAL, WM_CLOSE, WS_EX_LAYERED,
};
use windows_core::Interface;

#[derive(Clone, Debug)]
pub struct TrayItem {
    pub name: String,
    pub exe: String,
    pub pid: u32,
    pub uia_index: Option<usize>,
    pub uia_name: String,
}

#[derive(Clone)]
struct ProcInfo {
    pid: u32,
    exe: String,
    exe_low: String,
    file_low: String,
    stem_low: String,
}

#[derive(Clone)]
struct RegEntry {
    name: String,
    exe: String,
    pid: u32,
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
                        if QueryFullProcessImageNameW(
                            proc_h,
                            PROCESS_NAME_WIN32,
                            windows::core::PWSTR(buf.as_mut_ptr()),
                            &mut len,
                        )
                        .is_ok()
                            && len > 0
                        {
                            let exe = String::from_utf16_lossy(&buf[..len as usize]);
                            let exe_low = exe.to_lowercase();
                            let file_low = exe_low.rsplit(['\\', '/']).next().unwrap_or("").to_string();
                            let stem_low = file_low.strip_suffix(".exe").unwrap_or(&file_low).to_string();
                            out.push(ProcInfo { pid, exe, exe_low, file_low, stem_low });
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
        RegGetValueW(
            key,
            None,
            &wname,
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr() as *mut _),
            Some(&mut bytes),
        )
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

fn registry_entries(procs: &[ProcInfo]) -> Vec<RegEntry> {
    let mut by_exe: HashMap<String, &ProcInfo> = HashMap::new();
    let mut by_file: HashMap<String, &ProcInfo> = HashMap::new();
    for p in procs {
        by_exe.entry(p.exe_low.clone()).or_insert(p);
        by_file.entry(p.file_low.clone()).or_insert(p);
    }

    let mut out = Vec::new();
    let mut seen_exe = HashSet::new();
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
                let r = RegEnumKeyExW(
                    root,
                    idx,
                    Some(windows::core::PWSTR(name_buf.as_mut_ptr())),
                    &mut name_len,
                    None,
                    None,
                    None,
                    None,
                );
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
                                out.push(RegEntry {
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
    out
}

fn match_proc_for_name<'a>(
    uia_name: &str,
    reg: &'a [RegEntry],
    procs: &'a [ProcInfo],
) -> Option<(String, u32)> {
    let low = uia_name.trim().to_lowercase();
    if low.is_empty() {
        return None;
    }
    for r in reg {
        let rn = r.name.trim().to_lowercase();
        if !rn.is_empty() && (low == rn || low.starts_with(&rn) || rn.starts_with(&low)) {
            return Some((r.exe.clone(), r.pid));
        }
    }
    let aliases: [(&str, &str); 9] = [
        ("windows security", "securityhealthsystray.exe"),
        ("microsoft edge", "msedge.exe"),
        ("microsoft teams", "ms-teams.exe"),
        ("chrome", "chrome.exe"),
        ("copilot", "copilot.exe"),
        ("tailscale", "tailscale-ipn.exe"),
        ("pageant", "pageant.exe"),
        ("forticlient", "fortitray.exe"),
        ("breezeos", "breezeos.exe"),
    ];
    for (needle, exe_file) in aliases {
        if low.contains(needle) {
            if let Some(p) = procs.iter().find(|p| p.file_low == exe_file) {
                return Some((p.exe.clone(), p.pid));
            }
        }
    }
    let first_tok = low
        .split(|c: char| !c.is_alphanumeric())
        .find(|s| s.len() >= 3)
        .unwrap_or("");
    if !first_tok.is_empty() {
        if let Some(p) = procs
            .iter()
            .find(|p| p.stem_low == first_tok || p.stem_low.contains(first_tok))
        {
            return Some((p.exe.clone(), p.pid));
        }
    }
    for p in procs {
        if p.stem_low.len() >= 4 && low.contains(&p.stem_low) {
            return Some((p.exe.clone(), p.pid));
        }
    }
    None
}

fn find_overflow_hwnd() -> Option<HWND> {
    unsafe {
        FindWindowW(w!("TopLevelWindowForOverflowXamlIsland"), None)
            .ok()
            .filter(|h| !h.0.is_null())
            .or_else(|| {
                FindWindowW(w!("NotifyIconOverflowWindow"), None)
                    .ok()
                    .filter(|h| !h.0.is_null())
            })
    }
}

pub fn close_native_overflow() {
    if let Some(ov) = find_overflow_hwnd() {
        unsafe {
            if IsWindowVisible(ov).as_bool() {
                let _ = ShowWindow(ov, SW_HIDE);
            }
        }
    }
}

fn invoke_chevron(tray_hwnd: HWND) -> bool {
    unsafe {
        let bridge = FindWindowExW(
            Some(tray_hwnd),
            None,
            w!("Windows.UI.Composition.DesktopWindowContentBridge"),
            None,
        )
        .unwrap_or(tray_hwnd);
        let Ok(uia) = CoCreateInstance::<_, IUIAutomation>(&CUIAutomation, None, CLSCTX_INPROC_SERVER)
        else {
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

struct HiddenOverflow {
    hwnd: HWND,
    orig_ex: i32,
}

impl HiddenOverflow {
    unsafe fn open() -> Option<Self> {
        let ov = find_overflow_hwnd()?;
        let orig_ex = GetWindowLongW(ov, GWL_EXSTYLE);
        let one = BOOL(1);
        let _ = DwmSetWindowAttribute(
            ov,
            DWMWA_TRANSITIONS_FORCEDISABLED,
            &one as *const _ as *const _,
            std::mem::size_of::<BOOL>() as u32,
        );
        SetWindowLongW(ov, GWL_EXSTYLE, orig_ex | WS_EX_LAYERED.0 as i32);
        let _ = SetLayeredWindowAttributes(ov, COLORREF(0), 1, LWA_ALPHA);
        let rgn = CreateRectRgn(0, 0, 1, 1);
        if !rgn.0.is_null() {
            let _ = SetWindowRgn(ov, Some(rgn), false);
        }

        if !IsWindowVisible(ov).as_bool() {
            let prim_area = crate::monitors::list()
                .into_iter()
                .find(|m| m.primary)
                .map(|m| m.area)
                .unwrap_or(nacre_core::display::Area { x: 0, y: 0, w: 1920, h: 1080 });
            let invoked =
                crate::shell::taskbar::with_tray_ready_on_area(prim_area, invoke_chevron).unwrap_or(false);
            if !invoked {
                let _ = ShowWindow(ov, SW_SHOW);
            }
            for _ in 0..35 {
                if IsWindowVisible(ov).as_bool() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(8));
            }
        }
        if !IsWindowVisible(ov).as_bool() {
            let zero = BOOL(0);
            let _ = SetWindowRgn(ov, None, false);
            let _ = SetLayeredWindowAttributes(ov, COLORREF(0), 255, LWA_ALPHA);
            SetWindowLongW(ov, GWL_EXSTYLE, orig_ex);
            let _ = DwmSetWindowAttribute(
                ov,
                DWMWA_TRANSITIONS_FORCEDISABLED,
                &zero as *const _ as *const _,
                std::mem::size_of::<BOOL>() as u32,
            );
            return None;
        }
        SetWindowLongW(ov, GWL_EXSTYLE, orig_ex | WS_EX_LAYERED.0 as i32);
        let _ = SetLayeredWindowAttributes(ov, COLORREF(0), 1, LWA_ALPHA);
        let _ = SetWindowPos(ov, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE);
        let _ = SetForegroundWindow(ov);
        Some(Self { hwnd: ov, orig_ex })
    }
}

impl Drop for HiddenOverflow {
    fn drop(&mut self) {
        unsafe {
            let zero = BOOL(0);
            let _ = ShowWindow(self.hwnd, SW_HIDE);
            let _ = SetWindowRgn(self.hwnd, None, false);
            let _ = SetLayeredWindowAttributes(self.hwnd, COLORREF(0), 255, LWA_ALPHA);
            SetWindowLongW(self.hwnd, GWL_EXSTYLE, self.orig_ex);
            let _ = DwmSetWindowAttribute(
                self.hwnd,
                DWMWA_TRANSITIONS_FORCEDISABLED,
                &zero as *const _ as *const _,
                std::mem::size_of::<BOOL>() as u32,
            );
        }
    }
}

fn query_overflow_uia_names(ov: HWND) -> Vec<String> {
    unsafe {
        let bridge = FindWindowExW(
            Some(ov),
            None,
            w!("Windows.UI.Composition.DesktopWindowContentBridge"),
            None,
        )
        .unwrap_or(ov);
        let Ok(uia) = CoCreateInstance::<_, IUIAutomation>(&CUIAutomation, None, CLSCTX_INPROC_SERVER)
        else {
            return Vec::new();
        };
        let Ok(root) = uia.ElementFromHandle(bridge) else {
            return Vec::new();
        };
        let Ok(cond) = uia.CreateTrueCondition() else {
            return Vec::new();
        };
        let Ok(arr) = root.FindAll(TreeScope_Descendants, &cond) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        let n = arr.Length().unwrap_or(0);
        for i in 0..n {
            if let Ok(el) = arr.GetElement(i) {
                let aid = el.CurrentAutomationId().map(|b| b.to_string()).unwrap_or_default();
                if aid == "NotifyItemIcon" {
                    let name = el.CurrentName().map(|b| b.to_string()).unwrap_or_default();
                    out.push(name);
                }
            }
        }
        out
    }
}

pub fn list() -> Vec<TrayItem> {
    let procs = running_processes();
    let reg = registry_entries(&procs);

    let uia_names = if let Some(ov) = find_overflow_hwnd() {
        let names = query_overflow_uia_names(ov);
        if !names.is_empty() {
            names
        } else {
            let _guard = unsafe { HiddenOverflow::open() };
            query_overflow_uia_names(ov)
        }
    } else {
        Vec::new()
    };

    if !uia_names.is_empty() {
        let mut items = Vec::new();
        for (idx, raw_name) in uia_names.into_iter().enumerate() {
            let trimmed = raw_name.trim().to_string();
            if trimmed.is_empty() {
                continue;
            }
            let (exe, pid) = match_proc_for_name(&trimmed, &reg, &procs).unwrap_or_default();
            let display = friendly_tray_name(Some(&trimmed), &exe);
            items.push(TrayItem {
                name: display,
                exe,
                pid,
                uia_index: Some(idx),
                uia_name: raw_name,
            });
        }
        if !items.is_empty() {
            return items;
        }
    }

    let mut items: Vec<TrayItem> = reg
        .into_iter()
        .map(|r| TrayItem {
            name: r.name,
            exe: r.exe,
            pid: r.pid,
            uia_index: None,
            uia_name: String::new(),
        })
        .collect();
    items.sort_by_key(|a| a.name.to_lowercase());
    items
}

fn find_main_window_of_pid(pid: u32) -> Option<isize> {
    if pid == 0 {
        return None;
    }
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

unsafe fn find_uia_notify_element(
    ov: HWND,
    uia_name: &str,
    uia_index: Option<usize>,
) -> Option<IUIAutomationElement> {
    let bridge = FindWindowExW(
        Some(ov),
        None,
        w!("Windows.UI.Composition.DesktopWindowContentBridge"),
        None,
    )
    .unwrap_or(ov);
    let uia = CoCreateInstance::<_, IUIAutomation>(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok()?;
    let root = uia.ElementFromHandle(bridge).ok()?;
    let cond = uia.CreateTrueCondition().ok()?;
    let arr = root.FindAll(TreeScope_Descendants, &cond).ok()?;
    let n = arr.Length().unwrap_or(0);
    let mut by_index = None;
    let mut seen = 0usize;
    for i in 0..n {
        if let Ok(el) = arr.GetElement(i) {
            let aid = el.CurrentAutomationId().map(|b| b.to_string()).unwrap_or_default();
            if aid == "NotifyItemIcon" {
                let name = el.CurrentName().map(|b| b.to_string()).unwrap_or_default();
                if !uia_name.is_empty() && name == uia_name {
                    return Some(el);
                }
                if uia_index == Some(seen) {
                    by_index = Some(el);
                }
                seen += 1;
            }
        }
    }
    by_index
}

pub fn activate(item: &TrayItem) {
    if item.uia_index.is_some() || !item.uia_name.is_empty() {
        let uia_name = item.uia_name.clone();
        let uia_index = item.uia_index;
        let fallback_item = item.clone();
        std::thread::spawn(move || unsafe {
            let com = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
            let mut ok = false;
            if let Some(ov) = HiddenOverflow::open() {
                if let Some(el) = find_uia_notify_element(ov.hwnd, &uia_name, uia_index) {
                    if let Ok(pat) = el.GetCurrentPattern(UIA_InvokePatternId) {
                        if let Ok(inv) = pat.cast::<IUIAutomationInvokePattern>() {
                            ok = inv.Invoke().is_ok();
                        }
                    }
                }
            }
            if com {
                CoUninitialize();
            }
            if !ok {
                activate_fallback(&fallback_item);
            }
        });
        return;
    }
    activate_fallback(item);
}

fn activate_fallback(item: &TrayItem) {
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
    if item.exe.is_empty() {
        return;
    }
    let exe = item.exe.clone();
    std::thread::spawn(move || unsafe {
        let _ = ShellExecuteW(
            None,
            w!("open"),
            &HSTRING::from(exe.as_str()),
            None,
            None,
            SW_SHOWNORMAL,
        );
    });
}

pub fn open_folder(item: &TrayItem) {
    if item.exe.is_empty() {
        return;
    }
    let arg = format!("/select,\"{}\"", item.exe);
    std::thread::spawn(move || unsafe {
        let _ = ShellExecuteW(
            None,
            w!("open"),
            w!("explorer.exe"),
            &HSTRING::from(arg.as_str()),
            None,
            SW_SHOWNORMAL,
        );
    });
}

pub fn quit_app(item: &TrayItem) {
    let pid = item.pid;
    if pid == 0 {
        return;
    }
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

unsafe fn send_mouse(flags: windows::Win32::UI::Input::KeyboardAndMouse::MOUSE_EVENT_FLAGS) {
    let inp = [INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dwFlags: flags,
                ..Default::default()
            },
        },
    }];
    SendInput(&inp, std::mem::size_of::<INPUT>() as i32);
}

unsafe fn snapshot_visible_popups() -> HashSet<isize> {
    let mut set = HashSet::new();
    unsafe extern "system" fn each(hwnd: HWND, lp: LPARAM) -> BOOL {
        if IsWindowVisible(hwnd).as_bool() {
            let set = &mut *(lp.0 as *mut HashSet<isize>);
            set.insert(hwnd.0 as isize);
        }
        BOOL(1)
    }
    let _ = EnumWindows(Some(each), LPARAM(&mut set as *mut HashSet<isize> as isize));
    set
}

unsafe fn find_new_popup(before: &HashSet<isize>, ignore: HWND) -> Option<HWND> {
    let mut found: Option<HWND> = None;
    struct Ctx<'a> {
        before: &'a HashSet<isize>,
        ignore: isize,
        found: &'a mut Option<HWND>,
    }
    unsafe extern "system" fn each(hwnd: HWND, lp: LPARAM) -> BOOL {
        let ctx = &mut *(lp.0 as *mut Ctx);
        let raw = hwnd.0 as isize;
        if raw == ctx.ignore || ctx.before.contains(&raw) || !IsWindowVisible(hwnd).as_bool() {
            return BOOL(1);
        }
        let mut cls_buf = [0u16; 64];
        let n = GetClassNameW(hwnd, &mut cls_buf);
        let cls = String::from_utf16_lossy(&cls_buf[..n.max(0) as usize]);
        if cls == "BreezeOSTrayMenu"
            || cls == "NacreMenu"
            || cls == "TopLevelWindowForOverflowXamlIsland"
        {
            return BOOL(1);
        }
        let mut r = RECT::default();
        if GetWindowRect(hwnd, &mut r).is_ok()
            && (r.right - r.left) >= 40
            && (r.bottom - r.top) >= 24
        {
            *ctx.found = Some(hwnd);
            return BOOL(0);
        }
        BOOL(1)
    }
    let mut ctx = Ctx { before, ignore: ignore.0 as isize, found: &mut found };
    let _ = EnumWindows(Some(each), LPARAM(&mut ctx as *mut Ctx as isize));
    found
}

unsafe fn wait_stable_icon_rect(ov: HWND, el: &IUIAutomationElement) -> Option<RECT> {
    if let Ok(pat) = el.GetCurrentPattern(UIA_ScrollItemPatternId) {
        if let Ok(sc) = pat.cast::<IUIAutomationScrollItemPattern>() {
            let _ = sc.ScrollIntoView();
        }
    }
    let mut prev_ov = RECT::default();
    let mut prev_el = RECT::default();
    for _ in 0..16 {
        std::thread::sleep(Duration::from_millis(10));
        let mut cur_ov = RECT::default();
        let _ = GetWindowRect(ov, &mut cur_ov);
        let Ok(cur_el) = el.CurrentBoundingRectangle() else {
            return None;
        };
        if (cur_el.right - cur_el.left) > 4
            && (cur_el.bottom - cur_el.top) > 4
            && cur_ov.left == prev_ov.left
            && cur_ov.top == prev_ov.top
            && cur_el.left == prev_el.left
            && cur_el.top == prev_el.top
        {
            return Some(cur_el);
        }
        prev_ov = cur_ov;
        prev_el = cur_el;
    }
    el.CurrentBoundingRectangle()
        .ok()
        .filter(|r| (r.right - r.left) > 4 && (r.bottom - r.top) > 4)
}

unsafe fn position_popup_near(pop: HWND, sx: i32, sy: i32) {
    let mut r = RECT::default();
    if GetWindowRect(pop, &mut r).is_err() {
        return;
    }
    let (pw, ph) = (r.right - r.left, r.bottom - r.top);
    if pw < 20 || ph < 20 {
        return;
    }
    let mon = crate::monitors::at(sx, sy).area;
    let nx = sx.clamp(mon.x + 6, (mon.right() - pw - 6).max(mon.x + 6));
    let ny = sy.clamp(mon.y + 6, (mon.bottom() - ph - 6).max(mon.y + 6));
    let _ = SetWindowPos(pop, Some(HWND_TOPMOST), nx, ny, 0, 0, SWP_NOSIZE);
}

/// Opens the target app's native tray context menu directly at (sx, sy).
pub fn open_native_context_menu(item: &TrayItem, sx: i32, sy: i32) -> bool {
    if item.uia_index.is_none() && item.uia_name.is_empty() {
        return false;
    }
    let uia_name = item.uia_name.clone();
    let uia_index = item.uia_index;
    std::thread::spawn(move || unsafe {
        let com = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
        let before = snapshot_visible_popups();
        let ov_hwnd = find_overflow_hwnd().unwrap_or_default();

        let clicked = if let Some(ov) = HiddenOverflow::open() {
            if let Some(el) = find_uia_notify_element(ov.hwnd, &uia_name, uia_index) {
                if let Some(el_r) = wait_stable_icon_rect(ov.hwnd, &el) {
                    let mut ov_r = RECT::default();
                    let _ = GetWindowRect(ov.hwnd, &mut ov_r);
                    let mut orig_pt = POINT::default();
                    let _ = GetCursorPos(&mut orig_pt);
                    let cx = (el_r.left + el_r.right) / 2;
                    let cy = (el_r.top + el_r.bottom) / 2;
                    let lx = (cx - ov_r.left).max(0);
                    let ly = (cy - ov_r.top).max(0);
                    let hit_rgn = CreateRectRgn(lx, ly, lx + 2, ly + 2);
                    if !hit_rgn.0.is_null() {
                        let _ = SetWindowRgn(ov.hwnd, Some(hit_rgn), false);
                    }
                    let _ = SetWindowPos(ov.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE);
                    let _ = SetCursorPos(cx, cy);
                    std::thread::sleep(Duration::from_millis(8));
                    send_mouse(MOUSEEVENTF_RIGHTDOWN);
                    std::thread::sleep(Duration::from_millis(12));
                    send_mouse(MOUSEEVENTF_RIGHTUP);
                    let _ = SetCursorPos(orig_pt.x, orig_pt.y);
                    true
                } else {
                    false
                }
            } else {
                false
            }
        } else {
            false
        };

        if clicked {
            for _ in 0..30 {
                std::thread::sleep(Duration::from_millis(8));
                if let Ok(m) = FindWindowW(w!("#32768"), None) {
                    if !m.0.is_null() && IsWindowVisible(m).as_bool() {
                        position_popup_near(m, sx, sy);
                        break;
                    }
                }
                if let Some(pop) = find_new_popup(&before, ov_hwnd) {
                    position_popup_near(pop, sx, sy);
                    break;
                }
            }
        }
        if com {
            CoUninitialize();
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
