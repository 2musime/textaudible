//! TextAudible backend.
//!
//! Offline text-to-speech. The application makes no outbound network connection
//! (C1) and writes user text only to files the user explicitly asked for (C5).

pub mod audio;
pub mod batch;
pub mod cache;
pub mod commands;
pub mod engine;
pub mod error;
pub mod estimate;
pub mod fsx;
pub mod guards;
pub mod lexicon;
pub mod log;
pub mod migrate;
pub mod normalize;
#[cfg(windows)]
pub mod onnxruntime;
pub mod pipeline;
pub mod plan;
pub mod profile;
pub mod script;
pub mod segment;
pub mod settings;
pub mod state;

use state::AppState;
use tauri::Manager;

/// Start the desktop application.
pub fn run() {
    // Before anything can reach G2P. See guards for why this is not optional.
    guards::apply_all();

    let state = AppState::default();

    let result = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(state.clone())
        .invoke_handler(tauri::generate_handler![
            commands::engine_status,
            commands::preview_line,
            commands::cancel_preview,
            commands::voice_sample,
            commands::restart_engine,
            commands::lexicon_list,
            commands::lexicon_set,
            commands::lexicon_remove,
            commands::preview_pronunciation,
            commands::estimate_script,
            commands::render_script,
            commands::cancel_render,
            commands::output_audio,
            commands::list_recordings,
            commands::read_recording,
            commands::settings_get,
            commands::settings_set,
            commands::settings_reset,
            commands::performance_info,
            commands::reset_measured_speed,
            commands::about_info,
            commands::diagnostics,
            commands::read_script,
            commands::save_script,
            commands::remember_script,
            commands::remembered_script,
            commands::forget_script,
        ])
        .setup(move |app| {
            let handle = app.handle().clone();
            let state = state.clone();
            // Load off the UI thread so the window paints immediately (C3).
            // The lexicon lives beside the app's other settings, not with the
            // models: it is the user's data, and survives reinstalling weights.
            if let Ok(dir) = handle.path().app_data_dir() {
                let moved = migrate::adopt_old_data_dir(&dir);
                if let Err(e) =
                    tauri::async_runtime::block_on(state.init_lexicon(dir.join("lexicon.json")))
                {
                    eprintln!("pronunciation list: {e}");
                }
                tauri::async_runtime::block_on(
                    state.init_performance(dir.join("performance.json")),
                );
                tauri::async_runtime::block_on(state.init_settings(dir.join("settings.json")));
                log::init(&dir.join("logs"));
                if moved {
                    log::event("data_dir_migrated", &[]);
                }
                let p = state.profile();
                log::event(
                    "started",
                    &[
                        ("engines", p.engines as f64),
                        ("threads", p.options.intra_threads.unwrap_or(0) as f64),
                        ("cpus", profile::machine().cpus as f64),
                    ],
                );
            }

            #[cfg(windows)]
            if let Ok(dir) = handle.path().resource_dir() {
                onnxruntime::set_library_path(onnxruntime::bundled_dll(&dir));
            }

            tauri::async_runtime::spawn(async move {
                let (model, voices) = resolve_model_paths(&handle);
                state.load(model, voices).await;
            });
            Ok(())
        })
        .run(tauri::generate_context!());

    // No expect() here: launching is a user action, and a panic would surface
    // as a silent crash with no explanation (NFR-2.5).
    if let Err(e) = result {
        eprintln!("TextAudible could not start: {e}");
        eprintln!("This usually means the window system is unavailable.");
        std::process::exit(1);
    }
}

/// Where the weights live.
///
/// Bundled resources win in a packaged build; in development we fall back to
/// the workspace layout that `scripts/fetch-models.sh` creates.
fn resolve_model_paths(app: &tauri::AppHandle) -> (std::path::PathBuf, std::path::PathBuf) {
    if let Ok(dir) = app.path().resource_dir() {
        let model = dir.join("models").join("model.onnx");
        let voices = dir.join("voices");
        if model.exists() && voices.is_dir() {
            return (model, voices);
        }
    }
    (engine::default_model_path(), engine::default_voices_dir())
}
