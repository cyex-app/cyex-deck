//! The Linux side of `corners` (L10): the compositor draws window corners and there is no
//! call to ask for them, so this does nothing.

pub fn small_corners(_window: &tauri::WebviewWindow) {}
