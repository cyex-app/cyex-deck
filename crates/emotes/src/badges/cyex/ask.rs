//! V119-27 Asking for cyex badges: cyex.tv's API (`deck`), and the first one (api.cyex.app) once
//! when that fails. An answer that says "slow down" (429) is no failure: nothing else is asked.

use std::time::Duration;

use serde::de::DeserializeOwned;

use cyex_twitch::{Call, Error, Http, Reply, Result, Verb};

use super::{KINDS, Kinds, MAX_BODY, Snapshot, USERS, deck};

/// Where both APIs are.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bases {
    /// cyex.tv's API.
    pub deck: String,
    /// api.cyex.app, the fallback; also the documented pictures of a kind nobody named yet.
    pub first: String,
}

impl Default for Bases {
    /// The real ones.
    fn default() -> Self {
        Self { deck: deck::BASE.to_owned(), first: super::BASE.to_owned() }
    }
}

/// Which API an answer came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Deck,
    First,
}

/// An answer, and how long the server wants to be left alone (`Retry-After`).
#[derive(Debug)]
pub struct Asked<T> {
    pub got: Result<T>,
    pub hold: Option<Duration>,
}

/// Keeps the ETag between asks: unchanged (`304`) answers keep what's loaded. The tag belongs to
/// one API: after an answer from the other one, the next ask loads the whole list.
#[derive(Debug, Default)]
pub struct Tagged {
    etag: Option<(Source, String)>,
}

impl Tagged {
    pub fn header(&self, from: Source) -> Option<&str> {
        self.etag.as_ref().filter(|(s, _)| *s == from).map(|(_, t)| t.as_str())
    }

    /// Forgets the tag, so the next ask loads the whole list (the switch went off and on).
    pub fn reset(&mut self) {
        self.etag = None;
    }

    /// `Ok(None)`: unchanged. The tag is only kept from an answer that parsed.
    pub fn read(&mut self, from: Source, reply: Reply) -> Result<Option<Snapshot>> {
        if reply.status == 304 && self.header(from).is_some() {
            return Ok(None);
        }
        let snap = match from {
            Source::Deck => parse::<deck::Users>(&reply, "cyex badges")?.into(),
            Source::First => parse::<Snapshot>(&reply, "cyex badges")?,
        };
        self.etag = reply.etag.filter(|t| t.len() <= 200 && t.is_ascii()).map(|t| (from, t));
        Ok(Some(snap))
    }
}

fn parse<T: DeserializeOwned>(reply: &Reply, what: &str) -> Result<T> {
    if !(200..300).contains(&reply.status) {
        return Err(Error::Api { status: reply.status, message: what.into() });
    }
    serde_json::from_slice(&reply.body).map_err(Error::Decode)
}

async fn get(http: &Http, url: &str, tag: Option<&str>, max: usize) -> (Result<Reply>, Option<Duration>) {
    let call = Call { if_none_match: tag, max, ..Call::default() };
    match http.call(Verb::Get, url, call).await {
        Ok(r) => {
            let hold = r.retry_after.map(Duration::from_secs);
            (Ok(r), hold)
        }
        Err(e) => (Err(e), None),
    }
}

/// The first API is asked when cyex.tv's didn't answer properly, not when it says "slow down".
fn falls_back<T>(got: &Result<T>) -> bool {
    got.as_ref().is_err_and(|e| !e.is_rate_limited())
}

/// The snapshot of who wears what; `Ok(None)` when it hasn't changed since the last one. `from`:
/// `First` leaves cyex.tv alone (it just asked for quiet).
pub async fn fetch_users(http: &Http, at: &Bases, from: Source, tag: &mut Tagged) -> Asked<Option<Snapshot>> {
    let mut hold = None;
    if from == Source::Deck {
        let (reply, wait) = get(http, &format!("{}{}", at.deck, deck::USERS), tag.header(Source::Deck), MAX_BODY).await;
        let got = reply.and_then(|r| tag.read(Source::Deck, r));
        hold = wait;
        if !falls_back(&got) {
            return Asked { got, hold };
        }
    }
    let (reply, later) = get(http, &format!("{}{USERS}", at.first), tag.header(Source::First), MAX_BODY).await;
    Asked { got: reply.and_then(|r| tag.read(Source::First, r)), hold: hold.max(later) }
}

/// The badge kinds, their names and pictures.
pub async fn fetch_kinds(http: &Http, at: &Bases) -> Asked<Kinds> {
    let (reply, hold) = get(http, &format!("{}{}", at.deck, deck::KINDS), None, 1 << 20).await;
    let got = reply.and_then(|r| parse::<deck::Badges>(&r, "cyex badge kinds").map(Kinds::from));
    if !falls_back(&got) {
        return Asked { got, hold };
    }
    let (reply, later) = get(http, &format!("{}{KINDS}", at.first), None, 1 << 20).await;
    Asked { got: reply.and_then(|r| parse(&r, "cyex badge kinds")), hold: hold.max(later) }
}

#[cfg(test)]
mod tests;
