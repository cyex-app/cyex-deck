//! The Windows side of `render` (L123): WebView2 picks its own renderer, and pages keep view
//! transitions (`Platform::windows`).

pub fn tune_renderer() {}

/// V118-29 Linux only.
pub fn note_hang() -> Option<&'static str> {
    None
}
