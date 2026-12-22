//! The Linux side of `render` (L123, L137); the rules are in `mod.rs`.

use std::sync::OnceLock;

/// V117-01 The switches `tune_renderer` set itself, for `--diagnose` and the debug report.
static SET: OnceLock<Vec<&'static str>> = OnceLock::new();

/// L123 Turns WebKit's DMABUF renderer off when there is no GPU render node (see
/// `dmabuf_off`). L137 Then NVIDIA's driver workarounds (`nvidia_switch`, V117-01
/// `nvidia_video_switch`). Called first in `main`, while the app has one thread.
pub fn tune_renderer() {
    let mut set_here = Vec::new();
    let nodes = std::fs::read_dir("/dev/dri")
        .map(|d| {
            d.flatten()
                .filter(|e| e.file_name().to_string_lossy().starts_with("renderD"))
                .count()
        })
        .unwrap_or(0);
    let current = std::env::var(super::DMABUF_OFF).ok();
    if super::dmabuf_off(nodes, current.as_deref()) {
        eprintln!("render: no GPU render node, so WebKit draws without its DMABUF renderer");
        // SAFETY: called at the top of main, before any other thread exists.
        unsafe { std::env::set_var(super::DMABUF_OFF, "1") };
        set_here.push(super::DMABUF_OFF);
    }
    if super::nvidia(&drm_cards()) {
        let set = |k: &str| std::env::var_os(k).is_some();
        let wayland = crate::sys::workarea::on_wayland();
        let session = super::nvidia_switch(wayland, set(super::DMABUF_OFF), set(super::NV_EXPLICIT_SYNC_OFF));
        let video = super::nvidia_video_switch(set(super::DMABUF_SINK_OFF));
        for var in [session, video].into_iter().flatten() {
            eprintln!("render: NVIDIA driver, so {var}=1");
            // SAFETY: as above, before any other thread exists.
            unsafe { std::env::set_var(var, "1") };
            set_here.push(var);
        }
    }
    let _ = SET.set(set_here);
}

/// V117-01 The `--diagnose` line naming the workarounds `tune_renderer` set.
pub fn workarounds() -> String {
    super::workaround_line(SET.get().map(Vec::as_slice).unwrap_or_default())
}

/// L137 Each `/sys/class/drm/cardN/device`'s PCI vendor and driver name (connectors such as
/// `card0-DP-1` are skipped).
fn drm_cards() -> Vec<(String, Option<String>)> {
    let Ok(dir) = std::fs::read_dir("/sys/class/drm") else { return Vec::new() };
    dir.flatten()
        .filter(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            name.strip_prefix("card").is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
        })
        .filter_map(|e| {
            let device = e.path().join("device");
            let vendor = std::fs::read_to_string(device.join("vendor")).ok()?;
            let driver = std::fs::read_link(device.join("driver"))
                .ok()
                .and_then(|l| l.file_name().map(|n| n.to_string_lossy().into_owned()));
            Some((vendor, driver))
        })
        .collect()
}
