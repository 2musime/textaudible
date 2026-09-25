//! Tauri command surface. Deliberately thin: it validates input, calls into the
//! engine, and converts typed errors into user-facing strings. No synthesis
//! logic lives here.
//!
//! The frontend holds no shell permission and no network permission
//! (NFR-3.7, C1); these commands are its only way to reach the backend.

use crate::batch::{self, BatchRequest, LineOutcome, LineSpec, Progress};
use crate::engine::KokoroEngine;
use crate::error::{AudioError, EngineError, UiError};
use crate::lexicon::Entry;
use crate::settings::{Loaded, Settings};
use crate::state::AppState;
use crate::{estimate, pipeline, plan};
use serde::Serialize;
use std::sync::Arc;
use tauri::{Emitter, State};

/// What the UI needs to render the engine's status without knowing about
/// Kokoro, models or file paths.
#[derive(Debug, Serialize)]
pub struct EngineStatus {
    pub ready: bool,
    pub voices: Vec<String>,
    /// Present only when the engine failed to load. Already user-facing
    /// (NFR-2.5): states what failed, why, and what to do.
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PreviewResult {
    /// 16-bit PCM WAV, ready for an <audio> element via a blob URL.
    /// Preview is ephemeral and never written to disk (FR-4.2, C5).
    pub wav: Vec<u8>,
    pub duration_secs: f32,
    pub elapsed_secs: f32,
}

#[tauri::command]
pub async fn engine_status(state: State<'_, AppState>) -> Result<EngineStatus, UiError> {
    Ok(state.status().await)
}

/// The engine, or the reason there is none.
async fn engine_or_reason(state: &AppState) -> Result<Arc<KokoroEngine>, UiError> {
    state
        .engine()
        .await
        .ok_or_else(|| match state.load_error() {
            Some(e) => UiError::new("engine_unavailable", &e),
            None => EngineError::NotReady.into(),
        })
}

/// Shared by line preview and pronunciation audition: bounded length, bounded
/// time, cancellable, and segmented so long text cannot reach the upstream
/// phoneme crash.
async fn preview(
    state: &AppState,
    spoken: &str,
    voice: &str,
    speed: f32,
) -> Result<PreviewResult, UiError> {
    pipeline::check_preview_length(spoken, voice, speed)?;
    let engine = engine_or_reason(state).await?;
    let cancel = state.begin_preview().await;

    let started = std::time::Instant::now();
    let audio = pipeline::speak(&engine, spoken, voice, speed, &cancel, |t| {
        pipeline::timeout_for(t, speed)
    })
    .await?;
    let elapsed = started.elapsed().as_secs_f32();

    let wav = crate::audio::encode_wav(&audio)?;
    Ok(PreviewResult {
        wav,
        duration_secs: audio.duration_secs(),
        elapsed_secs: elapsed,
    })
}

/// Synthesise one line for immediate listening.
///
/// Returns audio in memory. Nothing is written to disk, so the user has no file
/// to manage and their text never lands anywhere they did not ask for.
#[tauri::command]
pub async fn preview_line(
    state: State<'_, AppState>,
    text: String,
    voice: String,
    speed: f32,
) -> Result<PreviewResult, UiError> {
    if text.trim().is_empty() {
        return Err(UiError::new(
            "nothing_to_preview",
            "Nothing to preview.\nType a line first.",
        ));
    }
    // Guard rails matching the UI slider, so a malformed call cannot produce
    // an unbounded render.
    let speed = speed.clamp(0.5, 2.0);

    // Lexicon first, so a user override wins over any built-in rule; the
    // engine then applies normalisation (FR-1.5).
    let spoken = state.apply_lexicon(&text).await;
    preview(&state, &spoken, &voice, speed).await
}

/// What every voice sample says: short, ordinary, and with a few sounds that
/// tell voices apart.
const VOICE_SAMPLE_TEXT: &str = "Hello. This is how I sound when I read your script aloud.";

/// A short sample of a voice, for choosing one. Made on first request and
/// kept in memory, so the second listen is instant; never written to disk.
#[tauri::command]
pub async fn voice_sample(
    state: State<'_, AppState>,
    voice: String,
) -> Result<PreviewResult, UiError> {
    if let Some(hit) = state.voice_sample(&voice) {
        return Ok(hit);
    }
    let r = preview(&state, VOICE_SAMPLE_TEXT, &voice, 1.0).await?;
    state.store_voice_sample(&voice, r.clone());
    Ok(r)
}

/// FR-2.7: stop a preview. Takes effect between segments; the UI stops waiting
/// at once and discards anything that arrives late.
#[tauri::command]
pub async fn cancel_preview(state: State<'_, AppState>) -> Result<(), UiError> {
    state.cancel_preview().await;
    Ok(())
}

/// Replace every engine with a freshly loaded one. Offered after a timeout or
/// crash, when an engine may still be busy with work nobody is waiting for.
#[tauri::command]
pub async fn restart_engine(state: State<'_, AppState>) -> Result<(), UiError> {
    let state = state.inner().clone();
    // Loading takes about a second; the UI polls status rather than waiting.
    tauri::async_runtime::spawn(async move { state.restart().await });
    Ok(())
}

// --- Pronunciation lexicon (FR-1.7, FR-1.8) ---

#[tauri::command]
pub async fn lexicon_list(state: State<'_, AppState>) -> Result<Vec<Entry>, UiError> {
    Ok(state.lexicon_entries().await)
}

#[tauri::command]
pub async fn lexicon_set(
    state: State<'_, AppState>,
    word: String,
    respelling: String,
) -> Result<Vec<Entry>, UiError> {
    state
        .set_lexicon_entry(&word, &respelling)
        .await
        .map_err(|e| UiError::new("lexicon", &e))?;
    Ok(state.lexicon_entries().await)
}

#[tauri::command]
pub async fn lexicon_remove(
    state: State<'_, AppState>,
    word: String,
) -> Result<Vec<Entry>, UiError> {
    state
        .remove_lexicon_entry(&word)
        .await
        .map_err(|e| UiError::new("lexicon", &e))?;
    Ok(state.lexicon_entries().await)
}

/// FR-1.8: hear a respelling before committing it.
///
/// Needed because a first attempt often misses — "Kah ne man" still
/// letter-spells "Kah" — and the only way to tell is to listen.
#[tauri::command]
pub async fn preview_pronunciation(
    state: State<'_, AppState>,
    respelling: String,
    voice: String,
) -> Result<PreviewResult, UiError> {
    if respelling.trim().is_empty() {
        return Err(UiError::new(
            "nothing_to_preview",
            "Nothing to listen to.\nType how the word should sound first.",
        ));
    }
    // Deliberately bypasses the lexicon: we are auditioning the replacement
    // itself, not the word it stands in for.
    preview(&state, &respelling, &voice, 1.0).await
}

// --- Batch rendering (FR-2.4 to FR-2.7, FR-4.5 to FR-4.9) ---

/// Progress events are pushed to the frontend under this name. The UI listens
/// rather than polling, so a long render never blocks the interface (NFR-2.1).
pub const RENDER_PROGRESS: &str = "render:progress";

/// Longest output a render may produce. Past this the wait runs to many
/// minutes on the target machine, and a script that long belongs in parts.
pub const MAX_OUTPUT_SECS: f32 = 30.0 * 60.0;

/// What the UI shows before a render: how long the speech will be, where the
/// limit will cut, and how long making it will take here.
#[derive(Debug, Serialize)]
pub struct ScriptEstimate {
    pub full_secs: f32,
    pub output_secs: f32,
    pub line_secs: Vec<f32>,
    pub cut: Option<plan::Cut>,
    pub wait_secs_low: f32,
    pub wait_secs_high: f32,
}

fn check_limit(limit_secs: Option<f32>) -> Result<(), UiError> {
    match limit_secs {
        Some(l) if !(l > 0.0 && l <= MAX_OUTPUT_SECS) => Err(UiError::new(
            "bad_limit",
            "That length limit is not available.\nChoose 1, 3 or 5 minutes, or the full text.",
        )),
        _ => Ok(()),
    }
}

/// FR-4.13: estimate before rendering. Cheap enough to run as the user types:
/// no synthesis, and G2P counts are remembered per sentence (estimate.rs).
#[tauri::command]
pub async fn estimate_script(
    state: State<'_, AppState>,
    lines: Vec<LineSpec>,
    voice: String,
    limit_secs: Option<f32>,
) -> Result<ScriptEstimate, UiError> {
    check_limit(limit_secs)?;
    let lexicon = state.lexicon_snapshot().await;
    let rtf = state.render_rtf();
    let survey = tauri::async_runtime::spawn_blocking(move || {
        plan::survey(
            &lines,
            limit_secs,
            |t| lexicon.apply(t),
            |t, speed| estimate::sentence_secs(t, &voice, speed),
            |chars, speed| estimate::line_overhead_secs(chars, &voice, speed),
        )
    })
    .await
    .map_err(|e| {
        UiError::new(
            "estimate_failed",
            &format!("Could not estimate this script.\nDetails: {e}"),
        )
    })?;

    // The render covers a little past the limit so the real cut can land on
    // any sentence near it; the wait reflects that.
    let rendered = limit_secs.map_or(survey.full_secs, |l| {
        survey.full_secs.min(l * (1.0 + plan::OVERSHOOT))
    });
    let wait = rendered * rtf;
    Ok(ScriptEstimate {
        full_secs: survey.full_secs,
        output_secs: survey.output_secs,
        line_secs: survey.line_secs,
        cut: survey.cut,
        wait_secs_low: wait * 0.8,
        wait_secs_high: wait * 1.25,
    })
}

// Each argument is a field the frontend sends by name; grouping them would
// only move the list into a struct.
#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub async fn render_script(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    lines: Vec<LineSpec>,
    voice: String,
    export_dir: String,
    overwrite: bool,
    limit_secs: Option<f32>,
    single_file: bool,
) -> Result<Vec<LineOutcome>, UiError> {
    check_limit(limit_secs)?;
    if lines.iter().all(|l| l.text.trim().is_empty()) {
        return Err(UiError::new(
            "nothing_to_render",
            "There is nothing to render.\nAdd some lines first.",
        ));
    }

    let dir = std::path::PathBuf::from(&export_dir);
    if !dir.is_dir() {
        return Err(AudioError::ExportDirMissing { path: dir }.into());
    }

    let single_path = if single_file {
        let first = lines
            .iter()
            .map(|l| l.text.trim())
            .find(|t| !t.is_empty())
            .unwrap_or("script");
        let name = crate::audio::script_filename(first);
        let path = crate::audio::resolve_export_path(&dir, &name)?;
        if path.exists() && !overwrite {
            return Err(AudioError::WouldOverwrite { path }.into());
        }
        Some(path)
    } else {
        None
    };

    let engines = state.render_pool().await;
    if engines.is_empty() {
        return Err(engine_or_reason(&state)
            .await
            .err()
            .unwrap_or_else(|| EngineError::NotReady.into()));
    }

    // Snapshot the lexicon once: a render must be internally consistent even if
    // the user edits a pronunciation while it runs.
    let lexicon = state.lexicon_snapshot().await;

    if limit_secs.is_none() {
        let full = plan::survey(
            &lines,
            None,
            |t| lexicon.apply(t),
            |t, speed| estimate::sentence_secs(t, &voice, speed),
            |chars, speed| estimate::line_overhead_secs(chars, &voice, speed),
        )
        .full_secs;
        if full > MAX_OUTPUT_SECS {
            return Err(UiError::new(
                "too_long",
                &format!(
                    "This script would run about {} minutes, longer than one render can make.\n\
                     Choose a length limit, or split the script into parts of 30 minutes or less.",
                    (full / 60.0).round() as u32
                ),
            ));
        }
    }

    let cancel = state.begin_render().await;
    let cache = state.cache();
    let started = std::time::Instant::now();
    let synthesized = Arc::new(std::sync::Mutex::new(0.0f32));
    let seen = Arc::clone(&synthesized);
    let written_file = Arc::new(std::sync::Mutex::new(None::<String>));
    let seen_file = Arc::clone(&written_file);

    let outcomes = batch::render(
        BatchRequest {
            lines,
            voice,
            export_dir: dir,
            overwrite,
            limit_secs,
            single_file: single_path,
        },
        engines,
        cache,
        cancel,
        move |text: &str| lexicon.apply(text),
        move |p: Progress| {
            if let Progress::Finished {
                synthesized_secs,
                file,
                ..
            } = &p
            {
                if let Ok(mut s) = seen.lock() {
                    *s = *synthesized_secs;
                }
                if let Ok(mut f) = seen_file.lock() {
                    f.clone_from(file);
                }
            }
            // A dropped event must not abort the render; the summary still
            // arrives through the command's return value.
            let _ = app.emit(RENDER_PROGRESS, &p);
        },
    )
    .await;

    let synthesized = synthesized.lock().map(|s| *s).unwrap_or(0.0);
    let wall = started.elapsed().as_secs_f32();
    crate::log::event(
        "render_finished",
        &[
            ("lines", outcomes.len() as f64),
            (
                "failed",
                outcomes
                    .iter()
                    .filter(|o| matches!(o, LineOutcome::Failed { .. }))
                    .count() as f64,
            ),
            ("synthesized_secs", synthesized as f64),
            ("wall_secs", wall as f64),
        ],
    );
    let file = written_file.lock().ok().and_then(|f| f.clone());
    state
        .set_last_output(file.map(std::path::PathBuf::from))
        .await;
    state
        .record_render(started.elapsed().as_secs_f32(), synthesized)
        .await;

    state.end_render().await;
    Ok(outcomes)
}

/// The single file the last render wrote, as raw WAV bytes for the player.
///
/// Takes no path: the frontend can read back only the file the app itself just
/// wrote, never an arbitrary one (NFR-3.4).
#[tauri::command]
pub async fn output_audio(state: State<'_, AppState>) -> Result<tauri::ipc::Response, UiError> {
    let path = state.last_output().await.ok_or_else(|| {
        UiError::new(
            "no_output",
            "There is no finished audio to play yet.\nMake the audio file first.",
        )
    })?;
    let bytes = std::fs::read(&path).map_err(|e| {
        UiError::new(
            "output_unreadable",
            &format!(
                "The finished file {} could not be read.\n\
                 It may have been moved or deleted. Make it again to hear it.\n\
                 Details: {e}",
                path.display()
            ),
        )
    })?;
    Ok(tauri::ipc::Response::new(bytes))
}

#[tauri::command]
pub async fn cancel_render(state: State<'_, AppState>) -> Result<(), UiError> {
    state.cancel_render().await;
    Ok(())
}

// --- Settings ---

/// Settings, plus what the UI should know about how they were loaded.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsView {
    pub settings: Settings,
    /// No settings file existed: first launch, or first after an upgrade.
    pub fresh: bool,
    /// Present when a damaged file was set aside. Already user facing.
    pub notice: Option<String>,
    pub data_dir: Option<String>,
}

#[tauri::command]
pub async fn settings_get(state: State<'_, AppState>) -> Result<SettingsView, UiError> {
    let (fresh, notice) = match state.take_settings_load().await {
        Some(Loaded::Fresh(_)) => (true, None),
        Some(Loaded::Recovered { set_aside, .. }) => (
            false,
            Some(format!(
                "Your settings file was damaged, so the defaults are in use. \
                 The old file was kept as {}.",
                set_aside.display()
            )),
        ),
        _ => (false, None),
    };
    Ok(SettingsView {
        settings: state.settings().await,
        fresh,
        notice,
        data_dir: state.data_dir().await.map(|d| d.display().to_string()),
    })
}

#[tauri::command]
pub async fn settings_set(
    state: State<'_, AppState>,
    settings: Settings,
) -> Result<Settings, UiError> {
    state
        .set_settings(settings)
        .await
        .map_err(|e| UiError::new("settings_not_saved", &e))
}

/// Everything back to defaults except the record of accepted terms, which
/// is not a preference.
#[tauri::command]
pub async fn settings_reset(state: State<'_, AppState>) -> Result<Settings, UiError> {
    let accepted = state.settings().await.accepted;
    state
        .set_settings(Settings {
            accepted,
            ..Settings::default()
        })
        .await
        .map_err(|e| UiError::new("settings_not_saved", &e))
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PerformanceInfo {
    pub engines: usize,
    /// `None` leaves the count to ONNX Runtime.
    pub threads_per_engine: Option<usize>,
    pub cpus: usize,
    pub ram_gb: Option<f64>,
    pub measured_rtf: Option<f32>,
    pub default_rtf: f32,
}

#[tauri::command]
pub async fn performance_info(state: State<'_, AppState>) -> Result<PerformanceInfo, UiError> {
    let profile = state.profile();
    let machine = crate::profile::machine();
    Ok(PerformanceInfo {
        engines: profile.engines,
        threads_per_engine: profile.options.intra_threads,
        cpus: machine.cpus,
        ram_gb: machine.ram_gb,
        measured_rtf: state.measured_rtf(),
        default_rtf: estimate::DEFAULT_RENDER_RTF,
    })
}

#[tauri::command]
pub async fn reset_measured_speed(state: State<'_, AppState>) -> Result<(), UiError> {
    state.reset_render_rtf().await;
    Ok(())
}

// --- About (NFR-6.5) ---

/// Versions of what is running, for the About page and bug reports.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AboutInfo {
    pub app_version: &'static str,
    pub engine: &'static str,
    pub model: &'static str,
    pub pronunciation: &'static str,
    pub platform: String,
}

fn about() -> AboutInfo {
    AboutInfo {
        app_version: env!("CARGO_PKG_VERSION"),
        engine: "kokoro-en 0.1.5, patched (SRS R-13)",
        model: "Kokoro-82M v1.0, fp32 ONNX, CPU only",
        pronunciation: "Misaki and CMUdict, with your pronunciation list",
        platform: format!("{} {}", std::env::consts::OS, std::env::consts::ARCH),
    }
}

#[tauri::command]
pub async fn about_info() -> Result<AboutInfo, UiError> {
    Ok(about())
}

/// A plain-text report to paste into a support request.
///
/// Contains no script text, no pronunciation entries and no file paths, which
/// can carry a user name. Only versions, machine size and choices.
#[tauri::command]
pub async fn diagnostics(state: State<'_, AppState>) -> Result<String, UiError> {
    let a = about();
    let p = state.profile();
    let m = crate::profile::machine();
    let s = state.settings().await;
    let status = state.status().await;
    let lines = [
        format!("Textaudible {}", a.app_version),
        format!("Platform: {}", a.platform),
        format!("Engine: {}", a.engine),
        format!("Model: {}", a.model),
        format!("Voice engine ready: {}", status.ready),
        format!("Voices installed: {}", status.voices.len()),
        format!("Logical cores: {}", m.cpus),
        format!(
            "Memory: {}",
            m.ram_gb.map_or("unknown".into(), |g| format!("{g:.1} GB"))
        ),
        format!(
            "Engines: {}, threads each: {}",
            p.engines,
            p.options
                .intra_threads
                .map_or("automatic".into(), |t| t.to_string())
        ),
        format!(
            "Measured speed (RTF): {}",
            state
                .measured_rtf()
                .map_or("not measured".into(), |r| format!("{r:.2}"))
        ),
        format!(
            "Length: {}",
            s.limit_secs.map_or("full text".into(), |l| format!(
                "{} min",
                (l / 60.0).round()
            ))
        ),
        format!(
            "Output: {}",
            if s.single_file {
                "one file"
            } else {
                "file per line"
            }
        ),
        format!("Speed: {:.2}, gap: {} ms", s.speed, s.pause_ms),
        format!("Export folder chosen: {}", s.export_dir.is_some()),
    ];
    Ok(lines.join("\n"))
}

// --- Script files (C5: only where the user asked) ---

#[tauri::command]
pub async fn read_script(path: String) -> Result<String, UiError> {
    crate::script::read(std::path::Path::new(&path)).map_err(|e| UiError::new("script_open", &e))
}

#[tauri::command]
pub async fn save_script(path: String, text: String) -> Result<(), UiError> {
    crate::script::write(std::path::Path::new(&path), &text)
        .map_err(|e| UiError::new("script_save", &e))
}

fn remembered_path(dir: std::path::PathBuf) -> std::path::PathBuf {
    dir.join("remembered-script.txt")
}

/// Keep the script for next launch. Refused unless the user turned
/// "Remember my script" on, so no call path can store text without consent.
#[tauri::command]
pub async fn remember_script(state: State<'_, AppState>, text: String) -> Result<(), UiError> {
    if !state.settings().await.remember_script {
        return Err(UiError::new(
            "not_remembering",
            "The script is not being remembered.\nTurn on Remember my script in Settings first.",
        ));
    }
    let Some(dir) = state.data_dir().await else {
        return Ok(());
    };
    std::fs::create_dir_all(&dir)
        .and_then(|()| std::fs::write(remembered_path(dir), text))
        .map_err(|e| {
            UiError::new(
                "script_save",
                &format!("The script could not be remembered.\nDetails: {e}"),
            )
        })
}

#[tauri::command]
pub async fn remembered_script(state: State<'_, AppState>) -> Result<Option<String>, UiError> {
    if !state.settings().await.remember_script {
        return Ok(None);
    }
    let Some(dir) = state.data_dir().await else {
        return Ok(None);
    };
    Ok(std::fs::read_to_string(remembered_path(dir)).ok())
}

/// Called when the user turns remembering off: the copy goes at once.
#[tauri::command]
pub async fn forget_script(state: State<'_, AppState>) -> Result<(), UiError> {
    if let Some(dir) = state.data_dir().await {
        let _ = std::fs::remove_file(remembered_path(dir));
    }
    Ok(())
}

// --- Recordings: play what was saved, without another app ---

/// A saved file, described from its header only: listing never reads audio.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Recording {
    pub name: String,
    pub duration_secs: f32,
    pub bytes: u64,
    /// Seconds since the Unix epoch.
    pub modified: u64,
}

/// More than anyone keeps in one folder; stops a huge folder slowing the list.
const MAX_RECORDINGS: usize = 500;

/// Larger than 30 minutes of 24 kHz mono 16 bit audio (about 86 MB).
const MAX_RECORDING_BYTES: u64 = 256 * 1024 * 1024;

fn export_dir(settings: &crate::settings::Settings) -> Result<std::path::PathBuf, UiError> {
    settings
        .export_dir
        .as_ref()
        .map(std::path::PathBuf::from)
        .filter(|d| d.is_dir())
        .ok_or_else(|| {
            UiError::new(
                "no_folder",
                "There is no folder to list yet.\nChoose where to save in Studio.",
            )
        })
}

fn is_wav(name: &str) -> bool {
    std::path::Path::new(name)
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("wav"))
}

/// WAV files directly in the save folder, newest first.
#[tauri::command]
pub async fn list_recordings(state: State<'_, AppState>) -> Result<Vec<Recording>, UiError> {
    let dir = export_dir(&state.settings().await)?;
    tauri::async_runtime::spawn_blocking(move || {
        let mut out: Vec<Recording> = std::fs::read_dir(&dir)
            .map_err(|e| {
                UiError::new(
                    "folder_unreadable",
                    &format!(
                        "The folder {} could not be read.\nDetails: {e}",
                        dir.display()
                    ),
                )
            })?
            .flatten()
            .filter_map(|entry| {
                let name = entry.file_name().to_string_lossy().into_owned();
                let meta = entry.metadata().ok()?;
                if !meta.is_file() || !is_wav(&name) {
                    return None;
                }
                // Header only: channels, rate and sample count.
                let reader = hound::WavReader::open(entry.path()).ok()?;
                let spec = reader.spec();
                let duration_secs = reader.duration() as f32 / spec.sample_rate.max(1) as f32;
                let modified = meta
                    .modified()
                    .ok()
                    .and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok())
                    .map_or(0, |d| d.as_secs());
                Some(Recording {
                    name,
                    duration_secs,
                    bytes: meta.len(),
                    modified,
                })
            })
            .collect();
        out.sort_by(|a, b| b.modified.cmp(&a.modified).then(a.name.cmp(&b.name)));
        out.truncate(MAX_RECORDINGS);
        Ok(out)
    })
    .await
    .map_err(|e| {
        UiError::new(
            "folder_unreadable",
            &format!("The folder could not be read.\nDetails: {e}"),
        )
    })?
}

/// One recording's bytes, for the player. Only a `.wav` directly inside the
/// chosen save folder can be read (NFR-3.4): the same check as writing.
#[tauri::command]
pub async fn read_recording(
    state: State<'_, AppState>,
    name: String,
) -> Result<tauri::ipc::Response, UiError> {
    let dir = export_dir(&state.settings().await)?;
    if !is_wav(&name) {
        return Err(UiError::new(
            "not_a_recording",
            "Only WAV recordings can be played here.",
        ));
    }
    let path = crate::audio::resolve_export_path(&dir, &name)?;
    let len = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
    if len > MAX_RECORDING_BYTES {
        return Err(UiError::new(
            "recording_too_large",
            "This file is too large to play here.\nOpen it in your audio editor.",
        ));
    }
    let bytes = tauri::async_runtime::spawn_blocking(move || std::fs::read(&path))
        .await
        .map_err(|e| UiError::new("recording_unreadable", &format!("The recording could not be read.\nDetails: {e}")))?
        .map_err(|e| {
            UiError::new(
                "recording_unreadable",
                &format!(
                    "The recording could not be read.\nIt may have been moved or deleted.\nDetails: {e}"
                ),
            )
        })?;
    Ok(tauri::ipc::Response::new(bytes))
}
