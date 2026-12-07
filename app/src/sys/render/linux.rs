//! The Linux side of `render` (L123, L124); the rules are in `mod.rs`.

/// L123 Turns WebKit's DMABUF renderer off when there is no GPU render node (see
/// `dmabuf_off`). Called first in `main`, while the app has one thread.
pub fn tune_renderer() {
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
    }
}

/// L124 Whether pages may use view transitions in this run (`Platform::view_transitions`).
pub fn page_cross_fades() -> bool {
    let var = |k: &str| std::env::var(k).ok();
    super::view_transitions(
        var(super::DMABUF_OFF).as_deref(),
        var(super::COMPOSITING_OFF).as_deref(),
    )
}
