//! V115-ST13 Export: one JSON document with everything kept. No avatars, no settings, no
//! excluded list, no message text (there is none to give).

use std::collections::{BTreeMap, HashMap};

use serde_json::{Value, json};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use super::Store;
use super::files;
use crate::clock;
use crate::keys;
use crate::milestones;
use crate::side::{ChatMonth, Clips, Streams};

pub const FORMAT_NAME: &str = "cyex-deck-stats";

/// UTC with milliseconds when there are any.
fn iso_ms(ms: i64) -> String {
    OffsetDateTime::from_unix_timestamp_nanos(i128::from(ms) * 1_000_000)
        .ok()
        .and_then(|t| t.format(&Rfc3339).ok())
        .unwrap_or_default()
}

impl Store {
    /// `logins`: account id -> login.
    pub fn export(&mut self, app_version: &str, logins: &HashMap<String, String>) -> Value {
        let _ = self.flush();
        let now = self.now();
        let day = clock::day_key(self.today());
        let p = self.paths.clone();
        let mut watch = Vec::new();
        for m in p.watch_months() {
            let mut pieces = files::read_watch(&p, &p.watch(&m), &day, &mut self.health);
            self.resolve_all(&mut pieces);
            for x in pieces {
                let mut row = json!({
                    "start": iso_ms(x.s), "end": iso_ms(x.e), "kind": x.k, "channel": x.c, "category": x.g, "stream": x.t,
                });
                if let Some((a, b)) = x.media() {
                    row["from"] = json!(a);
                    row["to"] = json!(b);
                }
                watch.push(row);
            }
        }
        let mut streams = Vec::new();
        for m in p.streams_months() {
            for (key, r) in files::read_json::<Streams>(&p, &p.streams(&m), &day, &mut self.health).streams {
                let length = r.len.or(r.up);
                streams.push(json!({
                    "key": key, "channel": r.c, "startedAt": keys::iso(r.st * 1000), "title": r.ti, "vodId": r.vod,
                    "lengthSeconds": length,
                }));
            }
        }
        let mut clips: BTreeMap<String, (String, String, f64, u32, f64)> = BTreeMap::new();
        for m in p.clips_months() {
            for (slug, r) in files::read_json::<Clips>(&p, &p.clips(&m), &day, &mut self.health).clips {
                let c = clips.entry(slug).or_insert_with(|| (r.ti.clone(), r.c.clone(), r.len, 0, 0.0));
                c.3 += r.plays;
                c.4 += r.secs;
            }
        }
        let clips: Vec<Value> = clips
            .into_iter()
            .map(|(slug, (title, channel, len, plays, secs))| {
                json!({ "slug": slug, "title": title, "channel": channel, "lengthSeconds": len, "plays": plays, "seconds": secs.round() })
            })
            .collect();
        let mut chat = Vec::new();
        for a in p.chat_accounts() {
            let mut days = Vec::new();
            let mut emotes: BTreeMap<String, u32> = BTreeMap::new();
            let mut emote_names: BTreeMap<String, String> = BTreeMap::new();
            let mut moving: BTreeMap<String, bool> = BTreeMap::new();
            for m in p.chat_months(&a) {
                let month = files::read_json::<ChatMonth>(&p, &p.chat(&a, &m), &day, &mut self.health);
                for (d, x) in &month.days {
                    for (c, n) in &x.ch {
                        // V115-ST25 Messages per local hour, when kept (since 0.1.15).
                        match x.hr.get(c).filter(|h| !h.is_empty()) {
                            Some(h) => days.push(json!({ "day": d, "channel": c, "messages": n, "hours": h })),
                            None => days.push(json!({ "day": d, "channel": c, "messages": n })),
                        }
                    }
                    for (e, n) in &x.em {
                        *emotes.entry(e.clone()).or_default() += n;
                    }
                }
                emote_names.extend(month.names);
                moving.extend(month.an);
            }
            let emotes: Vec<Value> = emotes
                .into_iter()
                .filter_map(|(k, uses)| {
                    let (provider, id) = k.split_once(':')?;
                    let mut e = json!({ "provider": provider, "id": id, "name": emote_names.get(&k), "uses": uses });
                    if let Some(m) = moving.get(&k) {
                        e["animated"] = json!(m);
                    }
                    Some(e)
                })
                .collect();
            let login = logins.get(&a).cloned().unwrap_or_default();
            chat.push(json!({ "account": { "id": a, "login": login }, "days": days, "emotes": emotes }));
        }
        let ix = self.index();
        let channels: Vec<Value> = ix
            .names
            .channels
            .iter()
            .map(|(k, n)| {
                let id = if keys::login_of_key(k).is_some() { Value::Null } else { json!(k) };
                json!({ "id": id, "login": n.login, "name": n.name })
            })
            .collect();
        let reached: Vec<Value> = ix
            .milestones
            .reached
            .iter()
            .map(|(id, at)| json!({ "id": id, "text": milestones::title(id, &ix.names), "reachedAt": iso_ms(*at) }))
            .collect();
        json!({
            "format": FORMAT_NAME,
            "version": crate::FORMAT,
            "exportedAt": keys::iso(now),
            "app": app_version,
            "utcOffsetMinutes": (self.off)(now) / 60,
            "channels": channels,
            "watch": watch,
            "streams": streams,
            "clips": clips,
            "chat": chat,
            "milestones": reached,
        })
    }
}
