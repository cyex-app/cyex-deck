//! V1051-01 The app's audio. On Windows its own sounds play here (`out`), and every audio
//! session of the app and its WebView2 processes gets the app's name, icon and grouping
//! (`sessions`), so Windows' volume mixer lists "cyex deck" (and "cyex deck - streams").
//! On Linux (L37) the sounds play through pw-play, paplay or aplay (`wav.rs`). L45 They and the
//! web processes' streams are named through flags and `PULSE_PROP`; there is no "streams"
//! split there, so the Platform flag `audioSessionNames` stays false.
//! Why it's built this way: docs/changes/v1.051-plans/batch-1.md.

#[cfg_attr(windows, path = "windows.rs")]
#[cfg_attr(not(windows), path = "linux.rs")]
mod imp;

pub use imp::{PROBES, Watcher, name_streams, outputs, play, prime, probe_sound_server, route, route_streams, without_stream_name};

#[cfg(any(target_os = "linux", test))]
mod pulse;

#[cfg(any(target_os = "linux", test))]
mod wav;
