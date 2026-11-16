//! The Linux side of `clipboard` (L47). Never compiled on Windows.

use std::sync::mpsc;
use std::time::Duration;

/// GTK's clipboard (the Ctrl+C one, not the selection) read on the GTK main thread. A
/// clipboard owner that doesn't answer can't hold us past two seconds.
pub fn read_text(app: &tauri::AppHandle) -> Option<String> {
    let (tx, rx) = mpsc::channel();
    app.run_on_main_thread(move || {
        let text = gtk::Clipboard::get(&gtk::gdk::SELECTION_CLIPBOARD).wait_for_text().map(|t| t.to_string());
        let _ = tx.send(text);
    })
    .ok()?;
    rx.recv_timeout(Duration::from_secs(2)).ok().flatten()
}
