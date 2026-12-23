//! The Windows side of `media` (L81): WebView2 picks its own decoders.

pub fn tune_decoders() {}

/// L153 WebView2 takes Twitch's low latency.
pub fn low_latency_works() -> bool {
    true
}

/// V118-17 Linux only: WebView2 has no plugins to scan.
pub fn scan_ahead() {}

pub fn scanning() -> bool {
    false
}

pub fn scanned() -> bool {
    false
}
