//! The seam every recognition backend implements.
//!
//! One backend value holds the shared, immutable model (weights, vocabulary, runtime).
//! Every caption session owns its own `Stream` (encoder state, decoder history): no
//! linguistic state is ever shared between streams.

/// Error from a backend or a speech detector.
#[derive(Debug, thiserror::Error)]
pub enum BackendError {
    #[error("caption runtime unavailable: {0}")]
    Runtime(String),
    #[error("caption model unavailable: {0}")]
    Model(String),
    #[error("could not create a recognition stream")]
    Stream,
}

pub trait RecognitionBackend {
    /// Per-session recognition state.
    type Stream;

    /// Sample rate the backend expects (16 kHz for every model here).
    fn sample_rate(&self) -> u32;
    fn new_stream(&self) -> Result<Self::Stream, BackendError>;
    /// A stream for one session. `lang` pins the spoken language on models that take it per
    /// stream (one multilingual model, many sessions); the rest ignore it.
    fn new_stream_for(&self, lang: Option<&str>) -> Result<Self::Stream, BackendError> {
        let _ = lang;
        self.new_stream()
    }
    /// Queues audio (mono f32, -1..1) for the stream; cheap (feature extraction only).
    fn accept(&self, stream: &mut Self::Stream, samples: &[f32]);
    /// No more audio for this utterance: the backend may flush its look-ahead.
    fn input_finished(&self, stream: &mut Self::Stream);
    /// Enough audio is queued for one decode step.
    fn is_ready(&self, stream: &Self::Stream) -> bool;

    /// Streaming models must consume every chunk even when the tile is hidden.
    fn ready_hidden(&self, stream: &Self::Stream) -> bool {
        self.is_ready(stream)
    }
    /// One decode step for every stream given (one batch when the backend can).
    fn decode(&self, streams: &mut [&mut Self::Stream]);
    /// The text decoded so far for the current utterance.
    fn text(&self, stream: &Self::Stream) -> String;
    /// The backend's own endpoint rules say the utterance is over.
    fn is_endpoint(&self, stream: &Self::Stream) -> bool;
    /// Starts a new utterance on the same stream (keeps nothing of the old text).
    fn reset(&self, stream: &mut Self::Stream);
    /// A speech detector over the same runtime, when the backend has one.
    fn speech_detector(&self) -> Result<Box<dyn SpeechDetector>, BackendError>;
}

/// Stage 2 of the speech gate. One instance per session (it keeps state).
pub trait SpeechDetector {
    /// Feeds audio and answers whether speech is going on at the end of it.
    fn accept(&mut self, samples: &[f32]) -> bool;
    fn reset(&mut self);
}
