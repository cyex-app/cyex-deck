//! The Linux side of `clipboard` (L47). Never compiled on Windows.

use std::sync::mpsc;
use std::time::Duration;

/// GTK's clipboard (the Ctrl+C one, not the selection) read on the GTK main thread. A
/// clipboard owner that doesn't answer can't hold us past two seconds. L141 Asked with
/// `request_text`, whose answer comes back through the main loop: `wait_for_text` ran a nested
/// main loop on the GTK thread, which then dispatched other events (and window calls) inside
/// it, for as long as the owner took.
pub fn read_text(app: &tauri::AppHandle) -> Option<String> {
    let (tx, rx) = mpsc::channel();
    app.run_on_main_thread(move || {
        gtk::Clipboard::get(&gtk::gdk::SELECTION_CLIPBOARD).request_text(move |_, text| {
            let _ = tx.send(text.map(str::to_owned));
        });
    })
    .ok()?;
    rx.recv_timeout(Duration::from_secs(2)).ok().flatten()
}
