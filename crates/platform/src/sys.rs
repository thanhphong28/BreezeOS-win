use std::sync::atomic::{AtomicU8, Ordering};
use windows::core::{w, GUID};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_REMOTESESSION};

#[link(name = "user32")]
extern "system" {
    fn RegisterPowerSettingNotification(recipient: isize, guid: *const GUID, flags: u32) -> isize;
    fn UnregisterPowerSettingNotification(handle: isize) -> i32;
}

const GUID_ACDC_POWER_SOURCE: GUID = GUID::from_u128(0x5d3e9a59_e9d5_4b00_a6bd_ff34ff516548);
const GUID_BATTERY_PERCENTAGE_REMAINING: GUID = GUID::from_u128(0xa7ad8041_b45a_4cae_87a3_eecbb468a9e1);
const GUID_POWERSCHEME_PERSONALITY: GUID = GUID::from_u128(0x245d8541_3943_4422_b025_13a784f679b7);

pub struct PowerWatch {
    handles: [isize; 3],
}

impl Drop for PowerWatch {
    fn drop(&mut self) {
        for h in self.handles {
            if h != 0 {
                unsafe {
                    let _ = UnregisterPowerSettingNotification(h);
                }
            }
        }
    }
}

/// Subscribes `hwnd` to Modern Standby (`S0 Low Power Idle`) AC/DC source, battery percentage,
/// and power personality broadcasts (`WM_POWERBROADCAST` / `PBT_POWERSETTINGCHANGE`).
pub fn register_power_notifications(hwnd: HWND) -> PowerWatch {
    let raw = hwnd.0 as isize;
    if raw == 0 {
        return PowerWatch { handles: [0; 3] };
    }
    unsafe {
        PowerWatch {
            handles: [
                RegisterPowerSettingNotification(raw, &GUID_ACDC_POWER_SOURCE, 0),
                RegisterPowerSettingNotification(raw, &GUID_BATTERY_PERCENTAGE_REMAINING, 0),
                RegisterPowerSettingNotification(raw, &GUID_POWERSCHEME_PERSONALITY, 0),
            ],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Conditions {
    pub transparency: bool,
    pub battery_saver: bool,
    pub remote_session: bool,
}

pub fn conditions() -> Conditions {
    let mut v = 1u32;
    let mut size = 4u32;
    let transparency = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("EnableTransparency"),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut v as *mut u32 as *mut _),
            Some(&mut size),
        )
        .is_err()
            || v != 0
    };
    let mut ps = SYSTEM_POWER_STATUS::default();
    let battery_saver = unsafe { GetSystemPowerStatus(&mut ps).is_ok() && ps.SystemStatusFlag & 1 != 0 };
    let remote_session = unsafe { GetSystemMetrics(SM_REMOTESESSION) != 0 };
    Conditions { transparency, battery_saver, remote_session }
}

fn fake_battery() -> Option<(u8, bool)> {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    let start = *START.get_or_init(std::time::Instant::now);
    let base = std::env::var("NACRE_FAKE_BATTERY").ok()?.parse::<u8>().ok()?.min(100);
    let drop = (start.elapsed().as_secs() / 60) as u8;
    Some((base.saturating_sub(drop), false))
}

static LAST_BATT_PCT: AtomicU8 = AtomicU8::new(255);
static LAST_BATT_CHG: AtomicU8 = AtomicU8::new(255);

/// Pure decoder for Win32 `SYSTEM_POWER_STATUS` handling transient Embedded Controller (`0xFF`)
/// states during AC/DC switching on Windows 11 laptops.
pub fn decode_power_status(ac_line: u8, flag: u8, pct: u8, prev_pct: Option<u8>, prev_chg: Option<bool>) -> Option<(u8, bool)> {
    // True desktop "no system battery" sets bit 128 (`0x80`), whereas `0xFF` (`255`) means
    // "unknown / EC transitioning" and also has bit 128 set — never confuse `0xFF` with desktop!
    if flag != 255 && (flag & 128 != 0) {
        return None;
    }
    let resolved_pct = if pct <= 100 { pct } else { prev_pct? };
    let charging = if ac_line == 1 || (flag != 255 && (flag & 8 != 0)) {
        true
    } else if ac_line == 0 {
        false
    } else {
        prev_chg.unwrap_or(false)
    };
    Some((resolved_pct, charging))
}

pub fn battery() -> Option<(u8, bool)> {
    if let Some(f) = fake_battery() {
        return Some(f);
    }
    let mut ps = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut ps).ok()? };
    let prev_pct = match LAST_BATT_PCT.load(Ordering::Relaxed) {
        p if p <= 100 => Some(p),
        _ => None,
    };
    let prev_chg = match LAST_BATT_CHG.load(Ordering::Relaxed) {
        0 => Some(false),
        1 => Some(true),
        _ => None,
    };
    let res = decode_power_status(ps.ACLineStatus, ps.BatteryFlag, ps.BatteryLifePercent, prev_pct, prev_chg);
    if let Some((p, c)) = res {
        LAST_BATT_PCT.store(p, Ordering::Relaxed);
        LAST_BATT_CHG.store(u8::from(c), Ordering::Relaxed);
    }
    res
}

pub fn accent_color() -> Option<[u8; 3]> {
    let mut v: u32 = 0;
    let mut size = std::mem::size_of::<u32>() as u32;
    unsafe {
        RegGetValueW(HKEY_CURRENT_USER, w!("Software\\Microsoft\\Windows\\DWM"), w!("AccentColor"), RRF_RT_REG_DWORD, None, Some(&mut v as *mut u32 as *mut _), Some(&mut size)).ok().ok()?;
    }
    Some([(v & 0xFF) as u8, ((v >> 8) & 0xFF) as u8, ((v >> 16) & 0xFF) as u8])
}

pub fn screen_size() -> (i32, i32) {
    if let Some(p) = std::env::var_os("NACRE_SCREEN_FILE") {
        if let Ok(text) = std::fs::read_to_string(p) {
            if let Some((w, h)) = text.trim().split_once('x') {
                if let (Ok(w), Ok(h)) = (w.parse(), h.parse()) {
                    return (w, h);
                }
            }
        }
    }
    unsafe { (GetSystemMetrics(windows::Win32::UI::WindowsAndMessaging::SM_CXSCREEN), GetSystemMetrics(windows::Win32::UI::WindowsAndMessaging::SM_CYSCREEN)) }
}

pub fn apps_dark() -> bool {
    let mut v = 1u32;
    let mut size = 4u32;
    let ok = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut v as *mut u32 as *mut _),
            Some(&mut size),
        )
        .is_ok()
    };
    ok && v == 0
}

pub fn screen_luma(points: &[(i32, i32)]) -> Option<f32> {
    use windows::Win32::Graphics::Gdi::{GetDC, GetPixel, ReleaseDC};
    unsafe {
        let dc = GetDC(None);
        if dc.is_invalid() {
            return None;
        }
        let (mut sum, mut n) = (0.0f32, 0u32);
        for (x, y) in points {
            let c = GetPixel(dc, *x, *y).0;
            if c == 0xFFFF_FFFF {
                continue;
            }
            let (r, g, b) = ((c & 0xFF) as f32, ((c >> 8) & 0xFF) as f32, ((c >> 16) & 0xFF) as f32);
            sum += (0.2126 * r + 0.7152 * g + 0.0722 * b) / 255.0;
            n += 1;
        }
        ReleaseDC(None, dc);
        (n > 0).then(|| sum / n as f32)
    }
}

pub fn cpu_times() -> Option<(u64, u64)> {
    use windows::Win32::Foundation::FILETIME;
    let (mut idle, mut kernel, mut user) = (FILETIME::default(), FILETIME::default(), FILETIME::default());
    unsafe { windows::Win32::System::Threading::GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)).ok()? };
    let v = |f: FILETIME| ((f.dwHighDateTime as u64) << 32) | f.dwLowDateTime as u64;
    Some((v(idle), v(kernel) + v(user)))
}

pub fn memory_load() -> Option<u8> {
    use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    let mut m = MEMORYSTATUSEX { dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    unsafe { GlobalMemoryStatusEx(&mut m).ok()? };
    Some(m.dwMemoryLoad.min(100) as u8)
}

pub fn utc_offset_min() -> i32 {
    use windows::Win32::System::Time::{GetTimeZoneInformation, TIME_ZONE_INFORMATION};
    let mut tz = TIME_ZONE_INFORMATION::default();
    let r = unsafe { GetTimeZoneInformation(&mut tz) };
    let dst = if r == 2 { tz.DaylightBias } else { tz.StandardBias };
    -(tz.Bias + dst)
}

static TRIM_GEN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static TRIM_RUNNING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static TRIM_DUE_MS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Places the calling background worker thread into Windows 11 Efficiency Mode (EcoQoS)
/// with below-normal scheduling priority so background work never steals turbo clocks
/// or frame budget from the 60fps UI compositor thread.
pub fn set_thread_eco_qos() {
    use windows::Win32::System::Threading::{
        GetCurrentThread, SetThreadInformation, SetThreadPriority, ThreadPowerThrottling,
        THREAD_POWER_THROTTLING_CURRENT_VERSION, THREAD_POWER_THROTTLING_EXECUTION_SPEED,
        THREAD_POWER_THROTTLING_STATE, THREAD_PRIORITY_BELOW_NORMAL,
    };
    unsafe {
        let thread = GetCurrentThread();
        let _ = SetThreadPriority(thread, THREAD_PRIORITY_BELOW_NORMAL);
        let state = THREAD_POWER_THROTTLING_STATE {
            Version: THREAD_POWER_THROTTLING_CURRENT_VERSION,
            ControlMask: THREAD_POWER_THROTTLING_EXECUTION_SPEED,
            StateMask: THREAD_POWER_THROTTLING_EXECUTION_SPEED,
        };
        let _ = SetThreadInformation(
            thread,
            ThreadPowerThrottling,
            &state as *const _ as *const _,
            std::mem::size_of::<THREAD_POWER_THROTTLING_STATE>() as u32,
        );
    }
}

/// Milliseconds elapsed since the last system-wide keyboard, mouse, or touch input.
pub fn idle_ms() -> u64 {
    use windows::Win32::System::SystemInformation::GetTickCount;
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
    let mut info = LASTINPUTINFO {
        cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    unsafe {
        if GetLastInputInfo(&mut info).as_bool() {
            GetTickCount().wrapping_sub(info.dwTime) as u64
        } else {
            0
        }
    }
}

pub fn trim_memory() {
    use windows::Win32::System::Threading::{GetCurrentProcess, SetProcessWorkingSetSize};
    unsafe {
        let _ = SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
    }
}

pub fn trim_later(ms: u64) {
    use std::sync::atomic::Ordering;
    let now = unsafe { windows::Win32::System::SystemInformation::GetTickCount64() };
    TRIM_DUE_MS.store(now.saturating_add(ms), Ordering::Relaxed);
    let _ = TRIM_GEN.fetch_add(1, Ordering::Relaxed);
    if TRIM_RUNNING.compare_exchange(false, true, Ordering::AcqRel, Ordering::Relaxed).is_err() {
        return;
    }
    let ok = std::thread::Builder::new().name("breezeos-trim".into()).spawn(move || {
        set_thread_eco_qos();
        loop {
            let cur = unsafe { windows::Win32::System::SystemInformation::GetTickCount64() };
            let due = TRIM_DUE_MS.load(Ordering::Relaxed);
            if cur >= due {
                trim_memory();
                TRIM_RUNNING.store(false, Ordering::Release);
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis((due - cur).min(2000)));
        }
    });
    if ok.is_err() {
        TRIM_RUNNING.store(false, Ordering::Release);
    }
}

#[cfg(test)]
mod tests {
    use super::decode_power_status;

    #[test]
    fn handles_ec_unknown_transition_and_ac_line_charging() {
        // AC online immediately marks charging even before BatteryFlag bit 8 flips
        assert_eq!(decode_power_status(1, 0, 42, None, None), Some((42, true)));
        // BatteryFlag 0xFF (unknown during EC plug/unplug transition) preserves last known pct instead of returning None
        assert_eq!(decode_power_status(1, 255, 255, Some(42), Some(false)), Some((42, true)));
        assert_eq!(decode_power_status(0, 255, 255, Some(42), Some(true)), Some((42, false)));
        // True desktop PC (flag = 128, not 255) returns None
        assert_eq!(decode_power_status(1, 128, 255, Some(42), Some(true)), None);
    }
}
