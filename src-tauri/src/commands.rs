//! Tauri command surface. Deliberately thin: it validates input, calls into the
//! engine, and converts typed errors into user-facing strings. No synthesis
//! logic lives here.
//!
//! The frontend holds no shell permission and no network permission
//! (NFR-3.7, C1); these commands are its only way to reach the backend.

use crate::engine::{Audio, SynthesisEngine, SynthesisRequest};
use crate::lexicon::Entry;
use crate::state::AppState;
use serde::Serialize;
use tauri::State;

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
pub async fn engine_status(state: State<'_, AppState>) -> Result<EngineStatus, String> {
    Ok(state.status().await)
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
) -> Result<PreviewResult, String> {
    if text.trim().is_empty() {
        return Err("Nothing to preview. Type a line first.".to_string());
    }
    // Guard rails matching the UI slider, so a malformed call cannot produce
    // an unbounded render.
    let speed = speed.clamp(0.5, 2.0);

    let engine = state.engine().await.ok_or_else(|| {
        state.load_error().unwrap_or_else(|| {
            "The speech engine is still starting up. Try again in a moment.".into()
        })
    })?;

    // Lexicon first, so a user override wins over any built-in rule; the
    // engine then applies normalisation (FR-1.5).
    let spoken = state.apply_lexicon(&text).await;

    let started = std::time::Instant::now();
    let request = SynthesisRequest::new(spoken, voice).with_speed(speed);
    let audio: Audio = engine
        .synthesize(&request)
        .await
        .map_err(|e| e.to_string())?;
    let elapsed = started.elapsed().as_secs_f32();

    let wav = crate::audio::encode_wav(&audio).map_err(|e| e.to_string())?;
    Ok(PreviewResult {
        wav,
        duration_secs: audio.duration_secs(),
        elapsed_secs: elapsed,
    })
}

/// Render one line to a file the user explicitly chose.
#[tauri::command]
pub async fn export_line(
    state: State<'_, AppState>,
    text: String,
    voice: String,
    speed: f32,
    export_dir: String,
    index: usize,
    overwrite: bool,
) -> Result<String, String> {
    if text.trim().is_empty() {
        return Err("Nothing to export. Type a line first.".to_string());
    }
    let speed = speed.clamp(0.5, 2.0);

    let engine = state.engine().await.ok_or_else(|| {
        state
            .load_error()
            .unwrap_or_else(|| "Engine not ready.".into())
    })?;

    let request = SynthesisRequest::new(&text, voice).with_speed(speed);
    let audio = engine
        .synthesize(&request)
        .await
        .map_err(|e| e.to_string())?;

    let dir = std::path::Path::new(&export_dir);
    let name = crate::audio::line_filename(index, &text);
    let path = crate::audio::resolve_export_path(dir, &name).map_err(|e| e.to_string())?;
    crate::audio::write_wav(&path, &audio, overwrite).map_err(|e| e.to_string())?;

    Ok(path.display().to_string())
}

// --- Pronunciation lexicon (FR-1.7, FR-1.8) ---

#[tauri::command]
pub async fn lexicon_list(state: State<'_, AppState>) -> Result<Vec<Entry>, String> {
    Ok(state.lexicon_entries().await)
}

#[tauri::command]
pub async fn lexicon_set(
    state: State<'_, AppState>,
    word: String,
    respelling: String,
) -> Result<Vec<Entry>, String> {
    state.set_lexicon_entry(&word, &respelling).await?;
    Ok(state.lexicon_entries().await)
}

#[tauri::command]
pub async fn lexicon_remove(
    state: State<'_, AppState>,
    word: String,
) -> Result<Vec<Entry>, String> {
    state.remove_lexicon_entry(&word).await?;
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
) -> Result<PreviewResult, String> {
    if respelling.trim().is_empty() {
        return Err("Type how the word should sound first.".to_string());
    }
    let engine = state.engine().await.ok_or_else(|| {
        state
            .load_error()
            .unwrap_or_else(|| "Engine not ready.".into())
    })?;

    let started = std::time::Instant::now();
    // Deliberately bypasses the lexicon: we are auditioning the replacement
    // itself, not the word it stands in for.
    let request = SynthesisRequest::new(respelling, voice);
    let audio: Audio = engine
        .synthesize(&request)
        .await
        .map_err(|e| e.to_string())?;
    let elapsed = started.elapsed().as_secs_f32();

    let wav = crate::audio::encode_wav(&audio).map_err(|e| e.to_string())?;
    Ok(PreviewResult {
        wav,
        duration_secs: audio.duration_secs(),
        elapsed_secs: elapsed,
    })
}
