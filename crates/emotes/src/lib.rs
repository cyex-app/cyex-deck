//! Third-party emotes, badges and name paints (1.37-1.39): 7TV, BTTV, FFZ and cyex.tv over HTTP,
//! live updates over their sockets, and the lookups chat uses (C7, C9, C11).

// V117-02 `println!` and `eprintln!` that never panic when the stream is closed (a launcher
// that went away): they shadow std's for the whole crate. See `cyex_core::stdio`.
#[allow(unused_macros)]
macro_rules! eprintln {
    () => { ::cyex_core::stdio::err_line(format_args!("")) };
    ($($t:tt)*) => { ::cyex_core::stdio::err_line(format_args!($($t)*)) };
}
#[allow(unused_macros)]
macro_rules! println {
    () => { ::cyex_core::stdio::out_line(format_args!("")) };
    ($($t:tt)*) => { ::cyex_core::stdio::out_line(format_args!($($t)*)) };
}

pub mod badges;
pub mod bttv;
pub mod capped;
pub mod cosmetics;
pub mod cyextv;
pub mod ffz;
pub mod index;
pub mod model;
pub mod seventv;

pub use capped::Capped;
pub use cosmetics::{BadgeDef, BadgeRef, Cosmetics, Look, Looks};
pub use index::{Lookup, RoomEmotes};
pub use model::{Emote, EmoteSet, Scope};

#[cfg(test)]
#[path = "../../chat/src/fuzz.rs"]
mod fuzz;
#[cfg(test)]
#[path = "../../chat/src/fuzz_json.rs"]
mod fuzz_json;
#[cfg(test)]
mod fuzz_tests;
