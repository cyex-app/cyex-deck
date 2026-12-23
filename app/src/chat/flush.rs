//! Sends each room's queued events to its views, at most every 50 ms (ARCHITECTURE §2).
//! Sleeps while chat is quiet. Each view gets only what its filters let through (F3).
//! With a chat delay (C19) other people's messages wait until their time; deletions and
//! timeouts don't wait and reach the held messages too, so those never show unstruck.

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use cyex_chat::model::{ChatMessage, Flag, Gone, RoomEvent};
use tauri::{AppHandle, Manager};
use tokio::sync::Notify;

use super::{Chat, Entry, Identity, RoomKey, View, now_ms, passes};

const BATCH: Duration = Duration::from_millis(50);

pub fn spawn(app: AppHandle, wake: Arc<Notify>) {
    tauri::async_runtime::spawn(async move {
        let mut next: Option<i64> = None;
        loop {
            match next {
                Some(at) => {
                    let wait = Duration::from_millis((at - now_ms()).max(0) as u64);
                    tokio::select! {
                        () = wake.notified() => {}
                        () = tokio::time::sleep(wait) => {}
                    }
                }
                None => wake.notified().await,
            }
            tokio::time::sleep(BATCH).await;
            next = flush(&app);
        }
    });
}

/// Returns when the next held message is due.
fn flush(app: &AppHandle) -> Option<i64> {
    let chat = app.state::<Chat>();
    let delay = chat.delay_ms.load(Ordering::Relaxed);
    let now = now_ms();
    let mut next: Option<i64> = None;
    // Sent after the lock is let go: turning a big batch into JSON shouldn't hold up the IRC pump.
    let mut out: Vec<(u32, View, Vec<RoomEvent>)> = Vec::new();
    let mut inner = chat.lock();
    // S8 One room per channel tells plugins what happened.
    let reporters: Vec<RoomKey> = if crate::plugins::events::wanted(app) {
        let mut logins: Vec<&String> = inner.rooms.keys().map(|k| &k.1).collect();
        logins.sort();
        logins.dedup();
        logins.into_iter().filter_map(|l| super::peek::pick(&inner, l)).collect()
    } else {
        Vec::new()
    };
    for (key, entry) in inner.rooms.iter_mut() {
        let login = &key.1;
        let mut batch = std::mem::take(&mut entry.outbox);
        // V109-F79 IRC's word on our own ban, timeout or warning outlives this room's views.
        if let Identity::Account(account) = &key.0 {
            for e in &batch {
                if let RoomEvent::Restricted { how } = e
                    && let Some(c) = entry.room.state.channel_id.clone().or_else(|| chat.channels.id(login))
                {
                    super::standing::said(account, &c, *how, now);
                }
            }
        }
        if delay > 0 || !entry.delayed.is_empty() {
            batch = hold(entry, batch, now, delay);
            if let Some((at, _)) = entry.delayed.front() {
                next = Some(next.map_or(*at, |n| n.min(*at)));
            }
        }
        if batch.is_empty() {
            continue;
        }
        if reporters.contains(key) {
            crate::plugins::events::room(app, login, &batch);
        }
        let filtered = entry.views.iter().any(|s| !s.filters.is_empty());
        let live = filtered && crate::tabs::live::is_live(app, login);
        // A closed window drops its channel; close() removes the view soon after.
        for sink in &mut entry.views {
            if sink.filters.is_empty() {
                if let Some(b) = route(&mut sink.held, batch.clone()) {
                    out.push((sink.id, sink.view.clone(), b));
                }
                continue;
            }
            let ok = |m: &ChatMessage| passes(&sink.filters, m, login, live);
            let mine: Vec<RoomEvent> = batch
                .iter()
                .filter_map(|e| match e {
                    RoomEvent::Message { message } if !ok(message) => None,
                    RoomEvent::History { messages } => Some(RoomEvent::History {
                        messages: messages.iter().filter(|m| ok(m)).cloned().collect(),
                    }),
                    RoomEvent::Gap { messages } => Some(RoomEvent::Gap {
                        messages: messages.iter().filter(|m| ok(m)).cloned().collect(),
                    }),
                    other => Some(other.clone()),
                })
                .collect();
            if !mine.is_empty()
                && let Some(b) = route(&mut sink.held, mine)
            {
                out.push((sink.id, sink.view.clone(), b));
            }
        }
    }
    drop(inner);
    for (id, view, batch) in out {
        // V118-26 Before it goes: a page it hangs says nothing any more.
        if crate::sys::paint::WATCHES_PROCESS {
            crate::windows::paint::steps::sent(id, &batch);
        }
        let _ = view.send(batch);
    }
    next
}

/// V115-P8 A batch for one view: to send now, or kept (in order) while the view waits for the
/// open's older lines (`chat::release`).
fn route(held: &mut Option<Vec<RoomEvent>>, batch: Vec<RoomEvent>) -> Option<Vec<RoomEvent>> {
    match held {
        Some(kept) => {
            kept.extend(batch);
            None
        }
        None => Some(batch),
    }
}

/// C19 Puts new chat lines on hold and returns what may go out now.
fn hold(entry: &mut Entry, batch: Vec<RoomEvent>, now: i64, delay: i64) -> Vec<RoomEvent> {
    let mut out = Vec::new();
    for e in batch {
        match &e {
            RoomEvent::Message { message } if delay > 0 && !message.has(Flag::Own) && message.sender.is_some() => {
                entry.delayed.push_back((now + delay, e));
            }
            RoomEvent::Delete { id, gone } => {
                strike(entry, gone.as_ref(), |m| m.id == *id);
                out.push(e);
            }
            RoomEvent::ClearUser { user_id, gone } => {
                let user = Some(user_id.as_str());
                strike(entry, Some(gone), |m| m.notice.is_none() && m.sender_id() == user);
                out.push(e);
            }
            _ => out.push(e),
        }
    }
    while entry.delayed.front().is_some_and(|(at, _)| *at <= now) {
        if let Some((_, e)) = entry.delayed.pop_front() {
            out.push(e);
        }
    }
    out
}

/// Marks held messages deleted; V107-R34 with why, when Twitch said.
fn strike(entry: &mut Entry, gone: Option<&Gone>, hit: impl Fn(&ChatMessage) -> bool) {
    for (_, e) in entry.delayed.iter_mut() {
        if let RoomEvent::Message { message } = e
            && hit(message)
        {
            let mut m = (**message).clone();
            let changed = match gone {
                Some(g) => m.mark_gone(g),
                None => !m.has(Flag::Deleted),
            };
            m.set(Flag::Deleted);
            if changed {
                *message = Arc::new(m);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn v115_p8_a_view_waiting_for_its_older_lines_keeps_batches_in_order() {
        let mut held = Some(Vec::new());
        assert!(route(&mut held, vec![RoomEvent::Wipe]).is_none());
        assert!(route(&mut held, vec![RoomEvent::Cleared]).is_none());
        let kept = held.take().unwrap();
        assert!(matches!(kept.as_slice(), [RoomEvent::Wipe, RoomEvent::Cleared]));
        // Released: batches go straight out again.
        assert!(matches!(route(&mut held, vec![RoomEvent::Wipe]).as_deref(), Some([RoomEvent::Wipe])));
    }
}
