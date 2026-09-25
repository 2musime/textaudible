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
//! # Why lines are finished in script order
//!
//! Workers finish segments out of order, but the length limit (FR-4.12) is a
//! property of the script as spoken, so a line can only be judged once every
//! line before it is known. Completed lines wait for their predecessors, then
//! finish in order against a running total of real samples. That total, not
//! the estimate, is what guarantees the output never exceeds the limit.
//!
//! Segments are planned by `plan.rs`, which also decides how much text is
//! worth rendering at all. Once the limit is reached, workers stop taking new
//! segments.

use crate::audio::{self};
use crate::cache::{CacheKey, SynthesisCache};
use crate::engine::{Audio, SAMPLE_RATE, SynthesisEngine, SynthesisRequest};
use crate::{estimate, pipeline, plan};
use serde::Serialize;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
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
    /// `trimmed` means the length limit cut this line short.
    Written {
        path: String,
        cached: bool,
        trimmed: bool,
    },
    Skipped {
        reason: String,
    },
    Failed {
        error: String,
    },
    Cancelled,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "event", rename_all = "camelCase")]
pub enum Progress {
    Started {
        total: usize,
    },
    /// Sent before synthesis starts, once the plan is known: how much work
    /// the render holds, in estimated seconds of speech.
    Planned {
        segments: usize,
        est_secs: f32,
    },
    /// One segment finished, successfully or not. `done_secs` counts the
    /// estimated speech of every finished segment, so progress moves by how
    /// much has been said, not by how many pieces it was cut into.
    Segment {
        done: usize,
        segments: usize,
        done_secs: f32,
        est_secs: f32,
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
        /// Seconds of audio written, gaps included.
        output_secs: f32,
        /// True when the length limit stopped the render before the text ended.
        limit_reached: bool,
        /// Seconds of audio the engines produced in this render, cache hits
        /// excluded. With the wall time, this is the machine's real speed.
        synthesized_secs: f32,
        /// The single output file, when one was asked for and holds audio.
        file: Option<String>,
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
    /// FR-4.12: a ceiling on output length. `None` renders the whole script.
    pub limit_secs: Option<f32>,
    /// FR-4.14: write the script as this one file instead of a file per line.
    /// The caller resolves it inside the export folder.
    pub single_file: Option<PathBuf>,
}

/// Append silence so the pause is part of the rendered file.
fn with_pause(mut audio: Audio, pause_ms: u32) -> Audio {
    if pause_ms > 0 {
        let n = (SAMPLE_RATE as u64 * pause_ms as u64 / 1000) as usize;
        audio.samples.extend(std::iter::repeat_n(0.0, n));
    }
    audio
}

/// Fade applied where the limit cuts into a line, so it ends rather than stops.
const CUT_FADE_MS: u64 = 50;

/// Render a script.
///
/// `prepare` turns raw text into the text the engine should speak, so the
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

    let voice = request.voice.clone();
    let planned = plan::plan(
        &request.lines,
        request.limit_secs,
        &prepare,
        |t, speed| estimate::sentence_secs(t, &voice, speed),
        |chars, speed| estimate::line_overhead_secs(chars, &voice, speed),
    );

    let mut lines: Vec<LineState> = (0..total).map(|_| LineState::default()).collect();
    for (i, state) in lines.iter_mut().enumerate() {
        let parts = planned.segments.iter().filter(|s| s.line == i).count();
        state.kind = if parts > 0 {
            LineKind::Planned
        } else if planned.line_secs[i] > 0.0 {
            LineKind::BeyondLimit
        } else {
            LineKind::Blank
        };
        *state.parts.get_mut().unwrap_or_else(|e| e.into_inner()) = vec![None; parts];
        state.remaining = AtomicUsize::new(parts);
        state.all_cached = AtomicBool::new(true);
    }

    let est_total: f32 = planned.segments.iter().map(|s| s.est_secs).sum();
    on_progress(Progress::Planned {
        segments: planned.segments.len(),
        est_secs: est_total,
    });

    let mut seq_in_line = vec![0usize; total];
    let jobs: Vec<SegmentJob> = planned
        .segments
        .into_iter()
        .map(|s| {
            let seq = seq_in_line[s.line];
            seq_in_line[s.line] += 1;
            SegmentJob {
                index: s.line,
                seq,
                text: s.text,
                est_secs: s.est_secs,
            }
        })
        .collect();

    // Opened before any synthesis, so a folder that cannot be written fails
    // in a second rather than after minutes of work.
    let sink = match &request.single_file {
        None => Ok(None),
        Some(path) => audio::WavSink::create(path, request.overwrite).map(Some),
    };
    let sink = match sink {
        Ok(s) => s,
        Err(e) => {
            let outcome = LineOutcome::Failed {
                error: e.to_string(),
            };
            for index in 0..total {
                on_progress(Progress::Line {
                    index,
                    outcome: outcome.clone(),
                });
            }
            on_progress(Progress::Finished {
                written: 0,
                failed: total,
                skipped: 0,
                cancelled: false,
                output_secs: 0.0,
                limit_reached: false,
                synthesized_secs: 0.0,
                file: None,
            });
            return vec![outcome; total];
        }
    };

    let shared = Arc::new(Shared {
        request,
        lines,
        order: Mutex::new(Order {
            next: 0,
            written_samples: 0,
            outcomes: vec![None; total],
            sink,
        }),
        limit_reached: AtomicBool::new(false),
        synthesized: AtomicU64::new(0),
        progress: Mutex::new((0, 0.0)),
        segments: jobs.len(),
        est_total,
        cancel,
        on_progress: Box::new(on_progress),
    });

    // Blank and unplanned lines at the head of the script can finish at once.
    shared.advance();

    let jobs = Arc::new(jobs);
    let next = Arc::new(AtomicUsize::new(0));
    let worker_count = engines.len().max(1).min(jobs.len().max(1));
    let mut handles = Vec::with_capacity(worker_count);

    for engine in engines.into_iter().take(worker_count) {
        let (next, jobs, shared, cache) = (
            Arc::clone(&next),
            Arc::clone(&jobs),
            Arc::clone(&shared),
            Arc::clone(&cache),
        );
        handles.push(tokio::spawn(async move {
            loop {
                if shared.limit_reached.load(Ordering::SeqCst) {
                    break;
                }
                let job_index = next.fetch_add(1, Ordering::SeqCst);
                let Some(job) = jobs.get(job_index) else {
                    break;
                };
                let state = &shared.lines[job.index];

                if shared.cancel.is_cancelled() {
                    state.fail("Cancelled".into());
                } else {
                    render_segment(&engine, &shared, job, state, &cache).await;
                }
                shared.segment_done(job.est_secs);

                // `fetch_sub` returning 1 happens exactly once per line.
                if state.remaining.fetch_sub(1, Ordering::SeqCst) == 1 {
                    state.complete.store(true, Ordering::SeqCst);
                    shared.advance();
                }
            }
        }));
    }

    for h in handles {
        let _ = h.await;
    }

    // Lines whose segments were never taken, because of Stop or the limit.
    shared.finish_rest();

    let (mut finals, output_samples, sink) = match shared.order.lock() {
        Ok(mut o) => (
            o.outcomes
                .iter()
                .cloned()
                .map(|o| o.unwrap_or(LineOutcome::Cancelled))
                .collect::<Vec<_>>(),
            o.written_samples,
            o.sink.take(),
        ),
        Err(_) => (vec![LineOutcome::Cancelled; total], 0, None),
    };

    // A stopped render still leaves a valid file of what was made.
    let file = match sink.map(audio::WavSink::finish) {
        Some(Ok(path)) => path.map(|p| p.display().to_string()),
        Some(Err(e)) => {
            for o in finals.iter_mut() {
                if matches!(o, LineOutcome::Written { .. }) {
                    *o = LineOutcome::Failed {
                        error: e.to_string(),
                    };
                }
            }
            None
        }
        None => None,
    };

    let count = |f: fn(&LineOutcome) -> bool| finals.iter().filter(|o| f(o)).count();
    (shared.on_progress)(Progress::Finished {
        written: count(|o| matches!(o, LineOutcome::Written { .. })),
        failed: count(|o| matches!(o, LineOutcome::Failed { .. })),
        skipped: count(|o| matches!(o, LineOutcome::Skipped { .. })),
        cancelled: shared.cancel.is_cancelled(),
        output_secs: output_samples as f32 / SAMPLE_RATE as f32,
        limit_reached: shared.limit_reached.load(Ordering::SeqCst),
        synthesized_secs: shared.synthesized.load(Ordering::SeqCst) as f32 / SAMPLE_RATE as f32,
        file,
    });

    finals
}

/// One synthesisable piece of one line.
struct SegmentJob {
    index: usize,
    seq: usize,
    text: String,
    est_secs: f32,
}

#[derive(Default, Clone, Copy, PartialEq)]
enum LineKind {
    #[default]
    Blank,
    /// Has words, but the plan left it out: it falls past the limit.
    BeyondLimit,
    Planned,
}

/// Where a line's segments accumulate until the line is complete.
#[derive(Default)]
struct LineState {
    kind: LineKind,
    /// Rendered audio per segment, in script order. `None` means that segment
    /// failed or never ran.
    parts: Mutex<Vec<Option<Audio>>>,
    /// Counts down to zero as segments land.
    remaining: AtomicUsize,
    /// Every segment has landed, so the line can be judged.
    complete: AtomicBool,
    /// Set by the first segment that fails, so the line reports a real reason
    /// rather than a generic one.
    error: Mutex<Option<String>>,
    /// True only while every segment so far came from the cache, which is what
    /// "cached" means for a line made of several pieces.
    all_cached: AtomicBool,
}

impl LineState {
    fn fail(&self, reason: String) {
        if let Ok(mut slot) = self.error.lock() {
            slot.get_or_insert(reason);
        }
    }
}

/// Everything the workers share for one render.
struct Shared {
    request: BatchRequest,
    lines: Vec<LineState>,
    order: Mutex<Order>,
    limit_reached: AtomicBool,
    /// Samples produced by synthesis, not the cache.
    synthesized: AtomicU64,
    /// Segments finished and their estimated seconds, under one lock so the
    /// two never disagree in an event.
    progress: Mutex<(usize, f32)>,
    segments: usize,
    est_total: f32,
    cancel: Cancel,
    on_progress: Box<dyn Fn(Progress) + Send + Sync>,
}

/// Script-order bookkeeping, behind one lock so lines finish in order.
struct Order {
    /// First line not yet finished.
    next: usize,
    /// Samples written so far, gaps included. Compared against the limit.
    written_samples: u64,
    outcomes: Vec<Option<LineOutcome>>,
    /// The one output file, when the script is written as one (FR-4.14).
    /// Lines reach it in script order because they finish in script order.
    sink: Option<audio::WavSink>,
}

impl Shared {
    fn segment_done(&self, est_secs: f32) {
        let Ok(mut p) = self.progress.lock() else {
            return;
        };
        p.0 += 1;
        p.1 += est_secs;
        (self.on_progress)(Progress::Segment {
            done: p.0,
            segments: self.segments,
            done_secs: p.1,
            est_secs: self.est_total,
        });
    }

    fn limit_samples(&self) -> Option<u64> {
        self.request
            .limit_secs
            .map(|s| (s.max(0.0) as f64 * SAMPLE_RATE as f64) as u64)
    }

    /// Finish every line that is ready, in order, stopping at the first that
    /// is still rendering.
    fn advance(&self) {
        let Ok(mut order) = self.order.lock() else {
            return;
        };
        while order.next < self.lines.len() {
            let i = order.next;
            let state = &self.lines[i];
            let ready = state.kind != LineKind::Planned || state.complete.load(Ordering::SeqCst);
            if !ready {
                break;
            }
            let outcome = self.finish_line(i, &mut order);
            self.publish(i, outcome, &mut order);
        }
    }

    /// After the workers stop: whatever is left was never rendered.
    fn finish_rest(&self) {
        self.advance();
        let Ok(mut order) = self.order.lock() else {
            return;
        };
        while order.next < self.lines.len() {
            let i = order.next;
            let outcome = match self.lines[i].kind {
                LineKind::Blank => blank(),
                _ if self.limit_reached.load(Ordering::SeqCst) => self.beyond_limit(),
                _ => LineOutcome::Cancelled,
            };
            self.publish(i, outcome, &mut order);
        }
    }

    fn publish(&self, i: usize, outcome: LineOutcome, order: &mut Order) {
        order.outcomes[i] = Some(outcome.clone());
        order.next = i + 1;
        (self.on_progress)(Progress::Line { index: i, outcome });
    }

    fn beyond_limit(&self) -> LineOutcome {
        let mins = self.request.limit_secs.unwrap_or(0.0) / 60.0;
        LineOutcome::Skipped {
            reason: format!("Beyond the {} minute limit", format_minutes(mins)),
        }
    }

    /// Judge one line against the limit and write it.
    fn finish_line(&self, index: usize, order: &mut Order) -> LineOutcome {
        let state = &self.lines[index];
        match state.kind {
            LineKind::Blank => return blank(),
            LineKind::BeyondLimit => {
                self.limit_reached.store(true, Ordering::SeqCst);
                return self.beyond_limit();
            }
            LineKind::Planned => {}
        }
        if self.limit_reached.load(Ordering::SeqCst) {
            return self.beyond_limit();
        }
        if self.cancel.is_cancelled() {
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

        let room = self
            .limit_samples()
            .map(|l| l.saturating_sub(order.written_samples));

        // Take whole segments while they fit. Segments near the expected cut
        // are single sentences (plan.rs), so this stops at a sentence.
        let mut samples: Vec<f32> = Vec::new();
        let mut trimmed = false;
        for part in parts.iter() {
            let Some(audio) = part else {
                return LineOutcome::Failed {
                    error: "A part of this line did not render".into(),
                };
            };
            if let Some(room) = room
                && (samples.len() + audio.samples.len()) as u64 > room
            {
                trimmed = true;
                break;
            }
            samples.extend_from_slice(&audio.samples);
        }
        drop(parts);

        if trimmed {
            self.limit_reached.store(true, Ordering::SeqCst);
            if samples.is_empty() {
                return self.beyond_limit();
            }
            fade_out(&mut samples);
        }

        let line = &self.request.lines[index];
        let mut audio = Audio { samples };
        if !trimmed {
            // The gap is part of the output, so it is held to the limit too.
            let pause = room.map_or(line.pause_after_ms, |room| {
                let left = room.saturating_sub(audio.samples.len() as u64);
                line.pause_after_ms
                    .min((left * 1000 / SAMPLE_RATE as u64) as u32)
            });
            audio = with_pause(audio, pause);
        }

        if let Some(sink) = order.sink.as_mut() {
            return match sink.append(&audio.samples) {
                Ok(()) => {
                    order.written_samples += audio.samples.len() as u64;
                    LineOutcome::Written {
                        path: sink.path().display().to_string(),
                        cached: state.all_cached.load(Ordering::SeqCst),
                        trimmed,
                    }
                }
                Err(e) => LineOutcome::Failed {
                    error: e.to_string(),
                },
            };
        }

        let name = audio::line_filename(index, &line.text);
        let path = match audio::resolve_export_path(&self.request.export_dir, &name) {
            Ok(p) => p,
            Err(e) => {
                return LineOutcome::Failed {
                    error: e.to_string(),
                };
            }
        };
        match audio::write_wav(&path, &audio, self.request.overwrite) {
            Ok(()) => {
                order.written_samples += audio.samples.len() as u64;
                LineOutcome::Written {
                    path: path.display().to_string(),
                    cached: state.all_cached.load(Ordering::SeqCst),
                    trimmed,
                }
            }
            Err(e) => LineOutcome::Failed {
                error: e.to_string(),
            },
        }
    }
}

fn blank() -> LineOutcome {
    LineOutcome::Skipped {
        reason: "Blank line".into(),
    }
}

fn format_minutes(mins: f32) -> String {
    if (mins - mins.round()).abs() < 0.01 {
        format!("{}", mins.round() as u32)
    } else {
        format!("{mins:.1}")
    }
}

/// Linear fade over the last [`CUT_FADE_MS`].
fn fade_out(samples: &mut [f32]) {
    let n = ((SAMPLE_RATE as u64 * CUT_FADE_MS / 1000) as usize).min(samples.len());
    let start = samples.len() - n;
    for (k, s) in samples[start..].iter_mut().enumerate() {
        *s *= 1.0 - (k + 1) as f32 / n as f32;
    }
}

/// Render one segment into its slot. Failures are recorded on the line rather
/// than returned, because the line is only judged once all its segments land.
async fn render_segment<E: SynthesisEngine + 'static>(
    engine: &Arc<E>,
    shared: &Shared,
    job: &SegmentJob,
    state: &LineState,
    cache: &Arc<Mutex<SynthesisCache>>,
) {
    let request = &shared.request;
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

            // Guarded so an upstream panic or a stuck call costs one segment
            // rather than the worker. Without that a worker stops decrementing
            // `remaining`, and its line never completes and is never reported.
            let limit = pipeline::timeout_for(&job.text, speed);
            match pipeline::synthesize_guarded(engine, req, limit).await {
                Ok(a) => {
                    shared
                        .synthesized
                        .fetch_add(a.samples.len() as u64, Ordering::SeqCst);
                    if let Ok(mut c) = cache.lock() {
                        c.insert(key, a.clone());
                    }
                    a
                }
                Err(e) => {
                    state.fail(e.to_string());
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

/// Convenience for callers that have no lexicon or normalisation to apply.
pub fn passthrough() -> impl Fn(&str) -> String + Send + Sync + 'static {
    |s: &str| s.to_string()
}
