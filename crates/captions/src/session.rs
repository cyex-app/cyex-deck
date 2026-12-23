//! Identifiers and the caption event every consumer sees (spec 21).

/// One caption session: one eligible player tile. Assigned by the coordinator.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SessionId(pub u64);

/// Playback generation. Bumped by the player on seek, quality change, reconnect,
/// discontinuity or channel change; results of an older generation are stale.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Generation(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CueKind {
    Partial,
    Final,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CaptionEvent {
    pub session: SessionId,
    pub generation: Generation,
    /// Increments per utterance within a session.
    pub cue: u64,
    /// Increments per change of this cue.
    pub revision: u32,
    pub kind: CueKind,
    /// Media time (s) of the cue's first fed sample and of the newest fed sample.
    pub start: f64,
    pub end: f64,
    pub text: String,
}
