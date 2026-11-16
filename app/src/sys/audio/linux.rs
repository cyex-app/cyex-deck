//! The Linux side of `audio` (L1).

use cyex_settings::schema::OutputDevice;

use crate::sound::Look;

pub struct Watcher;

impl Watcher {
    // L1 stub: name the app's PulseAudio/PipeWire streams ("cyex deck", "cyex deck - streams").
    pub fn start(_icon: String, _streams: Look, _sounds: Look) -> Self {
        Self
    }
    pub fn restyle(&self, _streams: Look, _sounds: Look) {}
}

// L1 stub: list sinks and the default one through PulseAudio/PipeWire.
pub fn outputs() -> (Vec<OutputDevice>, String) {
    (Vec::new(), String::new())
}

// L1 stub: play the sound on the chosen sink.
pub fn play(_pcm: std::sync::Arc<[f32]>, _device: Option<String>) {}

// L1 stub: open the output ahead of the first sound.
pub fn prime() {}
