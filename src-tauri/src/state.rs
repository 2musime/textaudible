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
use crate::commands::EngineStatus;
use crate::engine::{KokoroEngine, SynthesisEngine};
use crate::profile::{self, EngineProfile};
use crate::lexicon::{Entry, Lexicon};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tokio::sync::RwLock;


/// Roughly a 200-line script at 3 s per line. Bounded so a long session cannot
/// grow without limit (NFR-1.8).
const CACHE_ENTRIES: usize = 256;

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
        match KokoroEngine::load_with(&model, &voices, self.profile.options).await {
            Ok(engine) => {
                let mut guard = self.inner.write().await;
                guard.engine = Some(Arc::new(engine));
                guard.error = None;
            }
            Err(e) => {
                // Store the typed error's own message: it already tells the user
                // what failed and what to do (NFR-2.5).
                let mut guard = self.inner.write().await;
                guard.engine = None;
                guard.error = Some(e.to_string());
            }
        }
    }
}
