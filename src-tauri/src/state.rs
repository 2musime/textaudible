//! Application state.
//!
//! The engine is loaded once at startup and kept resident (FR-2.2): M0 measured
//! 0.95 s to load and 428 MB resident, so reloading per request would be both
//! slow and pointless.
//!
//! Loading happens on a background task so the window appears immediately and
//! the UI thread never blocks (C3, NFR-2.1). Until it finishes, commands report
//! "still starting up" rather than hanging.

use crate::batch::Cancel;
use crate::cache::SynthesisCache;
use crate::commands::{EngineStatus, PreviewResult};
use crate::engine::{KokoroEngine, SynthesisEngine};
use crate::lexicon::{Entry, Lexicon};
use crate::profile::{self, EngineProfile};
use crate::settings::{self, Loaded, Settings};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tokio::sync::RwLock;

/// Roughly a 200-line script at 3 s per line. Bounded so a long session cannot
/// grow without limit (NFR-1.8).
const CACHE_ENTRIES: usize = 256;

/// What is kept in `performance.json`. Numbers only, never script text (C5).
#[derive(serde::Serialize, serde::Deserialize)]
struct Performance {
    render_rtf: f32,
}

#[derive(Default)]
struct Inner {
    engine: Option<Arc<KokoroEngine>>,
    /// Already user-facing; set when loading failed.
    error: Option<String>,
}

#[derive(Clone)]
pub struct AppState {
    inner: Arc<RwLock<Inner>>,
    lexicon: Arc<RwLock<Lexicon>>,
    lexicon_path: Arc<RwLock<Option<PathBuf>>>,
    /// Second engine for batch rendering, loaded on first use. Keeping it lazy
    /// holds idle memory at the measured 603 MB rather than ~1031 MB, which
    /// matters on the 8 GB laptops the product targets.
    pool: Arc<RwLock<Vec<Arc<KokoroEngine>>>>,
    /// Engines and threads for this machine (profile.rs), fixed at startup.
    profile: EngineProfile,
    model_paths: Arc<RwLock<Option<(PathBuf, PathBuf)>>>,
    cache: Arc<Mutex<SynthesisCache>>,
    cancel: Arc<RwLock<Option<Cancel>>>,
    preview_cancel: Arc<RwLock<Option<Cancel>>>,
    /// Render speed measured on this machine, persisted as one number.
    render_rtf: Arc<Mutex<Option<f32>>>,
    perf_path: Arc<RwLock<Option<PathBuf>>>,
    /// The single file the last render wrote, the only file `output_audio`
    /// will read back.
    last_output: Arc<RwLock<Option<PathBuf>>>,
    settings: Arc<RwLock<Settings>>,
    settings_path: Arc<RwLock<Option<PathBuf>>>,
    /// How loading went, reported once to the UI.
    settings_load: Arc<RwLock<Option<Loaded>>>,
    /// Voice samples already made, by voice.
    voice_samples: Arc<Mutex<HashMap<String, PreviewResult>>>,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            inner: Arc::default(),
            lexicon: Arc::default(),
            lexicon_path: Arc::default(),
            pool: Arc::default(),
            profile: profile::detect(),
            model_paths: Arc::default(),
            cache: Arc::new(Mutex::new(SynthesisCache::new(CACHE_ENTRIES))),
            cancel: Arc::default(),
            preview_cancel: Arc::default(),
            render_rtf: Arc::default(),
            perf_path: Arc::default(),
            last_output: Arc::default(),
            settings: Arc::default(),
            settings_path: Arc::default(),
            settings_load: Arc::default(),
            voice_samples: Arc::default(),
        }
    }
}

impl AppState {
    pub async fn engine(&self) -> Option<Arc<KokoroEngine>> {
        self.inner.read().await.engine.clone()
    }

    /// Non-blocking so command handlers can report the reason without awaiting.
    pub fn load_error(&self) -> Option<String> {
        self.inner.try_read().ok().and_then(|g| g.error.clone())
    }

    pub async fn status(&self) -> EngineStatus {
        let guard = self.inner.read().await;
        match &guard.engine {
            Some(e) => EngineStatus {
                ready: true,
                voices: e.voices(),
                error: None,
            },
            None => EngineStatus {
                ready: false,
                voices: vec![],
                error: guard.error.clone(),
            },
        }
    }

    // --- Pronunciation lexicon (FR-1.5, FR-1.7) ---

    /// Read the saved lexicon. A missing file is an empty lexicon; a corrupt
    /// one surfaces as an error rather than silently discarding entries.
    pub async fn init_lexicon(&self, path: PathBuf) -> Result<(), String> {
        let loaded = Lexicon::load(&path)?;
        *self.lexicon.write().await = loaded;
        *self.lexicon_path.write().await = Some(path);
        Ok(())
    }

    /// A copy for a render to use, so edits mid-render cannot change the
    /// pronunciation partway through a script.
    pub async fn lexicon_snapshot(&self) -> Lexicon {
        self.lexicon.read().await.clone()
    }

    pub async fn lexicon_entries(&self) -> Vec<Entry> {
        self.lexicon.read().await.entries()
    }

    /// Apply the lexicon to a line. Runs before the engine's normalisation, so
    /// a user override wins over any built-in rule.
    pub async fn apply_lexicon(&self, text: &str) -> String {
        self.lexicon.read().await.apply(text)
    }

    pub async fn set_lexicon_entry(&self, word: &str, respelling: &str) -> Result<(), String> {
        self.lexicon.write().await.set(word, respelling)?;
        self.invalidate_cache();
        self.persist_lexicon().await
    }

    pub async fn remove_lexicon_entry(&self, word: &str) -> Result<(), String> {
        self.lexicon.write().await.remove(word);
        self.invalidate_cache();
        self.persist_lexicon().await
    }

    /// Cached audio is keyed on the text after substitution, so a lexicon
    /// change would otherwise keep serving the old pronunciation.
    fn invalidate_cache(&self) {
        if let Ok(mut c) = self.cache.lock() {
            c.clear();
        }
    }

    // --- Voice samples ---

    pub fn voice_sample(&self, voice: &str) -> Option<PreviewResult> {
        self.voice_samples.lock().ok()?.get(voice).cloned()
    }

    pub fn store_voice_sample(&self, voice: &str, sample: PreviewResult) {
        if let Ok(mut m) = self.voice_samples.lock() {
            m.insert(voice.to_owned(), sample);
        }
    }

    // --- Settings ---

    pub async fn init_settings(&self, path: PathBuf) {
        let loaded = settings::load(&path);
        *self.settings.write().await = loaded.settings().clone();
        *self.settings_path.write().await = Some(path);
        *self.settings_load.write().await = Some(loaded);
    }

    pub async fn settings(&self) -> Settings {
        self.settings.read().await.clone()
    }

    /// Whether the file was new or set aside, taken once.
    pub async fn take_settings_load(&self) -> Option<Loaded> {
        self.settings_load.write().await.take()
    }

    pub async fn set_settings(&self, next: Settings) -> Result<Settings, String> {
        let next = next.sanitized();
        if let Some(path) = self.settings_path.read().await.clone() {
            settings::save(&path, &next)?;
        }
        *self.settings.write().await = next.clone();
        Ok(next)
    }

    pub fn profile(&self) -> EngineProfile {
        self.profile
    }

    pub fn measured_rtf(&self) -> Option<f32> {
        self.render_rtf.lock().ok().and_then(|r| *r)
    }

    /// Forget the measured speed; estimates return to the benchmark default
    /// until the next render.
    pub async fn reset_render_rtf(&self) {
        if let Ok(mut slot) = self.render_rtf.lock() {
            *slot = None;
        }
        if let Some(path) = self.perf_path.read().await.clone() {
            let _ = std::fs::remove_file(path);
        }
    }

    pub async fn data_dir(&self) -> Option<PathBuf> {
        self.settings_path
            .read()
            .await
            .as_ref()
            .and_then(|p| p.parent().map(PathBuf::from))
    }

    // --- Render speed (FR-4.13) ---

    /// Read the measured render speed. Missing or unreadable means no
    /// measurement yet, and the benchmark default applies.
    pub async fn init_performance(&self, path: PathBuf) {
        let rtf = std::fs::read_to_string(&path)
            .ok()
            .and_then(|s| serde_json::from_str::<Performance>(&s).ok())
            .map(|p| p.render_rtf)
            .filter(|r| r.is_finite() && *r > 0.0);
        if let Ok(mut slot) = self.render_rtf.lock() {
            *slot = rtf;
        }
        *self.perf_path.write().await = Some(path);
    }

    /// Wall seconds per second of synthesised audio on this machine.
    pub fn render_rtf(&self) -> f32 {
        self.render_rtf
            .lock()
            .ok()
            .and_then(|r| *r)
            .unwrap_or(crate::estimate::DEFAULT_RENDER_RTF)
    }

    /// Fold a finished render into the measured speed. Short renders are
    /// ignored: per-call overhead dominates them and would skew the figure.
    pub async fn record_render(&self, wall_secs: f32, synthesized_secs: f32) {
        if synthesized_secs < 15.0 {
            return;
        }
        let measured = wall_secs / synthesized_secs;
        let updated = {
            let Ok(mut slot) = self.render_rtf.lock() else {
                return;
            };
            let next = match *slot {
                Some(old) => old * 0.6 + measured * 0.4,
                None => measured,
            };
            *slot = Some(next);
            next
        };
        if let Some(path) = self.perf_path.read().await.clone() {
            let body = serde_json::to_string(&Performance {
                render_rtf: updated,
            });
            if let Ok(body) = body {
                let _ = std::fs::create_dir_all(path.parent().unwrap_or(&path));
                let _ = std::fs::write(&path, body);
            }
        }
    }

    // --- Batch rendering ---

    pub fn cache(&self) -> Arc<Mutex<SynthesisCache>> {
        Arc::clone(&self.cache)
    }

    /// Engines for a batch render, growing the pool to the profile's size on
    /// first use. Returns whatever is available rather than failing: rendering with
    /// one engine is slower, not broken.
    pub async fn render_pool(&self) -> Vec<Arc<KokoroEngine>> {
        {
            let pool = self.pool.read().await;
            if pool.len() >= self.profile.engines {
                return pool.clone();
            }
        }

        let Some(primary) = self.engine().await else {
            return vec![];
        };
        let mut pool = self.pool.write().await;
        if pool.is_empty() {
            pool.push(primary);
        }

        if pool.len() < self.profile.engines {
            let paths = self.model_paths.read().await.clone();
            if let Some((model, voices)) = paths {
                match KokoroEngine::load_with(&model, &voices, self.profile.options).await {
                    Ok(extra) => pool.push(Arc::new(extra)),
                    // One engine still renders; say so in the log rather than
                    // failing the job.
                    Err(e) => eprintln!("second render engine unavailable: {e}"),
                }
            }
        }
        pool.clone()
    }

    pub async fn set_last_output(&self, path: Option<PathBuf>) {
        *self.last_output.write().await = path;
    }

    pub async fn last_output(&self) -> Option<PathBuf> {
        self.last_output.read().await.clone()
    }

    pub async fn begin_render(&self) -> Cancel {
        let token = Cancel::default();
        *self.cancel.write().await = Some(token.clone());
        token
    }

    pub async fn cancel_render(&self) {
        if let Some(c) = self.cancel.read().await.as_ref() {
            c.cancel();
        }
    }

    pub async fn end_render(&self) {
        *self.cancel.write().await = None;
    }

    /// A new preview replaces any earlier one: cancelling the old token stops
    /// it between segments, so two previews never queue behind each other.
    pub async fn begin_preview(&self) -> Cancel {
        let token = Cancel::default();
        if let Some(old) = self.preview_cancel.write().await.replace(token.clone()) {
            old.cancel();
        }
        token
    }

    pub async fn cancel_preview(&self) {
        if let Some(c) = self.preview_cancel.read().await.as_ref() {
            c.cancel();
        }
    }

    /// Drop every engine and load a fresh one.
    ///
    /// The way out when a call timed out: an engine still busy with that call
    /// holds its session lock until the call returns, and a new engine does not
    /// share it.
    pub async fn restart(&self) {
        if let Some(c) = self.cancel.read().await.as_ref() {
            c.cancel();
        }
        self.pool.write().await.clear();
        {
            let mut guard = self.inner.write().await;
            guard.engine = None;
            guard.error = None;
        }
        let paths = self.model_paths.read().await.clone();
        if let Some((model, voices)) = paths {
            self.load(model, voices).await;
        }
    }

    async fn persist_lexicon(&self) -> Result<(), String> {
        let path = self.lexicon_path.read().await.clone();
        match path {
            Some(p) => self.lexicon.read().await.save(&p),
            // In-memory only: the UI still works, but say so rather than
            // pretending the entry was saved.
            None => Err("Pronunciations cannot be saved: no storage folder is available.".into()),
        }
    }

    /// Load the model in the background and publish the outcome.
    pub async fn load(&self, model: PathBuf, voices: PathBuf) {
        *self.model_paths.write().await = Some((model.clone(), voices.clone()));
        let started = std::time::Instant::now();
        match KokoroEngine::load_with(&model, &voices, self.profile.options).await {
            Ok(engine) => {
                crate::log::event(
                    "engine_loaded",
                    &[("secs", started.elapsed().as_secs_f64())],
                );
                let mut guard = self.inner.write().await;
                guard.engine = Some(Arc::new(engine));
                guard.error = None;
            }
            Err(e) => {
                crate::log::event("engine_load_failed", &[]);
                // Store the typed error's own message: it already tells the user
                // what failed and what to do (NFR-2.5).
                let mut guard = self.inner.write().await;
                guard.engine = None;
                guard.error = Some(e.to_string());
            }
        }
    }
}
