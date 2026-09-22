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
//!
//! # Why the unit of work is a segment, not a line
//!
//! A line used to be the unit, which meant a script of one long paragraph ran
//! on exactly one engine while the rest of the pool sat idle. `kokoro-en`
//! splits such a line internally and then renders the pieces one after another
//! on a single session, so the work was divisible all along, just not anywhere
//! the pool could reach it.
//!
//! Now `segment::segments` divides each line first and the queue holds
//! segments. Short lines produce exactly one segment each and behave as before.
//! A long line produces several that render at the same time and are joined
//! back in order, so the file written is the same file, sooner.
//!
//! A line's outcome is emitted by whichever worker finishes that line's last
//! segment, so progress still arrives as the render proceeds rather than in one
//! burst at the end.

use crate::audio::{self};
use crate::cache::{CacheKey, SynthesisCache};
use crate::engine::{Audio, SAMPLE_RATE, SynthesisEngine, SynthesisRequest};
use crate::segment;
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
    let request = Arc::new(request);
    let prepare: Arc<dyn Fn(&str) -> String + Send + Sync> = Arc::new(prepare);
    let on_progress = Arc::new(on_progress);

    // Plan the whole render up front. Blank lines never reach a worker: they
    // are reported here and contribute no segments.
    let mut jobs: Vec<SegmentJob> = Vec::new();
    let mut lines: Vec<LineState> = Vec::with_capacity(total);
    for (index, line) in request.lines.iter().enumerate() {
        let spoken = prepare(&line.text);
        let pieces = segment::segments(&spoken);
        if pieces.is_empty() {
            let outcome = LineOutcome::Skipped {
                reason: "Blank line".into(),
            };
            if let Ok(mut slot) = outcomes.lock() {
                slot[index] = Some(outcome.clone());
            }
            on_progress(Progress::Line { index, outcome });
            lines.push(LineState::default());
            continue;
        }
        lines.push(LineState::with_parts(pieces.len()));
        for (seq, text) in pieces.into_iter().enumerate() {
            jobs.push(SegmentJob { index, seq, text });
        }
    }

    let jobs = Arc::new(jobs);
    let lines = Arc::new(lines);
    let next = Arc::new(AtomicUsize::new(0));

    let worker_count = engines.len().max(1).min(jobs.len().max(1));
    let mut handles = Vec::with_capacity(worker_count);

    for engine in engines.into_iter().take(worker_count) {
        let (next, jobs, lines, outcomes, request, cache, cancel, on_progress) = (
            Arc::clone(&next),
            Arc::clone(&jobs),
            Arc::clone(&lines),
            Arc::clone(&outcomes),
            Arc::clone(&request),
            Arc::clone(&cache),
            cancel.clone(),
            Arc::clone(&on_progress),
        );

        handles.push(tokio::spawn(async move {
            loop {
                let job_index = next.fetch_add(1, Ordering::SeqCst);
                let Some(job) = jobs.get(job_index) else {
                    break;
                };
                let state = &lines[job.index];

                if cancel.is_cancelled() {
                    state.fail("Cancelled".into());
                } else {
                    render_segment(&engine, &request, job, state, &cache).await;
                }

                // Whoever completes the last segment of a line owns finishing
                // it. `fetch_sub` returning 1 happens exactly once per line, so
                // no lock is needed to decide that.
                if state.remaining.fetch_sub(1, Ordering::SeqCst) == 1 {
                    let outcome = finish_line(&request, job.index, state, cancel.is_cancelled());
                    if let Ok(mut slot) = outcomes.lock() {
                        slot[job.index] = Some(outcome.clone());
                    }
                    on_progress(Progress::Line {
                        index: job.index,
                        outcome,
                    });
                }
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

/// One synthesisable piece of one line.
struct SegmentJob {
    index: usize,
    seq: usize,
    text: String,
}

/// Where a line's segments accumulate until the line is complete.
#[derive(Default)]
struct LineState {
    /// Rendered audio per segment, in script order. `None` means that segment
    /// failed, which fails the line.
    parts: Mutex<Vec<Option<Audio>>>,
    /// Counts down to zero as segments land. The worker that takes it to zero
    /// assembles and writes the line.
    remaining: AtomicUsize,
    /// Set by the first segment that fails, so the line reports a real reason
    /// rather than a generic one.
    error: Mutex<Option<String>>,
    /// True only while every segment so far came from the cache, which is what
    /// "cached" means for a line made of several pieces.
    all_cached: AtomicBool,
}

impl LineState {
    fn with_parts(n: usize) -> Self {
        Self {
            parts: Mutex::new(vec![None; n]),
            remaining: AtomicUsize::new(n),
            error: Mutex::new(None),
            all_cached: AtomicBool::new(true),
        }
    }

    fn fail(&self, reason: String) {
        if let Ok(mut slot) = self.error.lock() {
            slot.get_or_insert(reason);
        }
    }
}

/// Render one segment into its slot. Failures are recorded on the line rather
/// than returned, because the line is only judged once all its segments land.
async fn render_segment<E: SynthesisEngine + 'static>(
    engine: &Arc<E>,
    request: &BatchRequest,
    job: &SegmentJob,
    state: &LineState,
    cache: &Arc<Mutex<SynthesisCache>>,
) {
    let speed = request.lines[job.index].speed;
    // Keyed on the segment, not the line, so an edit to one sentence of a long
    // paragraph still hits the cache for every other sentence in it.
    let key = CacheKey::new(&job.text, &request.voice, speed);

    let cached = cache.lock().ok().and_then(|mut c| c.get(&key));
    let audio = match cached {
        Some(a) => a,
        None => {
            state.all_cached.store(false, Ordering::SeqCst);
            let req = SynthesisRequest::new(job.text.clone(), &request.voice).with_speed(speed);

            // Synthesis runs in its own task so an upstream panic costs one
            // segment rather than the worker. kokoro-en 0.1.5 can panic on
            // phoneme strings past 508 characters; `segment.rs` keeps us inside
            // that, and this is the net under it. Without the net a panicking
            // worker stops decrementing `remaining`, and the line it was on
            // would never complete and never be reported.
            let owned = Arc::clone(engine);
            let outcome = tokio::spawn(async move { owned.synthesize(&req).await }).await;

            match outcome {
                Ok(Ok(a)) => {
                    if let Ok(mut c) = cache.lock() {
                        c.insert(key, a.clone());
                    }
                    a
                }
                Ok(Err(e)) => {
                    state.fail(e.to_string());
                    return;
                }
                Err(join) => {
                    state.fail(if join.is_panic() {
                        "The synthesis engine failed on this text. Try shortening the line.".into()
                    } else {
                        format!("Synthesis did not complete: {join}")
                    });
                    return;
                }
            }
        }
    };

    if let Ok(mut parts) = state.parts.lock()
        && let Some(slot) = parts.get_mut(job.seq)
    {
        *slot = Some(audio);
    }
}

/// Join a line's segments and write the file.
fn finish_line(
    request: &BatchRequest,
    index: usize,
    state: &LineState,
    cancelled: bool,
) -> LineOutcome {
    if cancelled {
        return LineOutcome::Cancelled;
    }
    if let Ok(err) = state.error.lock()
        && let Some(e) = err.clone()
    {
        return LineOutcome::Failed { error: e };
    }

    let Ok(parts) = state.parts.lock() else {
        return LineOutcome::Failed {
            error: "Internal error joining rendered audio".into(),
        };
    };

    // Segments concatenate by plain append, which is what kokoro-en does with
    // its own internal chunks, so a split line sounds like an unsplit one.
    let mut samples: Vec<f32> = Vec::new();
    for part in parts.iter() {
        let Some(audio) = part else {
            return LineOutcome::Failed {
                error: "A part of this line did not render".into(),
            };
        };
        samples.extend_from_slice(&audio.samples);
    }
    drop(parts);

    let line = &request.lines[index];
    let audio = with_pause(Audio { samples }, line.pause_after_ms);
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
            cached: state.all_cached.load(Ordering::SeqCst),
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
