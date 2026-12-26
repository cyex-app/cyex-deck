//! OS calls that need `unsafe` (D28), one module per feature, each with `windows.rs` and
//! `linux.rs` behind the same public API (L1): which apps are running, for streamer mode
//! (U4, `process`), the web engine's low-memory mode and page calls (`webview`), and the
//! app's audio (V1051-01, `audio`), the window subclass (`frame`, V103-14, V106-01), the
//! taskbar flash (`flash`, V106-35), toasts (`notify`), the clipboard read (`clipboard`, L47),
//! Wayland global hotkeys (`shortcuts`, L43), the GStreamer decoders on Linux (`media`, L81),
//! WebKit's renderer on Linux (`render`, L123), whether the tray library loads (`indicator`,
//! L136), the open-files limit (`limits`, L143), `--diagnose` and the start log (`diag`, L158),
//! what programs we start inherit (`child_env`, V118-15), whether a downloaded one starts
//! (`trial`, V119-02).
//! The only module in the app allowed to use `unsafe`; every call is small and checked here. Callers never write `cfg`.
#![allow(unsafe_code)]

pub mod arenas;
pub mod audio;
pub mod browsers;
pub mod cache;
#[cfg_attr(windows, allow(dead_code))]
pub mod child_env;
pub mod clipboard;
pub mod corners;
pub mod devtools;
pub mod diag;
pub mod disk;
pub mod fatal;
pub mod flash;
pub mod frame;
#[cfg(feature = "mocks")]
pub mod heap;
pub mod indicator;
pub mod limits;
pub mod media;
pub mod notify;
pub mod paint;
pub mod process;
pub mod render;
pub mod shortcuts;
pub mod thumb;
#[cfg(target_os = "linux")]
pub mod trial;
pub mod usage;
#[cfg(any(target_os = "linux", test))]
#[cfg_attr(windows, allow(dead_code))]
pub mod webmem;
pub mod webview;
pub mod workarea;

pub use corners::set_corners;
pub use process::any_running;
#[cfg(windows)]
pub use process::webview_tree;
pub use webview::{allow_speaker_choice, clear_picture_cache, last_probe_reply, low_memory, on_page_close, probe, run_script, script_note};

use process::processes;
