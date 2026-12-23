//! V118-26 What our processes do while a page hangs, for `paint.log` (and so the debug report): per
//! process its state and CPU split into user and kernel time, and the same for its busiest threads with
//! what they wait on. Everything comes from `/proc` of our own processes: no tools, no root, and names,
//! numbers and kernel function names only. A process that was ended but still runs shows too: a thread
//! stuck in a driver keeps it, and that is the case this is for.

use std::collections::BTreeMap;
#[cfg(target_os = "linux")]
use std::collections::BTreeSet;
#[cfg(target_os = "linux")]
use std::time::{Duration, Instant};

/// Busiest threads named per process.
const TOP: usize = 3;
/// The kernel counts CPU time in hundredths of a second.
const TICKS: f64 = 100.0;

/// A `/proc/<pid>/stat` or `/proc/<pid>/task/<tid>/stat` line.
#[derive(Clone, Debug, Default, PartialEq)]
struct Stat {
    name: String,
    state: char,
    user: u64,
    kernel: u64,
}

/// `pid (name) state … utime stime …`; the name may hold spaces and brackets.
fn stat(line: &str) -> Option<Stat> {
    let (_, rest) = line.split_once(" (")?;
    let (name, rest) = rest.rsplit_once(") ")?;
    let f: Vec<&str> = rest.split_whitespace().collect();
    Some(Stat { name: plain(name), state: f.first()?.chars().next()?, user: f.get(11)?.parse().ok()?, kernel: f.get(12)?.parse().ok()? })
}

/// A name from `/proc` as it may stand in the log.
fn plain(s: &str) -> String {
    s.trim().chars().filter(|c| c.is_ascii_alphanumeric() || " _-.:#".contains(*c)).take(32).collect()
}

/// The first field of `/proc/<pid>/task/<tid>/syscall`: a number, or `running`. The rest holds
/// arguments and addresses and stays out.
fn call(line: &str) -> String {
    match line.split_whitespace().next() {
        Some("running") => "running".into(),
        Some(n) if n.parse::<i64>().is_ok() => n.to_owned(),
        _ => "?".into(),
    }
}

/// The soft limit of open files in `/proc/<pid>/limits`.
fn open_limit(limits: &str) -> Option<usize> {
    limits.lines().find_map(|l| l.strip_prefix("Max open files")?.split_whitespace().next()?.parse().ok())
}

/// Files a process has open that say whether it uses the graphics driver.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Files {
    all: usize,
    /// V118-43 How many it may open.
    limit: usize,
    nvidia: usize,
    dri: usize,
    buffers: usize,
    /// V118-43 GPU fences (`anon_inode:sync_file`): thousands mean the driver leaks them.
    fences: usize,
}

#[derive(Clone, Debug, Default)]
struct Proc {
    stat: Stat,
    /// MB of its own (anonymous), 0 once it let go of its memory.
    mb: u64,
    files: Files,
    threads: BTreeMap<u32, Stat>,
}

/// Share of one core over `secs`, in percent.
fn pct(before: u64, after: u64, secs: f64) -> u64 {
    if secs <= 0.0 { 0 } else { ((after.saturating_sub(before)) as f64 / TICKS / secs * 100.0).round() as u64 }
}

/// One process as a log line. `waits`: a thread's wait and system call, asked only for the ones named.
fn describe(pid: u32, me: bool, before: Option<&Proc>, now: &Proc, secs: f64, waits: impl Fn(u32) -> (String, String)) -> String {
    let none = Stat::default();
    let share = |b: Option<&Stat>, n: &Stat| {
        // A thread or process new since the first look has no share yet.
        let b = b.unwrap_or(if before.is_some() { &none } else { n });
        (pct(b.user, n.user, secs), pct(b.kernel, n.kernel, secs))
    };
    let (user, kernel) = share(before.map(|b| &b.stat), &now.stat);
    let mut busy: Vec<(u64, u32, &Stat, u64, u64)> = now
        .threads
        .iter()
        .map(|(tid, t)| {
            let (u, k) = share(before.and_then(|b| b.threads.get(tid)), t);
            (u + k, *tid, t, u, k)
        })
        .collect();
    // The busiest first; the main thread before others that do as much.
    busy.sort_by_key(|(sum, tid, ..)| (std::cmp::Reverse(*sum), *tid != pid, *tid));
    let threads: Vec<String> = busy
        .iter()
        .take(TOP)
        .map(|(_, tid, t, u, k)| {
            let (wait, call) = waits(*tid);
            let main = if *tid == pid { " (main)" } else { "" };
            format!("{}{main} {} user {u} % kernel {k} % wait {wait} call {call}", t.name, t.state)
        })
        .collect();
    let f = now.files;
    format!(
        "{}{} {}: user {user} % kernel {kernel} % of a core, {} MB, {} threads, files {} of {} (nvidia {}, dri {}, dma-buf {}, fences {}); {}",
        now.stat.name,
        if me { " (the app)" } else { "" },
        now.stat.state,
        now.mb,
        now.threads.len(),
        f.all,
        f.limit,
        f.nvidia,
        f.dri,
        f.buffers,
        f.fences,
        threads.join(" | ")
    )
}

#[cfg(target_os = "linux")]
fn text(path: &str) -> Option<String> {
    std::fs::read_to_string(path).ok()
}

#[cfg(target_os = "linux")]
fn look(pid: u32, files: bool) -> Option<Proc> {
    let stat_line = stat(&text(&format!("/proc/{pid}/stat"))?)?;
    let threads = std::fs::read_dir(format!("/proc/{pid}/task"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.file_name().to_str()?.parse::<u32>().ok())
        .filter_map(|tid| Some((tid, stat(&text(&format!("/proc/{pid}/task/{tid}/stat"))?)?)))
        .collect();
    let mb = text(&format!("/proc/{pid}/status"))
        .and_then(|s| s.lines().find_map(|l| l.strip_prefix("RssAnon:")?.split_whitespace().next()?.parse::<u64>().ok()))
        .unwrap_or(0)
        / 1024;
    let mut open = Files::default();
    if files {
        open.limit = text(&format!("/proc/{pid}/limits")).and_then(|l| open_limit(&l)).unwrap_or(0);
        for e in std::fs::read_dir(format!("/proc/{pid}/fd")).into_iter().flatten().flatten() {
            open.all += 1;
            let Ok(to) = std::fs::read_link(e.path()) else { continue };
            let to = to.to_string_lossy();
            open.nvidia += usize::from(to.starts_with("/dev/nvidia"));
            open.dri += usize::from(to.starts_with("/dev/dri/"));
            open.buffers += usize::from(to.contains("dmabuf"));
            open.fences += usize::from(crate::sys::usage::is_fence(&to));
        }
    }
    Some(Proc { stat: stat_line, mb, files: open, threads })
}

/// How long the two looks are apart.
#[cfg(target_os = "linux")]
const APART: Duration = Duration::from_secs(1);

/// The lines for our processes and `also` (ended ones that may still run), and which there are.
/// Takes about a second; blocks, so not on an async worker.
#[cfg(target_os = "linux")]
pub fn collect(also: &BTreeSet<u32>) -> (Vec<String>, BTreeSet<u32>) {
    let mut pids: BTreeSet<u32> = crate::sys::usage::own_pids().into_iter().collect();
    // A pid the system gave to another program meanwhile is none of ours: ours are WebKit's.
    pids.extend(also.iter().filter(|p| look(**p, false).is_some_and(|x| x.stat.name.starts_with("WebKit"))));
    let first: BTreeMap<u32, Proc> = pids.iter().filter_map(|p| Some((*p, look(*p, false)?))).collect();
    let at = Instant::now();
    std::thread::sleep(APART);
    let secs = at.elapsed().as_secs_f64();
    let me = std::process::id();
    let lines = pids
        .iter()
        .filter_map(|&pid| {
            let now = look(pid, true)?;
            let waits = |tid: u32| {
                let of = |what: &str| text(&format!("/proc/{pid}/task/{tid}/{what}"));
                (of("wchan").map(|w| plain(&w)).filter(|w| !w.is_empty()).unwrap_or_else(|| "?".into()), of("syscall").map_or_else(|| "?".into(), |c| call(&c)))
            };
            let old = if also.contains(&pid) && now.stat.name.starts_with("WebKitWeb") { "still there from before: " } else { "" };
            Some(format!("{old}{pid} {}", describe(pid, pid == me, first.get(&pid), &now, secs, waits)))
        })
        .collect();
    (lines, pids)
}

#[cfg(test)]
mod tests {
    use super::*;

    const LINE: &str = "4242 (WebKitWebProces) R 1 4242 4242 0 -1 4194560 100 0 7 0 250 9800 0 0 20 0 23 0 1234 0 0";

    #[test]
    fn v118_26_a_stat_line_reads_with_any_name() {
        let s = stat(LINE).unwrap();
        assert_eq!((s.name.as_str(), s.state, s.user, s.kernel), ("WebKitWebProces", 'R', 250, 9800));
        let odd = stat("7 (a) b (c)) S 1 7 7 0 -1 0 0 0 0 0 1 2 0 0").unwrap();
        assert_eq!((odd.name.as_str(), odd.state, odd.user, odd.kernel), ("a b c", 'S', 1, 2));
        assert!(stat("").is_none() && stat("7 (x) S 1").is_none());
    }

    #[test]
    fn v118_43_the_limit_of_open_files_reads() {
        let text = "Limit                     Soft Limit           Hard Limit           Units     \nMax processes             115887               115887               processes \nMax open files            65536                524288               files     \n";
        assert_eq!(open_limit(text), Some(65_536));
        assert_eq!(open_limit(""), None);
    }

    #[test]
    fn v118_26_a_system_call_line_keeps_no_arguments() {
        assert_eq!(call("running"), "running");
        assert_eq!(call("16 0x11 0xc0104652 0x7ffd1a2b 0x0 0x0 0x0 0x7ffd1a00 0x7f00aa"), "16");
        assert_eq!(call("-1 0x7ffd1a00 0x7f00aa"), "-1");
        assert_eq!(call(""), "?");
        assert_eq!(call("/home/me"), "?");
    }

    fn thread(name: &str, state: char, user: u64, kernel: u64) -> Stat {
        Stat { name: name.into(), state, user, kernel }
    }

    /// The Mint tester's guess: a thread of the page spins in the driver, also after it was ended.
    #[test]
    fn v118_26_the_line_says_user_or_kernel_and_which_thread() {
        let before = Proc {
            stat: thread("WebKitWebProces", 'S', 100, 100),
            threads: [(9, thread("WebKitWebProces", 'S', 50, 50)), (10, thread("Compositor", 'R', 20, 50)), (11, thread("idle", 'S', 5, 0))].into(),
            ..Proc::default()
        };
        let now = Proc {
            stat: thread("WebKitWebProces", 'S', 102, 199),
            mb: 290,
            files: Files { all: 60, limit: 65_536, nvidia: 14, dri: 2, buffers: 3, fences: 7 },
            threads: [(9, thread("WebKitWebProces", 'S', 51, 50)), (10, thread("Compositor", 'R', 21, 149)), (11, thread("idle", 'S', 5, 0)), (12, thread("new", 'S', 0, 0))].into(),
        };
        let line = describe(9, false, Some(&before), &now, 1.0, |tid| if tid == 10 { ("0".into(), "running".into()) } else { ("futex_wait_queue".into(), "202".into()) });
        assert_eq!(
            line,
            "WebKitWebProces S: user 2 % kernel 99 % of a core, 290 MB, 4 threads, files 60 of 65536 (nvidia 14, dri 2, dma-buf 3, fences 7); \
             Compositor R user 1 % kernel 99 % wait 0 call running | WebKitWebProces (main) S user 1 % kernel 0 % wait futex_wait_queue call 202 | \
             idle S user 0 % kernel 0 % wait futex_wait_queue call 202"
        );
        // One that started between the looks shows no share it didn't have.
        assert!(describe(9, true, None, &now, 1.0, |_| ("0".into(), "?".into())).starts_with("WebKitWebProces (the app) S: user 0 % kernel 0 %"));
    }
}
