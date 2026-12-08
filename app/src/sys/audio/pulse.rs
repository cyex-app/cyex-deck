//! L148 One round trip to the sound server, to tell a stalled one (no answer within the time
//! limit) from a gone one (no socket, refused) and a working one. PulseAudio and pipewire-pulse
//! serve the same native protocol on the same socket; an AUTH command gets an answer either way
//! (a reply, or an error when the cookie doesn't match: an answer all the same). Linux only.

use std::path::PathBuf;

/// The protocol version we say we speak; no shared memory (bits above 16 stay clear).
const VERSION: u32 = 35;
const COMMAND_ERROR: u32 = 0;
const COMMAND_REPLY: u32 = 2;
const COMMAND_AUTH: u32 = 8;
const TAG: u32 = 1;
const TAG_U32: u8 = b'L';
const TAG_ARBITRARY: u8 = b'x';
const COOKIE_LEN: usize = 256;
const DESCRIPTOR_LEN: usize = 20;

/// The server's socket: the first `unix:` (or plain path) entry of `PULSE_SERVER`, else
/// `$XDG_RUNTIME_DIR/pulse/native`. `None` for a server we can't reach by path (tcp): no probe.
pub fn server_path(pulse_server: Option<&str>, runtime_dir: Option<&str>) -> Option<PathBuf> {
    if let Some(list) = pulse_server.map(str::trim).filter(|s| !s.is_empty()) {
        return list.split_whitespace().find_map(|entry| {
            // `{machine-id}unix:/path` names the machine the entry is for.
            let entry = entry.strip_prefix('{').and_then(|r| r.split_once('}')).map_or(entry, |(_, rest)| rest);
            let path = entry.strip_prefix("unix:").unwrap_or(entry);
            path.starts_with('/').then(|| PathBuf::from(path))
        });
    }
    let dir = runtime_dir.filter(|d| d.starts_with('/'))?;
    Some(PathBuf::from(dir).join("pulse").join("native"))
}

/// The AUTH packet: descriptor (length, control channel, no offset, no flags), then the tag
/// struct (command, tag, version, cookie).
pub fn auth_packet(cookie: &[u8]) -> Vec<u8> {
    let mut cookie = cookie.to_vec();
    cookie.resize(COOKIE_LEN, 0);
    let mut body = Vec::with_capacity(3 * 5 + 5 + COOKIE_LEN);
    for v in [COMMAND_AUTH, TAG, VERSION] {
        body.push(TAG_U32);
        body.extend_from_slice(&v.to_be_bytes());
    }
    body.push(TAG_ARBITRARY);
    body.extend_from_slice(&(COOKIE_LEN as u32).to_be_bytes());
    body.extend_from_slice(&cookie);
    let mut out = Vec::with_capacity(DESCRIPTOR_LEN + body.len());
    for v in [body.len() as u32, u32::MAX, 0, 0, 0] {
        out.extend_from_slice(&v.to_be_bytes());
    }
    out.extend_from_slice(&body);
    out
}

/// Whether `buf` starts with the server's answer to our AUTH: a reply or an error for our tag.
pub fn is_answer(buf: &[u8]) -> bool {
    let Some(body) = buf.get(DESCRIPTOR_LEN..DESCRIPTOR_LEN + 10) else { return false };
    let u32_at = |i: usize| body.get(i + 1..i + 5).and_then(|b| b.try_into().ok()).map(u32::from_be_bytes);
    body[0] == TAG_U32
        && body[5] == TAG_U32
        && matches!(u32_at(0), Some(COMMAND_REPLY | COMMAND_ERROR))
        && u32_at(5) == Some(TAG)
}

/// One probe: connect, AUTH, wait up to `limit` for the answer.
#[cfg(target_os = "linux")]
pub fn probe(path: &std::path::Path, cookie: &[u8], limit: std::time::Duration) -> crate::sound::server::Probe {
    use std::io::{Read, Write};
    use crate::sound::server::Probe;
    use std::os::unix::net::UnixStream;

    // A server that stopped accepting with its backlog full blocks `connect` for good (seen in
    // WSL): it runs on a helper thread, at most one at a time, and counts as stalled meanwhile.
    static CONNECTING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if CONNECTING.swap(true, std::sync::atomic::Ordering::AcqRel) {
        return Probe::Stalled;
    }
    let (tx, rx) = std::sync::mpsc::channel();
    let to = path.to_owned();
    let spawned = std::thread::Builder::new().name("sound probe".into()).spawn(move || {
        let r = UnixStream::connect(&to);
        CONNECTING.store(false, std::sync::atomic::Ordering::Release);
        let _ = tx.send(r);
    });
    if spawned.is_err() {
        CONNECTING.store(false, std::sync::atomic::Ordering::Release);
        return Probe::Stalled;
    }
    let mut s = match rx.recv_timeout(limit) {
        Ok(Ok(s)) => s,
        Ok(Err(_)) => return Probe::Gone,
        Err(_) => return Probe::Stalled,
    };
    if s.set_read_timeout(Some(limit)).is_err() || s.set_write_timeout(Some(limit)).is_err() {
        return Probe::Stalled;
    }
    if s.write_all(&auth_packet(cookie)).is_err() {
        return Probe::Stalled;
    }
    let deadline = std::time::Instant::now() + limit;
    let mut buf = [0u8; 64];
    let mut got = 0;
    while got < DESCRIPTOR_LEN + 10 {
        if std::time::Instant::now() >= deadline {
            return Probe::Stalled;
        }
        match s.read(&mut buf[got..]) {
            // Closed before answering: the server went away under us.
            Ok(0) => return Probe::Gone,
            Ok(n) => got += n,
            Err(_) => return Probe::Stalled,
        }
    }
    if is_answer(&buf[..got]) { Probe::Ok } else { Probe::Stalled }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_socket() {
        let p = |s: Option<&str>, r: Option<&str>| server_path(s, r).map(|p| p.to_string_lossy().replace(std::path::MAIN_SEPARATOR, "/"));
        assert_eq!(p(Some("unix:/mnt/wslg/PulseServer"), None).as_deref(), Some("/mnt/wslg/PulseServer"));
        assert_eq!(p(Some("/run/x/native"), None).as_deref(), Some("/run/x/native"));
        assert_eq!(p(Some("{abc}unix:/a/b tcp:host"), None).as_deref(), Some("/a/b"));
        assert_eq!(p(Some("tcp:localhost:4713"), Some("/run/user/1000")), None);
        assert_eq!(p(None, Some("/run/user/1000")).as_deref(), Some("/run/user/1000/pulse/native"));
        assert_eq!(p(Some("  "), Some("/run/user/1000")).as_deref(), Some("/run/user/1000/pulse/native"));
        assert_eq!(p(None, None), None);
    }

    #[test]
    fn auth_packet_is_well_formed() {
        let p = auth_packet(&[7; 3]);
        assert_eq!(p.len(), DESCRIPTOR_LEN + 15 + 5 + COOKIE_LEN);
        assert_eq!(u32::from_be_bytes(p[0..4].try_into().unwrap()) as usize, p.len() - DESCRIPTOR_LEN);
        assert_eq!(&p[4..8], &[0xff; 4]);
        assert_eq!(&p[20..25], &[b'L', 0, 0, 0, 8]);
        assert_eq!(&p[25..30], &[b'L', 0, 0, 0, 1]);
        assert_eq!(&p[30..35], &[b'L', 0, 0, 0, 35]);
        assert_eq!(p[35], b'x');
        assert_eq!(&p[40..43], &[7, 7, 7]);
        assert_eq!(p[43], 0);
    }

    fn answer(cmd: u32, tag: u32) -> Vec<u8> {
        let mut v = vec![0u8; DESCRIPTOR_LEN];
        v.push(b'L');
        v.extend_from_slice(&cmd.to_be_bytes());
        v.push(b'L');
        v.extend_from_slice(&tag.to_be_bytes());
        v
    }

    #[test]
    fn a_reply_or_an_error_is_an_answer() {
        assert!(is_answer(&answer(2, 1)));
        assert!(is_answer(&answer(0, 1)));
        assert!(!is_answer(&answer(2, 9)));
        assert!(!is_answer(&answer(5, 1)));
        assert!(!is_answer(&answer(2, 1)[..25]));
    }
}
