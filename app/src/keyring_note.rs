//! L40 Linux with no Secret Service: one short note per run, that sign-ins won't be kept.
//! L110 A locked keyring that keeps the app waiting gets its own note.
//! The window asks once it's up (`keyring_take_note`); Windows never has the note.

use std::sync::atomic::{AtomicBool, Ordering};

use cyex_auth::secrets;

static SHOWN: AtomicBool = AtomicBool::new(false);

/// Whether the note is due: tokens are in memory only, and it hasn't been shown this run.
fn due(memory_only: bool, already_shown: bool) -> bool {
    memory_only && !already_shown
}

/// Which note to show now, once per run: "locked" (L110, waiting on the unlock prompt) or
/// "none" (no keyring). Nothing otherwise.
#[tauri::command]
pub async fn keyring_take_note() -> Option<&'static str> {
    if cfg!(windows) {
        return None;
    }
    // A first read finds out whether there's a Secret Service, even before any sign-in.
    let locked = secrets::waiting_on_keyring();
    if !due(secrets::memory_only(), SHOWN.load(Ordering::Relaxed)) || SHOWN.swap(true, Ordering::Relaxed) {
        return None;
    }
    Some(if locked { "locked" } else { "none" })
}

#[cfg(test)]
mod tests {
    use super::due;

    #[test]
    fn only_when_memory_only_and_not_shown() {
        assert!(due(true, false));
        assert!(!due(true, true));
        assert!(!due(false, false));
        assert!(!due(false, true));
    }
}
