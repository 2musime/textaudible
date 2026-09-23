//! Fault injection for the synthesis path: an engine that panics, one that
//! never answers, and one that returns silence. Each must reach the caller as
//! a typed error within its time limit, never as a reply that does not arrive.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use textaudible::batch::{BatchRequest, Cancel, LineOutcome, LineSpec, Progress, render};
use textaudible::cache::SynthesisCache;
use textaudible::engine::{Audio, MockEngine, SynthesisEngine, SynthesisRequest};
use textaudible::error::{EngineError, UiError};
use textaudible::pipeline;

#[derive(Clone, Copy)]
enum Fault {
    Panic,
    Hang,
    Silence,
}

struct FaultEngine(Fault);

impl SynthesisEngine for FaultEngine {
    fn voices(&self) -> Vec<String> {
        vec!["af_heart".into()]
    }

    async fn synthesize(&self, _request: &SynthesisRequest) -> Result<Audio, EngineError> {
        match self.0 {
            Fault::Panic => panic!("index out of bounds: the len is 510 but the index is 510"),
            Fault::Hang => std::future::pending().await,
            Fault::Silence => Err(EngineError::EmptyOutput),
        }
    }
}

/// Records the size of every request, so tests can see how text was split.
#[derive(Default)]
struct Recorder {
    inner: MockEngine,
    sizes: Mutex<Vec<usize>>,
}

impl SynthesisEngine for Recorder {
    fn voices(&self) -> Vec<String> {
        self.inner.voices()
    }

    async fn synthesize(&self, request: &SynthesisRequest) -> Result<Audio, EngineError> {
        if let Ok(mut s) = self.sizes.lock() {
            s.push(request.text.chars().count());
        }
        self.inner.synthesize(request).await
    }
}

const SHORT: Duration = Duration::from_millis(200);

async fn speak_with(fault: Fault) -> Result<Audio, EngineError> {
    pipeline::speak(
        &Arc::new(FaultEngine(fault)),
        "A short line to speak.",
        "af_heart",
        1.0,
        &Cancel::default(),
        |_| SHORT,
    )
    .await
}

#[tokio::test]
async fn a_panic_becomes_an_error() {
    let err = speak_with(Fault::Panic).await.expect_err("must fail");
    assert!(matches!(err, EngineError::Crashed), "{err:?}");
    assert_eq!(UiError::from(err).code, "crashed");
}

#[tokio::test]
async fn a_hang_times_out() {
    let started = Instant::now();
    let err = speak_with(Fault::Hang).await.expect_err("must fail");
    assert!(matches!(err, EngineError::TimedOut { .. }), "{err:?}");
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "did not honour the limit"
    );
}

#[tokio::test]
async fn silence_is_reported() {
    let err = speak_with(Fault::Silence).await.expect_err("must fail");
    assert!(matches!(err, EngineError::EmptyOutput), "{err:?}");
}

#[tokio::test]
async fn cancelled_before_start_does_no_work() {
    let cancel = Cancel::default();
    cancel.cancel();
    let err = pipeline::speak(
        &Arc::new(MockEngine::default()),
        "Anything at all.",
        "af_heart",
        1.0,
        &cancel,
        |_| SHORT,
    )
    .await
    .expect_err("must stop");
    assert!(matches!(err, EngineError::Cancelled));
}

/// The case that used to hang the UI: a pasted paragraph sent to preview.
#[tokio::test]
async fn a_pasted_paragraph_is_refused_for_preview() {
    let paragraph =
        "Most editors leave this setting on its default value, and most never look at it again. "
            .repeat(35);
    assert!(paragraph.len() > 3000);
    let err = pipeline::check_preview_length(&paragraph, "af_heart", 1.0).expect_err("too long");
    assert!(matches!(err, EngineError::PreviewTooLong { .. }), "{err:?}");
}

/// A long preview that is allowed must be split, never sent whole.
#[tokio::test]
async fn an_allowed_long_preview_is_segmented() {
    let text = "Most editors leave this setting on its default value. ".repeat(18);
    pipeline::check_preview_length(&text, "af_heart", 1.0).expect("under the preview limit");

    let engine = Arc::new(Recorder::default());
    pipeline::speak(&engine, &text, "af_heart", 1.0, &Cancel::default(), |_| {
        Duration::from_secs(5)
    })
    .await
    .expect("speaks");

    let sizes = engine.sizes.lock().expect("lock").clone();
    assert!(sizes.len() > 1, "expected several segments, got {sizes:?}");
    assert!(sizes.iter().all(|&n| n <= 480), "{sizes:?}");
}

fn line(text: &str) -> LineSpec {
    LineSpec {
        text: text.into(),
        speed: 1.0,
        pause_after_ms: 0,
    }
}

/// A render over a panicking engine still reports every line and finishes.
#[tokio::test]
async fn a_render_survives_a_panicking_engine() {
    let dir = std::env::temp_dir().join(format!("ta-faults-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("temp dir");
    let lines_reported = Arc::new(AtomicUsize::new(0));
    let finished = Arc::new(AtomicUsize::new(0));
    let (lr, fin) = (Arc::clone(&lines_reported), Arc::clone(&finished));

    let outcomes = render(
        BatchRequest {
            lines: vec![line("One."), line("Two."), line("Three.")],
            voice: "af_heart".into(),
            export_dir: dir.clone(),
            overwrite: true,
            limit_secs: None,
            single_file: None,
        },
        vec![Arc::new(FaultEngine(Fault::Panic))],
        Arc::new(Mutex::new(SynthesisCache::new(8))),
        Cancel::default(),
        |s: &str| s.to_string(),
        move |p| match p {
            Progress::Line { .. } => {
                lr.fetch_add(1, Ordering::SeqCst);
            }
            Progress::Finished { .. } => {
                fin.fetch_add(1, Ordering::SeqCst);
            }
            _ => {}
        },
    )
    .await;

    assert_eq!(outcomes.len(), 3);
    assert!(
        outcomes
            .iter()
            .all(|o| matches!(o, LineOutcome::Failed { .. })),
        "{outcomes:?}"
    );
    assert_eq!(lines_reported.load(Ordering::SeqCst), 3);
    assert_eq!(finished.load(Ordering::SeqCst), 1);
    let _ = std::fs::remove_dir_all(&dir);
}
