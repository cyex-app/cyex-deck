//! L40 Linux with no Secret Service: one short note per run, that sign-ins won't be kept.
//! The window asks once it's up (`keyring_take_note`); Windows never has the note.

use std::sync::atomic::{AtomicBool, Ordering};

use cyex_auth::secrets::{KeyringStore, SecretStore};

static SHOWN: AtomicBool = AtomicBool::new(false);

/// Whether the note is due: tokens are in memory only, and it hasn't been shown this run.
fn due(memory_only: bool, already_shown: bool) -> bool {
    memory_only && !already_shown
}

/// Whether to show "no keyring" now. Once per run.
#[tauri::command]
pub async fn keyring_take_note() -> bool {
    if cfg!(windows) {
        return false;
    }
    // A first read finds out whether there's a Secret Service, even before any sign-in.
    let _ = KeyringStore.load("keyring-probe");
    if !due(cyex_auth::secrets::memory_only(), SHOWN.load(Ordering::Relaxed)) {
        return false;
    }
    !SHOWN.swap(true, Ordering::Relaxed)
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
