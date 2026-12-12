//! V114-26 Stream Recaps for Home: the highlight reel of a followed channel's last stream.
//! Twitch lists them per channel (the stories list with `includesOnlyRecaps`), so Home asks
//! for the channels that streamed lately, a few at a time, and keeps each answer 15 minutes.
//! A GQL sign-in is needed, as for stories.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use cyex_twitch::gql::{self, Story};
use serde::Serialize;
use tauri::{AppHandle, Manager};
use tokio::sync::Mutex;
use ts_rs::TS;

use super::follows::error_text;
use crate::auth::{gql_auth, gql_token};

const AGE: Duration = Duration::from_secs(15 * 60);
/// Channels asked in one go, and calls at once.
const MAX: usize = 30;
const PARALLEL: usize = 4;

/// What was read for (account, channel id), and when; `None`: no recap.
type Entry = (Instant, Option<Recap>);

#[derive(Default)]
pub struct Recaps {
    cache: Mutex<HashMap<(String, String), Entry>>,
}

/// A channel's recap, as one tile of Home's row.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Recap {
    pub channel_id: String,
    /// RFC 3339, of its newest part.
    pub created_at: String,
    /// Its picture: the newest part's.
    pub image: Option<String>,
    /// Parts in the reel.
    pub parts: u32,
}

/// The tile for a channel's recap parts (any order); `None` when there are none.
fn tile(channel_id: &str, parts: &[Story]) -> Option<Recap> {
    let newest = parts.iter().max_by(|a, b| a.created_at.cmp(&b.created_at))?;
    Some(Recap {
        channel_id: channel_id.to_owned(),
        created_at: newest.created_at.clone(),
        image: newest.image.clone(),
        parts: parts.len() as u32,
    })
}

/// A GQL token for `account`; a test build on the browse mock needs none.
pub(crate) fn token(app: &AppHandle, account: &str) -> Option<(String, String)> {
    #[cfg(feature = "mocks")]
    if super::http(app).mock_base().is_some() {
        return Some(("mock".into(), "mock".into()));
    }
    gql_token(app, account)
}

/// The recap of each of `ids` that has one, newest first. A channel that failed is left out
/// and not cached, so the next ask tries it again.
pub async fn read(app: &AppHandle, account: &str, ids: Vec<String>) -> Result<Vec<Recap>, String> {
    let (tok, client) = token(app, account).ok_or(crate::needs::NEEDS_GQL)?;
    let state = app.state::<Recaps>();
    let mut found = Vec::new();
    let mut missing = Vec::new();
    {
        let cache = state.cache.lock().await;
        for id in ids.into_iter().take(MAX) {
            match cache.get(&(account.to_owned(), id.clone())) {
                Some((at, value)) if at.elapsed() < AGE => found.extend(value.clone()),
                _ => missing.push(id),
            }
        }
    }
    let http = super::http(app);
    for group in missing.chunks(PARALLEL) {
        let mut set = tokio::task::JoinSet::new();
        for id in group.iter().cloned() {
            let (http, tok, client) = (http.clone(), tok.clone(), client.clone());
            set.spawn(async move {
                let got = gql::recaps(&http, gql_auth(&tok, &client), &id).await;
                (id, got)
            });
        }
        while let Some((id, got)) = next_done(&mut set).await {
            match got {
                Ok(parts) => {
                    let value = tile(&id, &parts);
                    found.extend(value.clone());
                    let mut cache = state.cache.lock().await;
                    cache.retain(|_, (at, _)| at.elapsed() < AGE);
                    cache.insert((account.to_owned(), id), (Instant::now(), value));
                }
                Err(e) => eprintln!("recaps: {id}: {}", error_text(e)),
            }
        }
    }
    found.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    Ok(found)
}

/// V114-26 The next finished task of `set`, skipping ones that panicked or were cancelled
/// (one channel's failure doesn't end the rest). `None` once the set is empty.
async fn next_done<T: 'static>(set: &mut tokio::task::JoinSet<T>) -> Option<T> {
    while let Some(joined) = set.join_next().await {
        if let Ok(v) = joined {
            return Some(v);
        }
    }
    None
}

/// One channel's recap parts, oldest first, for the story player.
pub async fn stories(app: &AppHandle, account: &str, channel_id: &str) -> Result<Vec<Story>, String> {
    let (tok, client) = token(app, account).ok_or(crate::needs::NEEDS_GQL)?;
    gql::recaps(&super::http(app), gql_auth(&tok, &client), channel_id)
        .await
        .map_err(error_text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn v114_26_a_failed_task_doesnt_end_the_drain() {
        tauri::async_runtime::block_on(async {
            let mut set = tokio::task::JoinSet::new();
            set.spawn(async { 1 });
            set.spawn(async { panic!("one channel blew up") });
            set.spawn(async { 3 });
            let mut got = Vec::new();
            while let Some(v) = next_done(&mut set).await {
                got.push(v);
            }
            got.sort();
            assert_eq!(got, [1, 3]);
        });
    }

    fn part(created: &str, image: Option<&str>) -> Story {
        Story {
            id: created.into(),
            created_at: created.into(),
            expires_at: String::new(),
            subs_only: false,
            views: 0,
            video: None,
            image: image.map(Into::into),
            caption: String::new(),
            clip: None,
        }
    }

    #[test]
    fn a_tile_takes_the_newest_part() {
        let parts = [part("2026-12-10T10:00:00Z", Some("old")), part("2026-12-11T10:00:00Z", Some("new")), part("2026-12-09T10:00:00Z", None)];
        let t = tile("7", &parts).unwrap();
        assert_eq!((t.created_at.as_str(), t.image.as_deref(), t.parts), ("2026-12-11T10:00:00Z", Some("new"), 3));
        assert_eq!(t.channel_id, "7");
    }

    #[test]
    fn no_parts_no_tile() {
        assert!(tile("7", &[]).is_none());
    }
}
