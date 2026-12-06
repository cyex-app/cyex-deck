//! The Linux side of `media` (L81); the rules are in `mod.rs`.

/// L81 Sets `GST_PLUGIN_FEATURE_RANK` for the web processes (see `feature_ranks`). Called
/// first in `main`, while the app has one thread.
pub fn tune_decoders() {
    let release = std::fs::read_to_string("/proc/sys/kernel/osrelease").unwrap_or_default();
    let distro = std::env::var("WSL_DISTRO_NAME").ok();
    let current = std::env::var("GST_PLUGIN_FEATURE_RANK").ok();
    if let Some(v) = super::feature_ranks(current.as_deref(), super::is_wsl(&release, distro.as_deref())) {
        // SAFETY: called at the top of main, before any other thread exists.
        unsafe { std::env::set_var("GST_PLUGIN_FEATURE_RANK", v) };
    }
}
