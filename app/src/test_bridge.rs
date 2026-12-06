//! L38 Test builds only: with `CYEX_TEST_BRIDGE=<port>`, a tiny HTTP server on 127.0.0.1 that runs
//! JS in a webview, so UI test scripts work where there is no CDP (Linux, WebKitGTK).
//!
//!   POST /eval     {"window":"main","js":"<expression>"}  ->  {"ok":true,"value":<json>} | {"ok":false,"error":".."}
//!   GET  /windows  ->  {"windows":["main",..]}
//!   GET  /rect?window=main  ->  {"ok":true,"window":[l,t,r,b],"frame":[..],"client":[..],"zoomed":bool,"fullscreen":bool,"dpi":n}  (L100: the OS rectangles, physical px, for tools/ui/window-rect.mjs where there is no PowerShell; on Wayland the position is 0,0)
//!
//! Loopback peers only, bodies up to 1 MB, one request per connection. The app refuses to start the
//! bridge without CYEX_TEST_BRIDGE_TOKEN; every request must carry it as `X-Bridge-Token`, have no
//! `Origin` header (browsers add one on cross-site requests) and `Host: 127.0.0.1:<port>`. Promises are awaited: the
//! expression runs through a page-side wrapper that parks its result in `window.__br`, and the
//! bridge polls for it (`run_script` itself only returns what the script returns).

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tauri::{AppHandle, Manager};

const VAR: &str = "CYEX_TEST_BRIDGE";
const TOKEN_VAR: &str = "CYEX_TEST_BRIDGE_TOKEN";
const MAX_BODY: usize = 1 << 20;
/// How long one eval may take (a promise that never settles ends here).
const EVAL_LIMIT: Duration = Duration::from_secs(30);

static NEXT: AtomicU64 = AtomicU64::new(1);

pub fn init(app: &AppHandle) {
    let Some(port) = std::env::var(VAR).ok().and_then(|v| v.trim().parse::<u16>().ok()) else {
        return;
    };
    let Some(token) = std::env::var(TOKEN_VAR).ok().map(|t| t.trim().to_owned()).filter(|t| !t.is_empty()) else {
        eprintln!("test bridge: {TOKEN_VAR} is not set; the bridge stays off");
        return;
    };
    let listener = match TcpListener::bind(("127.0.0.1", port)) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("test bridge: cannot listen on 127.0.0.1:{port}: {e}");
            return;
        }
    };
    let app = app.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let app = app.clone();
            let token = token.clone();
            std::thread::spawn(move || {
                let _ = handle(&app, stream, &token, port);
            });
        }
    });
}

fn handle(app: &AppHandle, mut s: TcpStream, token: &str, port: u16) -> std::io::Result<()> {
    s.set_read_timeout(Some(Duration::from_secs(5)))?;
    if !s.peer_addr()?.ip().is_loopback() {
        return reply(&mut s, 403, &json!({"ok": false, "error": "loopback only"}));
    }
    let Some((method, path, headers, body)) = read_request(&mut s)? else {
        return reply(&mut s, 404, &json!({"ok": false, "error": "not found"}));
    };
    if let Err(why) = check_request(&headers, token, port) {
        return reply(&mut s, 403, &json!({"ok": false, "error": why}));
    }
    match (method.as_str(), path.as_str()) {
        ("GET", "/windows") => {
            let mut labels: Vec<String> = app.webview_windows().keys().cloned().collect();
            labels.sort();
            reply(&mut s, 200, &json!({"ok": true, "windows": labels}))
        }
        ("GET", p) if p == "/rect" || p.starts_with("/rect?") => {
            let label = p.split_once("window=").map_or("main", |(_, r)| r.split('&').next().unwrap_or("main"));
            if label.is_empty() {
                label = "main";
            }
            reply(&mut s, 200, &rect(app, label))
        }
        ("POST", "/eval") => {
            let out = eval(app, &body);
            reply(&mut s, 200, &out)
        }
        _ => reply(&mut s, 404, &json!({"ok": false, "error": "not found"})),
    }
}

type Headers = Vec<(String, String)>;
type Request = (String, String, Headers, Vec<u8>);

/// Token, Origin and Host rules (pure). Header names compare case-insensitively.
fn check_request(headers: &Headers, token: &str, port: u16) -> Result<(), &'static str> {
    let get = |name: &str| headers.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str());
    if headers.iter().any(|(k, _)| k.eq_ignore_ascii_case("origin")) {
        return Err("cross-origin requests are refused");
    }
    if get("host") != Some(format!("127.0.0.1:{port}").as_str()) {
        return Err("bad host");
    }
    match get("x-bridge-token") {
        Some(t) if ct_eq(t.as_bytes(), token.as_bytes()) => Ok(()),
        _ => Err("bad token"),
    }
}

/// Equal compare without an early exit.
fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    let mut diff = a.len() ^ b.len();
    for i in 0..a.len().max(b.len()) {
        diff |= usize::from(a.get(i).copied().unwrap_or(0) ^ b.get(i).copied().unwrap_or(0));
    }
    diff == 0
}

/// Method, path, headers and body; `None` for anything that is not a well-formed small request.
fn read_request(s: &mut TcpStream) -> std::io::Result<Option<Request>> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 8192];
    let head_end = loop {
        if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break i + 4;
        }
        if buf.len() > 16 * 1024 {
            return Ok(None);
        }
        let n = s.read(&mut chunk)?;
        if n == 0 {
            return Ok(None);
        }
        buf.extend_from_slice(&chunk[..n]);
    };
    let head = String::from_utf8_lossy(&buf[..head_end]).into_owned();
    let mut lines = head.lines();
    let mut first = lines.next().unwrap_or("").split_whitespace();
    let (method, path) = (first.next().unwrap_or("").to_owned(), first.next().unwrap_or("").to_owned());
    let headers: Headers = lines
        .filter_map(|l| l.split_once(':'))
        .map(|(k, v)| (k.trim().to_owned(), v.trim().to_owned()))
        .collect();
    let len = headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("content-length"))
        .and_then(|(_, v)| v.parse::<usize>().ok())
        .unwrap_or(0);
    if len > MAX_BODY {
        return Ok(None);
    }
    let mut body = buf[head_end..].to_vec();
    while body.len() < len {
        let n = s.read(&mut chunk)?;
        if n == 0 {
            return Ok(None);
        }
        body.extend_from_slice(&chunk[..n]);
    }
    body.truncate(len);
    Ok(Some((method, path, headers, body)))
}

fn reply(s: &mut TcpStream, code: u16, v: &Value) -> std::io::Result<()> {
    let body = v.to_string();
    let text = match code {
        200 => "OK",
        403 => "Forbidden",
        _ => "Not Found",
    };
    write!(
        s,
        "HTTP/1.1 {code} {text}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )?;
    s.flush()
}

/// L100 Outer (window and frame) and inner (client) rectangles of a window in physical pixels.
fn rect(app: &AppHandle, label: &str) -> Value {
    let Some(w) = app.get_webview_window(label) else {
        return json!({"ok": false, "error": format!("no window {label}")});
    };
    let (Ok(op), Ok(os), Ok(ip), Ok(is)) = (w.outer_position(), w.outer_size(), w.inner_position(), w.inner_size()) else {
        return json!({"ok": false, "error": "window geometry unavailable"});
    };
    let r = |x: i32, y: i32, wd: u32, ht: u32| json!([x, y, x + wd as i32, y + ht as i32]);
    json!({
        "ok": true,
        "window": r(op.x, op.y, os.width, os.height),
        "frame": r(op.x, op.y, os.width, os.height),
        "client": r(ip.x, ip.y, is.width, is.height),
        "zoomed": w.is_maximized().unwrap_or(false),
        "fullscreen": w.is_fullscreen().unwrap_or(false),
        "dpi": (w.scale_factor().unwrap_or(1.0) * 96.0).round() as u32,
    })
}

fn eval(app: &AppHandle, body: &[u8]) -> Value {
    let fail = |e: &str| json!({"ok": false, "error": e});
    let Ok(req) = serde_json::from_slice::<Value>(body) else {
        return fail("body is not JSON");
    };
    let label = req.get("window").and_then(Value::as_str).unwrap_or("main");
    let Some(js) = req.get("js").and_then(Value::as_str) else {
        return fail("missing js");
    };
    let Some(window) = app.get_webview_window(label) else {
        return fail(&format!("no window {label}"));
    };
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    // run_script wants a 'static script; a test build can afford the few leaked bytes.
    let start: &'static str = Box::leak(start_script(id, js).into_boxed_str());
    let poll: &'static str = Box::leak(poll_script(id).into_boxed_str());
    let inline = inline_scripts(id, js).map(|s| &*Box::leak(s.into_boxed_str()));
    tauri::async_runtime::block_on(async {
        // L55 Scripts of their own, so a syntax error in `js` only loses that fallback.
        for s in inline {
            let _ = crate::sys::run_script(&window, s).await;
        }
        if crate::sys::run_script(&window, start).await.is_none() {
            return fail("script did not run");
        }
        let t0 = Instant::now();
        loop {
            // The poll returns null while pending, else the JSON text of the settled result.
            if let Some(raw) = crate::sys::run_script(&window, poll).await
                && let Ok(Value::String(text)) = serde_json::from_str::<Value>(&raw)
            {
                return match serde_json::from_str::<Value>(&text) {
                    Ok(r) if r.get("e").is_some() => fail(r["e"].as_str().unwrap_or("error")),
                    Ok(r) => json!({"ok": true, "value": r.get("v").cloned().unwrap_or(Value::Null)}),
                    Err(_) => fail("bad result"),
                };
            }
            if t0.elapsed() > EVAL_LIMIT {
                return fail("timed out");
            }
            tokio::time::sleep(Duration::from_millis(40)).await;
        }
    })
}

/// L55 `js` as a function, for pages whose CSP refuses eval: WebKitGTK applies the app's CSP (no
/// 'unsafe-eval') to eval in injected scripts, WebView2 doesn't. Kept under `window.__brf[id]`; the
/// start script calls it only when eval throws an EvalError. L57 Two tries in one go: as a function
/// body first (statements; only an explicit `return` gives a value, unlike eval), then as an
/// expression, which replaces it when `js` parses as one. A syntax error only loses that try.
/// L60 `window.__brParse` is set while the tries are parsed (the start script clears it), so the
/// driver's console capture can skip the syntax error a failed try reports.
fn inline_scripts(id: u64, js: &str) -> [String; 3] {
    [
        "window.__brParse=1;".to_owned(),
        format!("(window.__brf||(window.__brf={{}}))[{id}]=async()=>{{\n{js}\n}};"),
        format!("(window.__brf||(window.__brf={{}}))[{id}]=()=>(\n{js}\n);"),
    ]
}

/// Runs `js` as an expression (indirect eval, like CDP's Runtime.evaluate), awaits a promise and
/// stores `{v}` or `{e}` as JSON text under `window.__br[id]`. Where the CSP refuses eval, the
/// inline copy runs instead (L55).
fn start_script(id: u64, js: &str) -> String {
    let js = serde_json::to_string(js).unwrap_or_default();
    format!(
        "(()=>{{window.__brParse=0;const b=window.__br||(window.__br={{}});b[{id}]=null;const f=window.__brf||{{}};\
         Promise.resolve().then(()=>{{const g=f[{id}];delete f[{id}];try{{return (0,eval)({js})}}\
         catch(x){{if(x instanceof EvalError&&g)return g();throw x}}}}).then(\
         v=>{{try{{b[{id}]=JSON.stringify({{v:v===undefined?null:v}})}}catch(x){{b[{id}]=JSON.stringify({{e:'not serializable: '+x}})}}}},\
         e=>{{const s=String((e&&e.stack)||e);b[{id}]=JSON.stringify({{e:e&&e.name&&!s.startsWith(e.name)?e.name+': '+e.message+'\\n'+s:s}})}});return 1}})()"
    )
}

fn poll_script(id: u64) -> String {
    format!("(()=>{{const b=window.__br;const r=b&&b[{id}];if(typeof r==='string'){{delete b[{id}];return r}}return null}})()")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scripts_embed_id_and_quote_the_expression() {
        let s = start_script(7, "1 + \"2\"");
        assert!(s.contains("b[7]"));
        assert!(s.contains(r#"(0,eval)("1 + \"2\"")"#));
        assert!(poll_script(7).contains("b[7]"));
        let [flag, body, expr] = inline_scripts(7, "1 + 2");
        assert_eq!(flag, "window.__brParse=1;");
        assert_eq!(body, "(window.__brf||(window.__brf={}))[7]=async()=>{\n1 + 2\n};");
        assert_eq!(expr, "(window.__brf||(window.__brf={}))[7]=()=>(\n1 + 2\n);");
    }

    fn h(pairs: &[(&str, &str)]) -> Headers {
        pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }

    #[test]
    fn request_needs_token_host_and_no_origin() {
        let ok = h(&[("Host", "127.0.0.1:9475"), ("x-bridge-token", "abc")]);
        assert_eq!(check_request(&ok, "abc", 9475), Ok(()));
        assert_eq!(check_request(&ok, "abd", 9475), Err("bad token"));
        assert_eq!(check_request(&h(&[("Host", "127.0.0.1:9475")]), "abc", 9475), Err("bad token"));
        assert_eq!(check_request(&ok, "abc", 9476), Err("bad host"));
        let rebind = h(&[("Host", "evil.example:9475"), ("X-Bridge-Token", "abc")]);
        assert_eq!(check_request(&rebind, "abc", 9475), Err("bad host"));
        let cross = h(&[("Host", "127.0.0.1:9475"), ("X-Bridge-Token", "abc"), ("Origin", "https://x.test")]);
        assert!(check_request(&cross, "abc", 9475).is_err());
    }

    #[test]
    fn ct_eq_compares_lengths_and_bytes() {
        assert!(ct_eq(b"abc", b"abc"));
        assert!(!ct_eq(b"abc", b"abcd"));
        assert!(!ct_eq(b"abc", b"abd"));
    }
}
