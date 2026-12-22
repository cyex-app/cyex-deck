//! The Linux side of `corners` (L10): the compositor draws window corners and there is no
//! call to ask for them, so this does nothing.

pub fn set_corners(_window: &tauri::WebviewWindow, _look: Option<cyex_settings::schema::Corners>) {}
