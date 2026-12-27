//! V119-29 One list asked for with the tag of the last answer: a server that knows tags answers
//! 304 and sends nothing when nothing changed.

use cyex_twitch::{Call, Error, Http, Reply, Result, Verb};
use serde::de::DeserializeOwned;

use super::Loaded;

/// The biggest list asked this way is well under 1 MB.
const MAX: usize = 4 << 20;

/// What's kept between two asks of one set.
#[derive(Debug, Default)]
pub struct Asked {
    /// The tag of the last answer that parsed.
    pub etag: Option<String>,
    /// The seconds the last answer, a 429 or a 503, asked to be left alone for.
    pub retry_after: Option<u64>,
}

/// `Ok(None)`: nothing changed since the answer the tag came with.
pub(crate) async fn get<T: DeserializeOwned>(
    http: &Http,
    url: &str,
    asked: &mut Asked,
    make: impl FnOnce(T) -> Result<Loaded>,
) -> Result<Option<Loaded>> {
    asked.retry_after = None;
    let call = Call { if_none_match: asked.etag.as_deref(), max: MAX, ..Call::default() };
    let reply = http.call(Verb::Get, url, call).await?;
    read(reply, asked, make)
}

/// The tag is only kept from an answer that parsed.
fn read<T: DeserializeOwned>(reply: Reply, asked: &mut Asked, make: impl FnOnce(T) -> Result<Loaded>) -> Result<Option<Loaded>> {
    match reply.status {
        304 if asked.etag.is_some() => Ok(None),
        200..=299 => {
            let loaded = make(serde_json::from_slice(&reply.body).map_err(Error::Decode)?)?;
            asked.etag = reply.etag.filter(|t| t.len() <= 200 && t.is_ascii());
            Ok(Some(loaded))
        }
        status => {
            asked.retry_after = reply.retry_after.filter(|_| matches!(status, 429 | 503));
            Err(Error::Api { status, message: "badges".into() })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reply(status: u16, etag: Option<&str>, body: &str) -> Reply {
        Reply { status, etag: etag.map(str::to_owned), body: body.into(), retry_after: Some(90) }
    }

    fn ask(reply: Reply, asked: &mut Asked) -> Result<Option<Loaded>> {
        read(reply, asked, |_: Vec<u8>| Ok(Loaded::default()))
    }

    #[test]
    fn v119_29_an_unchanged_list_is_kept() {
        let mut asked = Asked::default();
        assert!(ask(reply(304, None, ""), &mut asked).is_err(), "nothing asked for that");
        assert!(ask(reply(200, Some("\"g1\""), "[]"), &mut asked).unwrap().is_some());
        assert!(ask(reply(304, None, ""), &mut asked).unwrap().is_none());
        assert_eq!(asked.etag.as_deref(), Some("\"g1\""));
        assert!(ask(reply(200, None, "[]"), &mut asked).unwrap().is_some());
        assert_eq!(asked.etag, None, "a list without a tag is asked for whole");
    }

    #[test]
    fn v119_29_a_broken_answer_keeps_the_old_tag() {
        let mut asked = Asked { etag: Some("\"g1\"".into()), retry_after: None };
        assert!(ask(reply(200, Some("\"g2\""), "<html>"), &mut asked).is_err());
        assert!(ask(reply(500, Some("\"g2\""), ""), &mut asked).is_err());
        assert_eq!((asked.etag.as_deref(), asked.retry_after), (Some("\"g1\""), None));
    }

    #[test]
    fn v119_29_a_busy_server_says_how_long() {
        for status in [429, 503] {
            let mut asked = Asked::default();
            assert!(ask(reply(status, None, ""), &mut asked).is_err());
            assert_eq!(asked.retry_after, Some(90));
        }
    }
}
