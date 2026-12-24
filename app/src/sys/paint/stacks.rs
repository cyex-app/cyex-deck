//! V118-70 Where each thread of a web process stands while the page hangs, without a debugger: the words
//! on its stack that lie right behind a call instruction, as `library+offset`. With the libraries' debug
//! symbols (the build ids are in the log too) that names the functions; old calls still on the stack show
//! as well, so it is a list of candidates, not a clean backtrace. A thread waiting for a pthread mutex
//! also names the thread that holds it. Library names, thread names and numbers only: no memory
//! contents, no addresses of the process, no paths.

use std::collections::BTreeMap;

/// Bytes read of each stack.
const DEPTH: usize = 256 * 1024;
/// Candidates per thread: the main thread, any other.
const MAIN_MAX: usize = 60;
const OTHER_MAX: usize = 16;
/// Longest text of one look: `paint.log` holds other things too.
const TEXT_MAX: usize = 24 * 1024;

/// One mapping of `/proc/<pid>/maps`.
#[derive(Clone, Debug, PartialEq)]
struct Map {
    from: u64,
    to: u64,
    exec: bool,
    offset: u64,
    path: String,
}

fn maps(text: &str) -> Vec<Map> {
    text.lines()
        .filter_map(|l| {
            let mut f = l.split_whitespace();
            let (from, to) = f.next()?.split_once('-')?;
            let hex = |s: &str| u64::from_str_radix(s, 16).ok();
            let exec = f.next()?.contains('x');
            let offset = hex(f.next()?)?;
            let path = f.nth(2).unwrap_or("").to_owned();
            Some(Map { from: hex(from)?, to: hex(to)?, exec, offset, path })
        })
        .collect()
}

fn at(maps: &[Map], addr: u64) -> Option<&Map> {
    let i = maps.partition_point(|m| m.to <= addr);
    maps.get(i).filter(|m| m.from <= addr)
}

/// The file's name alone, as it may stand in the log.
fn file(path: &str) -> String {
    path.rsplit('/').next().unwrap_or("").chars().filter(|c| c.is_ascii_alphanumeric() || "_-.+".contains(*c)).take(48).collect()
}

/// `library+offset in its file` of a code address; `None`: not code of a file (JIT, data).
fn place(maps: &[Map], addr: u64) -> Option<String> {
    let m = at(maps, addr).filter(|m| m.exec && m.path.starts_with('/'))?;
    Some(format!("{}+{:x}", file(&m.path), addr - m.from + m.offset))
}

/// Whether the bytes before a return address end in a call (x86-64; elsewhere every address counts).
fn after_call(before: &[u8]) -> bool {
    if !cfg!(target_arch = "x86_64") {
        return true;
    }
    let n = before.len();
    let ff = |back: usize| n >= back && before[n - back] == 0xff && before[n - back + 1] & 0x38 == 0x10;
    (n >= 5 && before[n - 5] == 0xe8) || [2, 3, 4, 6, 7].into_iter().any(ff)
}

/// `/proc/<pid>/task/<tid>/syscall`: call number, its first argument, stack pointer, program counter.
fn registers(line: &str) -> Option<(i64, u64, u64, u64)> {
    let f: Vec<&str> = line.split_whitespace().collect();
    let hex = |s: &str| u64::from_str_radix(s.trim_start_matches("0x"), 16).ok();
    let nr = f.first()?.parse().ok()?;
    let arg = if f.len() == 9 { hex(f[1])? } else { 0 };
    Some((nr, arg, hex(f.get(f.len().checked_sub(2)?)?)?, hex(f.last()?)?))
}

/// The candidates on a stack, newest first, a repeated one once in a row.
fn candidates(stack: &[u8], max: usize, name: impl Fn(u64) -> Option<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for w in stack.as_chunks::<8>().0 {
        let Some(p) = name(u64::from_ne_bytes(*w)) else { continue };
        if out.last() != Some(&p) {
            out.push(p);
        }
        if out.len() >= max {
            break;
        }
    }
    out
}

/// Threads that stand in the same place share a line (a renderer's 16 idle helpers say it once), and no
/// more than `TEXT_MAX` in all.
fn lines(threads: Vec<(String, String)>) -> Vec<String> {
    let mut groups: Vec<(String, String, usize)> = Vec::new();
    for (who, body) in threads {
        match groups.iter_mut().find(|(_, b, _)| *b == body) {
            Some(g) => g.2 += 1,
            None => groups.push((who, body, 0)),
        }
    }
    let (mut out, mut size, mut left) = (Vec::new(), 0, 0);
    for (who, body, more) in groups {
        if size > TEXT_MAX {
            left += 1 + more;
            continue;
        }
        let line = if more > 0 { format!("{who} (+{more} like it) {body}") } else { format!("{who} {body}") };
        size += line.len();
        out.push(line);
    }
    if left > 0 {
        out.push(format!("{left} more threads"));
    }
    out
}

/// The GNU build id in the first bytes of a library.
fn build_id(head: &[u8]) -> Option<String> {
    let mark = b"\x04\0\0\0\x14\0\0\0\x03\0\0\0GNU\0";
    let i = head.windows(mark.len()).position(|w| w == mark)? + mark.len();
    Some(head.get(i..i + 20)?.iter().map(|b| format!("{b:02x}")).collect())
}

/// The lines for one process, the main thread first. Reads only; nothing is stopped.
#[cfg(target_os = "linux")]
pub fn of(pid: u32) -> Vec<String> {
    use std::io::Read;
    use std::os::unix::fs::FileExt;
    let text = |p: String| std::fs::read_to_string(p).ok();
    let Ok(mem) = std::fs::File::open(format!("/proc/{pid}/mem")) else { return vec!["the stacks can't be read".into()] };
    let maps = maps(&text(format!("/proc/{pid}/maps")).unwrap_or_default());
    let mut tids: Vec<u32> = std::fs::read_dir(format!("/proc/{pid}/task")).into_iter().flatten().flatten().filter_map(|e| e.file_name().to_str()?.parse().ok()).collect();
    tids.sort_by_key(|t| (*t != pid, *t));
    let names: BTreeMap<u32, String> = tids.iter().map(|t| (*t, file(text(format!("/proc/{pid}/task/{t}/comm")).unwrap_or_default().trim()))).collect();
    let name = |addr: u64| {
        let p = place(&maps, addr)?;
        let mut b = [0; 8];
        mem.read_exact_at(&mut b, addr.checked_sub(8)?).ok()?;
        after_call(&b).then_some(p)
    };
    let mut all = Vec::new();
    for tid in &tids {
        let who = format!("{tid} {}{}", names[tid], if *tid == pid { " (main)" } else { "" });
        let Some((nr, arg, sp, pc)) = text(format!("/proc/{pid}/task/{tid}/syscall")).and_then(|l| registers(&l)) else {
            all.push((who, "running".into()));
            continue;
        };
        let mut stack = vec![0; at(&maps, sp).map_or(0, |m| usize::try_from(m.to - sp).unwrap_or(DEPTH).min(DEPTH))];
        let n = mem.read_at(&mut stack, sp).unwrap_or(0);
        stack.truncate(n);
        // A pthread mutex keeps its owner 8 bytes in; a condition or WebKit's own lock has no such number.
        let mut owner = [0; 4];
        let futex = if cfg!(target_arch = "x86_64") { 202 } else { 98 };
        let held = (nr == futex && mem.read_exact_at(&mut owner, arg.wrapping_add(8)).is_ok())
            .then(|| names.get(&u32::from_ne_bytes(owner)).map(|n| format!(", lock held by {} {n}", u32::from_ne_bytes(owner))))
            .flatten()
            .unwrap_or_default();
        let places = candidates(&stack, if *tid == pid { MAIN_MAX } else { OTHER_MAX }, name);
        all.push((who, format!("call {nr}{held}: {}", place(&maps, pc).into_iter().chain(places).collect::<Vec<_>>().join(" < "))));
    }
    let mut out = lines(all);
    let used: std::collections::BTreeSet<String> = out.iter().flat_map(|l| l.split(['<', ' '])).filter_map(|p| p.rsplit_once('+')).map(|(l, _)| l.to_owned()).filter(|l| !l.starts_with('(')).collect();
    let ids: Vec<String> = used
        .iter()
        .filter_map(|l| {
            let path = &maps.iter().find(|m| m.exec && file(&m.path) == *l)?.path;
            let mut head = Vec::new();
            std::fs::File::open(path).ok()?.take(4096).read_to_end(&mut head).ok()?;
            Some(format!("{l} {}", build_id(&head)?))
        })
        .collect();
    out.push(format!("build ids: {}", ids.join(", ")));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAPS: &str = "7f0000000000-7f0000001000 r--p 00000000 08:01 12 /home/me/lib/libx.so.0\n7f0000001000-7f0000003000 r-xp 00001000 08:01 12 /home/me/lib/libx.so.0\n7f0000005000-7f0000006000 r-xp 00000000 00:00 0 \n7ffd00000000-7ffd00020000 rw-p 00000000 00:00 0 [stack]\n";

    #[test]
    fn v118_70_a_code_address_becomes_library_and_offset_without_its_folder() {
        let m = maps(MAPS);
        assert_eq!(m.len(), 4);
        assert_eq!(place(&m, 0x7f0000001234).as_deref(), Some("libx.so.0+1234"));
        // Data, JIT code without a file, the stack and nothing at all name nothing.
        for a in [0x7f0000000010, 0x7f0000005010, 0x7ffd00000010, 0x10, u64::MAX] {
            assert_eq!(place(&m, a), None);
        }
    }

    #[test]
    fn v118_70_the_registers_read_with_and_without_a_call() {
        assert_eq!(registers("202 0x7f01 0x189 0x0 0x0 0x0 0xffffffff 0x7ffd10 0x7f20\n"), Some((202, 0x7f01, 0x7ffd10, 0x7f20)));
        assert_eq!(registers("-1 0x7ffd10 0x7f20"), Some((-1, 0, 0x7ffd10, 0x7f20)));
        assert_eq!(registers("running"), None);
        assert_eq!(registers(""), None);
    }

    #[test]
    #[cfg(target_arch = "x86_64")]
    fn v118_70_only_addresses_behind_a_call_count() {
        assert!(after_call(&[0, 0, 0, 0xe8, 1, 2, 3, 4]));
        assert!(after_call(&[0, 0, 0, 0, 0, 0, 0xff, 0xd0]));
        assert!(after_call(&[0, 0, 0xff, 0x15, 1, 2, 3, 4]));
        assert!(!after_call(&[0x90; 8]) && !after_call(&[]));
    }

    #[test]
    fn v118_70_a_stack_gives_its_newest_places_and_no_more_than_asked() {
        let stack: Vec<u8> = [1u64, 7, 7, 2, 8, 9].iter().flat_map(|w| w.to_ne_bytes()).collect();
        let name = |a: u64| (a > 5).then(|| format!("l+{a}"));
        assert_eq!(candidates(&stack, 9, name), ["l+7", "l+8", "l+9"]);
        assert_eq!(candidates(&stack, 2, name), ["l+7", "l+8"]);
    }

    #[test]
    fn v118_70_threads_in_the_same_place_share_a_line_and_the_text_has_an_end() {
        let t = |who: &str, body: &str| (who.to_owned(), body.to_owned());
        assert_eq!(lines(vec![t("1 a", "x"), t("2 p-0", "y"), t("3 p-1", "y"), t("4 p-2", "y")]), ["1 a x", "2 p-0 (+2 like it) y"]);
        let long = "z".repeat(TEXT_MAX + 1);
        assert_eq!(lines(vec![t("1 a", &long), t("2 b", "x"), t("3 c", "x")])[1..], ["2 more threads"]);
    }

    #[test]
    fn v118_70_a_build_id_reads() {
        let mut head = vec![0; 40];
        head.extend(b"\x04\0\0\0\x14\0\0\0\x03\0\0\0GNU\0");
        head.extend(0..20u8);
        assert_eq!(build_id(&head).as_deref(), Some("000102030405060708090a0b0c0d0e0f10111213"));
        assert_eq!(build_id(&head[..60]), None);
    }
}
