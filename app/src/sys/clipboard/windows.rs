//! The Windows side of `clipboard` (L47): not used, the page's own clipboard call works.

pub fn read_text(_app: &tauri::AppHandle) -> Option<String> {
    None
}
