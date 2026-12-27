//! The licence texts beside the models. The app carries them (`ui/public/licences`), so Settings
//! shows them offline; with a download they go into the captions folder too, next to the files they
//! belong to, and leave with the last model.

use cyex_captions::plan::{TEXTS_DIR, known_texts, texts};
use tauri::AppHandle;

use super::store::{Root, test_build};

/// Writes the texts for everything this build offers. Never stops a download: the app has them.
pub fn put(app: &AppHandle, root: &Root) {
    let dir = root.path.join(TEXTS_DIR);
    if !root.own || std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    for name in texts(test_build()) {
        // A page that isn't there comes back as the app's own HTML.
        let text = app.asset_resolver().get(format!("licences/{name}")).filter(|a| a.mime_type.starts_with("text/plain"));
        let written = text.map(|a| std::fs::write(dir.join(&name), a.bytes));
        if !matches!(written, Some(Ok(()))) {
            eprintln!("captions: no licence text {name}");
        }
    }
}

/// Takes them away again: only what we put there, anything else in the folder stays.
pub fn clear(root: &Root) {
    if !root.own {
        return;
    }
    let dir = root.path.join(TEXTS_DIR);
    for name in known_texts() {
        let _ = std::fs::remove_file(dir.join(name));
    }
    let _ = std::fs::remove_dir(dir);
}
