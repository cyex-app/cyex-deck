//! V116-10 What Discord may say, decided in one place. Pure: every gate is an input.
//!
//! Order: the switch, streamer mode, the tray pause, then what plays. Only a live stream is
//! shared (a VOD, a rerun, a clip never). Several live tiles with none picked (no sound
//! focus) give the generic line, as does a channel on the never-share list or the generic level.

use cyex_settings::schema::{DiscordActivity, DiscordDetail};
use serde::Deserialize;
use ts_rs::TS;

/// What plays in the tile that counts (picked by the window, see `ui/src/features/discord/onAir.ts`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "OnAirKind")]
pub enum Kind {
    Live,
    /// A VOD, a replay or a rerun.
    Vod,
    Clip,
}

/// The channel playing, as the window knows it.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "OnAirChannel")]
pub struct Channel {
    pub id: String,
    pub login: String,
    /// Display name (CJK and capitals kept).
    pub name: String,
    /// The channel's profile picture, https.
    pub picture: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct OnAir {
    pub kind: Kind,
    /// `None`: several streams play and none is the one (no sound focus).
    pub channel: Option<Channel>,
}

/// What the activity shows. `None` from [`decide`] clears it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Shown {
    /// "Watching Twitch".
    Generic,
    /// "Watching <channel>" with its picture.
    Channel(Channel),
}

pub struct Inputs<'a> {
    pub setting: &'a DiscordActivity,
    pub streamer: bool,
    pub paused: bool,
    pub on_air: Option<&'a OnAir>,
}

pub fn decide(i: &Inputs) -> Option<Shown> {
    if !i.setting.share || i.streamer || i.paused {
        return None;
    }
    let on = i.on_air.filter(|o| o.kind == Kind::Live)?;
    let Some(c) = &on.channel else {
        return Some(Shown::Generic);
    };
    if i.setting.detail == DiscordDetail::Generic || i.setting.never_shares(&c.id) {
        return Some(Shown::Generic);
    }
    Some(Shown::Channel(c.clone()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use cyex_settings::schema::NeverShare;

    fn chan(id: &str) -> Channel {
        Channel {
            id: id.into(),
            login: format!("c{id}"),
            name: format!("C{id}"),
            picture: None,
        }
    }

    /// Every combination of the gates, the level, the list and what plays.
    #[test]
    fn decision_table() {
        let listed = "2";
        let plays: [Option<OnAir>; 6] = [
            None,
            Some(OnAir {
                kind: Kind::Live,
                channel: Some(chan("1")),
            }),
            Some(OnAir {
                kind: Kind::Live,
                channel: Some(chan(listed)),
            }),
            Some(OnAir {
                kind: Kind::Live,
                channel: None,
            }),
            Some(OnAir {
                kind: Kind::Vod,
                channel: Some(chan("1")),
            }),
            Some(OnAir {
                kind: Kind::Clip,
                channel: Some(chan("1")),
            }),
        ];
        let mut rows = 0;
        for share in [false, true] {
            for detail in [DiscordDetail::Generic, DiscordDetail::Channel] {
                for streamer in [false, true] {
                    for paused in [false, true] {
                        for on_air in &plays {
                            let setting = DiscordActivity {
                                share,
                                detail,
                                never: vec![NeverShare {
                                    id: listed.into(),
                                    login: "secret".into(),
                                }],
                            };
                            let got = decide(&Inputs {
                                setting: &setting,
                                streamer,
                                paused,
                                on_air: on_air.as_ref(),
                            });
                            let live = on_air.as_ref().filter(|o| o.kind == Kind::Live);
                            let want = match live {
                                _ if !share || streamer || paused => None,
                                None => None,
                                Some(OnAir { channel: None, .. }) => Some(Shown::Generic),
                                Some(OnAir { channel: Some(c), .. }) if c.id == listed => {
                                    Some(Shown::Generic)
                                }
                                Some(_) if detail == DiscordDetail::Generic => Some(Shown::Generic),
                                Some(OnAir { channel: Some(c), .. }) => Some(Shown::Channel(c.clone())),
                            };
                            assert_eq!(
                                got, want,
                                "share {share} {detail:?} streamer {streamer} paused {paused} {on_air:?}"
                            );
                            rows += 1;
                        }
                    }
                }
            }
        }
        assert_eq!(rows, 2 * 2 * 2 * 2 * 6);
    }

    #[test]
    fn spot_checks() {
        let on = DiscordActivity {
            share: true,
            detail: DiscordDetail::Channel,
            never: vec![],
        };
        let live = OnAir {
            kind: Kind::Live,
            channel: Some(chan("1")),
        };
        let base = Inputs {
            setting: &on,
            streamer: false,
            paused: false,
            on_air: Some(&live),
        };
        assert_eq!(decide(&base), Some(Shown::Channel(chan("1"))));
        assert_eq!(
            decide(&Inputs {
                streamer: true,
                ..base
            }),
            None
        );
        let vod = OnAir {
            kind: Kind::Vod,
            channel: Some(chan("1")),
        };
        assert_eq!(
            decide(&Inputs {
                setting: &on,
                streamer: false,
                paused: false,
                on_air: Some(&vod)
            }),
            None
        );
        let off = DiscordActivity::default();
        assert_eq!(
            decide(&Inputs {
                setting: &off,
                streamer: false,
                paused: false,
                on_air: Some(&live)
            }),
            None
        );
    }
}
