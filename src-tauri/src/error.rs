//! Typed errors (SRS NFR-6.3).
//!
//! Every variant answers three questions for the user: what failed, why, and
//! what to do next (NFR-2.5). No raw stack traces, no bare exit codes.

use serde::Serialize;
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

    #[error(
        "The speech engine failed on this text.\n\
         Try shortening the line, or splitting it into sentences."
    )]
    Crashed,

    #[error(
        "Speech generation took longer than {secs} seconds and was stopped.\n\
         The computer may be busy. Try again, or restart the voice engine."
    )]
    TimedOut { secs: u64 },

    #[error(
        "This line would take about {secs} seconds to speak, too long to preview.\n\
         Preview a shorter line, or make the audio file to hear all of it."
    )]
    PreviewTooLong { secs: u32 },

    #[error("The speech engine is still starting up. Try again in a moment.")]
    NotReady,

    #[cfg(windows)]
    #[error(
        "The speech runtime could not be loaded from {path}.\n\
         Reinstall Textaudible to restore it.\n\
         Details: {source_message}"
    )]
    RuntimeUnavailable {
        path: PathBuf,
        source_message: String,
    },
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

impl EngineError {
    /// Stable identifier the UI keys behaviour on, such as offering a restart.
    pub fn code(&self) -> &'static str {
        match self {
            Self::ModelMissing { .. } | Self::VoicesMissing { .. } | Self::NoVoices { .. } => {
                "model_missing"
            }
            Self::ModelUnreadable { .. } => "model_unreadable",
            Self::UnknownVoice { .. } => "unknown_voice",
            Self::SynthesisFailed(_) => "synthesis_failed",
            Self::EmptyOutput => "empty_output",
            Self::Cancelled => "cancelled",
            Self::NotReady => "not_ready",
            #[cfg(windows)]
            Self::RuntimeUnavailable { .. } => "runtime_unavailable",
            Self::Crashed => "crashed",
            Self::TimedOut { .. } => "timed_out",
            Self::PreviewTooLong { .. } => "preview_too_long",
        }
    }
}

impl AudioError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::WriteFailed { .. } => "write_failed",
            Self::ExportDirMissing { .. } => "export_dir_missing",
            Self::WouldOverwrite { .. } => "would_overwrite",
            Self::PathEscapesExportDir { .. } => "path_escapes",
        }
    }
}

/// An error as the UI shows it: what failed, what to do, and any detail.
///
/// Built from the messages above, whose first line states what failed, whose
/// following lines say what to do, and whose `Details:` line carries the
/// underlying cause. Keeping that one format means each message is written once.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct UiError {
    pub code: &'static str,
    pub message: String,
    pub action: Option<String>,
    pub details: Option<String>,
}

impl UiError {
    pub fn new(code: &'static str, text: &str) -> Self {
        let mut lines = text.lines().map(str::trim).filter(|l| !l.is_empty());
        let message = lines.next().unwrap_or("Something went wrong.").to_owned();
        let mut action = Vec::new();
        let mut details = None;
        for line in lines {
            match line.strip_prefix("Details:") {
                Some(d) => details = Some(d.trim().to_owned()),
                None => action.push(line),
            }
        }
        Self {
            code,
            message,
            action: (!action.is_empty()).then(|| action.join(" ")),
            details,
        }
    }
}

impl From<EngineError> for UiError {
    fn from(e: EngineError) -> Self {
        Self::new(e.code(), &e.to_string())
    }
}

impl From<AudioError> for UiError {
    fn from(e: AudioError) -> Self {
        Self::new(e.code(), &e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn message_action_and_details_are_separated() {
        let e = UiError::from(EngineError::SynthesisFailed("boom".into()));
        assert_eq!(e.code, "synthesis_failed");
        assert_eq!(e.message, "Speech generation failed for this line.");
        assert_eq!(
            e.action.as_deref(),
            Some("Try shortening it, or removing unusual characters.")
        );
        assert_eq!(e.details.as_deref(), Some("boom"));
    }

    #[test]
    fn a_single_line_has_no_action() {
        let e = UiError::from(EngineError::Cancelled);
        assert_eq!(e.message, "Speech generation was cancelled.");
        assert!(e.action.is_none() && e.details.is_none());
    }
}
