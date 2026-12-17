//! V116-T8 The seam: what each source can do, the real one refusing writes without sending
//! anything, Helix parsing through the real source, and every mock write's op and arguments.

use std::io::{Read, Write as _};
use std::net::TcpListener;
use std::thread::JoinHandle;

use serde_json::{Value, json};

use super::*;

const AUTH: helix::Auth<'static> = helix::Auth { client_id: "mock-client", token: "mock-token" };

/// A request as the server saw it: the first line and the body.
struct Seen {
    line: String,
    body: String,
}

/// Answers each connection with the next `(status, body)`.
fn serve(replies: Vec<(u16, String)>) -> (String, JoinHandle<Vec<Seen>>) {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", l.local_addr().unwrap());
    let h = std::thread::spawn(move || {
        let mut seen = Vec::new();
        for (status, body) in replies {
            let (mut s, _) = l.accept().unwrap();
            let mut got = Vec::new();
            let mut buf = [0u8; 4096];
            let (end, len) = loop {
                let n = s.read(&mut buf).unwrap();
                got.extend_from_slice(&buf[..n]);
                if let Some(end) = got.windows(4).position(|w| w == b"\r\n\r\n") {
                    let head = String::from_utf8_lossy(&got[..end]).to_lowercase();
                    let len = head
                        .lines()
                        .find_map(|l| l.strip_prefix("content-length:"))
                        .and_then(|v| v.trim().parse::<usize>().ok())
                        .unwrap_or(0);
                    if got.len() >= end + 4 + len {
                        break (end, len);
                    }
                }
                assert!(n > 0, "request cut short");
            };
            let head = String::from_utf8_lossy(&got[..end]).into_owned();
            seen.push(Seen {
                line: head.lines().next().unwrap_or_default().to_owned(),
                body: String::from_utf8_lossy(&got[end + 4..end + 4 + len]).into_owned(),
            });
            let reply = format!(
                "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            s.write_all(reply.as_bytes()).unwrap();
        }
        seen
    });
    (base, h)
}

fn all_writes() -> Vec<Write> {
    let edit = Edit { display_name: "Team".into(), about: String::new() };
    vec![
        Write::Accept { invite: "i1".into() },
        Write::Decline { invite: "i1".into() },
        Write::Leave { team: "t1".into() },
        Write::Primary { team: "t1".into() },
        Write::Stats { team: "t1".into(), on: true },
        Write::Remove { team: "t1".into(), user: "u1".into() },
        Write::Invite { team: "t1".into(), login: "someone".into() },
        Write::Cancel { team: "t1".into(), invite: "p1".into() },
        Write::Edit { team: "t1".into(), edit },
        Write::Create { team: NewTeam { name: "new_team".into(), display_name: "New".into(), about: String::new() } },
    ]
}

#[test]
fn v116_t8_real_can_only_read_and_mock_can_do_everything() {
    let http = Http::new().unwrap();
    let real = Source::Twitch { http: &http, auth: AUTH, id: "1" };
    let mock = Source::Mock { http: &http, base: "http://127.0.0.1:9", id: "1" };
    assert!(real.can().is_empty());
    assert_eq!(mock.can(), &Action::ALL);
    // Every write maps to its own action, and ALL holds each once.
    let acts: Vec<Action> = all_writes().iter().map(Write::action).collect();
    assert_eq!(acts, Action::ALL.to_vec());
}

#[tokio::test]
async fn v116_t8_the_real_source_refuses_every_write_and_sends_nothing() {
    // A closed port: any request would fail as Network, not NotYet.
    let http = Http::new().unwrap().mocked("http://127.0.0.1:9");
    let real = Source::Twitch { http: &http, auth: AUTH, id: "1" };
    for w in all_writes() {
        match real.act(&w).await {
            Err(TeamsError::NotYet(a)) => assert_eq!(a, w.action()),
            other => panic!("{w:?}: {other:?}"),
        }
    }
}

#[tokio::test]
async fn v116_t1_the_real_source_reads_helix_and_marks_the_first_primary() {
    let (base, h) = serve(vec![(
        200,
        json!({"data":[
            {"id":"2","team_name":"second","team_display_name":"Second","info":"<p>B</p>","thumbnail_url":"","banner":null},
            {"id":"1","team_name":"first","team_display_name":"","created_at":"2020-01-01T00:00:00Z"}
        ]})
        .to_string(),
    )]);
    let http = Http::new().unwrap().mocked(&base);
    let v = Source::Twitch { http: &http, auth: AUTH, id: "42" }.view().await.unwrap();
    let seen = h.join().unwrap();
    assert!(seen[0].line.starts_with("GET /helix/teams/channel?broadcaster_id=42"), "{}", seen[0].line);
    assert!(v.can.is_empty() && v.invites.is_empty());
    assert_eq!(v.teams.len(), 2);
    assert!(v.teams[0].primary && v.teams[0].team.name == "second");
    assert_eq!(v.teams[0].team.about, "B");
    assert!(v.teams[0].team.logo.is_none(), "an empty URL is no logo");
    assert_eq!(v.teams[1].team.display_name, "first");
}

#[tokio::test]
async fn v116_t1_no_team_is_an_empty_list() {
    let (base, h) = serve(vec![(200, r#"{"data":null}"#.into())]);
    let http = Http::new().unwrap().mocked(&base);
    let v = Source::Twitch { http: &http, auth: AUTH, id: "42" }.view().await.unwrap();
    h.join().unwrap();
    assert!(v.teams.is_empty());
}

#[tokio::test]
async fn v116_t2_the_real_roster_comes_from_helix_teams() {
    let (base, h) = serve(vec![(
        200,
        json!({"data":[{"id":"6","team_name":"t","users":[
            {"user_id":"1","user_login":"ab","user_name":"Ab"},{"user_id":"","user_login":""}
        ]}]})
        .to_string(),
    )]);
    let http = Http::new().unwrap().mocked(&base);
    let r = Source::Twitch { http: &http, auth: AUTH, id: "42" }.roster("6").await.unwrap();
    let seen = h.join().unwrap();
    assert!(seen[0].line.starts_with("GET /helix/teams?id=6"), "{}", seen[0].line);
    assert_eq!(r.members, vec![Person { id: "1".into(), login: "ab".into(), display_name: "Ab".into() }]);
    assert!(r.pending.is_empty());
}

#[tokio::test]
async fn v116_t8_the_mock_reads_its_view_and_sorts_primary_first() {
    let team = |id: &str| json!({"id":id,"name":id,"displayName":id,"about":"","logo":null,"banner":null,"createdAt":null,"members":3});
    let body = json!({"data":{"can":[],"invites":[{"id":"i1","team":team("x"),"from":null,"sentAt":null,"expiresAt":null}],
        "teams":[
            {"team":team("a"),"primary":false,"sharesStats":true,"owner":null,"owned":false},
            {"team":team("b"),"primary":true,"sharesStats":null,"owner":{"id":"1","login":"o","displayName":"O"},"owned":true}
        ]}});
    let (base, h) = serve(vec![(200, body.to_string())]);
    let http = Http::new().unwrap();
    let v = Source::Mock { http: &http, base: &base, id: "42" }.view().await.unwrap();
    let seen = h.join().unwrap();
    assert!(seen[0].line.starts_with("POST /_teams"));
    let sent: Value = serde_json::from_str(&seen[0].body).unwrap();
    assert_eq!((sent["op"].as_str(), sent["account"].as_str()), (Some("view"), Some("42")));
    assert_eq!(v.can, Action::ALL.to_vec(), "the source sets what it can, not the answer");
    assert_eq!(v.teams[0].team.id, "b");
    assert_eq!(v.invites.len(), 1);
}

#[tokio::test]
async fn v116_t3_to_t6_each_mock_write_sends_its_op_and_arguments() {
    let writes = all_writes();
    let (base, h) = serve(writes.iter().map(|_| (200, r#"{"data":null}"#.to_owned())).collect());
    let http = Http::new().unwrap();
    let mock = Source::Mock { http: &http, base: &base, id: "42" };
    for w in &writes {
        mock.act(w).await.unwrap_or_else(|e| panic!("{w:?}: {e}"));
    }
    let seen: Vec<Value> = h.join().unwrap().iter().map(|s| serde_json::from_str(&s.body).unwrap()).collect();
    let ops: Vec<&str> = seen.iter().map(|s| s["op"].as_str().unwrap()).collect();
    assert_eq!(ops, ["accept", "decline", "leave", "primary", "stats", "remove", "invite", "cancel", "edit", "create"]);
    assert!(seen.iter().all(|s| s["account"] == "42"));
    assert_eq!(seen[0]["invite"], "i1");
    assert_eq!(seen[4]["on"], true);
    assert_eq!((seen[5]["team"].as_str(), seen[5]["user"].as_str()), (Some("t1"), Some("u1")));
    assert_eq!(seen[6]["login"], "someone");
    assert_eq!(seen[7]["invite"], "p1");
    assert_eq!(seen[8]["displayName"], "Team");
    assert_eq!(seen[9]["name"], "new_team");
}

#[tokio::test]
async fn v116_t8_a_mock_refusal_carries_its_message() {
    let (base, h) = serve(vec![(400, r#"{"message":"That invite has expired."}"#.into())]);
    let http = Http::new().unwrap();
    let mock = Source::Mock { http: &http, base: &base, id: "42" };
    let e = mock.act(&Write::Accept { invite: "old".into() }).await.unwrap_err();
    h.join().unwrap();
    match e {
        TeamsError::Twitch(crate::Error::Api { status: 400, message }) => assert!(message.contains("expired"), "{message}"),
        other => panic!("{other:?}"),
    }
}

#[tokio::test]
async fn v116_t6_bad_fields_never_leave_the_app() {
    let http = Http::new().unwrap();
    // A closed port: only Invalid can come back.
    let mock = Source::Mock { http: &http, base: "http://127.0.0.1:9", id: "1" };
    for w in [
        Write::Edit { team: "t".into(), edit: Edit { display_name: "  ".into(), about: String::new() } },
        Write::Invite { team: "t".into(), login: " ".into() },
        Write::Create { team: NewTeam { name: "Has Caps".into(), display_name: "x".into(), about: String::new() } },
    ] {
        assert!(matches!(mock.act(&w).await, Err(TeamsError::Invalid(_))), "{w:?}");
    }
}

#[test]
fn v116_t6_field_rules() {
    let ok = Edit { display_name: "Team".into(), about: String::new() };
    assert!(ok.problem().is_none());
    assert!(Edit { display_name: "x".repeat(41), ..ok.clone() }.problem().is_some());
    assert_eq!(Edit { display_name: "非常に長い表示名".into(), ..ok.clone() }.problem(), None);
    let long = Edit { about: "a".repeat(ABOUT_MAX + 1), ..ok.clone() }.problem().unwrap();
    assert!(long.contains("2.000"), "{long}");
    let new = |name: &str| NewTeam { name: name.into(), display_name: "T".into(), about: String::new() };
    assert!(new("my_team_2").problem().is_none());
    for bad in ["ab", "x".repeat(26).as_str(), "has-dash", "Caps", "ümlaut"] {
        assert!(new(bad).problem().is_some(), "{bad}");
    }
    assert_eq!(dots(2_000), "2.000");
    assert_eq!(dots(1_000_000), "1.000.000");
    assert_eq!(dots(40), "40");
}

#[test]
fn v116_t8_writes_read_from_the_ui_shape() {
    let w: Write = serde_json::from_value(json!({"kind":"stats","team":"t","on":false})).unwrap();
    assert_eq!(w, Write::Stats { team: "t".into(), on: false });
    let w: Write = serde_json::from_value(json!({"kind":"edit","team":"t","edit":{"displayName":"D","about":"A"}})).unwrap();
    assert_eq!(w.action(), Action::Edit);
}
