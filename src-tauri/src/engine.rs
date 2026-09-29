//! Speech synthesis behind a trait (SRS FR-2.3).
//!
//! Every other module talks to [`SynthesisEngine`], never to Kokoro directly, so
//! a different model can be substituted without touching the command layer or
//! the frontend. [`MockEngine`] exercises the same contract in tests without
//! loading 428 MB of weights.

use crate::error::EngineError;
use crate::guards;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Kokoro emits mono f32 PCM at this rate. Not configurable.
pub const SAMPLE_RATE: u32 = 24_000;

/// One synthesis request.
#[derive(Debug, Clone, PartialEq)]
pub struct SynthesisRequest {
    pub text: String,
    pub voice: String,
    pub speed: f32,
}

impl SynthesisRequest {
    pub fn new(text: impl Into<String>, voice: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            voice: voice.into(),
            speed: 1.0,
        }
    }

    pub fn with_speed(mut self, speed: f32) -> Self {
        self.speed = speed;
        self
    }
}

/// Mono f32 PCM at [`SAMPLE_RATE`].
#[derive(Debug, Clone)]
pub struct Audio {
    pub samples: Vec<f32>,
}

impl Audio {
    pub fn duration_secs(&self) -> f32 {
        self.samples.len() as f32 / SAMPLE_RATE as f32
    }

    pub fn rms(&self) -> f32 {
        if self.samples.is_empty() {
            return 0.0;
        }
        let sum: f64 = self.samples.iter().map(|&s| (s as f64) * (s as f64)).sum();
        (sum / self.samples.len() as f64).sqrt() as f32
    }

    /// Rejects the "valid WAV containing nothing" failure mode (FR-2.6).
    /// Kokoro speech sits well above this; digital near-silence sits below.
    pub fn is_audible(&self) -> bool {
        !self.samples.is_empty() && self.rms() >= 1e-4
    }
}

#[allow(async_fn_in_trait)]
pub trait SynthesisEngine: Send + Sync {
    /// Voice names available to the user, sorted.
    fn voices(&self) -> Vec<String>;

    /// Synthesise one request. Implementations must return
    /// [`EngineError::EmptyOutput`] rather than silent audio.
    fn synthesize(
        &self,
        request: &SynthesisRequest,
    ) -> impl std::future::Future<Output = Result<Audio, EngineError>> + Send;
}

/// Kokoro-82M via `kokoro-en`.
///
/// **fp32, not int8.** M0 measured int8 at RTF 1.342 against fp32's 0.367 —
/// 3.66x slower for a 233 MB disk saving. ADR-0001 and the build brief both
/// assumed the opposite. See docs/benchmarks/M0-baseline.md §4.1.
pub struct KokoroEngine {
    tts: kokoro_en::KokoroTts,
    voices: Vec<String>,
}

/// ONNX Runtime threading for one engine. Defaults leave the runtime to choose,
/// which is every core: right for one engine, contention for several.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct EngineOptions {
    pub intra_threads: Option<usize>,
    pub intra_spinning: Option<bool>,
}

impl KokoroEngine {
    /// Load the model and enumerate voices. Call once at startup and keep
    /// resident (FR-2.2): M0 measured 0.95 s to load and 428 MB resident.
    pub async fn load(model_path: &Path, voices_dir: &Path) -> Result<Self, EngineError> {
        Self::load_with(model_path, voices_dir, EngineOptions::default()).await
    }

    pub async fn load_with(
        model_path: &Path,
        voices_dir: &Path,
        options: EngineOptions,
    ) -> Result<Self, EngineError> {
        // Must precede any engine or G2P work.
        guards::apply_all();

        if !model_path.exists() {
            return Err(EngineError::ModelMissing {
                path: model_path.to_path_buf(),
            });
        }
        if !voices_dir.is_dir() {
            return Err(EngineError::VoicesMissing {
                path: voices_dir.to_path_buf(),
            });
        }

        let voices = enumerate_voices(voices_dir)?;
        if voices.is_empty() {
            return Err(EngineError::NoVoices {
                path: voices_dir.to_path_buf(),
            });
        }

        #[cfg(windows)]
        crate::onnxruntime::ensure_loaded()?;

        // Both parameters share one generic `P`, so they must be the same type.
        let session = kokoro_en::SessionOptions {
            intra_threads: options.intra_threads,
            intra_spinning: options.intra_spinning,
        };
        let tts = kokoro_en::KokoroTts::new_with_options(
            model_path.to_path_buf(),
            voices_dir.to_path_buf(),
            session,
        )
        .await
        .map_err(|e| EngineError::ModelUnreadable {
            path: model_path.to_path_buf(),
            source_message: e.to_string(),
        })?;

        Ok(Self { tts, voices })
    }
}

fn enumerate_voices(dir: &Path) -> Result<Vec<String>, EngineError> {
    let entries = std::fs::read_dir(dir).map_err(|e| EngineError::ModelUnreadable {
        path: dir.to_path_buf(),
        source_message: e.to_string(),
    })?;
    let mut names: Vec<String> = entries
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "bin"))
        .filter_map(|e| {
            e.path()
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
        })
        .collect();
    names.sort();
    Ok(names)
}

impl SynthesisEngine for KokoroEngine {
    fn voices(&self) -> Vec<String> {
        self.voices.clone()
    }

    async fn synthesize(&self, request: &SynthesisRequest) -> Result<Audio, EngineError> {
        if !self.voices.iter().any(|v| v == &request.voice) {
            return Err(EngineError::UnknownVoice {
                name: request.voice.clone(),
                available: self.voices.join(", "),
            });
        }

        // FR-1.1 to FR-1.3. Normalisation belongs here rather than in the
        // command layer so every caller gets it, including batch rendering.
        let spoken = crate::normalize::normalize(&request.text);

        let voice = kokoro_en::Voice::new(request.voice.clone()).with_speed(request.speed);
        let (samples, _took) = self
            .tts
            .synth(spoken.as_str(), voice)
            .await
            .map_err(|e| EngineError::SynthesisFailed(e.to_string()))?;

        let audio = Audio { samples };
        if !audio.is_audible() {
            return Err(EngineError::EmptyOutput);
        }
        Ok(audio)
    }
}

/// Deterministic stand-in for tests. Satisfies the full trait contract without
/// loading weights, so the rest of the system is testable on any machine.
pub struct MockEngine {
    voices: Vec<String>,
}

impl Default for MockEngine {
    fn default() -> Self {
        Self {
            voices: vec!["af_heart".into(), "am_michael".into()],
        }
    }
}

impl SynthesisEngine for MockEngine {
    fn voices(&self) -> Vec<String> {
        self.voices.clone()
    }

    async fn synthesize(&self, request: &SynthesisRequest) -> Result<Audio, EngineError> {
        if !self.voices.iter().any(|v| v == &request.voice) {
            return Err(EngineError::UnknownVoice {
                name: request.voice.clone(),
                available: self.voices.join(", "),
            });
        }
        if request.text.trim().is_empty() {
            return Err(EngineError::EmptyOutput);
        }
        // One tenth of a second of tone per character, scaled by speed, so
        // callers can assert on duration without a real model.
        let n =
            ((request.text.len() as f32 / request.speed) * (SAMPLE_RATE as f32 / 10.0)) as usize;
        let samples = (0..n).map(|i| (i as f32 * 0.05).sin() * 0.25).collect();
        Ok(Audio { samples })
    }
}

/// Default on-disk layout, matching `scripts/fetch-models.sh`.
pub fn default_model_path() -> PathBuf {
    PathBuf::from("models/model.onnx")
}

pub fn default_voices_dir() -> PathBuf {
    PathBuf::from("voices")
}

/// Shareable handle. `KokoroTts` holds `Arc<Mutex<Session>>` internally, so one
/// instance serialises all inference: M0 measured 0.95x speedup from concurrent
/// calls on a shared engine. Real batch throughput needs a small pool of
/// separate engines, which arrives with batch rendering in Phase 2.
pub type SharedEngine<E> = Arc<E>;

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn mock_satisfies_the_contract() {
        let e = MockEngine::default();
        assert!(e.voices().contains(&"af_heart".to_string()));
        let audio = e
            .synthesize(&SynthesisRequest::new("hello there", "af_heart"))
            .await
            .unwrap();
        assert!(audio.is_audible());
        assert!(audio.duration_secs() > 0.0);
    }

    #[tokio::test]
    async fn unknown_voice_names_the_alternatives() {
        let e = MockEngine::default();
        let err = e
            .synthesize(&SynthesisRequest::new("hi", "nonexistent"))
            .await
            .unwrap_err();
        let msg = err.to_string();
        assert!(
            msg.contains("nonexistent"),
            "error must name the bad voice: {msg}"
        );
        assert!(
            msg.contains("af_heart"),
            "error must list what is available: {msg}"
        );
    }

    #[tokio::test]
    async fn empty_text_is_an_error_not_silent_audio() {
        let e = MockEngine::default();
        assert!(matches!(
            e.synthesize(&SynthesisRequest::new("   ", "af_heart"))
                .await,
            Err(EngineError::EmptyOutput)
        ));
    }

    #[tokio::test]
    async fn speed_changes_duration() {
        let e = MockEngine::default();
        let slow = e
            .synthesize(&SynthesisRequest::new("hello", "af_heart"))
            .await
            .unwrap();
        let fast = e
            .synthesize(&SynthesisRequest::new("hello", "af_heart").with_speed(2.0))
            .await
            .unwrap();
        assert!(fast.duration_secs() < slow.duration_secs());
    }

    #[test]
    fn silence_is_not_audible() {
        assert!(
            !Audio {
                samples: vec![0.0; 1000]
            }
            .is_audible()
        );
        assert!(!Audio { samples: vec![] }.is_audible());
    }

    #[tokio::test]
    async fn missing_model_says_what_to_do() {
        // KokoroEngine is not Debug (it owns an ONNX session), so match rather
        // than unwrap_err.
        match KokoroEngine::load(Path::new("/nonexistent/model.onnx"), Path::new("voices")).await {
            Err(e) => assert!(e.to_string().contains("fetch-models.sh"), "{e}"),
            Ok(_) => panic!("loading a nonexistent model must fail"),
        }
    }
}
