//! V118-74 What the web process's memory is made of, for the diagnostics (Linux): a tester's grew by 160 MB
//! an hour beside one stream, and one number doesn't say what kind of memory that was. Sums of
//! `/proc/<pid>/smaps` in MB by kind, how many mappings and how many open files. Numbers only.

use serde_json::{Value, json};

/// Anonymous memory by the size of its mapping (kB): the allocator's small pieces, buffers, glibc's
/// arenas (up to 64 MB each) and anything bigger.
const SMALL: u64 = 1024;
const MIDDLE: u64 = 8 * 1024;
const ARENA: u64 = 64 * 1024;

#[derive(Default)]
struct Sums {
    private: u64,
    shared: u64,
    heap: u64,
    jit: u64,
    small: u64,
    middle: u64,
    arena: u64,
    big: u64,
    files: u64,
    shm: u64,
    gpu: u64,
    maps: u64,
}

/// `7f00-7f10 rw-p 0000 08:01 12  /a name`: its protection and name; None for the lines below it.
fn head(line: &str) -> Option<(&str, &str)> {
    let (range, rest) = line.split_once(' ')?;
    let (a, b) = range.split_once('-')?;
    u64::from_str_radix(a, 16).ok()?;
    u64::from_str_radix(b, 16).ok()?;
    // Protection, offset, device, inode; then the name, which may hold spaces.
    let prot = rest.split(' ').next()?;
    Some((prot, rest.splitn(5, ' ').nth(4).unwrap_or("").trim()))
}

fn sums(smaps: &str) -> Sums {
    let mut s = Sums::default();
    let (mut prot, mut name) = ("", "");
    let mut size = 0;
    for line in smaps.lines() {
        if let Some(h) = head(line) {
            (prot, name) = h;
            size = 0;
            s.maps += 1;
            continue;
        }
        let Some((key, value)) = line.split_once(':') else { continue };
        let Some(kb) = value.split_whitespace().next().and_then(|v| v.parse::<u64>().ok()) else { continue };
        let gpu = name.starts_with("/dev/nvidia") || name.starts_with("/dev/dri");
        match key {
            "Size" => {
                size = kb;
                // The card's memory isn't counted as used by anyone: what is mapped.
                if gpu {
                    s.gpu += kb;
                }
            }
            "Private_Clean" | "Private_Dirty" => {
                s.private += kb;
                let kind = if name == "[heap]" {
                    &mut s.heap
                } else if !name.is_empty() && !name.starts_with("[anon") {
                    // Shared memory files are counted by `Rss` below.
                    if gpu || is_shm(name) { continue } else { &mut s.files }
                } else if prot.contains('x') {
                    &mut s.jit
                } else if size < SMALL {
                    &mut s.small
                } else if size < MIDDLE {
                    &mut s.middle
                } else if size <= ARENA {
                    &mut s.arena
                } else {
                    &mut s.big
                };
                *kind += kb;
            }
            "Shared_Clean" | "Shared_Dirty" => s.shared += kb,
            "Rss" if is_shm(name) => s.shm += kb,
            _ => {}
        }
    }
    s
}

fn is_shm(name: &str) -> bool {
    name.starts_with("/memfd:") || name.starts_with("/dev/shm/") || name.starts_with("/SYSV") || name.contains("dmabuf")
}

/// The record's numbers (MB; `maps` and `open` are counts).
fn record(smaps: &str, open: usize) -> Value {
    let s = sums(smaps);
    let mb = |kb: u64| kb / 1024;
    json!({
        "private": mb(s.private), "shared": mb(s.shared), "heap": mb(s.heap), "jit": mb(s.jit),
        "anon1": mb(s.small), "anon8": mb(s.middle), "anon64": mb(s.arena), "anonBig": mb(s.big),
        "files": mb(s.files), "shm": mb(s.shm), "gpu": mb(s.gpu), "maps": s.maps, "open": open,
    })
}

/// The biggest web process's memory by kind; None when it can't be read.
#[cfg(target_os = "linux")]
pub fn look(pids: &std::collections::HashSet<u32>) -> Option<Value> {
    let web = pids.iter().filter(|p| std::fs::read_to_string(format!("/proc/{p}/comm")).is_ok_and(|c| c.starts_with("WebKitWeb")));
    let biggest = web.max_by_key(|p| {
        let pages = std::fs::read_to_string(format!("/proc/{p}/statm")).ok();
        pages.and_then(|s| s.split(' ').nth(1)?.parse::<u64>().ok())
    })?;
    let open = std::fs::read_dir(format!("/proc/{biggest}/fd")).map(|d| d.count()).unwrap_or(0);
    Some(record(&std::fs::read_to_string(format!("/proc/{biggest}/smaps")).ok()?, open))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map(line: &str, size: u64, rss: u64, private: u64, shared: u64) -> String {
        format!("{line}\nSize:           {size} kB\nKernelPageSize:        4 kB\nRss:            {rss} kB\nPss:            {rss} kB\nShared_Clean:          {shared} kB\nShared_Dirty:          0 kB\nPrivate_Clean:         0 kB\nPrivate_Dirty:         {private} kB\nVmFlags: rd wr mr\n")
    }

    #[test]
    fn v118_74_each_kind_of_memory_is_summed_and_no_name_gets_out() {
        const MB: u64 = 1024;
        let smaps = [
            map("5500aa-5500bb rw-p 00000000 00:00 0                          [heap]", 12 * MB, 11 * MB, 11 * MB, 0),
            map("7f0000-7f0001 rw-p 00000000 00:00 0 ", 512, 512, 512, 0),
            map("7f0000-7f0001 rw-p 00000000 00:00 0 ", 512, 512, 512, 0),
            map("7f0010-7f0020 rw-p 00000000 00:00 0 ", 4 * MB, 4 * MB, 4 * MB, 0),
            map("7f0100-7f0200 rw-p 00000000 00:00 0 ", 64 * MB, 30 * MB, 30 * MB, 0),
            map("7f1000-7f2000 rw-p 00000000 00:00 0                          [anon:something]", 900 * MB, 70 * MB, 70 * MB, 0),
            map("7f3000-7f4000 rwxp 00000000 00:00 0 ", 128 * MB, 3 * MB, 3 * MB, 0),
            map("7f5000-7f6000 r-xp 00001000 08:01 1234   /home/me/My Files/lib one.so", 20 * MB, 9 * MB, 2 * MB, 7 * MB),
            map("7f6000-7f7000 rw-s 00000000 00:01 77     /memfd:WebKitSharedMemory (deleted)", 8 * MB, 8 * MB, 0, 8 * MB),
            map("7f7000-7f8000 rw-s 00000000 00:05 99     /dev/nvidia0", 40 * MB, 0, 0, 0),
        ]
        .concat();
        let got = record(&smaps, 48);
        assert_eq!(
            got,
            json!({"private": 121, "shared": 15, "heap": 11, "jit": 3, "anon1": 1, "anon8": 4, "anon64": 30, "anonBig": 70, "files": 2, "shm": 8, "gpu": 40, "maps": 10, "open": 48})
        );
        assert!(got.as_object().unwrap().values().all(Value::is_number));
    }

    #[test]
    fn v118_74_lines_that_are_no_mapping_are_left_alone() {
        assert_eq!(record("", 0)["maps"], 0);
        assert_eq!(record("Rss: 5 kB\nnonsense\nVmFlags: rd\nSize: x kB\n", 1)["private"], 0);
        assert_eq!(head("7f00-7f10 r--p 00000000 08:01 12                         /a b"), Some(("r--p", "/a b")));
        assert_eq!(head("Private_Dirty:         0 kB"), None);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn v118_74_a_real_one_adds_up() {
        let s = sums(&std::fs::read_to_string("/proc/self/smaps").unwrap());
        assert!(s.maps > 5 && s.private > 0);
        assert!(s.heap + s.jit + s.small + s.middle + s.arena + s.big + s.files <= s.private);
    }
}
