//! V115-ST13 Export: a save dialog, then one JSON file with everything kept (no avatars, no
//! settings, no message text).

use tauri::AppHandle;
use tauri_plugin_dialog::DialogExt;

const FILTER: (&str, &[&str]) = ("JSON", &["json"]);

/// False = cancelled.
pub async fn run(app: &AppHandle) -> Result<bool, String> {
    let today = cyex_stats::clock::local_day(super::now_ms(), &cyex_stats::clock::system_offset);
    let name = format!("cyex-deck-stats-{}.json", cyex_stats::clock::day_key(today));
    // The picker blocks: off the runtime's workers.
    let asked = app.clone();
    let picked = tauri::async_runtime::spawn_blocking(move || {
        asked.dialog().file().set_title("Export stats").set_file_name(name).add_filter(FILTER.0, FILTER.1).blocking_save_file()
    })
    .await
    .map_err(|_| "Couldn't open the dialog.".to_owned())?;
    let Some(target) = picked else {
        return Ok(false);
    };
    let path = target.into_path().map_err(|_| "Couldn't write the file.".to_owned())?;
    let logins = super::account_logins(app);
    let version = app.package_info().version.to_string();
    let doc = super::query(app, move |q| q.export(&version, &logins)).await.ok_or("Couldn't read the stats.")?;
    let bytes = serde_json::to_vec_pretty(&doc).map_err(|_| "Couldn't write the file.".to_owned())?;
    tauri::async_runtime::spawn_blocking(move || cyex_settings::write_atomic(&path, &bytes))
        .await
        .map_err(|_| "Couldn't write the file.".to_owned())?
        .map_err(|e| {
            eprintln!("stats: export: {e}");
            "Couldn't write the file.".to_owned()
        })?;
    Ok(true)
}
