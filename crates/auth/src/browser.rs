//! V108-01 "Sign in with Twitch" in the user's own browser: OAuth implicit grant (no
//! secret) with `clients::SIGN_IN`, redirected to a one-shot listener on 127.0.0.1.
//! Twitch puts the token in the URL fragment, which never reaches a server, so the page
//! the listener serves posts `location.hash` back to it.
//! V117-25 It asks for Twitch's ID token too (`openid`): cyex cosmetics send that, never a token.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::time::{Duration, Instant};

use crate::{AuthError, scopes};

pub mod link;

/// Fixed: the redirect URL has to be registered for the client in Twitch's console.
pub const PORT: u16 = 17563;
pub const REDIRECT: &str = "http://localhost:17563/auth";
pub const TIMEOUT: Duration = Duration::from_secs(5 * 60);
const AUTHORIZE: &str = "https://id.twitch.tv/oauth2/authorize";
/// Largest request the listener reads (the fragment is about 200 bytes).
const MAX_REQUEST: usize = 16 * 1024;

/// A random `state`: 128 bits from two OS-seeded SipHash keys. Only has to be unguessable
/// for the few minutes a sign-in runs.
pub fn new_state() -> String {
    use std::hash::{BuildHasher, Hasher};
    let mut out = String::with_capacity(32);
    for i in 0..2u8 {
        let mut h = std::collections::hash_map::RandomState::new().build_hasher();
        h.write_u8(i);
        h.write_u128(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos()));
        out.push_str(&format!("{:016x}", h.finish()));
    }
    out
}

/// Twitch's sign-in page for `client_id` with the Helix scopes. `force_verify=false`: a
/// browser already signed in to Twitch just approves. V117-25 With `openid` and `nonce`,
/// Twitch's ID token comes back next to the token (`token+id_token`).
pub fn authorize_url(client_id: &str, state: &str, nonce: &str) -> String {
    let scope: Vec<&str> = scopes::HELIX.iter().copied().chain(["openid"]).collect();
    format!(
        "{AUTHORIZE}?response_type=token+id_token&client_id={}&redirect_uri={}&scope={}&state={}&nonce={}&force_verify=false",
        encode(client_id),
        encode(REDIRECT),
        encode(&scope.join(" ")),
        encode(state),
        encode(nonce),
    )
}

/// V117-25 Twitch's page for only an ID token (`openid`, no token, no other scope): proof of
/// which Twitch user is signed in, for cyex cosmetics. Approves on its own once allowed.
pub fn id_token_url(client_id: &str, state: &str, nonce: &str) -> String {
    format!(
        "{AUTHORIZE}?response_type=id_token&client_id={}&redirect_uri={}&scope=openid&state={}&nonce={}&force_verify=false",
        encode(client_id),
        encode(REDIRECT),
        encode(state),
        encode(nonce),
    )
}

/// Whether `url` is Twitch's sign-in page, the only thing the browser sign-in opens.
pub fn is_authorize_url(url: &str) -> bool {
    url.strip_prefix(AUTHORIZE).is_some_and(|rest| rest.starts_with('?'))
}

/// What the redirect's fragment says.
#[derive(Debug, PartialEq, Eq)]
pub enum Fragment {
    /// V117-25 `id_token`: Twitch's ID token when one was asked for and has the right shape.
    Token { access: String, state: String, id_token: Option<String> },
    /// V117-25 Only an ID token (`response_type=id_token`).
    IdToken { id_token: String, state: String },
    /// `error=access_denied` and the like.
    Error { error: String, state: String },
}

impl Fragment {
    /// The `state` it came back with.
    pub fn state(&self) -> &str {
        match self {
            Self::Token { state, .. } | Self::IdToken { state, .. } | Self::Error { state, .. } => state,
        }
    }
}

/// Reads `#access_token=…&id_token=…&state=…` (the leading `#` is optional). V119-26 Twitch sends a
/// refusal in the query (`?error=access_denied&state=…`), read the same way.
pub fn parse_fragment(raw: &str) -> Option<Fragment> {
    let raw = raw.trim().trim_start_matches(['#', '?']);
    let mut access = None;
    let mut id_token = None;
    let mut state = None;
    let mut error = None;
    for pair in raw.split('&') {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        let v = decode(v)?;
        match k {
            "access_token" => access = Some(v),
            "id_token" => id_token = Some(v),
            "state" => state = Some(v),
            "error" => error = Some(v),
            _ => {}
        }
    }
    let state = state?;
    // A malformed ID token is left out; the token itself still counts.
    let id_token = id_token.filter(|t| crate::oidc::shape_ok(t));
    match (access, id_token, error) {
        (_, _, Some(error)) => Some(Fragment::Error { error, state }),
        (Some(access), id_token, None) if !access.is_empty() && access.bytes().all(|b| b.is_ascii_alphanumeric()) => {
            Some(Fragment::Token { access, state, id_token })
        }
        (None, Some(id_token), None) => Some(Fragment::IdToken { id_token, state }),
        _ => None,
    }
}

/// What a browser sign-in got: the token and, V117-25, Twitch's ID token when it came along.
pub struct Granted {
    pub access: String,
    pub id_token: Option<String>,
}

/// The listener for one sign-in, on 127.0.0.1 only.
pub struct Listener(pub(crate) TcpListener);

impl Listener {
    pub fn bind() -> Result<Self, AuthError> {
        Self::bind_on(PORT)
    }

    /// Port 0 picks a free one (tests).
    pub fn bind_on(port: u16) -> Result<Self, AuthError> {
        let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
        let l = TcpListener::bind(addr).map_err(|e| match e.kind() {
            std::io::ErrorKind::AddrInUse | std::io::ErrorKind::PermissionDenied => AuthError::PortBusy(port),
            _ => AuthError::Listener(e.to_string()),
        })?;
        l.set_nonblocking(true).map_err(|e| AuthError::Listener(e.to_string()))?;
        Ok(Self(l))
    }

    pub fn port(&self) -> u16 {
        self.0.local_addr().map_or(0, |a| a.port())
    }

    /// Serves the page and waits for its post. Returns the token once one with `state`
    /// arrives; the listener is consumed, so the port closes then. Blocking: run it off the
    /// async runtime. `cancelled` is asked about 10 times a second.
    pub fn wait(self, state: &str, timeout: Duration, cancelled: impl Fn() -> bool) -> Result<Granted, AuthError> {
        self.wait_for(state, timeout, cancelled, PAGE, |f| match f {
            Fragment::Token { access, id_token, .. } => Some((Ok(Granted { access, id_token }), "ok")),
            Fragment::Error { error, .. } => Some((
                Err(if error == "access_denied" { AuthError::Denied } else { AuthError::Twitch(error) }),
                "denied",
            )),
            Fragment::IdToken { .. } => None,
        })?
    }

    /// V119-26 The same for a check that only wants Twitch's ID token (`id_token_url`): the first
    /// answer with `state` goes to `judge`, which gives the result and the line the page shows.
    pub fn wait_id_token<T>(
        self,
        state: &str,
        timeout: Duration,
        cancelled: impl Fn() -> bool,
        judge: impl Fn(Fragment) -> (T, &'static str),
    ) -> Result<T, AuthError> {
        let page = PAGE.replace("Signing in…", "One moment…");
        self.wait_for(state, timeout, cancelled, &page, |f| Some(judge(f)))
    }

    /// `take`: what an answer with `state` means and the page's reply; `None` keeps waiting.
    fn wait_for<T>(
        self,
        state: &str,
        timeout: Duration,
        cancelled: impl Fn() -> bool,
        page: &str,
        take: impl Fn(Fragment) -> Option<(T, &'static str)>,
    ) -> Result<T, AuthError> {
        let deadline = Instant::now() + timeout;
        loop {
            if cancelled() {
                return Err(AuthError::Cancelled);
            }
            if Instant::now() >= deadline {
                return Err(AuthError::TimedOut);
            }
            match self.0.accept() {
                Ok((stream, peer)) => {
                    if !peer.ip().is_loopback() {
                        continue;
                    }
                    // V119-26 A cancel (or the end) counts up to the answer itself.
                    let over = || cancelled() || Instant::now() >= deadline;
                    if let Some(done) = serve(stream, state, page, &over, &|f| if over() { None } else { take(f) }) {
                        return Ok(done);
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(100));
                }
                Err(e) => return Err(AuthError::Listener(e.to_string())),
            }
        }
    }
}

/// One request. `Some` ends the sign-in.
fn serve<T>(
    mut stream: TcpStream,
    state: &str,
    page: &str,
    over: &dyn Fn() -> bool,
    take: &impl Fn(Fragment) -> Option<(T, &'static str)>,
) -> Option<T> {
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(Duration::from_millis(100)));
    let patient = Patient { stream: &stream, until: Instant::now() + Duration::from_secs(2), over };
    let Some(req) = read_request(patient) else {
        respond(&mut stream, "400 Bad Request", "text/plain", "Bad request.");
        return None;
    };
    if !host_ok(req.host.as_deref()) {
        respond(&mut stream, "421 Misdirected Request", "text/plain", "Wrong host.");
        return None;
    }
    match (req.method.as_str(), req.path.as_str()) {
        ("GET", "/auth") => {
            respond(&mut stream, "200 OK", "text/html; charset=utf-8", page);
            None
        }
        ("POST", "/token") => {
            // Another site's page can post here too; only ours is same-origin.
            if req.origin.as_deref().is_some_and(|o| !origin_ok(o)) {
                respond(&mut stream, "403 Forbidden", "text/plain", "Wrong origin.");
                return None;
            }
            match parse_fragment(&req.body).filter(|f| f.state() == state).and_then(take) {
                Some((done, reply)) => {
                    respond(&mut stream, "200 OK", "text/plain; charset=utf-8", reply);
                    Some(done)
                }
                // An old tab or a forged post: refused, the sign-in keeps waiting.
                None => {
                    respond(&mut stream, "400 Bad Request", "text/plain", "stale");
                    None
                }
            }
        }
        _ => {
            respond(&mut stream, "404 Not Found", "text/plain", "Not found.");
            None
        }
    }
}

/// V119-26 Reads for up to two seconds, but not past a cancel: browsers open connections ahead and
/// say nothing on them, and the port must be free for the next sign-in at once.
struct Patient<'a> {
    stream: &'a TcpStream,
    until: Instant,
    over: &'a dyn Fn() -> bool,
}

impl Read for Patient<'_> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        use std::io::ErrorKind::{TimedOut, WouldBlock};
        loop {
            match self.stream.read(buf) {
                Err(e) if matches!(e.kind(), TimedOut | WouldBlock) && Instant::now() < self.until && !(self.over)() => {}
                r => return r,
            }
        }
    }
}

pub(crate) struct Request {
    pub(crate) method: String,
    pub(crate) path: String,
    /// What follows `?`, as sent (V112-14 the cyex.tv callback reads it).
    pub(crate) query: String,
    pub(crate) host: Option<String>,
    origin: Option<String>,
    body: String,
}

pub(crate) fn read_request(stream: impl Read) -> Option<Request> {
    let mut r = BufReader::new(stream.take(MAX_REQUEST as u64));
    let mut line = String::new();
    r.read_line(&mut line).ok()?;
    let mut parts = line.split_whitespace();
    let method = parts.next()?.to_owned();
    let target = parts.next()?;
    let path = target.split(['?', '#']).next().unwrap_or(target).to_owned();
    let query = target.split('#').next().unwrap_or(target).split_once('?').map_or(String::new(), |(_, q)| q.to_owned());
    let (mut host, mut origin, mut length) = (None, None, 0usize);
    loop {
        let mut h = String::new();
        if r.read_line(&mut h).ok()? == 0 {
            return None;
        }
        let h = h.trim_end();
        if h.is_empty() {
            break;
        }
        let (k, v) = h.split_once(':')?;
        let v = v.trim().to_owned();
        match k.trim().to_ascii_lowercase().as_str() {
            "host" => host = Some(v),
            "origin" => origin = Some(v),
            "content-length" => length = v.parse().ok()?,
            _ => {}
        }
    }
    if length > MAX_REQUEST {
        return None;
    }
    let mut body = vec![0; length];
    r.read_exact(&mut body).ok()?;
    Some(Request {
        method,
        path,
        query,
        host,
        origin,
        body: String::from_utf8(body).ok()?,
    })
}

/// DNS rebinding guard: only the names the redirect uses.
pub(crate) fn host_ok(host: Option<&str>) -> bool {
    host.is_some_and(|h| {
        let name = h.rsplit_once(':').map_or(h, |(n, _)| n);
        matches!(name, "localhost" | "127.0.0.1")
    })
}

fn origin_ok(origin: &str) -> bool {
    origin
        .strip_prefix("http://")
        .is_some_and(|h| host_ok(Some(h)))
}

pub(crate) fn respond(stream: &mut TcpStream, status: &str, kind: &str, body: &str) {
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: no-store\r\n\
         Referrer-Policy: no-referrer\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(body.as_bytes());
    let _ = stream.flush();
}

/// Posts the fragment back, clears it from the address bar, says how it went.
const PAGE: &str = r#"<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>cyex deck</title><style>:root{color-scheme:dark light}body{margin:0;min-height:100vh;display:grid;place-items:center;font:15px/1.5 "IBM Plex Sans","Segoe UI",system-ui,sans-serif;background:#141414;color:#e8e8e8}@media(prefers-color-scheme:light){body{background:#f5f5f4;color:#1b1b1b}}p{margin:0}</style></head><body><p id="m">Signing in…</p><script>(async()=>{const m=document.getElementById('m');const h=location.hash||location.search;history.replaceState(null,'',location.pathname);try{const r=await fetch('/token',{method:'POST',headers:{'Content-Type':'text/plain'},body:h});const t=await r.text();m.textContent=t==='ok'?'Signed in. You can close this tab.':t==='denied'?'Sign-in cancelled. You can close this tab.':r.ok?t:'This sign-in is old. Start again in cyex deck.'}catch(e){m.textContent='cyex deck isn’t waiting for this. Start again there.'}})()</script></body></html>"#;

/// Percent-encodes a query value (unreserved characters stay), as `authorize_url` does.
pub fn encode_component(s: &str) -> String {
    encode(s)
}

pub(crate) fn encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

pub(crate) fn decode(s: &str) -> Option<String> {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' => {
                let hex = std::str::from_utf8(bytes.get(i + 1..i + 3)?).ok()?;
                out.push(u8::from_str_radix(hex, 16).ok()?);
                i += 3;
            }
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8(out).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;

    #[test]
    fn url_has_client_redirect_scopes_and_state() {
        let u = authorize_url("abc123", "s1", "n1");
        assert!(is_authorize_url(&u));
        assert!(u.starts_with("https://id.twitch.tv/oauth2/authorize?response_type=token+id_token&client_id=abc123&"));
        assert!(u.contains("&redirect_uri=http%3A%2F%2Flocalhost%3A17563%2Fauth&"));
        assert!(u.contains("&scope=chat%3Aedit%20chat%3Aread%20"));
        assert!(u.contains("%20openid&state="), "V117-25 openid last, with the Helix scopes");
        assert!(u.ends_with("&state=s1&nonce=n1&force_verify=false"));
        let i = id_token_url("abc123", "s/2", "n+2");
        assert!(is_authorize_url(&i));
        assert_eq!(
            i,
            "https://id.twitch.tv/oauth2/authorize?response_type=id_token&client_id=abc123&redirect_uri=http%3A%2F%2Flocalhost%3A17563%2Fauth&scope=openid&state=s%2F2&nonce=n%2B2&force_verify=false"
        );
        assert!(!is_authorize_url("https://id.twitch.tv/oauth2/authorizeX?a"));
        assert!(!is_authorize_url("https://evil.example/?https://id.twitch.tv/oauth2/authorize?"));
    }

    #[test]
    fn states_differ() {
        let (a, b) = (new_state(), new_state());
        assert_eq!(a.len(), 32);
        assert_ne!(a, b);
    }

    #[test]
    fn fragments_parse() {
        assert_eq!(
            parse_fragment("#access_token=abc123&scope=chat%3Aread+chat%3Aedit&state=xyz&token_type=bearer"),
            Some(Fragment::Token { access: "abc123".into(), state: "xyz".into(), id_token: None })
        );
        // V117-25 With Twitch's ID token, or only that.
        assert_eq!(
            parse_fragment("#access_token=abc123&id_token=aGk.eyJzdWIiOiIxIn0.c2ln&scope=openid&state=xyz&token_type=bearer"),
            Some(Fragment::Token { access: "abc123".into(), state: "xyz".into(), id_token: Some("aGk.eyJzdWIiOiIxIn0.c2ln".into()) })
        );
        assert_eq!(
            parse_fragment("id_token=aGk.eyJzdWIiOiIxIn0.c2ln&state=xyz"),
            Some(Fragment::IdToken { id_token: "aGk.eyJzdWIiOiIxIn0.c2ln".into(), state: "xyz".into() })
        );
        assert_eq!(
            parse_fragment("#access_token=abc&id_token=not%20a%20jwt&state=s"),
            Some(Fragment::Token { access: "abc".into(), state: "s".into(), id_token: None }),
            "a malformed ID token is left out"
        );
        assert_eq!(parse_fragment("#id_token=a.b&state=s"), None, "two parts");
        assert_eq!(parse_fragment(&format!("#id_token=a.{}.c&state=s", "b".repeat(5000))), None, "too long");
        assert_eq!(parse_fragment("#id_token=a.b.c"), None, "no state");
        assert_eq!(
            parse_fragment("error=access_denied&error_description=The+user+denied&state=xyz"),
            Some(Fragment::Error { error: "access_denied".into(), state: "xyz".into() })
        );
        assert_eq!(
            parse_fragment("?error=access_denied&error_description=The+user+denied+you+access&state=xyz"),
            Some(Fragment::Error { error: "access_denied".into(), state: "xyz".into() }),
            "V119-26 in the query"
        );
        assert_eq!(parse_fragment("#access_token=abc"), None, "no state");
        assert_eq!(parse_fragment("#state=x"), None, "no token");
        assert_eq!(parse_fragment("#access_token=a%22b&state=x"), None, "odd token");
        assert_eq!(parse_fragment("#access_token=a&state=%zz"), None, "bad escape");
        assert_eq!(parse_fragment(""), None);
    }

    fn send(port: u16, raw: &str) -> String {
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        s.write_all(raw.as_bytes()).unwrap();
        let mut out = String::new();
        let _ = s.read_to_string(&mut out);
        out
    }

    fn post(port: u16, body: &str, origin: &str) -> String {
        send(
            port,
            &format!(
                "POST /token HTTP/1.1\r\nHost: localhost:{port}\r\nOrigin: {origin}\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            ),
        )
    }

    fn start(state: &'static str, timeout: Duration) -> (u16, std::thread::JoinHandle<Result<String, AuthError>>) {
        let l = Listener::bind_on(0).unwrap();
        let port = l.port();
        (port, std::thread::spawn(move || l.wait(state, timeout, || false).map(|g| g.access)))
    }

    #[test]
    fn serves_page_rejects_bad_posts_takes_the_right_one_then_closes() {
        let (port, done) = start("good", Duration::from_secs(10));
        let page = send(port, &format!("GET /auth HTTP/1.1\r\nHost: localhost:{port}\r\n\r\n"));
        assert!(page.starts_with("HTTP/1.1 200") && page.contains("fetch('/token'"));
        assert!(send(port, &format!("GET /x HTTP/1.1\r\nHost: localhost:{port}\r\n\r\n")).starts_with("HTTP/1.1 404"));
        // DNS rebinding: another name pointing at 127.0.0.1.
        assert!(send(port, "GET /auth HTTP/1.1\r\nHost: evil.example\r\n\r\n").starts_with("HTTP/1.1 421"));
        let me = format!("http://localhost:{port}");
        assert!(post(port, "#access_token=abc&state=bad", &me).contains("stale"), "state mismatch");
        assert!(post(port, "#access_token=abc&state=good", "https://evil.example").starts_with("HTTP/1.1 403"));
        assert!(post(port, "#access_token=abc123&state=good", &me).ends_with("ok"));
        assert_eq!(done.join().unwrap().unwrap(), "abc123");
        // One-shot: the port is closed now.
        assert!(TcpStream::connect(("127.0.0.1", port)).is_err());
    }

    #[test]
    fn denied_ends_the_sign_in() {
        let (port, done) = start("s", Duration::from_secs(10));
        post(port, "#error=access_denied&state=s", &format!("http://127.0.0.1:{port}"));
        assert!(matches!(done.join().unwrap(), Err(AuthError::Denied)));
    }

    #[test]
    fn v119_26_an_id_token_check_takes_only_its_own_state_then_closes() {
        let l = Listener::bind_on(0).unwrap();
        let port = l.port();
        let done = std::thread::spawn(move || {
            l.wait_id_token("good", Duration::from_secs(10), || false, |f| match f {
                Fragment::IdToken { id_token, .. } => (id_token, "Confirmed."),
                _ => (String::new(), "No."),
            })
        });
        let page = send(port, &format!("GET /auth HTTP/1.1\r\nHost: localhost:{port}\r\n\r\n"));
        assert!(page.contains("One moment…") && !page.contains("Signing in…"));
        let me = format!("http://localhost:{port}");
        assert!(post(port, "#id_token=a.b.c&state=bad", &me).contains("stale"), "state");
        assert!(post(port, "#id_token=a.b.c&state=good", "https://evil.example").starts_with("HTTP/1.1 403"));
        assert!(post(port, "#id_token=a.b.c&state=good", &me).ends_with("Confirmed."));
        assert_eq!(done.join().unwrap().unwrap(), "a.b.c");
        assert!(TcpStream::connect(("127.0.0.1", port)).is_err(), "closed once taken");
        // A sign-in that wants a token never ends on an ID token alone.
        let (port, done) = start("s", Duration::from_secs(10));
        let me = format!("http://localhost:{port}");
        assert!(post(port, "#id_token=a.b.c&state=s", &me).contains("stale"));
        assert!(post(port, "#access_token=abc&state=s", &me).ends_with("ok"));
        assert_eq!(done.join().unwrap().unwrap(), "abc");
    }

    #[test]
    fn v119_26_a_cancel_counts_until_the_answer_and_frees_the_port_at_once() {
        let flag = Arc::new(AtomicBool::new(false));
        let start = |f: Arc<AtomicBool>| {
            let l = Listener::bind_on(0).unwrap();
            let port = l.port();
            let t = std::thread::spawn(move || l.wait_id_token("s", Duration::from_secs(10), || f.load(Ordering::Relaxed), |_| ((), "Confirmed.")));
            (port, t)
        };
        // Accepted before the cancel, answered after it.
        let (port, t) = start(flag.clone());
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        let body = "#id_token=a.b.c&state=s";
        write!(s, "POST /token HTTP/1.1\r\nHost: localhost:{port}\r\nContent-Length: {}\r\n", body.len()).unwrap();
        std::thread::sleep(Duration::from_millis(250));
        flag.store(true, Ordering::Relaxed);
        let _ = write!(s, "\r\n{body}");
        let mut out = String::new();
        let _ = s.read_to_string(&mut out);
        assert!(!out.contains("Confirmed."), "{out}");
        assert!(matches!(t.join().unwrap(), Err(AuthError::Cancelled)));
        // A connection that says nothing doesn't hold the port.
        flag.store(false, Ordering::Relaxed);
        let (port, t) = start(flag.clone());
        let _idle = TcpStream::connect(("127.0.0.1", port)).unwrap();
        std::thread::sleep(Duration::from_millis(250));
        let at = Instant::now();
        flag.store(true, Ordering::Relaxed);
        assert!(matches!(t.join().unwrap(), Err(AuthError::Cancelled)));
        assert!(at.elapsed() < Duration::from_millis(800), "{:?}", at.elapsed());
    }

    #[test]
    fn times_out_and_cancels() {
        let (_, done) = start("s", Duration::from_millis(300));
        assert!(matches!(done.join().unwrap(), Err(AuthError::TimedOut)));
        let flag = Arc::new(AtomicBool::new(false));
        let l = Listener::bind_on(0).unwrap();
        let f = flag.clone();
        let t = std::thread::spawn(move || l.wait("s", Duration::from_secs(10), || f.load(Ordering::Relaxed)).map(|g| g.access));
        flag.store(true, Ordering::Relaxed);
        assert!(matches!(t.join().unwrap(), Err(AuthError::Cancelled)));
    }

    #[test]
    fn binds_to_127_0_0_1_only_and_reports_a_busy_port() {
        let l = Listener::bind_on(0).unwrap();
        let addr = l.0.local_addr().unwrap();
        assert_eq!(addr.ip(), std::net::IpAddr::from(Ipv4Addr::LOCALHOST));
        assert!(matches!(Listener::bind_on(addr.port()), Err(AuthError::PortBusy(_))));
    }

    #[test]
    fn hosts() {
        assert!(host_ok(Some("localhost:17563")));
        assert!(host_ok(Some("127.0.0.1:17563")));
        assert!(!host_ok(Some("localhost.evil.example:17563")));
        assert!(!host_ok(None));
        assert!(origin_ok("http://localhost:17563"));
        assert!(!origin_ok("https://localhost:17563"));
        assert!(!origin_ok("null"));
    }
}
