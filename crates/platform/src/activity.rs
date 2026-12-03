//! Read-only process sampling. CPU is normalized to total machine capacity.
use std::collections::HashMap;
use std::time::Instant;
use windows::Win32::Foundation::{CloseHandle, FILETIME};
use windows::Win32::System::Diagnostics::ToolHelp::*;
use windows::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
use windows::Win32::System::Threading::{GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};

#[derive(Clone, Debug)]
pub struct Process {
    pub pid: u32,
    pub name: String,
    pub cpu: Option<f64>,
    pub memory: Option<usize>,
}

#[derive(Default)]
pub struct Sampler {
    // Creation time guards against PID reuse between samples.
    previous: HashMap<(u32, u64), u64>,
    at: Option<Instant>,
}

fn ticks(t: FILETIME) -> u64 {
    ((t.dwHighDateTime as u64) << 32) | t.dwLowDateTime as u64
}

fn cpu_percent(before: u64, after: u64, seconds: f64, cores: usize) -> Option<f64> {
    if seconds <= 0.0 || cores == 0 || after < before {
        return None;
    }
    Some(((after - before) as f64 / 10_000_000.0 / seconds / cores as f64 * 100.0).clamp(0.0, 100.0))
}

impl Sampler {
    pub fn sample(&mut self) -> windows::core::Result<Vec<Process>> {
        let now = Instant::now();
        let elapsed = self.at.map(|t| now.duration_since(t).as_secs_f64());
        let cores = std::thread::available_parallelism().map_or(1, |n| n.get());
        let mut current = HashMap::new();
        let mut rows = Vec::new();
        unsafe {
            let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)?;
            let mut entry = PROCESSENTRY32W {
                dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
                ..Default::default()
            };
            let mut next = Process32FirstW(snapshot, &mut entry).is_ok();
            while next {
                if entry.th32ProcessID != 0 {
                    let len = entry
                        .szExeFile
                        .iter()
                        .position(|c| *c == 0)
                        .unwrap_or(entry.szExeFile.len());
                    let mut row = Process {
                        pid: entry.th32ProcessID,
                        name: String::from_utf16_lossy(&entry.szExeFile[..len]),
                        cpu: None,
                        memory: None,
                    };
                    if let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, row.pid) {
                        let (mut created, mut exited, mut kernel, mut user) = (
                            FILETIME::default(),
                            FILETIME::default(),
                            FILETIME::default(),
                            FILETIME::default(),
                        );
                        if GetProcessTimes(handle, &mut created, &mut exited, &mut kernel, &mut user).is_ok() {
                            let key = (row.pid, ticks(created));
                            let total = ticks(kernel).saturating_add(ticks(user));
                            row.cpu = self
                                .previous
                                .get(&key)
                                .zip(elapsed)
                                .and_then(|(old, sec)| cpu_percent(*old, total, sec, cores));
                            current.insert(key, total);
                        }
                        let mut mem = PROCESS_MEMORY_COUNTERS {
                            cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
                            ..Default::default()
                        };
                        let size = mem.cb;
                        if K32GetProcessMemoryInfo(handle, &mut mem, size).as_bool() {
                            row.memory = Some(mem.WorkingSetSize);
                        }
                        let _ = CloseHandle(handle);
                    }
                    rows.push(row);
                }
                next = Process32NextW(snapshot, &mut entry).is_ok();
            }
            let _ = CloseHandle(snapshot);
        }
        self.previous = current;
        self.at = Some(now);
        rows.sort_by(|a, b| {
            b.cpu
                .unwrap_or(-1.0)
                .total_cmp(&a.cpu.unwrap_or(-1.0))
                .then_with(|| b.memory.cmp(&a.memory))
                .then_with(|| a.pid.cmp(&b.pid))
        });
        Ok(rows)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cpu_accounts_for_all_cores_and_rejects_invalid_samples() {
        assert_eq!(cpu_percent(0, 10_000_000, 1.0, 4), Some(25.0));
        assert_eq!(cpu_percent(2, 1, 1.0, 4), None);
        assert_eq!(cpu_percent(0, 1, 0.0, 4), None);
        assert_eq!(cpu_percent(0, 1, 1.0, 0), None);
    }

    #[test]
    fn sampler_reads_the_current_process_without_elevation() {
        let mut sampler = Sampler::default();
        let first = sampler.sample().unwrap();
        let own = first
            .iter()
            .find(|p| p.pid == std::process::id())
            .expect("current process");
        assert!(own.cpu.is_none(), "a first sample has no CPU delta");
        assert!(own.memory.is_some_and(|bytes| bytes > 0));
        let second = sampler.sample().unwrap();
        let own = second.iter().find(|p| p.pid == std::process::id()).unwrap();
        assert!(own.cpu.is_some_and(|cpu| (0.0..=100.0).contains(&cpu)));
    }
}
