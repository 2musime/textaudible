//! Batch rendering (SRS FR-2.4 to FR-2.7, FR-4.5 to FR-4.9).
//!
//! A script render is a background job with progress, cancellation and a
//! per-item outcome — never a single blocking call. At the measured RTF of
//! 0.367 a thirteen-minute script takes roughly five minutes, so the UI must
//! treat rendering as a job rather than a button that eventually returns.
//!
//! # Why a small pool of engines rather than rayon
//!
//! M0 measured `KokoroTts` holding `Arc<Mutex<Session>>`: one engine serialises
//! every call, so concurrency over a shared engine gives 0.95×, not a speed-up.
//! Real parallelism needs separate engines, and it plateaus immediately — two
//! give 1.37×, four and eight give nothing more while costing 1.8–3.3 GB.
//!
//! So the pool is deliberately small, and work is pulled from a shared counter
//! rather than pre-chunked, so a slow line does not leave one worker idle.

use crate::audio::{self};
use crate::cache::{CacheKey, SynthesisCache};
use crate::engine::{Audio, SAMPLE_RATE, SynthesisEngine, SynthesisRequest};
use serde::Serialize;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

/// One line of the script, with its own delivery settings (FR-4.9).
#[derive(Debug, Clone, Serialize, serde::Deserialize)]
pub struct LineSpec {
    pub text: String,
    #[serde(default = "default_speed")]
    pub speed: f32,
    /// Silence appended after the line, so the rendered files concatenate with
    /// the pacing the user set.
    #[serde(default)]
    pub pause_after_ms: u32,
}

fn default_speed() -> f32 {
    1.0
}

/// What happened to one line. A render continues past failures (FR-4.7).
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum LineOutcome {
    Written { path: String, cached: bool },
    Skipped { reason: String },
    Failed { error: String },
    Cancelled,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "event", rename_all = "camelCase")]
pub enum Progress {
    Started {
        total: usize,
    },
    Line {
        index: usize,
        outcome: LineOutcome,
    },
    Finished {
        written: usize,
        failed: usize,
        skipped: usize,
        cancelled: bool,
    },
}

/// Cooperative cancellation (FR-2.7). Checked before each line starts; a line
/// already in flight is allowed to finish rather than leaving a partial file.
#[derive(Clone, Default)]
pub struct Cancel(Arc<AtomicBool>);

impl Cancel {
    pub fn cancel(&self) {
        self.0.store(true, Ordering::SeqCst);
    }
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

pub struct BatchRequest {
    pub lines: Vec<LineSpec>,
    pub voice: String,
    pub export_dir: PathBuf,
    pub overwrite: bool,
}

/// Append silence so the pause is part of the rendered file.
fn with_pause(mut audio: Audio, pause_ms: u32) -> Audio {
    if pause_ms > 0 {
        let n = (SAMPLE_RATE as u64 * pause_ms as u64 / 1000) as usize;
        audio.samples.extend(std::iter::repeat_n(0.0, n));
    }
    audio
}

/// Render a script.
///
/// `prepare` turns raw line text into the text the engine should speak, so the
/// caller owns the lexicon and normalisation order and this module stays
/// testable without them.
#[allow(clippy::too_many_arguments)]
pub async fn render<E, P, F>(
    request: BatchRequest,
    engines: Vec<Arc<E>>,
    cache: Arc<Mutex<SynthesisCache>>,
    cancel: Cancel,
    prepare: P,
    on_progress: F,
) -> Vec<LineOutcome>
where
    E: SynthesisEngine + 'static,
    P: Fn(&str) -> String + Send + Sync + 'static,
    F: Fn(Progress) + Send + Sync + 'static,
{
    let total = request.lines.len();
    on_progress(Progress::Started { total });

    let outcomes: Arc<Mutex<Vec<Option<LineOutcome>>>> = Arc::new(Mutex::new(vec![None; total]));
    let next = Arc::new(AtomicUsize::new(0));
    let request = Arc::new(request);
    let prepare: Arc<dyn Fn(&str) -> String + Send + Sync> = Arc::new(prepare);
    let on_progress = Arc::new(on_progress);

    let worker_count = engines.len().max(1).min(total.max(1));
    let mut handles = Vec::with_capacity(worker_count);

    for engine in engines.into_iter().take(worker_count) {
        let (next, outcomes, request, cache, cancel, prepare, on_progress) = (
            Arc::clone(&next),
            Arc::clone(&outcomes),
            Arc::clone(&request),
            Arc::clone(&cache),
            cancel.clone(),
            Arc::clone(&prepare),
            Arc::clone(&on_progress),
        );

        handles.push(tokio::spawn(async move {
            loop {
                let index = next.fetch_add(1, Ordering::SeqCst);
                if index >= request.lines.len() {
                    break;
                }

                let outcome = if cancel.is_cancelled() {
                    LineOutcome::Cancelled
                } else {
                    render_one(&*engine, &request, index, &cache, &prepare).await
                };

                if let Ok(mut slot) = outcomes.lock() {
                    slot[index] = Some(outcome.clone());
                }
                on_progress(Progress::Line { index, outcome });
            }
        }));
    }

    for h in handles {
        let _ = h.await;
    }

    let finals: Vec<LineOutcome> = outcomes
        .lock()
        .map(|g| {
            g.iter()
                .cloned()
                .map(|o| o.unwrap_or(LineOutcome::Cancelled))
                .collect()
        })
        .unwrap_or_default();

    let written = finals
        .iter()
        .filter(|o| matches!(o, LineOutcome::Written { .. }))
        .count();
    let failed = finals
        .iter()
        .filter(|o| matches!(o, LineOutcome::Failed { .. }))
        .count();
    let skipped = finals
        .iter()
        .filter(|o| matches!(o, LineOutcome::Skipped { .. }))
        .count();
    on_progress(Progress::Finished {
        written,
        failed,
        skipped,
        cancelled: cancel.is_cancelled(),
    });

    finals
}

async fn render_one<E: SynthesisEngine>(
    engine: &E,
    request: &BatchRequest,
    index: usize,
    cache: &Arc<Mutex<SynthesisCache>>,
    prepare: &Arc<dyn Fn(&str) -> String + Send + Sync>,
) -> LineOutcome {
    let line = &request.lines[index];

    if line.text.trim().is_empty() {
        return LineOutcome::Skipped {
            reason: "Blank line".into(),
        };
    }

    let spoken = prepare(&line.text);
    let key = CacheKey::new(&spoken, &request.voice, line.speed);

    let cached = cache.lock().ok().and_then(|mut c| c.get(&key));
    let (audio, from_cache) = match cached {
        Some(a) => (a, true),
        None => {
            let req = SynthesisRequest::new(spoken, &request.voice).with_speed(line.speed);
            match engine.synthesize(&req).await {
                Ok(a) => {
                    if let Ok(mut c) = cache.lock() {
                        c.insert(key, a.clone());
                    }
                    (a, false)
                }
                Err(e) => {
                    return LineOutcome::Failed {
                        error: e.to_string(),
                    };
                }
            }
        }
    };

    let audio = with_pause(audio, line.pause_after_ms);
    let name = audio::line_filename(index, &line.text);

    let path = match audio::resolve_export_path(&request.export_dir, &name) {
        Ok(p) => p,
        Err(e) => {
            return LineOutcome::Failed {
                error: e.to_string(),
            };
        }
    };

    match audio::write_wav(&path, &audio, request.overwrite) {
        Ok(()) => LineOutcome::Written {
            path: path.display().to_string(),
            cached: from_cache,
        },
        Err(e) => LineOutcome::Failed {
            error: e.to_string(),
        },
    }
}

/// Convenience for callers that have no lexicon or normalisation to apply.
pub fn passthrough() -> impl Fn(&str) -> String + Send + Sync + 'static {
    |s: &str| s.to_string()
}
