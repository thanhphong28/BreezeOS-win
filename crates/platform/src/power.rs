use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows::core::{w, GUID, PCSTR, PCWSTR};
use windows::core::BOOL;
use windows::Win32::Foundation::{CloseHandle, HLOCAL, HWND, LocalFree};
use windows::Win32::Security::Authentication::Identity::{GetUserNameExW, NameDisplay};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::System::Power::{
    GetSystemPowerStatus, PowerGetActiveScheme, PowerReadACValueIndex, PowerSetActiveScheme,
    PowerWriteACValueIndex, PowerWriteDCValueIndex, SYSTEM_POWER_STATUS,
};
use windows::Win32::System::Registry::{
    RegDeleteKeyValueW, RegGetValueW, RegOpenKeyExW, RegSetKeyValueW, HKEY, HKEY_CURRENT_USER,
    HKEY_LOCAL_MACHINE, KEY_READ, REG_DWORD, REG_SZ, RRF_RT_REG_DWORD, RRF_RT_REG_EXPAND_SZ,
    RRF_RT_REG_SZ,
};
use windows::Win32::System::Shutdown::LockWorkStation;
use windows::Win32::System::Threading::{
    OpenProcess, ProcessPowerThrottling, SetProcessInformation, PROCESS_POWER_THROTTLING_CURRENT_VERSION,
    PROCESS_POWER_THROTTLING_EXECUTION_SPEED, PROCESS_POWER_THROTTLING_STATE, PROCESS_SET_INFORMATION,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetWindowRect, GetWindowThreadProcessId, IsIconic, IsWindowVisible,
    SystemParametersInfoW, SPIF_SENDCHANGE, SPIF_UPDATEINIFILE, SPI_GETSCREENSAVEACTIVE,
    SPI_GETSCREENSAVESECURE, SPI_GETSCREENSAVETIMEOUT, SPI_SETSCREENSAVEACTIVE,
    SPI_SETSCREENSAVESECURE, SPI_SETSCREENSAVETIMEOUT, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
};

const SUB_VIDEO: GUID = GUID::from_u128(0x7516b95f_f776_4464_8c53_06167f40cc99);
const VIDEO_OFF: GUID = GUID::from_u128(0x3c0bc021_c8a8_4e07_a973_6b14cbcb2b7e);
const SUB_SLEEP: GUID = GUID::from_u128(0x238c9fa8_0aad_41ed_83f4_97be242c8f20);
const SLEEP_IDLE: GUID = GUID::from_u128(0x29f6c1db_86da_48c5_9fdb_f2b67b1f44da);

// Windows 11 Overlay Schemes (Modern Standby & Power Slider)
const OVERLAY_SAVER: GUID = GUID::from_u128(0x961cc777_2547_4f9d_8174_7d86181b8a7a);
const OVERLAY_PERF: GUID = GUID::from_u128(0xded574b5_45a0_4f42_8737_46345c09c238);

// Classic Power Plans fallback for Desktop systems where overlay schemes are disabled
const PLAN_SAVER: GUID = GUID::from_u128(0xa1841308_3541_4fab_bc81_f71556f20b4a);
const PLAN_BALANCED: GUID = GUID::from_u128(0x381b4222_f694_41f0_9685_ff5bb260df2e);
const PLAN_HIGH: GUID = GUID::from_u128(0x8c5e7fda_e8bf_4a96_9a85_a6e23a8c635c);

pub const TIMEOUT_MINUTES: [u32; 8] = [1, 2, 5, 10, 15, 30, 60, 0];

pub const OS_SAVERS: &[(&str, &str)] = &[
    ("Breeze Aurora", ""),
    ("Breeze Drift", ""),
    ("Minimal Clock", ""),
    ("Bubbles (Windows)", "Bubbles.scr"),
    ("Ribbons (Windows)", "Ribbons.scr"),
    ("Mystify (Windows)", "Mystify.scr"),
    ("Blank Screen", "scrnsave.scr"),
    ("Off", ""),
];

struct PowerCache {
    at: Instant,
    mode: u8,
    display_mins: u32,
    sleep_mins: u32,
}

static CACHE: Mutex<Option<PowerCache>> = Mutex::new(None);

fn invalidate_cache() {
    if let Ok(mut g) = CACHE.lock() {
        *g = None;
    }
}

fn powrprof_fn(name: &str) -> Option<unsafe extern "system" fn() -> isize> {
    unsafe {
        let m = LoadLibraryW(w!("powrprof.dll")).ok()?;
        let c = format!("{name}\0");
        GetProcAddress(m, PCSTR(c.as_ptr()))
    }
}

fn read_mode_raw() -> u8 {
    if let Some(f) = powrprof_fn("PowerGetEffectiveOverlayScheme") {
        let get: unsafe extern "system" fn(*mut GUID) -> u32 = unsafe { std::mem::transmute(f) };
        let mut g = GUID::zeroed();
        if unsafe { get(&mut g) } == 0 {
            if g == OVERLAY_SAVER {
                return 0;
            }
            if g == OVERLAY_PERF {
                return 2;
            }
            if g == GUID::zeroed() {
                // Check active base scheme in case desktop switched classic plans
                unsafe {
                    let mut sc: *mut GUID = std::ptr::null_mut();
                    if PowerGetActiveScheme(None, &mut sc).is_ok() && !sc.is_null() {
                        let active = *sc;
                        let _ = LocalFree(Some(HLOCAL(sc as *mut c_void)));
                        if active == PLAN_SAVER {
                            return 0;
                        }
                        if active == PLAN_HIGH {
                            return 2;
                        }
                    }
                }
                return 1;
            }
        }
    }
    unsafe {
        let mut sc: *mut GUID = std::ptr::null_mut();
        if PowerGetActiveScheme(None, &mut sc).is_ok() && !sc.is_null() {
            let active = *sc;
            let _ = LocalFree(Some(HLOCAL(sc as *mut c_void)));
            if active == PLAN_SAVER {
                return 0;
            }
            if active == PLAN_HIGH {
                return 2;
            }
        }
    }
    1
}

fn read_timeout_raw(sub: &GUID, set: &GUID) -> u32 {
    unsafe {
        let mut scheme: *mut GUID = std::ptr::null_mut();
        if PowerGetActiveScheme(None, &mut scheme).is_err() || scheme.is_null() {
            return 10;
        }
        let mut secs = 0u32;
        let ok = PowerReadACValueIndex(None, Some(scheme), Some(sub), Some(set), &mut secs).0 == 0;
        let _ = LocalFree(Some(HLOCAL(scheme as *mut c_void)));
        if ok { secs / 60 } else { 10 }
    }
}

fn cached_snapshot() -> (u8, u32, u32) {
    if let Ok(g) = CACHE.lock() {
        if let Some(c) = g.as_ref() {
            if c.at.elapsed() < Duration::from_secs(2) {
                return (c.mode, c.display_mins, c.sleep_mins);
            }
        }
    }
    let mode = read_mode_raw();
    let display_mins = read_timeout_raw(&SUB_VIDEO, &VIDEO_OFF);
    let sleep_mins = read_timeout_raw(&SUB_SLEEP, &SLEEP_IDLE);
    if let Ok(mut g) = CACHE.lock() {
        *g = Some(PowerCache { at: Instant::now(), mode, display_mins, sleep_mins });
    }
    (mode, display_mins, sleep_mins)
}

/// Returns `Some((percent, charging))` if the machine has a battery, or `None` on desktop PCs.
pub fn battery_status() -> Option<(u8, bool)> {
    let mut s = SYSTEM_POWER_STATUS::default();
    unsafe {
        if GetSystemPowerStatus(&mut s).is_err() || s.BatteryFlag & 128 != 0 || s.BatteryFlag == 255 {
            return None;
        }
    }
    Some((s.BatteryLifePercent.min(100), s.BatteryFlag & 8 != 0 || s.ACLineStatus == 1))
}

/// `0 = Low Power`, `1 = Balanced`, `2 = High Performance`.
pub fn power_mode() -> u8 {
    cached_snapshot().0
}

pub fn set_power_mode(mode: u8) -> bool {
    let mut applied = false;
    if let Some(f) = powrprof_fn("PowerSetActiveOverlayScheme") {
        let set: unsafe extern "system" fn(GUID) -> u32 = unsafe { std::mem::transmute(f) };
        let target = match mode {
            0 => OVERLAY_SAVER,
            2 => OVERLAY_PERF,
            _ => GUID::zeroed(),
        };
        if unsafe { set(target) } == 0 {
            applied = true;
        }
    }
    // Also switch classic scheme when overlay isn't supported or when switching back from classic plans
    if !applied || mode == 1 {
        let plan = match mode {
            0 => PLAN_SAVER,
            2 => PLAN_HIGH,
            _ => PLAN_BALANCED,
        };
        unsafe {
            if PowerSetActiveScheme(None, Some(&plan)).0 == 0 {
                applied = true;
            }
        }
    }
    invalidate_cache();
    applied
}

pub fn display_off_minutes() -> u32 {
    cached_snapshot().1
}

pub fn sleep_minutes() -> u32 {
    cached_snapshot().2
}

pub fn timeout_index(mins: u32) -> usize {
    if mins == 0 {
        return TIMEOUT_MINUTES.len() - 1;
    }
    let mut best = 0usize;
    let mut best_diff = u32::MAX;
    for (i, &m) in TIMEOUT_MINUTES.iter().enumerate() {
        if m == 0 {
            continue;
        }
        let d = mins.abs_diff(m);
        if d < best_diff {
            best_diff = d;
            best = i;
        }
    }
    best
}

fn write_timeout(sub: &GUID, set: &GUID, minutes: u32) -> bool {
    unsafe {
        let mut scheme: *mut GUID = std::ptr::null_mut();
        if PowerGetActiveScheme(None, &mut scheme).is_err() || scheme.is_null() {
            return false;
        }
        let secs = minutes.saturating_mul(60);
        let r1 = PowerWriteACValueIndex(None, scheme, Some(sub), Some(set), secs);
        let _ = PowerWriteDCValueIndex(None, scheme, Some(sub), Some(set), secs);
        let r2 = PowerSetActiveScheme(None, Some(scheme));
        let _ = LocalFree(Some(HLOCAL(scheme as *mut c_void)));
        invalidate_cache();
        r1.0 == 0 && r2.0 == 0
    }
}

pub fn set_display_off_minutes(minutes: u32) -> bool {
    write_timeout(&SUB_VIDEO, &VIDEO_OFF, minutes)
}

pub fn set_sleep_minutes(minutes: u32) -> bool {
    write_timeout(&SUB_SLEEP, &SLEEP_IDLE, minutes)
}

// ================= Screen Saver OS helpers =================

fn wz(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn reg_get_sz(root: HKEY, subkey: &str, name: &str) -> String {
    let mut buf = [0u16; 512];
    let mut cb = (buf.len() * 2) as u32;
    let (k, n) = (wz(subkey), wz(name));
    unsafe {
        if RegGetValueW(
            root,
            PCWSTR(k.as_ptr()),
            PCWSTR(n.as_ptr()),
            RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ,
            None,
            Some(buf.as_mut_ptr() as *mut c_void),
            Some(&mut cb),
        )
        .is_err()
        {
            return String::new();
        }
    }
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

pub fn sync_os_screensaver(saver_kind: u8, mins: u8, lock_after: bool) {
    let idx = (saver_kind as usize).min(OS_SAVERS.len() - 1);
    let scr = OS_SAVERS[idx].1;
    let flags = SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(SPIF_UPDATEINIFILE.0 | SPIF_SENDCHANGE.0);
    unsafe {
        if !scr.is_empty() && mins > 0 {
            let sys_root = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
            let full = format!("{sys_root}\\System32\\{scr}");
            let (k, n, v) = (wz("Control Panel\\Desktop"), wz("SCRNSAVE.EXE"), wz(&full));
            let _ = RegSetKeyValueW(
                HKEY_CURRENT_USER,
                PCWSTR(k.as_ptr()),
                PCWSTR(n.as_ptr()),
                REG_SZ.0,
                Some(v.as_ptr() as *const c_void),
                (v.len() * 2) as u32,
            );
            let _ = SystemParametersInfoW(SPI_SETSCREENSAVETIMEOUT, (mins as u32) * 60, None, flags);
            let _ = SystemParametersInfoW(SPI_SETSCREENSAVEACTIVE, 1, None, flags);
        } else if idx == 7 || mins == 0 {
            let (k, n) = (wz("Control Panel\\Desktop"), wz("SCRNSAVE.EXE"));
            let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, PCWSTR(k.as_ptr()), PCWSTR(n.as_ptr()));
            let _ = SystemParametersInfoW(SPI_SETSCREENSAVEACTIVE, 0, None, flags);
        } else {
            // Built-in BreezeOS screen saver handles idle overlay directly; keep OS .scr inactive so they don't fight.
            let _ = SystemParametersInfoW(SPI_SETSCREENSAVEACTIVE, 0, None, flags);
        }
        let _ = SystemParametersInfoW(SPI_SETSCREENSAVESECURE, u32::from(lock_after), None, flags);
    }
}

pub fn os_screensaver_secure() -> bool {
    unsafe {
        let mut sec = BOOL(0);
        let _ = SystemParametersInfoW(
            SPI_GETSCREENSAVESECURE,
            0,
            Some(&mut sec as *mut BOOL as *mut c_void),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        );
        if sec.as_bool() {
            return true;
        }
        let mut active = BOOL(0);
        let mut timeout = 0u32;
        let _ = SystemParametersInfoW(SPI_GETSCREENSAVEACTIVE, 0, Some(&mut active as *mut BOOL as *mut c_void), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0));
        let _ = SystemParametersInfoW(SPI_GETSCREENSAVETIMEOUT, 0, Some(&mut timeout as *mut u32 as *mut c_void), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0));
        let _ = (active, timeout);
        false
    }
}

pub fn preview_os_screensaver(saver_kind: u8) -> bool {
    let idx = (saver_kind as usize).min(OS_SAVERS.len() - 1);
    let scr = OS_SAVERS[idx].1;
    if scr.is_empty() {
        let cur = reg_get_sz(HKEY_CURRENT_USER, "Control Panel\\Desktop", "SCRNSAVE.EXE");
        if !cur.is_empty() && std::path::Path::new(&cur).exists() {
            let _ = std::process::Command::new(&cur).arg("/s").spawn();
            return true;
        }
        return false;
    }
    let sys_root = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
    let full = format!("{sys_root}\\System32\\{scr}");
    if std::path::Path::new(&full).exists() {
        let _ = std::process::Command::new(&full).arg("/s").spawn();
        return true;
    }
    false
}

// ================= Touch ID / Windows Hello & Password =================

#[derive(Clone, Debug)]
pub struct HelloStatus {
    pub full_name: String,
    pub account_name: String,
    pub winbio_available: bool,
    pub pin_configured: bool,
    pub require_lock_on_wake: bool,
}

fn reg_key_exists(root: HKEY, subkey: &str) -> bool {
    let k = wz(subkey);
    let mut h = HKEY::default();
    unsafe {
        if RegOpenKeyExW(root, PCWSTR(k.as_ptr()), Some(0), KEY_READ, &mut h).is_ok() {
            let _ = windows::Win32::System::Registry::RegCloseKey(h);
            true
        } else {
            false
        }
    }
}

fn reg_get_dword(root: HKEY, subkey: &str, name: &str) -> Option<u32> {
    let (k, n) = (wz(subkey), wz(name));
    let mut v = 0u32;
    let mut cb = 4u32;
    unsafe {
        RegGetValueW(
            root,
            PCWSTR(k.as_ptr()),
            PCWSTR(n.as_ptr()),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut v as *mut u32 as *mut c_void),
            Some(&mut cb),
        )
        .ok()
        .map(|_| v).ok()
    }
}

pub fn user_display_name() -> String {
    unsafe {
        let mut buf = [0u16; 256];
        let mut len = buf.len() as u32;
        if GetUserNameExW(NameDisplay, Some( windows::core::PWSTR(buf.as_mut_ptr()) ), &mut len) && len > 0 {
            let s = String::from_utf16_lossy(&buf[..len as usize]).trim().to_string();
            if !s.is_empty() {
                return s;
            }
        }
    }
    std::env::var("USERNAME").unwrap_or_else(|_| "User".into())
}

pub fn hello_status() -> HelloStatus {
    let account_name = std::env::var("USERNAME").unwrap_or_else(|_| "User".into());
    let full_name = user_display_name();
    let winbio_available = reg_key_exists(
        HKEY_LOCAL_MACHINE,
        "SYSTEM\\CurrentControlSet\\Services\\WbioSrvc",
    ) && (reg_key_exists(
        HKEY_LOCAL_MACHINE,
        "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\WinBio\\SensorInfo",
    ) || reg_key_exists(
        HKEY_LOCAL_MACHINE,
        "SYSTEM\\CurrentControlSet\\Enum\\USB",
    ));
    let pin_configured = reg_key_exists(
        HKEY_LOCAL_MACHINE,
        "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Authentication\\LogonUI\\NGC",
    ) || reg_get_dword(
        HKEY_CURRENT_USER,
        "Software\\Microsoft\\Windows\\CurrentVersion\\WinBio",
        " EnrolledFactors",
    )
    .is_some();
    let require_lock_on_wake = os_screensaver_secure()
        || reg_get_dword(
            HKEY_CURRENT_USER,
            "Control Panel\\Desktop",
            "DelayLockInterval",
        )
        .unwrap_or(0)
            == 0;
    HelloStatus {
        full_name,
        account_name,
        winbio_available,
        pin_configured,
        require_lock_on_wake,
    }
}

pub fn set_require_lock_on_wake(on: bool) {
    let flags = SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(SPIF_UPDATEINIFILE.0 | SPIF_SENDCHANGE.0);
    unsafe {
        let _ = SystemParametersInfoW(SPI_SETSCREENSAVESECURE, u32::from(on), None, flags);
        let (k, n) = (wz("Control Panel\\Desktop"), wz("DelayLockInterval"));
        let val: u32 = if on { 0 } else { 300 };
        let _ = RegSetKeyValueW(
            HKEY_CURRENT_USER,
            PCWSTR(k.as_ptr()),
            PCWSTR(n.as_ptr()),
            REG_DWORD.0,
            Some(&val as *const u32 as *const c_void),
            4,
        );
    }
}

pub fn lock_workstation() {
    unsafe {
        let _ = LockWorkStation();
    }
}

// ================= App Nap (EcoQoS for background idle apps) & Game Mode =================

struct NapState {
    hidden_since: HashMap<u32, Instant>,
    throttled: HashSet<u32>,
}

static NAP: Mutex<Option<NapState>> = Mutex::new(None);

fn set_process_eco_qos(pid: u32, eco: bool) -> bool {
    unsafe {
        let Ok(h) = OpenProcess(PROCESS_SET_INFORMATION, false, pid) else {
            return false;
        };
        let state = PROCESS_POWER_THROTTLING_STATE {
            Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
            ControlMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
            StateMask: if eco { PROCESS_POWER_THROTTLING_EXECUTION_SPEED } else { 0 },
        };
        let ok = SetProcessInformation(
            h,
            ProcessPowerThrottling,
            &state as *const _ as *const c_void,
            std::mem::size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32,
        )
        .is_ok();
        let _ = CloseHandle(h);
        ok
    }
}

pub fn tick_app_nap(enabled: bool) {
    let mut guard = NAP.lock().unwrap_or_else(|e| e.into_inner());
    let st = guard.get_or_insert_with(|| NapState {
        hidden_since: HashMap::new(),
        throttled: HashSet::new(),
    });
    if !enabled {
        for pid in st.throttled.drain() {
            set_process_eco_qos(pid, false);
        }
        st.hidden_since.clear();
        return;
    }

    let self_pid = std::process::id();
    let fg_hwnd = unsafe { GetForegroundWindow() };
    let mut fg_pid = 0u32;
    if !fg_hwnd.0.is_null() {
        unsafe {
            GetWindowThreadProcessId(fg_hwnd, Some(&mut fg_pid));
        }
    }

    let wins = crate::wins::enumerate::list(self_pid);
    let mut visible_pids = HashSet::new();
    let mut all_app_pids = HashSet::new();
    visible_pids.insert(self_pid);
    if fg_pid != 0 {
        visible_pids.insert(fg_pid);
    }
    for w in &wins {
        let hwnd = HWND(w.hwnd as *mut c_void);
        let mut pid = 0u32;
        unsafe {
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
        }
        if pid == 0 || pid == self_pid {
            continue;
        }
        all_app_pids.insert(pid);
        let iconic = unsafe { IsIconic(hwnd).as_bool() };
        let vis = unsafe { IsWindowVisible(hwnd).as_bool() };
        if vis && !iconic {
            visible_pids.insert(pid);
        }
    }

    // Unthrottle anything now visible or gone
    let still_throttled: Vec<u32> = st.throttled.iter().copied().collect();
    for pid in still_throttled {
        if visible_pids.contains(&pid) || !all_app_pids.contains(&pid) {
            set_process_eco_qos(pid, false);
            st.throttled.remove(&pid);
            st.hidden_since.remove(&pid);
        }
    }

    let now = Instant::now();
    st.hidden_since.retain(|pid, _| all_app_pids.contains(pid) && !visible_pids.contains(pid));
    for pid in all_app_pids {
        if visible_pids.contains(&pid) || st.throttled.contains(&pid) {
            continue;
        }
        let since = *st.hidden_since.entry(pid).or_insert(now);
        if now.duration_since(since) >= Duration::from_secs(30) {
            if set_process_eco_qos(pid, true) {
                st.throttled.insert(pid);
            }
        }
    }
}

const NON_GAME_EXES: &[&str] = &[
    "explorer", "breezeos", "chrome", "msedge", "firefox", "brave", "opera", "vivaldi", "arc",
    "code", "devenv", "discord", "spotify", "slack", "teams", "zalo", "telegram", "vlc", "mpv",
    "obs64", "riotclientux", "riotclientservices", "steam", "steamwebhelper", "epicgameslauncher",
    "battle.net", "upc", "eadesktop", "galaxyclient", "taskmgr", "windowsterminal", "powershell",
    "cmd", "applicationframehost", "systemsettings",
];

/// Detects whether a fullscreen game (excluding browsers, desktop tools, and game launchers) is active in front.
pub fn is_fullscreen_game_active() -> bool {
    unsafe {
        let fg = GetForegroundWindow();
        if fg.0.is_null() || !IsWindowVisible(fg).as_bool() || IsIconic(fg).as_bool() {
            return false;
        }
        let mut r = windows::Win32::Foundation::RECT::default();
        if GetWindowRect(fg, &mut r).is_err() {
            return false;
        }
        let mon = crate::monitors::at((r.left + r.right) / 2, (r.top + r.bottom) / 2).area;
        let covers_screen = r.left <= mon.x + 2
            && r.top <= mon.y + 2
            && r.right >= mon.right() - 2
            && r.bottom >= mon.bottom() - 2;
        if !covers_screen {
            return false;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(fg, Some(&mut pid));
        if pid == 0 || pid == std::process::id() {
            return false;
        }
        let Some(exe) = crate::process::exe_path(pid) else {
            return false;
        };
        let stem = exe
            .rsplit(['\\', '/'])
            .next()
            .unwrap_or(&exe)
            .to_ascii_lowercase();
        let stem = stem.strip_suffix(".exe").unwrap_or(&stem);
        if stem.is_empty() || NON_GAME_EXES.contains(&stem) {
            return false;
        }
        // System binaries under C:\Windows are never games
        if exe.to_ascii_lowercase().starts_with("c:\\windows\\") {
            return false;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timeout_steps_map_cleanly() {
        assert_eq!(timeout_index(0), TIMEOUT_MINUTES.len() - 1);
        assert_eq!(TIMEOUT_MINUTES[timeout_index(5)], 5);
        assert_eq!(TIMEOUT_MINUTES[timeout_index(14)], 15);
    }

    #[test]
    fn power_queries_do_not_panic() {
        let mode = power_mode();
        assert!(mode <= 2);
        let _ = display_off_minutes();
        let _ = sleep_minutes();
        let h = hello_status();
        assert!(!h.account_name.is_empty());
    }
}
