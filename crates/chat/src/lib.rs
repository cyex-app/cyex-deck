//! Twitch chat (1.8, 1.9): IRC connection, parsing, tokenizing, room state,
//! and what phase 8 adds on top: custom commands, filters, search, rules (highlights,
//! ignores, routing), near-duplicates and repeats; v1.04 mentions and look-alike folding.

pub mod automate;
pub mod build;
pub mod commands;
pub mod filter;
pub mod irc;
pub mod lookalike;
pub mod mentions;
pub mod model;
pub mod moments;
mod room;
pub mod rules;
pub mod search;
pub mod similar;
pub mod tokenize;

#[cfg(test)]
mod fuzz;
#[cfg(test)]
mod fuzz_tests;

pub use room::{BACKGROUND, BUFFER, history_ask, CONFIRM_MS, budget, GAP_NOTE, gap_may_miss, LineChange, LineHook, LowTrust, PendingSend, Room, RoomSnapshot, old_cleared, old_deleted};
