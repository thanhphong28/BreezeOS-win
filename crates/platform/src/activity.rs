use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::sync::Mutex;
use std::time::Instant;
use windows::Win32::Foundation::{CloseHandle, FILETIME, HWND, LPARAM, WPARAM};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, GetSystemInfo, MEMORYSTATUSEX, SYSTEM_INFO};
use windows::Win32::System::Threading::{
    GetProcessIoCounters, GetProcessTimes, GetSystemTimes, OpenProcess, TerminateProcess, IO_COUNTERS,
    PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetWindowThreadProcessId, IsWindowVisible, PostMessageW, WM_CLOSE,
};

#[derive(Clone, Debug)]
pub struct ProcEntry {
    pub pid: u32,
    pub name: String,
    pub exe: String,
    pub cpu_pct: f32,
    pub mem_bytes: u64,
    pub threads: u32,
    pub read_bps: u64,
    pub write_bps: u64,
    pub read_total: u64,
    pub write_total: u64,
    pub energy_impact: f32,
    pub is_app: bool,
}

#[derive(Clone, Debug)]
pub struct ActivitySnapshot {
    pub procs: Vec<ProcEntry>,
    pub cpu_user: f32,
    pub cpu_sys: f32,
    pub cpu_idle: f32,
    pub cpu_history: Vec<f32>,
    pub mem_total: u64,
    pub mem_used: u64,
    pub mem_avail: u64,
    pub swap_used: u64,
    pub mem_pressure: f32,
    pub mem_history: Vec<f32>,
    pub total_read_bps: u64,
    pub total_write_bps: u64,
    pub thread_count: u32,
    pub proc_count: usize,
    pub cores: u32,
}

impl Default for ActivitySnapshot {
    fn default() -> Self {
        Self {
            procs: Vec::new(),
            cpu_user: 0.0,
            cpu_sys: 0.0,
            cpu_idle: 100.0,
            cpu_history: vec![0.0; 60],
            mem_total: 1,
            mem_used: 0,
            mem_avail: 1,
            swap_used: 0,
            mem_pressure: 0.0,
            mem_history: vec![0.0; 60],
            total_read_bps: 0,
            total_write_bps: 0,
            thread_count: 0,
            proc_count: 0,
            cores: 1,
        }
    }
}

struct PrevProc {
    cpu_100ns: u64,
    read_bytes: u64,
    write_bytes: u64,
}

struct Sampler {
    last_at: Option<Instant>,
    last_sys_idle: u64,
    last_sys_kernel: u64,
    last_sys_user: u64,
    prev: HashMap<u32, PrevProc>,
    exe_cache: HashMap<u32, String>,
    cpu_hist: Vec<f32>,
    mem_hist: Vec<f32>,
    cores: u32,
}

static SAMPLER: Mutex<Option<Sampler>> = Mutex::new(None);

fn ft_u64(ft: FILETIME) -> u64 {
    ((ft.dwHighDateTime as u64) << 32) | (ft.dwLowDateTime as u64)
}

fn logical_cores() -> u32 {
    unsafe {
        let mut si = SYSTEM_INFO::default();
        GetSystemInfo(&mut si);
        si.dwNumberOfProcessors.max(1)
    }
}

pub fn sample() -> ActivitySnapshot {
    let mut guard = SAMPLER.lock().unwrap_or_else(|e| e.into_inner());
    let s = guard.get_or_insert_with(|| Sampler {
        last_at: None,
        last_sys_idle: 0,
        last_sys_kernel: 0,
        last_sys_user: 0,
        prev: HashMap::new(),
        exe_cache: HashMap::new(),
        cpu_hist: vec![0.0; 60],
        mem_hist: vec![0.0; 60],
        cores: logical_cores(),
    });

    let now = Instant::now();
    let dt_sec = s
        .last_at
        .map(|t| now.duration_since(t).as_secs_f64().max(0.05))
        .unwrap_or(1.0);
    s.last_at = Some(now);

    // 1. System CPU times
    let (mut idle_ft, mut kern_ft, mut user_ft) = (FILETIME::default(), FILETIME::default(), FILETIME::default());
    let (mut cpu_user, mut cpu_sys, mut cpu_idle) = (0.0f32, 0.0f32, 100.0f32);
    unsafe {
        if GetSystemTimes(Some(&mut idle_ft), Some(&mut kern_ft), Some(&mut user_ft)).is_ok() {
            let (idle, kern, user) = (ft_u64(idle_ft), ft_u64(kern_ft), ft_u64(user_ft));
            let d_idle = idle.saturating_sub(s.last_sys_idle);
            let d_kern = kern.saturating_sub(s.last_sys_kernel);
            let d_user = user.saturating_sub(s.last_sys_user);
            let total = d_kern.saturating_add(d_user);
            if s.last_sys_kernel > 0 && total > 0 {
                let busy_kern = d_kern.saturating_sub(d_idle);
                cpu_sys = ((busy_kern as f64 / total as f64) * 100.0).clamp(0.0, 100.0) as f32;
                cpu_user = ((d_user as f64 / total as f64) * 100.0).clamp(0.0, 100.0) as f32;
                cpu_idle = (100.0 - cpu_sys - cpu_user).clamp(0.0, 100.0);
            }
            s.last_sys_idle = idle;
            s.last_sys_kernel = kern;
            s.last_sys_user = user;
        }
    }
    s.cpu_hist.push((cpu_user + cpu_sys).clamp(0.0, 100.0));
    if s.cpu_hist.len() > 60 {
        s.cpu_hist.remove(0);
    }

    // 2. Physical & Swap Memory + Memory Pressure
    let mut ms = MEMORYSTATUSEX {
        dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    unsafe {
        let _ = GlobalMemoryStatusEx(&mut ms);
    }
    let mem_total = ms.ullTotalPhys.max(1);
    let mem_avail = ms.ullAvailPhys.min(mem_total);
    let mem_used = mem_total.saturating_sub(mem_avail);
    let commit_total = ms.ullTotalPageFile.saturating_sub(ms.ullAvailPageFile);
    let swap_used = commit_total.saturating_sub(mem_used);
    let phys_ratio = mem_used as f32 / mem_total as f32;
    let commit_ratio = if ms.ullTotalPageFile > 0 {
        commit_total as f32 / ms.ullTotalPageFile as f32
    } else {
        phys_ratio
    };
    let mem_pressure = ((phys_ratio * 0.72 + commit_ratio * 0.28) * 100.0).clamp(0.0, 100.0);
    s.mem_hist.push(mem_pressure);
    if s.mem_hist.len() > 60 {
        s.mem_hist.remove(0);
    }

    // 3. Identify GUI application PIDs
    let mut app_pids = HashSet::new();
    for w in crate::wins::enumerate::list(0) {
        let hwnd = HWND(w.hwnd as *mut c_void);
        if unsafe { IsWindowVisible(hwnd).as_bool() } {
            let mut pid = 0u32;
            unsafe {
                GetWindowThreadProcessId(hwnd, Some(&mut pid));
            }
            if pid != 0 {
                app_pids.insert(pid);
            }
        }
    }

    // 4. Enumerate processes via ToolHelp
    let mut procs = Vec::with_capacity(256);
    let mut next_prev = HashMap::with_capacity(256);
    let mut total_threads = 0u32;
    let mut total_read_bps = 0u64;
    let mut total_write_bps = 0u64;
    let wall_100ns = (dt_sec * 10_000_000.0 * s.cores as f64).max(1.0);

    unsafe {
        if let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) {
            let mut pe = PROCESSENTRY32W {
                dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
                ..Default::default()
            };
            if Process32FirstW(snap, &mut pe).is_ok() {
                loop {
                    let pid = pe.th32ProcessID;
                    if pid != 0 {
                        let end = pe.szExeFile.iter().position(|&c| c == 0).unwrap_or(pe.szExeFile.len());
                        let raw_name = String::from_utf16_lossy(&pe.szExeFile[..end]);
                        let name = raw_name.strip_suffix(".exe").unwrap_or(&raw_name).to_string();
                        let threads = pe.cntThreads;
                        total_threads = total_threads.saturating_add(threads);

                        let mut mem_bytes = 0u64;
                        let mut cpu_100ns = 0u64;
                        let mut read_bytes = 0u64;
                        let mut write_bytes = 0u64;

                        if let Ok(hp) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
                            let mut pmc = PROCESS_MEMORY_COUNTERS {
                                cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
                                ..Default::default()
                            };
                            if K32GetProcessMemoryInfo(hp, &mut pmc, pmc.cb).as_bool() {
                                mem_bytes = pmc.WorkingSetSize as u64;
                            }
                            let (mut cr, mut ex, mut kr, mut us) = (
                                FILETIME::default(),
                                FILETIME::default(),
                                FILETIME::default(),
                                FILETIME::default(),
                            );
                            if GetProcessTimes(hp, &mut cr, &mut ex, &mut kr, &mut us).is_ok() {
                                cpu_100ns = ft_u64(kr).saturating_add(ft_u64(us));
                            }
                            let mut io = IO_COUNTERS::default();
                            if GetProcessIoCounters(hp, &mut io).is_ok() {
                                read_bytes = io.ReadTransferCount;
                                write_bytes = io.WriteTransferCount;
                            }
                            let _ = CloseHandle(hp);
                        }

                        let (cpu_pct, read_bps, write_bps) = if let Some(p) = s.prev.get(&pid) {
                            let dc = cpu_100ns.saturating_sub(p.cpu_100ns);
                            let dr = read_bytes.saturating_sub(p.read_bytes);
                            let dw = write_bytes.saturating_sub(p.write_bytes);
                            let cpu = ((dc as f64 / wall_100ns) * 100.0).clamp(0.0, 100.0) as f32;
                            (cpu, (dr as f64 / dt_sec) as u64, (dw as f64 / dt_sec) as u64)
                        } else {
                            (0.0, 0, 0)
                        };

                        total_read_bps = total_read_bps.saturating_add(read_bps);
                        total_write_bps = total_write_bps.saturating_add(write_bps);
                        next_prev.insert(pid, PrevProc { cpu_100ns, read_bytes, write_bytes });

                        let exe = s
                            .exe_cache
                            .entry(pid)
                            .or_insert_with(|| crate::process::exe_path(pid).unwrap_or_default())
                            .clone();

                        let io_mb = (read_bps + write_bps) as f32 / (1024.0 * 1024.0);
                        let energy_impact = (cpu_pct * 1.35 + io_mb * 0.8 + if app_pids.contains(&pid) { 0.2 } else { 0.0 }).clamp(0.0, 100.0);

                        procs.push(ProcEntry {
                            pid,
                            name,
                            exe,
                            cpu_pct,
                            mem_bytes,
                            threads,
                            read_bps,
                            write_bps,
                            read_total: read_bytes,
                            write_total: write_bytes,
                            energy_impact,
                            is_app: app_pids.contains(&pid),
                        });
                    }
                    if Process32NextW(snap, &mut pe).is_err() {
                        break;
                    }
                }
            }
            let _ = CloseHandle(snap);
        }
    }

    if s.exe_cache.len() > 1024 {
        s.exe_cache.retain(|pid, _| next_prev.contains_key(pid));
    }
    s.prev = next_prev;
    let proc_count = procs.len();

    ActivitySnapshot {
        procs,
        cpu_user,
        cpu_sys,
        cpu_idle,
        cpu_history: s.cpu_hist.clone(),
        mem_total,
        mem_used,
        mem_avail,
        swap_used,
        mem_pressure,
        mem_history: s.mem_hist.clone(),
        total_read_bps,
        total_write_bps,
        thread_count: total_threads,
        proc_count,
        cores: s.cores,
    }
}

/// Requests all visible windows of `pid` to close gracefully via `WM_CLOSE`.
pub fn quit_graceful(pid: u32) -> bool {
    if pid == 0 || pid == std::process::id() {
        return false;
    }
    let mut sent = false;
    for w in crate::wins::enumerate::list(std::process::id()) {
        let hwnd = HWND(w.hwnd as *mut c_void);
        let mut wpid = 0u32;
        unsafe {
            GetWindowThreadProcessId(hwnd, Some(&mut wpid));
            if wpid == pid {
                let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
                sent = true;
            }
        }
    }
    sent
}

/// Immediately terminates `pid` (used only when the user explicitly clicks Force Quit).
pub fn force_quit(pid: u32) -> bool {
    if pid == 0 || pid == std::process::id() {
        return false;
    }
    unsafe {
        let Ok(h) = OpenProcess(PROCESS_TERMINATE, false, pid) else {
            return false;
        };
        let ok = TerminateProcess(h, 1).is_ok();
        let _ = CloseHandle(h);
        ok
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn activity_sampler_collects_live_processes_and_memory() {
        let s1 = sample();
        assert!(!s1.procs.is_empty());
        assert!(s1.mem_total > 0 && s1.mem_used > 0);
        assert!(s1.cores >= 1);
    }
}
