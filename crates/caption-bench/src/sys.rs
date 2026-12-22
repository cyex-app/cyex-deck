//! Process counters (CPU time, memory, threads) and the environment record.
#![allow(unsafe_code)]

use serde_json::{Value, json};

#[derive(Clone, Copy, Debug, Default)]
pub struct Mem {
    pub working_set: u64,
    pub peak_working_set: u64,
    pub private: u64,
}

pub const MIB: f64 = 1_048_576.0;

#[cfg(windows)]
mod imp {
    use super::Mem;
    use windows::Win32::Foundation::FILETIME;
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next,
    };
    use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX};
    use windows::Win32::System::Threading::{GetCurrentProcess, GetCurrentProcessId, GetProcessTimes};

    fn ft(f: FILETIME) -> u64 {
        (u64::from(f.dwHighDateTime) << 32) | u64::from(f.dwLowDateTime)
    }

    /// User + kernel CPU seconds of this process.
    pub fn cpu_seconds() -> f64 {
        let (mut c, mut e, mut k, mut u) = Default::default();
        // SAFETY: plain out-parameters on the current process pseudo-handle.
        if unsafe { GetProcessTimes(GetCurrentProcess(), &mut c, &mut e, &mut k, &mut u) }.is_err() {
            return 0.0;
        }
        (ft(k) + ft(u)) as f64 / 1e7
    }

    pub fn mem() -> Mem {
        let mut pmc = PROCESS_MEMORY_COUNTERS_EX {
            cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32,
            ..Default::default()
        };
        // SAFETY: the struct is sized and owned here; the EX layout starts with the base one.
        let ok = unsafe { GetProcessMemoryInfo(GetCurrentProcess(), (&raw mut pmc).cast(), pmc.cb) };
        if ok.is_err() {
            return Mem::default();
        }
        Mem {
            working_set: pmc.WorkingSetSize as u64,
            peak_working_set: pmc.PeakWorkingSetSize as u64,
            private: pmc.PrivateUsage as u64,
        }
    }

    /// Asks Windows to give back unused heap pages of this process; seconds it took. Only
    /// sensible when nothing is loaded.
    pub fn trim_heaps() -> f64 {
        use windows::Win32::System::Memory::{HeapOptimizeResources, HeapSetInformation};
        use windows::Win32::System::SystemServices::{
            HEAP_OPTIMIZE_RESOURCES_CURRENT_VERSION, HEAP_OPTIMIZE_RESOURCES_INFORMATION,
        };
        let info = HEAP_OPTIMIZE_RESOURCES_INFORMATION { Version: HEAP_OPTIMIZE_RESOURCES_CURRENT_VERSION, Flags: 0 };
        let t = std::time::Instant::now();
        // SAFETY: the structure outlives this synchronous call; no heap means every heap.
        let _ = unsafe {
            HeapSetInformation(None, HeapOptimizeResources, Some((&raw const info).cast()), std::mem::size_of_val(&info))
        };
        t.elapsed().as_secs_f64()
    }

    pub fn threads() -> u32 {
        // SAFETY: snapshot handle used and dropped here; THREADENTRY32 sized.
        unsafe {
            let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) else {
                return 0;
            };
            let pid = GetCurrentProcessId();
            let mut te = THREADENTRY32 {
                dwSize: std::mem::size_of::<THREADENTRY32>() as u32,
                ..Default::default()
            };
            let mut n = 0;
            if Thread32First(snap, &mut te).is_ok() {
                loop {
                    if te.th32OwnerProcessID == pid {
                        n += 1;
                    }
                    if Thread32Next(snap, &mut te).is_err() {
                        break;
                    }
                }
            }
            let _ = windows::Win32::Foundation::CloseHandle(snap);
            n
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use super::Mem;

    fn status(key: &str) -> u64 {
        let s = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
        s.lines()
            .find(|l| l.starts_with(key))
            .and_then(|l| l.split_whitespace().nth(1))
            .and_then(|v| v.parse::<u64>().ok())
            .unwrap_or(0)
    }

    pub fn cpu_seconds() -> f64 {
        // utime + stime (fields 14, 15) in clock ticks; 100 Hz on Linux x64.
        let s = std::fs::read_to_string("/proc/self/stat").unwrap_or_default();
        let rest = s.rsplit_once(')').map(|x| x.1).unwrap_or("");
        let f: Vec<&str> = rest.split_whitespace().collect();
        let t = |i: usize| f.get(i).and_then(|v| v.parse::<u64>().ok()).unwrap_or(0);
        (t(11) + t(12)) as f64 / 100.0
    }

    pub fn mem() -> Mem {
        Mem {
            working_set: status("VmRSS:") * 1024,
            peak_working_set: status("VmHWM:") * 1024,
            // Closest Linux counterpart of private bytes: anonymous resident memory.
            private: status("RssAnon:") * 1024,
        }
    }

    /// No counterpart measured here.
    pub fn trim_heaps() -> f64 {
        0.0
    }

    pub fn threads() -> u32 {
        status("Threads:") as u32
    }
}

pub use imp::{cpu_seconds, mem, threads, trim_heaps};

fn cmd(program: &str, args: &[&str]) -> String {
    std::process::Command::new(program)
        .args(args)
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .unwrap_or_default()
}

fn isa() -> Vec<&'static str> {
    let mut v = Vec::new();
    #[cfg(target_arch = "x86_64")]
    {
        for (n, on) in [
            ("sse4.2", std::arch::is_x86_feature_detected!("sse4.2")),
            ("avx", std::arch::is_x86_feature_detected!("avx")),
            ("avx2", std::arch::is_x86_feature_detected!("avx2")),
            ("fma", std::arch::is_x86_feature_detected!("fma")),
            ("avx512f", std::arch::is_x86_feature_detected!("avx512f")),
            ("avx512vnni", std::arch::is_x86_feature_detected!("avx512vnni")),
        ] {
            if on {
                v.push(n);
            }
        }
    }
    #[cfg(target_arch = "aarch64")]
    v.push("neon");
    v
}

/// Environment record (benchmark-v1.md section 6). Fields that need the app are "n/a".
pub fn environment() -> Value {
    #[cfg(windows)]
    let (os, cpu, ram, gpu, power) = {
        let ps = |c: &str| cmd("powershell", &["-NoProfile", "-Command", c]);
        (
            ps("(Get-CimInstance Win32_OperatingSystem | % { $_.Caption + ' ' + $_.Version })"),
            ps(
                "(Get-CimInstance Win32_Processor | Select -First 1 | % { $_.Name + ' | cores ' + $_.NumberOfCores + ' | logical ' + $_.NumberOfLogicalProcessors })",
            ),
            ps("[math]::Round((Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory / 1GB, 1)"),
            ps(
                "(Get-CimInstance Win32_VideoController | % { $_.Name + ' (driver ' + $_.DriverVersion + ')' }) -join '; '",
            ),
            cmd("powercfg", &["/getactivescheme"]),
        )
    };
    #[cfg(not(windows))]
    let (os, cpu, ram, gpu, power) = (
        cmd("uname", &["-srv"]),
        cmd(
            "sh",
            &["-c", "grep -m1 'model name' /proc/cpuinfo | cut -d: -f2; nproc"],
        ),
        cmd("sh", &["-c", "grep MemTotal /proc/meminfo"]),
        "not recorded".to_owned(),
        "not recorded".to_owned(),
    );
    let git = cmd("git", &["rev-parse", "HEAD"]);
    let dirty = !cmd("git", &["status", "--porcelain", "--untracked-files=no"]).is_empty();
    json!({
        "os": os,
        "cpu": cpu,
        "logical_cores": std::thread::available_parallelism().map(|n| n.get()).unwrap_or(0),
        "isa": isa(),
        "ram_gib": ram,
        "gpu": if gpu.is_empty() { "not recorded".to_owned() } else { gpu },
        "power_mode": if power.is_empty() { "not recorded".to_owned() } else { power },
        "rustc": cmd("rustc", &["--version"]),
        "profile": if cfg!(debug_assertions) { "debug" } else { "release" },
        "git_commit": git,
        "git_dirty": dirty,
        "webview": "n/a (engine layer)",
        "stream_resolution": "n/a (engine layer)",
        "hw_video_decoding": "n/a (engine layer)",
        "open_tabs": "n/a (engine layer)",
        "playing_streams": "n/a (engine layer)",
    })
}
