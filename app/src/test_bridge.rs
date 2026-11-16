//! L38 Test builds only: with `CYEX_TEST_BRIDGE=<port>`, a tiny HTTP server on 127.0.0.1 that runs
//! JS in a webview, so UI test scripts work where there is no CDP (Linux, WebKitGTK).
//!
//!   POST /eval     {"window":"main","js":"<expression>"}  ->  {"ok":true,"value":<json>} | {"ok":false,"error":".."}
//!   GET  /windows  ->  {"windows":["main",..]}
//!
//! Loopback peers only, bodies up to 1 MB, one request per connection. Promises are awaited: the
//! expression runs through a page-side wrapper that parks its result in `window.__br`, and the
//! bridge polls for it (`run_script` itself only returns what the script returns).

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tauri::{AppHandle, Manager};

const VAR: &str = "CYEX_TEST_BRIDGE";
const MAX_BODY: usize = 1 << 20;
/// How long one eval may take (a promise that never settles ends here).
const EVAL_LIMIT: Duration = Duration::from_secs(30);

static NEXT: AtomicU64 = AtomicU64::new(1);

pub fn init(app: &AppHandle) {
    let Some(port) = std::env::var(VAR).ok().and_then(|v| v.trim().parse::<u16>().ok()) else {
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
            std::thread::spawn(move || {
                let _ = handle(&app, stream);
            });
        }
    });
}

fn handle(app: &AppHandle, mut s: TcpStream) -> std::io::Result<()> {
    s.set_read_timeout(Some(Duration::from_secs(5)))?;
    if !s.peer_addr()?.ip().is_loopback() {
        return reply(&mut s, 403, &json!({"ok": false, "error": "loopback only"}));
    }
    let Some((method, path, body)) = read_request(&mut s)? else {
        return reply(&mut s, 404, &json!({"ok": false, "error": "not found"}));
    };
    match (method.as_str(), path.as_str()) {
        ("GET", "/windows") => {
            let mut labels: Vec<String> = app.webview_windows().keys().cloned().collect();
            labels.sort();
            reply(&mut s, 200, &json!({"ok": true, "windows": labels}))
        }
        ("POST", "/eval") => {
            let out = eval(app, &body);
            reply(&mut s, 200, &out)
        }
        _ => reply(&mut s, 404, &json!({"ok": false, "error": "not found"})),
    }
}

/// Method, path and body; `None` for anything that is not a well-formed small request.
fn read_request(s: &mut TcpStream) -> std::io::Result<Option<(String, String, Vec<u8>)>> {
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
    let len = lines
        .filter_map(|l| l.split_once(':'))
        .find(|(k, _)| k.trim().eq_ignore_ascii_case("content-length"))
        .and_then(|(_, v)| v.trim().parse::<usize>().ok())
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
    Ok(Some((method, path, body)))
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
    tauri::async_runtime::block_on(async {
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

/// Runs `js` as an expression (indirect eval, like CDP's Runtime.evaluate), awaits a promise and
/// stores `{v}` or `{e}` as JSON text under `window.__br[id]`.
fn start_script(id: u64, js: &str) -> String {
    let js = serde_json::to_string(js).unwrap_or_default();
    format!(
        "(()=>{{const b=window.__br||(window.__br={{}});b[{id}]=null;\
         Promise.resolve().then(()=>(0,eval)({js})).then(\
         v=>{{try{{b[{id}]=JSON.stringify({{v:v===undefined?null:v}})}}catch(x){{b[{id}]=JSON.stringify({{e:'not serializable: '+x}})}}}},\
         e=>{{b[{id}]=JSON.stringify({{e:String((e&&e.stack)||e)}})}});return 1}})()"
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
    }
}
