//! The Linux side of `render` (L123, L137); the rules are in `mod.rs`.

use std::sync::OnceLock;

use super::after_hang::{self, On, State};

/// V117-01 The switches `tune_renderer` set itself, for `--diagnose` and the debug report.
static SET: OnceLock<Vec<&'static str>> = OnceLock::new();

/// V118-29 What a hang needs to know later: set only when NVIDIA's own driver draws.
static HANG: OnceLock<Hang> = OnceLock::new();
struct Hang {
    on: On,
    /// This run is without the renderer because of the note.
    by_note: bool,
    /// It is without it at all.
    off: bool,
}

/// L123 Turns WebKit's DMABUF renderer off when there is no GPU render node (see
/// `dmabuf_off`). L137 Then NVIDIA's driver workarounds (`nvidia_switch`, V117-01
/// and V118-08 `nvidia_video_switches`). Called first in `main`, while the app has one thread.
pub fn tune_renderer() {
    let mut set_here = Vec::new();
    let nodes = std::fs::read_dir("/dev/dri")
        .map(|d| {
            d.flatten()
                .filter(|e| e.file_name().to_string_lossy().starts_with("renderD"))
                // V118-16 One the user can't open (remote desktops) is no use to WebKit either.
                .filter(|e| std::fs::OpenOptions::new().read(true).write(true).open(e.path()).is_ok())
                // V118-18 Nor is a virtual machine's card without 3D.
                .filter(|e| !virtio_features(&e.file_name()).is_some_and(|f| super::virtio_without_3d(&f)))
                .count()
        })
        .unwrap_or(0);
    let current = std::env::var(super::DMABUF_OFF).ok();
    if super::dmabuf_off(nodes, current.as_deref()) {
        eprintln!("render: no GPU that draws, so WebKit draws without its DMABUF renderer");
        // SAFETY: called at the top of main, before any other thread exists.
        unsafe { std::env::set_var(super::DMABUF_OFF, "1") };
        set_here.push(super::DMABUF_OFF);
    }
    let cards = drm_cards();
    if super::nvidia(&cards) && !stands_by() {
        // Before any of ours: only what the user set counts.
        let theirs: Vec<String> = std::env::vars_os().filter_map(|(k, _)| k.into_string().ok()).filter(|k| !set_here.contains(&k.as_str())).collect();
        let set = |k: &str| theirs.iter().any(|t| t == k);
        let wayland = crate::sys::workarea::on_wayland();
        let session = super::nvidia_switch(wayland, set(super::DMABUF_OFF), set(super::NV_EXPLICIT_SYNC_OFF));
        let video = super::nvidia_video_switches(crate::sys::media::gstreamer_version(), set);
        for var in session.into_iter().chain(video) {
            if set_here.contains(&var) {
                continue;
            }
            eprintln!("render: NVIDIA driver, so {var}=1");
            // SAFETY: as above, before any other thread exists.
            unsafe { std::env::set_var(var, "1") };
            set_here.push(var);
        }
        // V118-43 The driver's fence leak. X11 and the green picture have the renderer off already; the user's switches win.
        let driver = std::fs::read_to_string("/sys/module/nvidia/version").ok();
        if !set(super::DMABUF_OFF) && !set(super::CPU_PAINT) && !set_here.contains(&super::DMABUF_OFF) && super::leaks_fences(driver.as_deref(), crate::sys::diag::webkit_version()) {
            eprintln!("render: this NVIDIA driver runs out of open files with WebKit's DMABUF renderer, so {}=1", super::DMABUF_OFF);
            // SAFETY: as above, before any other thread exists.
            unsafe { std::env::set_var(super::DMABUF_OFF, "1") };
            set_here.push(super::DMABUF_OFF);
        }
        // V118-29 Last: only when nobody chose anything about the renderer.
        if let Some(on) = running() {
            let by_note = after_hang::applies(noted(&on), set(super::DMABUF_OFF) || set_here.contains(&super::DMABUF_OFF));
            if by_note {
                eprintln!("render: a page hung before, so {}=1", super::DMABUF_OFF);
                // SAFETY: as above, before any other thread exists.
                unsafe { std::env::set_var(super::DMABUF_OFF, "1") };
                set_here.push(super::DMABUF_OFF);
            }
            let off = std::env::var(super::DMABUF_OFF).is_ok_and(|v| v != "0");
            let _ = HANG.set(Hang { on, by_note, off });
        }
    }
    let _ = SET.set(set_here);
}

/// V118-29 The app and NVIDIA driver running now (`None`: the driver doesn't say).
fn running() -> Option<On> {
    let driver = std::fs::read_to_string("/sys/module/nvidia/version").ok()?.trim().to_owned();
    Some(On { app: env!("CARGO_PKG_VERSION").into(), driver })
}

fn note_path() -> Option<std::path::PathBuf> {
    Some(crate::sys::diag::logs_dir()?.join("after-hang.txt"))
}

fn noted(on: &On) -> Option<State> {
    after_hang::read(&std::fs::read_to_string(note_path()?).ok()?, on)
}

/// V118-29 The watchdog ended a page that never answered. The log line about it, if this changes
/// how the app starts next time.
pub fn note_hang() -> Option<&'static str> {
    let h = HANG.get()?;
    let state = after_hang::after_hang(noted(&h.on), h.by_note, h.off)?;
    let path = note_path()?;
    std::fs::write(path, after_hang::write(state, &h.on)).ok()?;
    after_hang::line(Some(state), false)
}

/// V118-29 For `--diagnose`, the debug report and the start log.
pub fn after_hang_line() -> Option<&'static str> {
    let h = HANG.get()?;
    after_hang::line(noted(&h.on), h.by_note)
}

/// V118-18 The virtio feature bits of a render node's card (`None` for any other card).
fn virtio_features(node: &std::ffi::OsStr) -> Option<String> {
    let device = std::path::Path::new("/sys/class/drm").join(node).join("device");
    let virtio = std::fs::read_dir(device).ok()?.flatten().find(|e| e.file_name().to_string_lossy().starts_with("virtio"))?;
    std::fs::read_to_string(virtio.path().join("features")).ok()
}

/// V118-14 Reads what `nvidia_stands_by` needs.
fn stands_by() -> bool {
    let set = |k: &str, v: &str| std::env::var(k).is_ok_and(|x| x == v);
    let offload = set("__NV_PRIME_RENDER_OFFLOAD", "1") || set("__GLX_VENDOR_LIBRARY_NAME", "nvidia");
    let prime = std::fs::read_to_string("/etc/prime-discrete").ok();
    super::nvidia_stands_by(prime.as_deref(), &gpus(), offload)
}

/// V118-14 Every card with whether one of its connectors (`cardN-*`) has a screen.
fn gpus() -> Vec<super::Gpu> {
    let Ok(dir) = std::fs::read_dir("/sys/class/drm") else { return Vec::new() };
    let entries: Vec<_> = dir.flatten().map(|e| (e.file_name().to_string_lossy().into_owned(), e.path())).collect();
    entries
        .iter()
        .filter(|(name, _)| is_card(name))
        .map(|(name, path)| super::Gpu {
            nvidia: card_ids(path).is_some_and(|ids| super::nvidia(&[ids])),
            screen: entries.iter().any(|(n, p)| {
                n.strip_prefix(name.as_str()).is_some_and(|rest| rest.starts_with('-'))
                    && std::fs::read_to_string(p.join("status")).is_ok_and(|s| s.trim() == "connected")
            }),
        })
        .collect()
}

/// `card0`, not a connector such as `card0-DP-1`.
fn is_card(name: &str) -> bool {
    name.strip_prefix("card").is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

/// A card's PCI vendor and driver name.
fn card_ids(card: &std::path::Path) -> Option<(String, Option<String>)> {
    let device = card.join("device");
    let vendor = std::fs::read_to_string(device.join("vendor")).ok()?;
    let driver =
        std::fs::read_link(device.join("driver")).ok().and_then(|l| l.file_name().map(|n| n.to_string_lossy().into_owned()));
    Some((vendor, driver))
}

/// V117-01 The `--diagnose` line naming the workarounds `tune_renderer` set.
pub fn workarounds() -> String {
    super::workaround_line(SET.get().map(Vec::as_slice).unwrap_or_default())
}

/// L137 Each `/sys/class/drm/cardN/device`'s PCI vendor and driver name (connectors such as
/// `card0-DP-1` are skipped).
fn drm_cards() -> Vec<(String, Option<String>)> {
    let Ok(dir) = std::fs::read_dir("/sys/class/drm") else { return Vec::new() };
    dir.flatten().filter(|e| is_card(&e.file_name().to_string_lossy())).filter_map(|e| card_ids(&e.path())).collect()
}
