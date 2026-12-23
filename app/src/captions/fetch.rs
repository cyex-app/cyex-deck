//! Captions pass 7: one file from the model host, checked against its pin.
//!
//! It is written to `<name>.part` beside its place and moved there only when every byte is right.
//! A download that was cut goes on where it stopped (`Range`); a host that sends the whole file
//! instead, or another file than last time, makes it start over.

use std::ffi::OsString;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use cyex_captions::plan::FileSpec;
use reqwest::{Client, Response, StatusCode, header, redirect};
use sha2::{Digest, Sha256};
use tokio::sync::watch;

/// Waits before each new try on a bad line. Five tries without a new byte and it gives up.
const WAITS: [Duration; 4] = [Duration::from_secs(1), Duration::from_secs(2), Duration::from_secs(4), Duration::from_secs(8)];
/// Where the host may send us on to, besides itself: GitHub keeps release files on these, and answers
/// the release's own address with a redirect to a short-lived one there. Every try starts at the
/// release's address again, so a download can go on after that one ran out.
const FILE_HOSTS: [&str; 2] = ["release-assets.githubusercontent.com", "objects.githubusercontent.com"];
/// Most redirects for one request (a renamed repository adds one).
const MAX_HOPS: usize = 5;
/// No byte for this long: the line is dead.
const IDLE: Duration = Duration::from_secs(30);

#[derive(Debug)]
pub enum FetchError {
    Cancelled,
    /// The host can't be reached, or the line keeps breaking.
    Offline,
    /// The host answers, but not with this file.
    Gone(u16),
    /// What came isn't the pinned file.
    Wrong,
    Disk(io::Error),
}

pub enum Step {
    /// Bytes of this file that are here.
    Have(u64),
    /// The line broke; another try follows.
    Retrying,
}

/// Set to true to stop a download.
pub type Stop = watch::Receiver<bool>;

async fn stopped(stop: &Stop) {
    // The sender is gone: nobody can stop it any more, so this never ends.
    if stop.clone().wait_for(|s| *s).await.is_err() {
        std::future::pending::<()>().await;
    }
}

pub fn part_path(dest: &Path) -> PathBuf {
    let mut name = OsString::from(dest.as_os_str());
    name.push(".part");
    PathBuf::from(name)
}

/// The files' address: https, or a mock on this computer. Anything else is refused.
fn address(base: &str, mock: bool) -> Option<String> {
    let base = base.trim().trim_end_matches('/');
    let u = url::Url::parse(base).ok()?;
    let fine = if mock { loopback(&u) } else { u.scheme() == "https" };
    (fine && u.query().is_none() && u.fragment().is_none()).then(|| base.to_owned())
}

/// Whether a redirect to `to` is followed: https on the usual port, to the host itself or one of
/// `FILE_HOSTS`, without a name or password in it. The mock may only send to this computer.
fn follow(base: &url::Url, to: &url::Url, mock: bool) -> bool {
    if mock {
        return local(to);
    }
    let known = to.host_str().is_some_and(|h| base.host_str() == Some(h) || FILE_HOSTS.contains(&h));
    to.scheme() == "https" && to.port_or_known_default() == base.port_or_known_default() && to.username().is_empty() && to.password().is_none() && known
}

/// A redirect that isn't followed ends there: its answer has no file, so the download fails.
fn hops(base: url::Url, mock: bool) -> redirect::Policy {
    redirect::Policy::custom(move |a| if a.previous().len() <= MAX_HOPS && follow(&base, a.url(), mock) { a.follow() } else { a.stop() })
}

/// `http://127.0.0.1:<port>` and nothing else (`mock_url` has the same rule for mocks builds).
#[cfg(any(test, feature = "mocks"))]
fn loopback(u: &url::Url) -> bool {
    local(u) && u.path() == "/"
}

#[cfg(any(test, feature = "mocks"))]
fn local(u: &url::Url) -> bool {
    let plain = u.scheme() == "http" && u.username().is_empty() && u.password().is_none();
    plain && u.host_str() == Some("127.0.0.1") && u.port().is_some()
}

/// A release build has no mock.
#[cfg(not(any(test, feature = "mocks")))]
fn loopback(_: &url::Url) -> bool {
    false
}

#[cfg(not(any(test, feature = "mocks")))]
fn local(_: &url::Url) -> bool {
    false
}

/// Where a try ended.
enum End {
    /// Worth another try.
    Line,
    /// Not the pinned file. `mixed`: part of it came from an earlier try, so one more from zero.
    Wrong { mixed: bool },
    Stop(FetchError),
}

impl From<io::Error> for End {
    fn from(e: io::Error) -> Self {
        End::Stop(FetchError::Disk(e))
    }
}

pub struct Fetcher {
    client: Client,
    base: String,
    waits: [Duration; 4],
    /// Tests: the drive is full once a file has this many bytes.
    #[cfg(test)]
    room: u64,
}

impl Fetcher {
    /// `None`: `base` is empty or not allowed.
    pub fn new(base: &str, mock: bool) -> Option<Self> {
        let base = address(base, mock)?;
        let hops = hops(url::Url::parse(&base).ok()?, mock);
        let client = Client::builder()
            .user_agent(cyex_core::app::user_agent())
            .connect_timeout(Duration::from_secs(10))
            .read_timeout(IDLE)
            // Redirects included.
            .https_only(!mock)
            .redirect(hops)
            // The next host needn't know the address that sent us.
            .referer(false)
            .build()
            .ok()?;
        Some(Self {
            client,
            base,
            waits: WAITS,
            #[cfg(test)]
            room: u64::MAX,
        })
    }

    /// Gets `spec` into its place under `root`.
    pub async fn file(&self, spec: &FileSpec, root: &Path, stop: &Stop, mut on: impl FnMut(Step)) -> Result<(), FetchError> {
        let dest = root.join(&spec.rel);
        let part = part_path(&dest);
        if let Some(dir) = dest.parent() {
            fs::create_dir_all(dir).map_err(FetchError::Disk)?;
        }
        let (mut tries, mut from_zero) = (0, false);
        loop {
            let before = size(&part);
            let end = tokio::select! {
                () = stopped(stop) => return Err(FetchError::Cancelled),
                r = self.attempt(spec, &part, &mut on) => r,
            };
            match end {
                Ok(()) => return fs::rename(&part, &dest).map_err(FetchError::Disk),
                Err(End::Stop(e)) => return Err(e),
                Err(End::Wrong { mixed }) => {
                    let _ = fs::remove_file(&part);
                    on(Step::Have(0));
                    if !mixed || from_zero {
                        return Err(FetchError::Wrong);
                    }
                    from_zero = true;
                }
                Err(End::Line) => {
                    if size(&part) > before {
                        tries = 0;
                    }
                    let Some(wait) = self.waits.get(tries) else { return Err(FetchError::Offline) };
                    tries += 1;
                    on(Step::Retrying);
                    tokio::select! {
                        () = stopped(stop) => return Err(FetchError::Cancelled),
                        () = tokio::time::sleep(*wait) => {}
                    }
                }
            }
        }
    }

    async fn attempt(&self, spec: &FileSpec, part: &Path, on: &mut impl FnMut(Step)) -> Result<(), End> {
        let mut have = size(part);
        if have > spec.size {
            fs::remove_file(part)?;
            have = 0;
        }
        let mut hash = Sha256::new();
        let mut mixed = false;
        if have < spec.size {
            let mut get = self.client.get(format!("{}/{}", self.base, spec.sha256)).header(header::ACCEPT_ENCODING, "identity");
            if have > 0 {
                get = get.header(header::RANGE, format!("bytes={have}-"));
            }
            let mut res = get.send().await.map_err(|_| End::Line)?;
            mixed = answer(&res, have, spec.size)?;
            if mixed {
                hash = hashed(part).await?;
            } else {
                have = 0;
            }
            on(Step::Have(have));
            let mut file = OpenOptions::new().create(true).write(true).append(mixed).truncate(!mixed).open(part)?;
            while let Some(chunk) = res.chunk().await.map_err(|_| End::Line)? {
                have += chunk.len() as u64;
                if have > spec.size {
                    return Err(End::Wrong { mixed });
                }
                #[cfg(test)]
                if have > self.room {
                    return Err(io::Error::from(io::ErrorKind::StorageFull).into());
                }
                file.write_all(&chunk)?;
                hash.update(&chunk);
                on(Step::Have(have));
            }
            if have < spec.size {
                return Err(End::Line);
            }
            file.sync_all()?;
        } else {
            // All of it was here already; the app closed before the last check.
            hash = hashed(part).await?;
        }
        let got: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
        if got == spec.sha256 { Ok(()) } else { Err(End::Wrong { mixed }) }
    }
}

/// Whether the body goes on at `have` (true) or is the whole file (false).
fn answer(res: &Response, have: u64, size: u64) -> Result<bool, End> {
    match res.status() {
        StatusCode::OK if res.content_length().is_none_or(|n| n == size) => Ok(false),
        StatusCode::OK => Err(End::Wrong { mixed: false }),
        StatusCode::PARTIAL_CONTENT if have > 0 => {
            let want = format!("bytes {have}-{}/{size}", size - 1);
            let same = res.headers().get(header::CONTENT_RANGE).is_some_and(|v| v.as_bytes() == want.as_bytes());
            if same { Ok(true) } else { Err(End::Wrong { mixed: true }) }
        }
        // The file on the host is shorter than what's here.
        StatusCode::RANGE_NOT_SATISFIABLE if have > 0 => Err(End::Wrong { mixed: true }),
        StatusCode::REQUEST_TIMEOUT | StatusCode::TOO_MANY_REQUESTS => Err(End::Line),
        s if s.is_server_error() => Err(End::Line),
        s => Err(End::Stop(FetchError::Gone(s.as_u16()))),
    }
}

pub fn size(path: &Path) -> u64 {
    path.metadata().map_or(0, |m| m.len())
}

async fn hashed(path: &Path) -> io::Result<Sha256> {
    let path = path.to_owned();
    let read = move || {
        let (mut file, mut hash) = (File::open(path)?, Sha256::new());
        let mut buf = vec![0u8; 1 << 20];
        loop {
            match file.read(&mut buf)? {
                0 => return Ok(hash),
                n => hash.update(&buf[..n]),
            }
        }
    };
    tokio::task::spawn_blocking(read).await.map_err(io::Error::other)?
}

#[cfg(test)]
#[path = "fetch_tests.rs"]
mod tests;
