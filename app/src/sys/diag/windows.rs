//! The Windows side of `diag` (L158): nothing; WebView2 reports its own start-up errors.

pub fn asked() -> bool {
    false
}

pub fn run() {}

pub fn log_start() {}

pub fn start_failed(_what: &str) {}

pub fn already_running() -> bool {
    false
}

pub fn watch_first_load() {}

pub fn first_load_done() {}
