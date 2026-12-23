//! The lean files of a pack (pass 6): the same weights with three changes that never change a
//! result, made by `tools/captions/lean_packs.py`:
//!
//! - big weights sit in a `.weights` file beside each model, so the runtime maps them;
//! - the encoder's relative-position table keeps `positions` rows to each side of its centre
//!   instead of 5.000;
//! - Spanish: `cpu.config` turns the runtime's CPU arena off, and nine no-op expansions are gone.
//!
//! An encoder that reads further than `positions` would fail inside the runtime, so a pack only
//! uses its lean files when `reach` proves it can't. Otherwise it takes the untrimmed files.

use crate::adapters::segment::SegConfig;
use crate::assets::Pinned;
use crate::engine::{EngineConfig, Pipeline};
use crate::packs::Setup;

pub struct Lean {
    /// Folder under the assets root; the model files in it have the pack's names.
    pub dir: &'static str,
    /// Every file, pinned: models, tokens, weights and the runtime config.
    pub files: &'static [Pinned],
    /// ONNX Runtime session options for the CPU provider, a file in `dir`.
    pub cpu_config: Option<&'static str>,
    /// Encoder frames the position table covers to each side.
    pub positions: usize,
    pub window: Window,
}

/// How many encoder frames one run of the encoder sees.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Window {
    /// Streaming: the graph reads `feats` feature frames per step, `subsampling` to one encoder
    /// frame, and `left` cached frames before them. Fixed in the pinned file (its metadata), no
    /// setting changes it.
    Chunk { feats: usize, subsampling: usize, left: usize },
    /// Non-streaming: the whole input of a decode, `subsampling` feature frames per encoder frame.
    Input { subsampling: usize },
}

/// Samples per feature frame (10 ms).
const HOP: usize = 160;

/// Most samples one decode of the segment path can read.
///
/// Before a step a segment holds less than `max_len`, or it would have been decoded and cut, or
/// what a cut carried over (at most `cut_search`). One step adds at most the session's queue, the
/// gate's pre-roll (speech start) and the tail pad (speech end) before the next decode.
pub fn longest_input(seg: &SegConfig, c: &EngineConfig) -> usize {
    let preroll = match c.pipeline {
        Pipeline::Gated(g) => g.preroll_samples,
        Pipeline::Raw => 0,
    };
    seg.max_len.max(seg.cut_search) + c.queue_cap + preroll + c.tail_pad
}

/// Furthest position the encoder can read with this set-up.
pub fn reach(w: Window, setup: &Setup, c: &EngineConfig) -> usize {
    match (w, setup) {
        (Window::Chunk { feats, subsampling, left }, _) => feats.div_ceil(subsampling) + left,
        (Window::Input { subsampling }, Setup::Segments { .. }) => {
            let seg = setup.segments().unwrap_or_default();
            // One more feature frame for the window's edge, one more encoder frame for the
            // convolutions' padding.
            (longest_input(&seg, c) / HOP + 1).div_ceil(subsampling) + 1
        }
        // A whole-input model without a segment limit has no bound.
        (Window::Input { .. }, _) => usize::MAX,
    }
}

impl Lean {
    pub fn fits(&self, setup: &Setup, c: &EngineConfig) -> bool {
        reach(self.window, setup, c) <= self.positions
    }
}

#[cfg(test)]
#[path = "lean_tests.rs"]
mod tests;
