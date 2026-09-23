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
use crate::pipeline;
use crate::state::AppState;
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

#[derive(Debug, Serialize)]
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
    pipeline::check_preview_length(spoken, speed)?;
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

#[tauri::command]
pub async fn render_script(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    lines: Vec<LineSpec>,
    voice: String,
    export_dir: String,
    overwrite: bool,
) -> Result<Vec<LineOutcome>, UiError> {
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

    let cancel = state.begin_render().await;
    let cache = state.cache();

    let outcomes = batch::render(
        BatchRequest {
            lines,
            voice,
            export_dir: dir,
            overwrite,
        },
        engines,
        cache,
        cancel,
        move |text: &str| lexicon.apply(text),
        move |p: Progress| {
            // A dropped event must not abort the render; the summary still
            // arrives through the command's return value.
            let _ = app.emit(RENDER_PROGRESS, &p);
        },
    )
    .await;

    state.end_render().await;
    Ok(outcomes)
}

#[tauri::command]
pub async fn cancel_render(state: State<'_, AppState>) -> Result<(), UiError> {
    state.cancel_render().await;
    Ok(())
}
