//! V115-ST1 Watch stats (15), kept on this PC only. Pure storage and counting: no network,
//! no logging of the data (`guard_tests.rs`). The app calls it from `app/src/stats`.

pub mod clock;
mod dedup;
pub mod keys;
mod milestones;
pub mod model;
mod piece;
pub mod query;
pub mod range;
mod rules;
mod side;
pub mod store;
mod totals;

#[cfg(test)]
mod guard_tests;
#[cfg(test)]
mod testutil;

pub use model::*;
pub use store::{SentEmote, Store, VodFact, Written};

/// The files' format version (`"v"`).
pub const FORMAT: u32 = 1;
