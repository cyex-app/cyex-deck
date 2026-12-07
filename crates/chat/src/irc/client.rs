//! One IRC connection for one identity, an account or anonymous (1.8). Logs in, joins
//! under the rate limit, answers PINGs, notices dead links and reconnects with backoff.
//! Lines go out as events; rooms parse them. Tells the app which JOINs went out (V105-05),
//! so it can tell one Twitch never confirms.

use std::collections::{BTreeSet, VecDeque};
use std::future::{Future, pending};
use std::io;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader, ReadHalf, WriteHalf};
use tokio::sync::{mpsc, oneshot};
use tokio::time::{Instant, interval, sleep, timeout};

use super::limiter::Window;
use super::line::Line;
use super::write;

const HOST: &str = "irc.chat.twitch.tv";
const PORT: u16 = 6697;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const LOGIN_TIMEOUT: Duration = Duration::from_secs(10);
/// Send our own PING after this long without any line.
const IDLE_PING: Duration = Duration::from_secs(60);
const PONG_TIMEOUT: Duration = Duration::from_secs(10);
/// V110-F85 A write that takes longer means a half-open link with a full send buffer: lost.
#[cfg(not(test))]
const WRITE_TIMEOUT: Duration = Duration::from_secs(10);
#[cfg(test)]
const WRITE_TIMEOUT: Duration = Duration::from_millis(200);
/// A send with no line back this long checks the link with a PING.
const SEND_ANSWER: Duration = Duration::from_secs(5);
/// V110-A21 The shared reconnect backoff: 1 s (a quarter more at random), doubling to a minute.
const BACKOFF: cyex_core::backoff::Backoff = cyex_core::backoff::Backoff::new(
    Duration::from_secs(1),
    Duration::from_millis(250),
    Duration::from_secs(60),
);
/// A session that lasted this long resets the backoff.
const STABLE: Duration = Duration::from_secs(60);
/// Keeps JOIN lines well under IRC's 512 bytes.
const MAX_JOIN_LINE: usize = 400;
/// V107-A7 A longer incoming line is dropped, so a stuck sender can't grow memory.
const MAX_LINE: usize = 64 * 1024;

pub trait Stream: AsyncRead + AsyncWrite + Send + Unpin {}
impl<T: AsyncRead + AsyncWrite + Send + Unpin> Stream for T {}

pub type BoxStream = Box<dyn Stream>;
pub type Connect =
    Arc<dyn Fn() -> Pin<Box<dyn Future<Output = io::Result<BoxStream>> + Send>> + Send + Sync>;

/// IRC login for an account.
pub struct Login {
    pub nick: String,
    pub token: String,
}

/// Asked on every (re)connect, so refreshed tokens are picked up.
pub trait Credentials: Send + Sync + 'static {
    /// `None` reads anonymously.
    fn login(&self) -> Option<Login>;

    /// C37 Ask for joins and leaves too.
    fn membership(&self) -> bool {
        false
    }
}

/// Anonymous reading.
pub struct Anonymous;

impl Credentials for Anonymous {
    fn login(&self) -> Option<Login> {
        None
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkStatus {
    Connecting,
    Connected,
    Reconnecting,
    AuthFailed,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Event {
    Status(LinkStatus),
    Line(String),
    /// V105-05 JOIN lines just went out for these channels. Twitch confirms each with our own JOIN.
    Joining(Vec<String>),
}

enum Cmd {
    Join(String),
    /// V109-F80 Sends the JOIN again for a channel already asked for.
    Rejoin(String),
    Part(String),
    /// The line and whether it went out.
    Send(String, oneshot::Sender<bool>),
    Reconnect,
    Stop,
}

/// Handle to the connection task. Dropping every handle stops it.
#[derive(Clone)]
pub struct Client {
    tx: mpsc::UnboundedSender<Cmd>,
}

impl Client {
    /// Returns the handle and the task to spawn.
    pub fn new(
        creds: Arc<dyn Credentials>,
        connect: Connect,
        events: mpsc::UnboundedSender<Event>,
    ) -> (Self, impl Future<Output = ()> + Send + 'static) {
        Self::with_join_limit(creds, connect, events, Window::JOIN_LIMIT)
    }

    /// V111-12 Same, with at most `join_limit` JOINs per 10 s (1 to [`Window::JOIN_LIMIT`]):
    /// a second reader of one account leaves room under Twitch's 20 for the account's chats.
    pub fn with_join_limit(
        creds: Arc<dyn Credentials>,
        connect: Connect,
        events: mpsc::UnboundedSender<Event>,
        join_limit: usize,
    ) -> (Self, impl Future<Output = ()> + Send + 'static) {
        let (tx, rx) = mpsc::unbounded_channel();
        (Self { tx }, run(creds, connect, rx, events, join_limit.clamp(1, Window::JOIN_LIMIT)))
    }

    pub fn join(&self, channel: &str) {
        let _ = self.tx.send(Cmd::Join(channel.to_ascii_lowercase()));
    }

    /// V109-F80 Asks for a channel once more (its JOIN went unanswered).
    pub fn rejoin(&self, channel: &str) {
        let _ = self.tx.send(Cmd::Rejoin(channel.to_ascii_lowercase()));
    }

    pub fn part(&self, channel: &str) {
        let _ = self.tx.send(Cmd::Part(channel.to_ascii_lowercase()));
    }

    /// A raw line, e.g. from [`write::privmsg`]. Queued at once, in order; the future says
    /// whether it was written. Between sessions, while logging in or on a write error it's
    /// dropped and the answer is false.
    pub fn send(&self, line: String) -> impl Future<Output = bool> + Send + use<> {
        let (ack, done) = oneshot::channel();
        let _ = self.tx.send(Cmd::Send(line, ack));
        async move { done.await.unwrap_or(false) }
    }

    /// Reconnects now, e.g. with a new token after an auth failure.
    pub fn reconnect(&self) {
        let _ = self.tx.send(Cmd::Reconnect);
    }

    pub fn stop(&self) {
        let _ = self.tx.send(Cmd::Stop);
    }
}

/// TLS to Twitch through Windows SChannel.
pub fn tls() -> Connect {
    Arc::new(|| {
        Box::pin(async {
            let tcp = tokio::net::TcpStream::connect((HOST, PORT)).await?;
            tcp.set_nodelay(true)?;
            let tls = tokio_native_tls::native_tls::TlsConnector::new().map_err(io::Error::other)?;
            let stream = tokio_native_tls::TlsConnector::from(tls)
                .connect(HOST, tcp)
                .await
                .map_err(io::Error::other)?;
            Ok(Box::new(stream) as BoxStream)
        })
    })
}

/// L131 Plain TCP to `addr` (`127.0.0.1:<port>`, a local chat mock in test builds); `None`: no
/// connection at all, every try fails at once.
pub fn plain(addr: Option<String>) -> Connect {
    Arc::new(move || {
        let addr = addr.clone();
        Box::pin(async move {
            let addr = addr.ok_or_else(|| io::Error::other("no chat mock"))?;
            let tcp = tokio::net::TcpStream::connect(addr).await?;
            tcp.set_nodelay(true)?;
            Ok(Box::new(tcp) as BoxStream)
        })
    })
}

enum End {
    Stop,
    AuthFailed,
    Lost { now: bool },
}

/// A stable session's end, or Twitch's first RECONNECT, comes back at once. Short sessions
/// in a row (a RECONNECT right after the welcome too) wait 1, 2, 4… s up to a minute, with up
/// to a quarter more at random so every client doesn't come back in the same second.
fn next_backoff(prev: Duration, now: bool, stable: bool) -> Duration {
    if stable || (now && prev.is_zero()) {
        return Duration::ZERO;
    }
    BACKOFF.next(prev)
}

async fn run(
    creds: Arc<dyn Credentials>,
    connect: Connect,
    mut rx: mpsc::UnboundedReceiver<Cmd>,
    events: mpsc::UnboundedSender<Event>,
    join_limit: usize,
) {
    let mut channels = BTreeSet::new();
    let mut backoff = Duration::ZERO;
    // V107-A7 One JOIN window for every session: a quick reconnect doesn't get a fresh 18.
    let mut joins = Window::joins();
    loop {
        let _ = events.send(Event::Status(LinkStatus::Connecting));
        let started = Instant::now();
        let delay = match session(creds.as_ref(), &connect, &mut channels, (&mut joins, join_limit), &mut rx, &events).await {
            End::Stop => return,
            End::AuthFailed => {
                let _ = events.send(Event::Status(LinkStatus::AuthFailed));
                backoff = Duration::ZERO;
                None
            }
            End::Lost { now } => {
                let _ = events.send(Event::Status(LinkStatus::Reconnecting));
                backoff = next_backoff(backoff, now, started.elapsed() >= STABLE);
                Some(backoff)
            }
        };
        if !idle(&mut rx, &mut channels, delay).await {
            return;
        }
    }
}

/// Waits between sessions while keeping track of joins and parts. `None` waits for an
/// explicit reconnect. Returns false when the client stops.
async fn idle(rx: &mut mpsc::UnboundedReceiver<Cmd>, channels: &mut BTreeSet<String>, delay: Option<Duration>) -> bool {
    let wait = async {
        match delay {
            Some(d) => sleep(d).await,
            None => pending().await,
        }
    };
    tokio::pin!(wait);
    loop {
        tokio::select! {
            () = &mut wait => return true,
            cmd = rx.recv() => match cmd {
                None | Some(Cmd::Stop) => return false,
                Some(Cmd::Join(c) | Cmd::Rejoin(c)) => { channels.insert(c); }
                Some(Cmd::Part(c)) => { channels.remove(&c); }
                Some(Cmd::Reconnect) => return true,
                Some(Cmd::Send(_, ack)) => { let _ = ack.send(false); }
            },
        }
    }
}

async fn session(
    creds: &dyn Credentials,
    connect: &Connect,
    channels: &mut BTreeSet<String>,
    (joins, join_limit): (&mut Window, usize),
    rx: &mut mpsc::UnboundedReceiver<Cmd>,
    events: &mpsc::UnboundedSender<Event>,
) -> End {
    let lost = End::Lost { now: false };
    let Ok(Ok(stream)) = timeout(CONNECT_TIMEOUT, connect()).await else {
        return lost;
    };
    let (reader, writer) = tokio::io::split(stream);
    let mut lines = Lines::new(reader);
    let mut out = Writer(writer);

    let mut hello = vec![write::CAPS.to_owned()];
    if creds.membership() {
        hello.push(write::MEMBERSHIP.to_owned());
    }
    match creds.login() {
        Some(l) => {
            hello.push(format!("PASS oauth:{}", l.token));
            hello.push(format!("NICK {}", l.nick.to_ascii_lowercase()));
        }
        None => hello.push(format!("NICK justinfan{}", anon_number())),
    }
    if out.lines(&hello).await.is_err() {
        return lost;
    }

    // Wait for the welcome (001) or a refusal.
    let deadline = sleep(LOGIN_TIMEOUT);
    tokio::pin!(deadline);
    loop {
        tokio::select! {
            () = &mut deadline => return lost,
            line = lines.next_line() => {
                let Ok(Some(raw)) = line else { return lost };
                let Some(l) = Line::parse(&raw) else { continue };
                match l.command {
                    "001" => break,
                    "PING" => { let _ = out.line(&pong(&l)).await; }
                    "NOTICE" if refused(l.trailing().unwrap_or("")) => return End::AuthFailed,
                    _ => {}
                }
            }
            cmd = rx.recv() => match cmd {
                None | Some(Cmd::Stop) => return End::Stop,
                Some(Cmd::Join(c) | Cmd::Rejoin(c)) => { channels.insert(c); }
                Some(Cmd::Part(c)) => { channels.remove(&c); }
                Some(Cmd::Reconnect) => return End::Lost { now: true },
                Some(Cmd::Send(_, ack)) => { let _ = ack.send(false); }
            },
        }
    }
    let _ = events.send(Event::Status(LinkStatus::Connected));

    let mut queue: VecDeque<String> = channels.iter().cloned().collect();
    let mut last_rx = Instant::now();
    let mut ping_sent: Option<Instant> = None;
    let mut tick = interval(Duration::from_secs(5));

    loop {
        match out.flush_joins(&mut queue, joins, join_limit).await {
            Err(_) => return lost,
            Ok(sent) if !sent.is_empty() => {
                let _ = events.send(Event::Joining(sent));
            }
            Ok(_) => {}
        }
        let join_wait = (!queue.is_empty())
            .then(|| joins.wait(join_limit, Instant::now()))
            .flatten();

        tokio::select! {
            line = lines.next_line() => {
                let Ok(Some(raw)) = line else { return lost };
                last_rx = Instant::now();
                ping_sent = None;
                let Some(l) = Line::parse(&raw) else { continue };
                match l.command {
                    "PING" => if out.line(&pong(&l)).await.is_err() { return lost },
                    "PONG" => {}
                    "RECONNECT" => return End::Lost { now: true },
                    _ => { let _ = events.send(Event::Line(raw)); }
                }
            }
            cmd = rx.recv() => {
                let sent = match cmd {
                    None | Some(Cmd::Stop) => return End::Stop,
                    Some(Cmd::Reconnect) => return End::Lost { now: true },
                    Some(Cmd::Join(c)) => {
                        if channels.insert(c.clone()) {
                            queue.push_back(c);
                        }
                        Ok(())
                    }
                    Some(Cmd::Rejoin(c)) => {
                        channels.insert(c.clone());
                        if !queue.contains(&c) {
                            queue.push_back(c);
                        }
                        Ok(())
                    }
                    Some(Cmd::Part(c)) => {
                        queue.retain(|q| *q != c);
                        if channels.remove(&c) { out.line(&write::part(&c)).await } else { Ok(()) }
                    }
                    Some(Cmd::Send(line, ack)) => {
                        let sent = out.line(&line).await;
                        let _ = ack.send(sent.is_ok());
                        // Twitch answers every send at once. Silence means a half-dead link:
                        // the idle PING goes out `SEND_ANSWER` after the send, not a minute.
                        let probe = Instant::now().checked_sub(IDLE_PING - SEND_ANSWER);
                        if let Some(p) = probe.filter(|p| *p < last_rx) {
                            last_rx = p;
                        }
                        sent
                    }
                };
                if sent.is_err() {
                    return lost;
                }
            }
            () = sleep(join_wait.unwrap_or_default()), if join_wait.is_some() => {}
            _ = tick.tick() => {
                match ping_sent {
                    Some(at) if at.elapsed() >= PONG_TIMEOUT => return lost,
                    None if last_rx.elapsed() >= IDLE_PING => {
                        if out.line("PING :tmi.twitch.tv").await.is_err() {
                            return lost;
                        }
                        ping_sent = Some(Instant::now());
                    }
                    _ => {}
                }
            }
        }
    }
}

/// V107-A7 Incoming lines, decoded lossily: a line that isn't UTF-8 keeps the link. Cancel
/// safe (`fill_buf`/`consume`, the partial line lives here), so it can sit in a `select!`.
struct Lines {
    inner: BufReader<ReadHalf<BoxStream>>,
    buf: Vec<u8>,
    /// Inside a line over `MAX_LINE`; dropped up to its end.
    skipping: bool,
}

impl Lines {
    fn new(reader: ReadHalf<BoxStream>) -> Self {
        Self {
            inner: BufReader::new(reader),
            buf: Vec::new(),
            skipping: false,
        }
    }

    async fn next_line(&mut self) -> io::Result<Option<String>> {
        loop {
            let chunk = self.inner.fill_buf().await?;
            if chunk.is_empty() {
                if self.buf.is_empty() || self.skipping {
                    return Ok(None);
                }
                return Ok(Some(decode(std::mem::take(&mut self.buf))));
            }
            let end = chunk.iter().position(|&b| b == b'\n');
            let part = &chunk[..end.unwrap_or(chunk.len())];
            if !self.skipping {
                if self.buf.len() + part.len() > MAX_LINE {
                    self.skipping = true;
                    self.buf = Vec::new();
                } else {
                    self.buf.extend_from_slice(part);
                }
            }
            let used = end.map_or(chunk.len(), |i| i + 1);
            self.inner.consume(used);
            if end.is_some() {
                let raw = std::mem::take(&mut self.buf);
                if std::mem::take(&mut self.skipping) {
                    continue;
                }
                return Ok(Some(decode(raw)));
            }
        }
    }
}

fn decode(mut raw: Vec<u8>) -> String {
    if raw.last() == Some(&b'\r') {
        raw.pop();
    }
    String::from_utf8(raw).unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned())
}

struct Writer(WriteHalf<BoxStream>);

impl Writer {
    async fn line(&mut self, line: &str) -> io::Result<()> {
        let write = async {
            self.0.write_all(format!("{line}\r\n").as_bytes()).await?;
            self.0.flush().await
        };
        timeout(WRITE_TIMEOUT, write)
            .await
            .unwrap_or_else(|_| Err(io::ErrorKind::TimedOut.into()))
    }

    async fn lines(&mut self, lines: &[String]) -> io::Result<()> {
        for l in lines {
            self.line(l).await?;
        }
        Ok(())
    }

    /// Sends as many queued JOINs as the rate limit allows, a few per line.
    async fn flush_joins(&mut self, queue: &mut VecDeque<String>, limit: &mut Window, max: usize) -> io::Result<Vec<String>> {
        let mut batch: Vec<String> = Vec::new();
        let mut sent: Vec<String> = Vec::new();
        let mut len = 0;
        while let Some(next) = queue.front() {
            if len + next.len() + 2 > MAX_JOIN_LINE && !batch.is_empty() {
                self.line(&write::join(&batch)).await?;
                sent.append(&mut batch);
                len = 0;
                continue;
            }
            if !limit.try_take(max, Instant::now()) {
                break;
            }
            len += next.len() + 2;
            batch.extend(queue.pop_front());
        }
        if !batch.is_empty() {
            self.line(&write::join(&batch)).await?;
            sent.append(&mut batch);
        }
        Ok(sent)
    }
}

fn pong(ping: &Line<'_>) -> String {
    format!("PONG :{}", ping.trailing().unwrap_or("tmi.twitch.tv"))
}

/// Twitch's answers to a bad or expired token.
fn refused(notice: &str) -> bool {
    let n = notice.to_ascii_lowercase();
    n.contains("authentication failed") || n.contains("improperly formatted auth") || n.contains("invalid nick")
}

fn anon_number() -> u32 {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.subsec_nanos())
        .unwrap_or(0);
    10_000 + nanos % 90_000
}

#[cfg(test)]
mod tests {
    use tokio::io::{DuplexStream, ReadHalf, duplex};
    use tokio::sync::Mutex;

    use super::*;

    #[tokio::test]
    async fn v110_f85_a_write_into_a_full_buffer_times_out() {
        // Nobody reads the other end and the pipe holds 8 bytes.
        let (client, _server) = duplex(8);
        let mut out = Writer(tokio::io::split(Box::new(client) as BoxStream).1);
        let started = std::time::Instant::now();
        let err = out.line("PRIVMSG #a :a line longer than the pipe").await.unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::TimedOut);
        assert!(started.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn reconnects_back_off_unless_the_session_held() {
        let s = Duration::from_secs;
        assert_eq!(next_backoff(Duration::ZERO, true, false), Duration::ZERO);
        assert_eq!(next_backoff(s(8), false, true), Duration::ZERO);
        // A second RECONNECT right after the first waits.
        let first = next_backoff(Duration::ZERO, false, false);
        assert!(first >= s(1) && first <= Duration::from_millis(1250));
        let again = next_backoff(first, true, false);
        assert!(again >= first * 2 && again <= (first * 2).mul_f64(1.25));
        assert!(next_backoff(s(600), false, false) <= BACKOFF.cap.mul_f64(1.25));
    }

    /// The fake server's side of each connection the client opens.
    type Servers = Arc<Mutex<mpsc::UnboundedReceiver<DuplexStream>>>;

    fn fake() -> (Connect, Servers) {
        let (tx, rx) = mpsc::unbounded_channel();
        let connect: Connect = Arc::new(move || {
            let (client, server) = duplex(64 * 1024);
            let _ = tx.send(server);
            Box::pin(async move { Ok(Box::new(client) as BoxStream) })
        });
        (connect, Arc::new(Mutex::new(rx)))
    }

    struct Server {
        lines: tokio::io::Lines<BufReader<ReadHalf<DuplexStream>>>,
        out: WriteHalf<DuplexStream>,
    }

    impl Server {
        async fn accept(servers: &Servers) -> Self {
            let s = servers.lock().await.recv().await.unwrap();
            let (r, w) = tokio::io::split(s);
            Self {
                lines: BufReader::new(r).lines(),
                out: w,
            }
        }

        async fn read(&mut self) -> String {
            self.lines.next_line().await.unwrap().unwrap()
        }

        async fn say_raw(&mut self, bytes: &[u8]) {
            self.out.write_all(bytes).await.unwrap();
        }

        async fn say(&mut self, line: &str) {
            self.out.write_all(format!("{line}\r\n").as_bytes()).await.unwrap();
        }
    }

    struct Token;

    impl Credentials for Token {
        fn login(&self) -> Option<Login> {
            Some(Login {
                nick: "Me".into(),
                token: "abc".into(),
            })
        }
    }

    fn start(creds: Arc<dyn Credentials>) -> (Client, mpsc::UnboundedReceiver<Event>, Servers) {
        let (connect, servers) = fake();
        let (tx, rx) = mpsc::unbounded_channel();
        let (client, task) = Client::new(creds, connect, tx);
        tokio::spawn(task);
        (client, rx, servers)
    }

    async fn next_line(events: &mut mpsc::UnboundedReceiver<Event>) -> String {
        loop {
            if let Event::Line(l) = events.recv().await.unwrap() {
                return l;
            }
        }
    }

    #[tokio::test]
    async fn anonymous_login_join_and_lines() {
        let (client, mut events, servers) = start(Arc::new(Anonymous));
        client.join("Foo");
        let mut s = Server::accept(&servers).await;
        assert_eq!(s.read().await, write::CAPS);
        assert!(s.read().await.starts_with("NICK justinfan"));
        s.say(":tmi.twitch.tv 001 justinfan1 :Welcome").await;
        assert_eq!(s.read().await, "JOIN #foo");
        assert_eq!(events.recv().await, Some(Event::Status(LinkStatus::Connecting)));
        assert_eq!(events.recv().await, Some(Event::Status(LinkStatus::Connected)));
        assert_eq!(events.recv().await, Some(Event::Joining(vec!["foo".into()])));

        s.say("PING :tmi.twitch.tv").await;
        assert_eq!(s.read().await, "PONG :tmi.twitch.tv");
        s.say(":a!a@a PRIVMSG #foo :hi").await;
        assert_eq!(next_line(&mut events).await, ":a!a@a PRIVMSG #foo :hi");

        assert!(client.send("PRIVMSG #foo :yo".into()).await);
        assert_eq!(s.read().await, "PRIVMSG #foo :yo");
        // V109-F80 A second join of the same channel sends nothing; a rejoin asks again.
        client.join("foo");
        client.rejoin("foo");
        assert_eq!(s.read().await, "JOIN #foo");
        client.part("foo");
        assert_eq!(s.read().await, "PART #foo");
    }

    #[tokio::test]
    async fn token_login_and_refusal() {
        let (client, mut events, servers) = start(Arc::new(Token));
        let mut s = Server::accept(&servers).await;
        assert_eq!(s.read().await, write::CAPS);
        assert_eq!(s.read().await, "PASS oauth:abc");
        assert_eq!(s.read().await, "NICK me");
        s.say(":tmi.twitch.tv NOTICE * :Login authentication failed").await;
        assert_eq!(events.recv().await, Some(Event::Status(LinkStatus::Connecting)));
        assert_eq!(events.recv().await, Some(Event::Status(LinkStatus::AuthFailed)));

        // Waits for an explicit reconnect, then tries again.
        client.reconnect();
        let mut s = Server::accept(&servers).await;
        assert_eq!(s.read().await, write::CAPS);
    }

    // V111-12 A second reader of one account joins at its own, lower pace.
    #[tokio::test(start_paused = true)]
    async fn a_lower_join_limit_paces_joins() {
        let (connect, servers) = fake();
        let (tx, mut events) = mpsc::unbounded_channel();
        let (client, task) = Client::with_join_limit(Arc::new(Anonymous), connect, tx, 2);
        tokio::spawn(task);
        for i in 0..5 {
            client.join(&format!("c{i}"));
        }
        let mut s = Server::accept(&servers).await;
        s.read().await;
        s.read().await;
        s.say(":tmi.twitch.tv 001 x :hi").await;
        assert_eq!(s.read().await.matches('#').count(), 2);
        let mut reported = 0;
        while let Ok(ev) = events.try_recv() {
            if let Event::Joining(sent) = ev {
                reported += sent.len();
            }
        }
        assert_eq!(reported, 2);
        // The next two only after the window moved on.
        assert_eq!(s.read().await.matches('#').count(), 2);
        assert_eq!(s.read().await.matches('#').count(), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn joins_respect_the_rate_limit_and_survive_reconnects() {
        let (client, mut events, servers) = start(Arc::new(Anonymous));
        for i in 0..25 {
            client.join(&format!("c{i:02}"));
        }
        let mut s = Server::accept(&servers).await;
        s.read().await;
        s.read().await;
        s.say(":tmi.twitch.tv 001 x :hi").await;
        let mut joined = 0;
        while joined < Window::JOIN_LIMIT {
            joined += s.read().await.matches('#').count();
        }
        assert_eq!(joined, Window::JOIN_LIMIT);
        // V105-05 The client reported exactly those JOINs.
        let mut reported = 0;
        while let Ok(ev) = events.try_recv() {
            if let Event::Joining(sent) = ev {
                reported += sent.len();
            }
        }
        assert_eq!(reported, Window::JOIN_LIMIT);
        // The rest follow once the window moves on.
        let rest = s.read().await;
        assert_eq!(rest.matches('#').count(), 25 - Window::JOIN_LIMIT);

        s.say(":tmi.twitch.tv RECONNECT").await;
        let mut s = Server::accept(&servers).await;
        s.read().await;
        s.read().await;
        s.say(":tmi.twitch.tv 001 x :hi").await;
        let mut joined = 0;
        while joined < Window::JOIN_LIMIT {
            joined += s.read().await.matches('#').count();
        }
        while events.try_recv().is_ok() {}
        client.stop();
    }

    #[tokio::test(start_paused = true)]
    async fn silent_link_is_pinged_then_dropped() {
        let (_client, mut events, servers) = start(Arc::new(Anonymous));
        let mut s = Server::accept(&servers).await;
        s.read().await;
        s.read().await;
        s.say(":tmi.twitch.tv 001 x :hi").await;
        assert_eq!(s.read().await, "PING :tmi.twitch.tv");
        // No PONG: the client gives up and reconnects.
        let mut statuses = Vec::new();
        while statuses.last() != Some(&LinkStatus::Reconnecting) {
            if let Some(Event::Status(st)) = events.recv().await {
                statuses.push(st);
            }
        }
        let _again = Server::accept(&servers).await;
    }

    /// A send while logging in or between sessions says it didn't go out.
    #[tokio::test]
    async fn a_send_while_not_connected_fails() {
        let (client, mut events, servers) = start(Arc::new(Token));
        let mut s = Server::accept(&servers).await;
        for _ in 0..3 {
            s.read().await;
        }
        assert!(!client.send("PRIVMSG #foo :early".into()).await);
        s.say(":tmi.twitch.tv NOTICE * :Login authentication failed").await;
        while events.recv().await != Some(Event::Status(LinkStatus::AuthFailed)) {}
        assert!(!client.send("PRIVMSG #foo :between".into()).await);
        client.stop();
        assert!(!client.send("PRIVMSG #foo :stopped".into()).await);
    }

    /// A send nobody answers checks the link soon, not after the idle minute.
    #[tokio::test(start_paused = true)]
    async fn an_unanswered_send_pings_soon() {
        let (client, mut events, servers) = start(Arc::new(Anonymous));
        let mut s = Server::accept(&servers).await;
        s.read().await;
        s.read().await;
        s.say(":tmi.twitch.tv 001 x :hi").await;
        // Logged in first: a send before the welcome is refused.
        while events.recv().await != Some(Event::Status(LinkStatus::Connected)) {}
        let t0 = Instant::now();
        assert!(client.send("PRIVMSG #foo :yo".into()).await);
        assert_eq!(s.read().await, "PRIVMSG #foo :yo");
        assert_eq!(s.read().await, "PING :tmi.twitch.tv");
        assert!(t0.elapsed() <= SEND_ANSWER + Duration::from_secs(5));
    }

    /// V107-A7 A line that isn't UTF-8 shows with U+FFFD and the link stays up.
    #[tokio::test]
    async fn a_line_that_is_not_utf8_is_kept_and_the_link_stays() {
        let (_client, mut events, servers) = start(Arc::new(Anonymous));
        let mut s = Server::accept(&servers).await;
        s.read().await;
        s.read().await;
        s.say(":tmi.twitch.tv 001 x :hi").await;
        s.say_raw(b":a!a@a PRIVMSG #foo :hi \xff\r\n").await;
        s.say(":a!a@a PRIVMSG #foo :next").await;
        let mut lines = Vec::new();
        while lines.len() < 2 {
            match events.recv().await.unwrap() {
                Event::Line(l) => lines.push(l),
                Event::Status(st) => assert_ne!(st, LinkStatus::Reconnecting),
                Event::Joining(_) => {}
            }
        }
        assert_eq!(lines[0], ":a!a@a PRIVMSG #foo :hi \u{fffd}");
        assert_eq!(lines[1], ":a!a@a PRIVMSG #foo :next");
    }

    /// V107-A7 An overlong line is dropped whole; the next one still reads.
    #[tokio::test]
    async fn an_overlong_line_is_dropped() {
        let (_client, mut events, servers) = start(Arc::new(Anonymous));
        let mut s = Server::accept(&servers).await;
        s.read().await;
        s.read().await;
        s.say(":tmi.twitch.tv 001 x :hi").await;
        let long = format!(":a!a@a PRIVMSG #foo :{}", "x".repeat(MAX_LINE + 10));
        s.say(&long).await;
        s.say(":a!a@a PRIVMSG #foo :after").await;
        assert_eq!(next_line(&mut events).await, ":a!a@a PRIVMSG #foo :after");
    }

    /// V107-A7 The JOIN window carries over a quick reconnect.
    #[tokio::test(start_paused = true)]
    async fn joins_stay_under_the_limit_across_a_quick_reconnect() {
        let (client, _events, servers) = start(Arc::new(Anonymous));
        for i in 0..25 {
            client.join(&format!("c{i:02}"));
        }
        let mut s = Server::accept(&servers).await;
        s.read().await;
        s.read().await;
        s.say(":tmi.twitch.tv 001 x :hi").await;
        let t0 = Instant::now();
        let mut joined = 0;
        while joined < Window::JOIN_LIMIT {
            joined += s.read().await.matches('#').count();
        }
        s.say(":tmi.twitch.tv RECONNECT").await;
        let mut s = Server::accept(&servers).await;
        s.read().await;
        s.read().await;
        s.say(":tmi.twitch.tv 001 x :hi").await;
        let (mut early, mut total) = (0, 0);
        while total < Window::JOIN_LIMIT {
            let n = s.read().await.matches('#').count();
            if Instant::now() < t0 + Window::JOIN_PERIOD {
                early += n;
            }
            total += n;
        }
        assert!(early < Window::JOIN_LIMIT);
        assert_eq!(early, 0);
        client.stop();
    }
}
