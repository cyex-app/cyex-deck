//! Pieces of a message body, tokenized in Rust so the UI only renders (ARCHITECTURE §2).

use std::sync::Arc;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

// V114-M23 A body has many fragments, so the largest variant sets every one's size: the rare
// parts sit behind one thin pointer each (`Box<Vec<_>>`, `Box<String>`: 8 bytes, where a
// `Vec` is 24), and an emote's id and name are shared with its provider's record. `Box<T>`
// and `Arc<str>` serialize and type exactly as `T` and `String`.
#[allow(clippy::box_collection)]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "t", rename_all = "camelCase")]
#[ts(export)]
pub enum Fragment {
    Text {
        text: String,
    },
    /// Image URLs are built in the UI from provider + id. The extras are left out for
    /// plain emotes.
    Emote {
        provider: Provider,
        id: Arc<str>,
        name: Arc<str>,
        /// C7 Zero-width emotes drawn on top, in order.
        #[serde(skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        stack: Option<Box<Vec<Layer>>>,
        /// C7 FFZ modifier flags ([`mods`]), BTTV's mapped onto them.
        #[serde(skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        mods: Option<u32>,
        /// V111-20 The BTTV modifier words (`h! w!`) that stood before the emote, with the
        /// spaces around them, as typed: shown as text when effects are off, and copied.
        #[serde(skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        pre: Option<Box<String>>,
        /// 2.4 Unlisted 7TV emote.
        #[serde(skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        unlisted: Option<bool>,
        /// V114-43 cyex.tv modifier codes drawn on it (`KEKW+w+f` → `w`, `f`), the channel's
        /// setting and the per-message cap applied. Moving ones stop under reduced motion (UI).
        #[serde(skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        codes: Option<Box<Vec<String>>>,
        /// V114-43 What followed the name as typed (`+w+w`): copied, and shown when hidden.
        #[serde(skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        post: Option<Box<String>>,
        #[serde(flatten)]
        look: EmoteLook,
    },
    /// V117-27 One emoji with zero-width emotes drawn on top, in order. Only made when at
    /// least one sits on it; any other emoji stays in a Text fragment.
    Emoji {
        text: String,
        stack: Box<Vec<Layer>>,
    },
    /// `@name`. Clicking it opens the usercard.
    Mention {
        text: String,
        login: String,
    },
    /// V102-05 `#channel`. Clicking it opens that channel's chat in its own window.
    Channel {
        text: String,
        login: String,
    },
    /// X2: `host` is the real domain (IDN shown as punycode), so look-alikes stand out.
    Link {
        text: String,
        url: String,
        host: String,
        /// Twitch clips and VODs open in the app.
        target: Option<Box<LinkTarget>>,
        /// V110-C66 On the trusted list (`tokenize::TRUSTED_HOSTS`): may be a card under the
        /// message and asked for ahead of a hover.
        embed: bool,
    },
    /// Bits: `cheer100`.
    Cheer {
        prefix: String,
        amount: u32,
    },
    /// 1.43 Chat GIF. The URL must be used as sent.
    Gif {
        id: String,
        url: String,
    },
    /// S7 Text from a plugin: its own color and style, a tip, and what a click does.
    Span {
        text: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        color: Option<Box<SpanColor>>,
        #[serde(skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        style: Option<SpanStyle>,
        #[serde(skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        tip: Option<Box<String>>,
        #[serde(skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        act: Option<Box<Act>>,
    },
    /// S10 A plugin's picture, at most 112 px high.
    Image {
        src: String,
        /// `url 2x, url 4x` for sharper screens.
        #[serde(skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        srcset: Option<Box<String>>,
        alt: String,
        /// Size at 1x in px, so the line doesn't jump while it loads.
        #[serde(skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        size: Option<(u16, u16)>,
        round: bool,
        #[serde(skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        tip: Option<Box<String>>,
        #[serde(skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        act: Option<Box<Act>>,
    },
    /// S7 A line break in a plugin's line.
    Break,
}

/// S7 A plugin span's color: the theme's link or system color, or its own made readable.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum SpanColor {
    Link,
    System,
    Rgb(super::NameColor),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum SpanStyle {
    Bold,
    Italic,
    Button,
}

/// S7 What clicking a plugin's piece does (Chatterino's link types).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export)]
pub enum Act {
    /// Opens it like a link in chat (X2: `host` is the real domain).
    Url {
        url: String,
        host: String,
        target: Option<LinkTarget>,
    },
    /// Opens the usercard.
    User { login: String },
    /// Runs it as if typed in the chat.
    Run { text: String },
    /// Scrolls to a line.
    Jump { id: String },
    Copy { text: String },
    /// Puts it in the chat box.
    Insert { text: String },
}

/// How a provider emote's picture is drawn. Twitch emotes leave it empty.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct EmoteLook {
    /// E2 Has a still frame to show while the window isn't focused.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub animated: Option<bool>,
    /// Size at 1x in px, when the provider says, so lines don't jump as pictures load.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub size: Option<(u16, u16)>,
}

/// C7 A zero-width emote on top of another.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Layer {
    pub provider: Provider,
    pub id: Arc<str>,
    pub name: Arc<str>,
    /// V114-43 An `o` (Over) emote's other cyex.tv modifier codes.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub codes: Option<Vec<String>>,
    /// V114-43 What followed the name as typed (`+o+sm`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub post: Option<String>,
    #[serde(flatten)]
    pub look: EmoteLook,
}

/// C7 Modifier bits, as FFZ numbers them (`modifier_flags`).
pub mod mods {
    pub const HIDDEN: u32 = 1;
    pub const FLIP_X: u32 = 1 << 1;
    pub const FLIP_Y: u32 = 1 << 2;
    pub const GROW_X: u32 = 1 << 3;
    pub const SLIDE: u32 = 1 << 4;
    pub const APPEAR: u32 = 1 << 5;
    pub const LEAVE: u32 = 1 << 6;
    pub const ROTATE: u32 = 1 << 7;
    pub const ROTATE_90: u32 = 1 << 8;
    pub const GREYSCALE: u32 = 1 << 9;
    pub const SEPIA: u32 = 1 << 10;
    pub const RAINBOW: u32 = 1 << 11;
    pub const HYPER_RED: u32 = 1 << 12;
    pub const SHAKE: u32 = 1 << 13;
    pub const CURSED: u32 = 1 << 14;
    pub const JAM: u32 = 1 << 15;
    pub const BOUNCE: u32 = 1 << 16;
    pub const NO_SPACE: u32 = 1 << 17;
    /// BTTV's own: `w!` four times as wide as high.
    pub const WIDE: u32 = 1 << 18;
    /// BTTV's own: `l!` turned left.
    pub const ROTATE_LEFT: u32 = 1 << 19;
    /// BTTV's own: `p!` cycling colors.
    pub const PARTY: u32 = 1 << 20;
    /// V111-20 BTTV's own: `s!` a slow, jumpy shake. FFZ's [`SHAKE`] is the fast hyper one.
    pub const JITTER: u32 = 1 << 21;
}

/// What a Twitch link opens in the app.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export)]
pub enum LinkTarget {
    /// 1.19, 1.20
    Clip { slug: String },
    /// P7 `at`: seconds to start from.
    Video { id: String, at: u32 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum Provider {
    Twitch,
    Seventv,
    Bttv,
    Ffz,
    /// V112-01 cyex.tv emotes.
    Cyextv,
}

impl Fragment {
    pub fn text(text: impl Into<String>) -> Self {
        Fragment::Text { text: text.into() }
    }

    /// A plain emote, e.g. one Twitch tagged.
    pub fn emote(provider: Provider, id: impl Into<Arc<str>>, name: impl Into<Arc<str>>) -> Self {
        Fragment::Emote {
            provider,
            id: id.into(),
            name: name.into(),
            stack: None,
            mods: None,
            pre: None,
            unlisted: None,
            codes: None,
            post: None,
            look: EmoteLook::default(),
        }
    }

    /// The text this fragment came from, for copying and searching.
    pub fn source(&self) -> String {
        match self {
            Fragment::Text { text }
            | Fragment::Emoji { text, .. }
            | Fragment::Mention { text, .. }
            | Fragment::Channel { text, .. }
            | Fragment::Link { text, .. }
            | Fragment::Span { text, .. } => text.clone(),
            Fragment::Emote { name, pre, post, .. } => {
                format!("{}{name}{}", pre.as_ref().map_or("", |p| p.as_str()), post.as_ref().map_or("", |p| p.as_str()))
            }
            Fragment::Cheer { prefix, amount } => format!("{prefix}{amount}"),
            Fragment::Gif { url, .. } => url.clone(),
            Fragment::Image { alt, .. } => alt.clone(),
            Fragment::Break => "\n".into(),
        }
    }
}

/// Plain text of a body.
pub fn plain(body: &[Fragment]) -> String {
    body.iter().map(Fragment::source).collect()
}
