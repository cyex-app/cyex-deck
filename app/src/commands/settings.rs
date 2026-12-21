//! Settings commands (2.8, 2.9, X6, V1041-02).

use std::collections::BTreeMap;
use std::fs;

use cyex_settings::chatterino::ImportReport;
use cyex_settings::schema::{Commands, Highlights};
use cyex_settings::{BackupStatus, Bundle, Clock, Partition, SystemClock, suggested_file_name};
use serde_json::Value;
use tauri::{AppHandle, State};
use tauri_plugin_dialog::DialogExt;
use time::Date;
use time::macros::format_description;

use crate::auth;
use crate::settings::{Imported, Settings};
use crate::tabs::import as chatterino;

use super::CmdResult;

const UI_DATE: &[time::format_description::BorrowedFormatItem<'static>] =
    format_description!("[year]/[month]/[day]");
const FILE_FILTER: (&str, &[&str]) = ("cyex settings", &["json"]);
/// V1041-02 `window-layout.json` and the 9 backups Chatterino keeps next to it.
const LAYOUT_FILTER: (&str, &[&str]) = (
    "Chatterino layout",
    &["json", "bkp-1", "bkp-2", "bkp-3", "bkp-4", "bkp-5", "bkp-6", "bkp-7", "bkp-8", "bkp-9"],
);

#[tauri::command]
pub fn settings_all(settings: State<Settings>) -> BTreeMap<Partition, Value> {
    settings.with(|s| s.all().clone())
}

#[tauri::command]
pub fn settings_patch(
    app: AppHandle,
    settings: State<Settings>,
    partition: Partition,
    patch: Value,
) -> CmdResult<Value> {
    rust_owned(partition)?;
    tabs_by_ops(partition, &patch)?;
    settings.patch(&app, partition, &patch, true)
}

/// V105-11 The uploader's headers come from the credential store; writing them goes through
/// `settings_patch` (`headers`), which keeps them out of the settings files.
#[tauri::command]
pub fn uploader_headers(settings: State<Settings>) -> String {
    settings.uploader_headers()
}

/// V114-38 The Discord webhook link comes from the credential store, like the uploader's headers;
/// writing it goes through `settings_patch` (`discord.url`).
#[tauri::command]
pub fn discord_webhook(settings: State<Settings>) -> String {
    settings.discord_webhook()
}

/// V105-12 The settings page was left: empty rules go. Returns the partitions it looks at.
#[tauri::command]
pub fn settings_prune_blank(app: AppHandle, settings: State<Settings>) -> CmdResult<BTreeMap<Partition, Value>> {
    settings.update::<Highlights>(&app, Partition::Highlights, Highlights::prune_blank)?;
    settings.update::<Commands>(&app, Partition::Commands, Commands::prune_blank)?;
    Ok(settings.with(|s| {
        [Partition::Highlights, Partition::Commands]
            .into_iter()
            .map(|p| (p, s.get(p).clone()))
            .collect()
    }))
}

#[tauri::command]
pub fn settings_reset(app: AppHandle, settings: State<Settings>, partition: Partition) -> CmdResult<Value> {
    rust_owned(partition)?;
    Ok(settings.reset(&app, partition))
}

/// The accounts list points at stored tokens, so only the account manager changes it.
fn rust_owned(partition: Partition) -> CmdResult<()> {
    if partition == Partition::Accounts {
        return Err("Accounts are changed in the account manager.".into());
    }
    Ok(())
}

/// L150 Tabs and groups change only through `tabs_apply`, so no page (one still loading after
/// a renderer crash, say) can write a whole list, empty or stale, over the saved one.
fn tabs_by_ops(partition: Partition, patch: &Value) -> CmdResult<()> {
    let lists = patch.as_object().is_none_or(|o| o.contains_key("tabs") || o.contains_key("groups"));
    if partition == Partition::Tabs && lists {
        return Err("Tabs are changed through tab edits.".into());
    }
    Ok(())
}

/// Opens a save dialog. Returns false if the user cancelled.
#[tauri::command]
pub async fn settings_export_file(
    app: AppHandle,
    settings: State<'_, Settings>,
    partitions: Vec<Partition>,
) -> CmdResult<bool> {
    if partitions.is_empty() {
        return Err("Pick at least one section".into());
    }
    let bundle = settings.with(|s| s.export(&partitions));
    let name = suggested_file_name(&partitions, SystemClock.now());
    // V110-F85 The picker blocks: off the runtime's workers (as in `schedule_save_ics`).
    let asked = app.clone();
    let picked = tokio::task::spawn_blocking(move || {
        asked
            .dialog()
            .file()
            .set_title("Export settings")
            .set_file_name(name)
            .add_filter(FILE_FILTER.0, FILE_FILTER.1)
            .blocking_save_file()
    })
    .await
    .map_err(|e| e.to_string())?;
    let Some(target) = picked else {
        return Ok(false);
    };
    let path = target.into_path().map_err(|e| e.to_string())?;
    fs::write(path, bundle.to_json()).map_err(|e| e.to_string())?;
    Ok(true)
}

/// Opens a file picker and reads the file. `None` = cancelled.
async fn pick_bundle(app: &AppHandle) -> CmdResult<Option<Bundle>> {
    // V110-F85 The picker blocks: off the runtime's workers.
    let asked = app.clone();
    let picked = tokio::task::spawn_blocking(move || {
        asked
            .dialog()
            .file()
            .set_title("Import settings")
            .add_filter(FILE_FILTER.0, FILE_FILTER.1)
            .blocking_pick_file()
    })
    .await
    .map_err(|e| e.to_string())?;
    let Some(source) = picked else {
        return Ok(None);
    };
    let path = source.into_path().map_err(|e| e.to_string())?;
    // V107-M0 Check the size before reading it all in.
    let size = fs::metadata(&path).map_err(|e| e.to_string())?.len();
    if size > cyex_settings::MAX_IMPORT_BYTES as u64 {
        return Err(cyex_settings::Error::TooBig.to_string());
    }
    let text = fs::read_to_string(path).map_err(|e| e.to_string())?;
    Bundle::from_json(&text).map(Some).map_err(|e| e.to_string())
}

/// Opens a file picker and imports the file. Empty result = cancelled.
#[tauri::command]
pub async fn settings_import_file(app: AppHandle, settings: State<'_, Settings>) -> CmdResult<Imported> {
    match pick_bundle(&app).await? {
        Some(bundle) => settings.import(&app, bundle),
        None => Ok(Imported::default()),
    }
}

/// V110-A-idea The import review, file: picks a file and tells what it brings; nothing changes
/// until `settings_import_apply`. `None` = cancelled.
#[tauri::command]
pub async fn settings_import_peek_file(
    app: AppHandle,
    settings: State<'_, Settings>,
) -> CmdResult<Option<cyex_settings::Review>> {
    Ok(pick_bundle(&app).await?.map(|bundle| settings.hold_import(bundle)))
}

/// V110-A-idea The import review, share code.
#[tauri::command]
pub fn settings_import_peek_code(settings: State<Settings>, code: String) -> CmdResult<cyex_settings::Review> {
    let bundle = Bundle::from_share_code(&code).map_err(|e| e.to_string())?;
    Ok(settings.hold_import(bundle))
}

/// V110-A-idea Apply in the review.
#[tauri::command]
pub fn settings_import_apply(app: AppHandle, settings: State<Settings>) -> CmdResult<Imported> {
    settings.apply_held_import(&app)
}

/// V110-A-idea Cancel in the review.
#[tauri::command]
pub fn settings_import_cancel(settings: State<Settings>) {
    settings.drop_held_import();
}

/// V1041-02 Picks a Chatterino layout and looks its channels up. `None` = cancelled.
#[tauri::command]
pub async fn settings_chatterino_preview(app: AppHandle) -> CmdResult<Option<ImportReport>> {
    // C1 Test builds: a layout file named in the environment instead of the picker,
    // looked up without an account.
    #[cfg(feature = "mocks")]
    if let Ok(path) = std::env::var("CYEX_CHATTERINO_LAYOUT") {
        let path = std::path::Path::new(&path);
        // V107-R20 Signed in: the picker's own path (Helix, joined as the default account).
        if chatterino::account(&app).is_ok() {
            return chatterino::preview(&app, path).await.map(Some);
        }
        return chatterino::preview_public(&app, path).await.map(Some);
    }
    // Said before the picker opens, not after.
    chatterino::account(&app)?;
    // V110-F85 The picker blocks: off the runtime's workers.
    let (asked, start) = (app.clone(), chatterino::folder(&app));
    let picked = tokio::task::spawn_blocking(move || {
        let mut dialog = asked
            .dialog()
            .file()
            .set_title("Import from Chatterino")
            .add_filter(LAYOUT_FILTER.0, LAYOUT_FILTER.1)
            .add_filter("All files", &["*"]);
        if let Some(dir) = start {
            dialog = dialog.set_directory(dir);
        }
        dialog.blocking_pick_file()
    })
    .await
    .map_err(|e| e.to_string())?;
    let Some(source) = picked else {
        return Ok(None);
    };
    let path = source.into_path().map_err(|e| e.to_string())?;
    chatterino::preview(&app, &path).await.map(Some)
}

/// V1041-02 Adds the previewed tabs: chat only, or chat and the stream (`player`).
#[tauri::command]
pub fn settings_chatterino_import(app: AppHandle, player: bool) -> CmdResult<ImportReport> {
    chatterino::confirm(&app, player)
}

#[tauri::command]
pub fn settings_share_code(settings: State<Settings>, partitions: Vec<Partition>) -> CmdResult<String> {
    if partitions.is_empty() {
        return Err("Pick at least one section".into());
    }
    Ok(settings.with(|s| s.export(&partitions).to_share_code()))
}

#[tauri::command]
pub fn settings_import_code(
    app: AppHandle,
    settings: State<Settings>,
    code: String,
) -> CmdResult<Imported> {
    let bundle = Bundle::from_share_code(&code).map_err(|e| e.to_string())?;
    settings.import(&app, bundle)
}

/// Backup dates as `yyyy/mm/dd`, newest first, then the `before-restore-…` snapshots.
#[tauri::command]
pub fn settings_backups(settings: State<Settings>) -> CmdResult<Vec<String>> {
    let dates = settings.with(|s| s.backups()).map_err(|e| e.to_string())?;
    let snaps = settings.with(|s| s.snapshots()).map_err(|e| e.to_string())?;
    let versions = settings.with(|s| s.version_snapshots()).map_err(|e| e.to_string())?;
    Ok(dates
        .into_iter()
        .map(|d| d.format(UI_DATE).expect("date formats"))
        .chain(snaps)
        .chain(versions)
        .collect())
}

/// V1052-03 Writes the current settings to a `before-restore-…` folder (no secrets, last 3 kept).
#[tauri::command]
pub fn settings_snapshot_now(settings: State<Settings>) -> CmdResult<Option<String>> {
    settings.snapshot_now()
}

/// V110-U55 The Backups line: the last daily copy (seconds since 1970) and the open failure.
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupLine {
    last_ok: Option<i64>,
    error: Option<String>,
}

impl From<BackupStatus> for BackupLine {
    fn from(s: BackupStatus) -> Self {
        Self { last_ok: s.last_ok, error: s.error }
    }
}

#[tauri::command]
pub fn settings_backup_status(settings: State<Settings>) -> BackupLine {
    settings.backup_status().into()
}

/// V110-U55 "Back up now": today's copy without the hour's wait.
#[tauri::command]
pub fn settings_backup_now(settings: State<Settings>) -> CmdResult<BackupLine> {
    settings.backup_now().map(Into::into)
}

#[tauri::command]
pub fn settings_restore_backup(
    app: AppHandle,
    settings: State<Settings>,
    date: String,
) -> CmdResult<Vec<Partition>> {
    let restored = if date.starts_with("before-") {
        settings.restore_snapshot(&app, &date)?
    } else {
        let date = Date::parse(&date, UI_DATE).map_err(|_| format!("\"{date}\" isn’t a backup date"))?;
        settings.restore_backup(&app, date)?
    };
    if restored.contains(&Partition::Accounts) {
        auth::reload(&app);
    }
    Ok(restored)
}

/// V110-A44 The files a start set aside as broken (name, section, date, size), newest first.
#[tauri::command]
pub fn settings_broken_files(settings: State<Settings>) -> Vec<cyex_settings::BrokenFile> {
    settings.broken_files()
}

/// V110-A44 Restores one of them by its listed name, never a path.
#[tauri::command]
pub fn settings_restore_broken(app: AppHandle, settings: State<Settings>, name: String) -> CmdResult<Partition> {
    settings.restore_broken(&app, &name)
}

/// V110-N6 Which settings files could be read again after a locked start, and which still can't.
#[derive(serde::Serialize)]
pub struct RetryResult {
    pub recovered: Vec<Partition>,
    pub blocked: Vec<Partition>,
}

/// V110-N6 Retry for files that couldn't be opened at start.
#[tauri::command]
pub fn settings_retry_blocked(app: AppHandle, settings: State<Settings>) -> RetryResult {
    let (recovered, blocked) = settings.retry_blocked(&app);
    RetryResult { recovered, blocked }
}

#[tauri::command]
pub fn settings_open_folder(app: AppHandle, settings: State<Settings>) -> CmdResult<()> {
    let dir = settings.with(|s| s.dir().to_path_buf());
    crate::paths::open_folder(&app, &dir)
}

/// Partitions reset at startup because their file was unreadable, and (V107-N10a) those that
/// came back from a backup. Returned once.
#[tauri::command]
pub fn settings_take_load_report(settings: State<Settings>) -> crate::settings::LoadNotice {
    settings.take_load_report()
}

#[cfg(test)]
mod l150_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn l150_tab_lists_only_change_through_tab_edits() {
        assert!(tabs_by_ops(Partition::Tabs, &json!({ "tabs": [] })).is_err());
        assert!(tabs_by_ops(Partition::Tabs, &json!({ "groups": [] })).is_err());
        assert!(tabs_by_ops(Partition::Tabs, &Value::Null).is_err(), "a whole-partition null");
        assert!(tabs_by_ops(Partition::Tabs, &json!({ "other": 1 })).is_ok());
        assert!(tabs_by_ops(Partition::Chat, &json!({ "tabs": [] })).is_ok());
    }
}
