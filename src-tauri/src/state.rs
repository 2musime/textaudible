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
