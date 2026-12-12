//! V114-49 Helper channels for badges kept across restarts: `miner\helpers-<account id>.json`
//! beside the stats folders (never the settings, and out of the stats' own folder, so
//! clearing the stats keeps them). Written when the helpers change.

use std::path::PathBuf;

use cyex_miner::badges::{self as core, Helper};
use tauri::AppHandle;

use super::lock;

fn file(app: &AppHandle, account: &str) -> Option<PathBuf> {
    if !super::stats::digits(account) {
        return None;
    }
    crate::paths::config(app)
        .ok()
        .map(|d| d.join("miner").join(format!("helpers-{account}.json")))
}

/// The helpers kept for `account`; none when there's no file.
pub(super) fn load(app: &AppHandle, account: &str) -> Vec<Helper> {
    file(app, account)
        .and_then(|p| std::fs::read_to_string(p).ok())
        .map_or_else(Vec::new, |t| core::read_helpers(&t))
}

/// Writes the mining account's helpers. Nothing without an account (the file stays as it is).
pub(super) fn save(app: &AppHandle) {
    let (account, helpers) = {
        let st = lock(app);
        let Some(account) = st.account.clone() else {
            return;
        };
        (account, st.helpers.clone())
    };
    let Some(path) = file(app, &account) else {
        return;
    };
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let json = serde_json::to_vec(&helpers).unwrap_or_default();
    if let Err(e) = cyex_settings::write_atomic(&path, &json) {
        eprintln!("miner: couldn't keep the badge channels: {e}");
    }
}
