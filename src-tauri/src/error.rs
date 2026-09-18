//! Typed errors (SRS NFR-6.3).
//!
//! Every variant answers three questions for the user: what failed, why, and
//! what to do next (NFR-2.5). No raw stack traces, no bare exit codes.

use std::path::PathBuf;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum EngineError {
    #[error("Speech model not found at {path}.\nRun scripts/fetch-models.sh to download it.")]
    ModelMissing { path: PathBuf },

    #[error(
        "Voice folder not found at {path}.\nRun scripts/fetch-models.sh to download the voices."
    )]
    VoicesMissing { path: PathBuf },

    #[error(
        "No voices are installed in {path}.\n\
         Run scripts/fetch-models.sh, or copy at least one .bin voice file into that folder."
    )]
    NoVoices { path: PathBuf },

    #[error(
        "The speech model at {path} could not be loaded. It may be incomplete or corrupt.\n\
         Delete it and run scripts/fetch-models.sh to fetch a verified copy.\n\
         Details: {source_message}"
    )]
    ModelUnreadable {
        path: PathBuf,
        source_message: String,
    },

    #[error("Voice {name:?} is not installed.\nAvailable voices: {available}.")]
    UnknownVoice { name: String, available: String },

    #[error(
        "Speech generation failed for this line.\n\
         Try shortening it, or removing unusual characters.\n\
         Details: {0}"
    )]
    SynthesisFailed(String),

    #[error(
        "The engine produced no audio for this line.\n\
         This usually means the text contained nothing speakable."
    )]
    EmptyOutput,

    #[error("Speech generation was cancelled.")]
    Cancelled,

    #[error("The speech engine is still starting up. Try again in a moment.")]
    NotReady,
}

#[derive(Debug, Error)]
pub enum AudioError {
    #[error(
        "Cannot write to {path}.\nChoose a different export folder, or free up disk space.\nDetails: {source_message}"
    )]
    WriteFailed {
        path: PathBuf,
        source_message: String,
    },

    #[error("The export folder {path} does not exist.\nChoose an existing folder.")]
    ExportDirMissing { path: PathBuf },

    #[error("{path} already exists.\nConfirm the overwrite, or choose a different name.")]
    WouldOverwrite { path: PathBuf },

    #[error(
        "The export path {path} is outside the chosen export folder.\n\
         Files are only written inside the folder you selected."
    )]
    PathEscapesExportDir { path: PathBuf },
}
