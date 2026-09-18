//! Application state.
//!
//! The engine is loaded once at startup and kept resident (FR-2.2): M0 measured
//! 0.95 s to load and 428 MB resident, so reloading per request would be both
//! slow and pointless.
//!
//! Loading happens on a background task so the window appears immediately and
//! the UI thread never blocks (C3, NFR-2.1). Until it finishes, commands report
//! "still starting up" rather than hanging.

use crate::commands::EngineStatus;
use crate::engine::{KokoroEngine, SynthesisEngine};
use crate::lexicon::{Entry, Lexicon};
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::RwLock;

#[derive(Default)]
struct Inner {
    engine: Option<Arc<KokoroEngine>>,
    /// Already user-facing; set when loading failed.
    error: Option<String>,
}

#[derive(Clone, Default)]
pub struct AppState {
    inner: Arc<RwLock<Inner>>,
    lexicon: Arc<RwLock<Lexicon>>,
    lexicon_path: Arc<RwLock<Option<PathBuf>>>,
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
        self.persist_lexicon().await
    }

    pub async fn remove_lexicon_entry(&self, word: &str) -> Result<(), String> {
        self.lexicon.write().await.remove(word);
        self.persist_lexicon().await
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
        match KokoroEngine::load(&model, &voices).await {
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
