//! cyex deck: Tauri shell. Commands live in `commands/`, window handling in `windows/`.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

// V117-02 `println!` and `eprintln!` that never panic when the stream is closed (a launcher
// that went away): they shadow std's for the whole crate. See `cyex_core::stdio`.
#[allow(unused_macros)]
macro_rules! eprintln {
    () => { ::cyex_core::stdio::err_line(format_args!("")) };
    ($($t:tt)*) => { ::cyex_core::stdio::err_line(format_args!($($t)*)) };
}
#[allow(unused_macros)]
macro_rules! println {
    () => { ::cyex_core::stdio::out_line(format_args!("")) };
    ($($t:tt)*) => { ::cyex_core::stdio::out_line(format_args!($($t)*)) };
}

mod alerts;
mod auth;
mod bell;
mod bell_dates;
mod browse;
mod busy;
// captions
mod captions;
mod badges;
mod cards;
mod chat;
mod clips;
mod commands;
mod cosmetics;
mod connections;
mod crash;
mod cyex;
mod cyextv;
mod dashboard;
mod debug_report;
mod discord;
mod discord_activity;
mod emotes;
mod feeds;
mod helix_busy;
mod hermes;
mod hotkeys;
mod icons;
mod keyring_note;
mod leftovers;
mod miner;
#[cfg(feature = "mocks")]
mod mock_url;
mod moderation;
mod needs;
mod paths;
#[cfg(feature = "mocks")]
mod perf_probe;
mod platform;
mod player;
mod plugins;
mod profile;
mod profile_images;
mod scheme;
mod settings;
mod sound;
mod stats;
mod streamer;
mod streammanager;
mod subs;
mod sys;
mod tabs;
#[cfg(feature = "mocks")]
mod test_bridge;
mod theme;
mod theme_share;
mod toasts;
mod tray;
mod update;
mod upload;
mod whispers;
mod windows;

use tauri::RunEvent;

/// V107-R2 Test builds count the heap for soak runs (`perf_probe`).
#[cfg(feature = "mocks")]
#[global_allocator]
static HEAP: sys::heap::Counting = sys::heap::Counting;

/// V115-P5 Async workers. Tokio's default is one per core (16 here), and the app's timers wake them
/// all through the day; the work is network waits and short locks. Blocking calls go to
/// `spawn_blocking`, which keeps its own default pool.
const WORKERS: usize = 4;

/// V115-P5 Set before the builder exists: nothing may have touched Tauri's runtime yet.
fn runtime() {
    match tokio::runtime::Builder::new_multi_thread().worker_threads(WORKERS).enable_all().build() {
        Ok(rt) => {
            // Lives as long as the app; never dropped (a drop would wait for blocking work).
            let rt: &'static tokio::runtime::Runtime = Box::leak(Box::new(rt));
            tauri::async_runtime::set(rt.handle().clone());
        }
        // Tauri then builds its default one on first use.
        Err(e) => eprintln!("async runtime: {e}"),
    }
}

fn main() {
    // V118-17 Linux: the plugin scan run of `scan_ahead` below. Everything is set for it already.
    if sys::media::scanned() {
        return;
    }
    // V119-02 Linux: `--version`, before anything is set or opened.
    if sys::diag::version_asked() {
        println!("cyex deck {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    // V118-15 First of all: programs the app starts get the user's environment, not ours.
    sys::child_env::remember();
    // L45 Before any thread: the web processes inherit the name their audio shows in the mixer.
    sys::audio::name_streams();
    // L167 And their way to the sound server: a link the app can cut while it doesn't answer.
    sys::audio::route_streams();
    // L81 Same reason: the web processes inherit the GStreamer decoder ranks.
    sys::media::tune_decoders();
    // L123 And whether WebKit draws through its DMABUF renderer (off without a GPU). L137 The
    // NVIDIA driver's workarounds.
    sys::render::tune_renderer();
    // V119-09 Linux: and how many pools their memory is kept in.
    sys::arenas::limit();
    // L143 And the open-files limit.
    sys::limits::raise_open_files();
    // L158 Linux: `--diagnose` prints what playback and start-up depend on, then quits (after
    // the switches above, so it shows them); otherwise one start-log line, and a failed start
    // says why. Windows: nothing.
    if sys::diag::asked() {
        sys::diag::run();
        return;
    }
    // V116-42 `--report`: the debug report without the app, for when it won't start (no start-log line).
    if debug_report::asked() {
        std::process::exit(debug_report::cli());
    }
    // V118-17 Linux: GStreamer's plugin scan beside the start, not in the page at its first video.
    sys::media::scan_ahead();
    sys::diag::log_start();
    // V111-25 A mocks build never runs on the real settings: without a test data folder it
    // stops before it reads or writes anything (an agent's test run once started without one).
    #[cfg(feature = "mocks")]
    if std::env::var_os(paths::DATA_DIR_VAR).is_none_or(|v| v.is_empty()) {
        eprintln!("test build: set {} to a test data folder", paths::DATA_DIR_VAR);
        std::process::exit(2);
    }
    // L111 A test copy on Linux keeps its sign-ins under its own keyring name, per data folder.
    #[cfg(all(feature = "mocks", not(windows)))]
    if let Some(dir) = std::env::var_os(paths::DATA_DIR_VAR) {
        cyex_auth::secrets::use_service_name(cyex_auth::secrets::test_service_name(&dir.to_string_lossy()));
    }
    runtime();
    let builder = tauri::Builder::default();
    // Must be the first plugin: a second launch focuses the running app instead.
    // Mocks builds only: CYEX_MULTI with CYEX_DATA_DIR lets test copies run side by side.
    #[cfg(feature = "mocks")]
    let multi = std::env::var_os("CYEX_MULTI").is_some() && std::env::var_os(paths::DATA_DIR_VAR).is_some();
    #[cfg(not(feature = "mocks"))]
    let multi = false;
    // L158 The plugin ends this start without a word when one runs already (Linux): say so
    // first. L162 No session bus (Linux): no plugin, its setup can panic.
    let builder = if multi || !sys::diag::single_instance() {
        builder
    } else {
        builder.plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            windows::show_main(app);
        }))
    };
    // L134 Linux: every webview, the Twitch and sign-in windows included: no capture, no device list.
    #[cfg(not(windows))]
    let builder = builder.plugin(sys::webview::no_capture_plugin());
    let app = builder
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(hotkeys::plugin())
        .register_asynchronous_uri_scheme_protocol(player::SCHEME, player::handle)
        .register_uri_scheme_protocol(theme::SCHEME, theme::handle)
        .setup(|app| {
            let handle = app.handle();
            // T01 Which folders this run uses, then V102-02, before anything reads its files.
            let dirs = paths::init(handle);
            // V107-R12 Before anything else can panic.
            crash::install(&dirs.local);
            paths::migrate(handle);
            paths::remove_old_env(handle);
            settings::init(handle)?;
            // V118-81 After the settings are read: temp files a kill left behind, off this thread.
            leftovers::start(dirs.config.clone(), dirs.local.clone());
            // V116-42 Recording only when the user turned it on.
            debug_report::init(handle);
            sound::init(handle);
            sound::server::init(handle);
            theme::init(handle);
            streamer::init(handle);
            auth::init(handle)?;
            cyex::init(handle);
    cyextv::init(handle);
            hermes::init(handle);
            emotes::init(handle);
            cosmetics::init(handle);
            emotes::edit::init(handle);
            plugins::init(handle);
            helix_busy::init(handle);
            chat::init(handle);
            tabs::init(handle);
            commands::highlights::init(handle);
            player::init(handle);
            browse::init(handle);
            miner::init(handle);
            moderation::init(handle);
            streammanager::init(handle);
            whispers::init(handle);
            upload::init(handle);
            profile_images::init(handle);
            update::init(handle);
            theme_share::init(handle);
            bell::init(handle);
            feeds::init(handle);
            alerts::init(handle);
            badges::init(handle);
            // V115-ST2 State only, no IO.
            stats::init(handle);
            windows::init(handle)?;
            // V108-N21 Shut down or log off can end the app before RunEvent::Exit.
            let ends = handle.clone();
            sys::frame::on_session_end(move |ending| tabs::session_end(&ends, ending));
            // V1051-01 The streams' speaker choice is set when the main page loads (windows::on_page_load).
            tray::init(handle)?;
            hotkeys::init(handle);
            #[cfg(feature = "mocks")]
            perf_probe::init(handle);
            #[cfg(feature = "mocks")]
            chat::chat_mock::start(handle);
            #[cfg(feature = "mocks")]
            test_bridge::init(handle);
            Ok(())
        })
        .on_window_event(windows::on_window_event)
        .on_page_load(windows::on_page_load)
        .invoke_handler(commands::handler())
        .build(tauri::generate_context!());
    let app = match app {
        Ok(app) => app,
        Err(e) => {
            // L158 Linux: stderr, the start log and a box; Windows as before.
            sys::diag::start_failed(&e.to_string());
            if cfg!(windows) {
                panic!("cyex deck failed to start: {e}");
            }
            std::process::exit(1);
        }
    };
    sys::diag::watch_first_load();

    app.run(|app, event| {
        // V115-ST2 Windows send what they counted before the app quits.
        if let RunEvent::ExitRequested { code, api, .. } = &event
            && stats::hold_exit(app, *code)
        {
            api.prevent_exit();
        }
        if let RunEvent::Exit = event {
            settings::flush_now(app);
            stats::flush_now(app);
            chat::missed::flush(app);
            // V108-N21
            tabs::clean_exit(app);
        }
    });
}
