//! Batch rendering, including the fault-injection cases the brief requires:
//! cancellation mid-render, a failing item, a read-only export path.
//!
//! Uses MockEngine so these run anywhere, in milliseconds, without weights.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use textaudible::batch::{BatchRequest, Cancel, LineOutcome, LineSpec, Progress, render};
use textaudible::cache::SynthesisCache;
use textaudible::engine::MockEngine;

fn line(text: &str) -> LineSpec {
    LineSpec {
        text: text.into(),
        speed: 1.0,
        pause_after_ms: 0,
    }
}

fn tempdir(tag: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("ta-batch-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).expect("temp dir");
    d
}

fn engines(n: usize) -> Vec<Arc<MockEngine>> {
    (0..n).map(|_| Arc::new(MockEngine::default())).collect()
}

fn request(dir: &std::path::Path, lines: Vec<LineSpec>) -> BatchRequest {
    BatchRequest {
        lines,
        voice: "af_heart".into(),
        export_dir: dir.to_path_buf(),
        overwrite: true,
        limit_secs: None,
        single_file: None,
    }
}

#[tokio::test]
async fn renders_every_line_to_its_own_file() {
    let dir = tempdir("basic");
    let lines = vec![line("First line"), line("Second line"), line("Third line")];

    let outcomes = render(
        request(&dir, lines),
        engines(2),
        Arc::new(Mutex::new(SynthesisCache::new(16))),
        Cancel::default(),
        |s: &str| s.to_string(),
        |_| {},
    )
    .await;

    assert_eq!(outcomes.len(), 3);
    assert!(
        outcomes
            .iter()
            .all(|o| matches!(o, LineOutcome::Written { .. })),
        "{outcomes:?}"
    );

    let files: Vec<_> = std::fs::read_dir(&dir).expect("read").flatten().collect();
    assert_eq!(files.len(), 3, "one file per line");
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn progress_is_reported_for_every_line() {
    let dir = tempdir("progress");
    let seen = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&seen);

    render(
        request(&dir, vec![line("a"), line("b")]),
        engines(2),
        Arc::new(Mutex::new(SynthesisCache::new(16))),
        Cancel::default(),
        |s: &str| s.to_string(),
        move |p| sink.lock().expect("lock").push(p),
    )
    .await;

    let events = seen.lock().expect("lock");
    assert!(matches!(
        events.first(),
        Some(Progress::Started { total: 2 })
    ));
    assert_eq!(
        events
            .iter()
            .filter(|e| matches!(e, Progress::Line { .. }))
            .count(),
        2
    );
    assert!(matches!(
        events.last(),
        Some(Progress::Finished { written: 2, .. })
    ));
    let _ = std::fs::remove_dir_all(&dir);
}

/// FR-2.5: a second render of unchanged content performs no synthesis.
#[tokio::test]
async fn unchanged_lines_are_served_from_cache() {
    let dir = tempdir("cache");
    let cache = Arc::new(Mutex::new(SynthesisCache::new(16)));
    let lines = vec![line("Repeat me"), line("And me")];

    let first = render(
        request(&dir, lines.clone()),
        engines(1),
        Arc::clone(&cache),
        Cancel::default(),
        |s: &str| s.to_string(),
        |_| {},
    )
    .await;
    assert!(
        first
            .iter()
            .all(|o| matches!(o, LineOutcome::Written { cached: false, .. }))
    );

    let second = render(
        request(&dir, lines),
        engines(1),
        Arc::clone(&cache),
        Cancel::default(),
        |s: &str| s.to_string(),
        |_| {},
    )
    .await;
    assert!(
        second
            .iter()
            .all(|o| matches!(o, LineOutcome::Written { cached: true, .. })),
        "second render should hit cache: {second:?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// FR-2.7: cancellation mid-render.
#[tokio::test]
async fn cancellation_stops_further_lines() {
    let dir = tempdir("cancel");
    let cancel = Cancel::default();
    let flag = cancel.clone();
    let done = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&done);

    let lines: Vec<_> = (0..40).map(|i| line(&format!("Line number {i}"))).collect();

    let outcomes = render(
        request(&dir, lines),
        engines(1),
        Arc::new(Mutex::new(SynthesisCache::new(64))),
        cancel,
        |s: &str| s.to_string(),
        move |p| {
            if let Progress::Line { .. } = p {
                // Cancel after a couple of lines have completed.
                if counter.fetch_add(1, Ordering::SeqCst) >= 2 {
                    flag.cancel();
                }
            }
        },
    )
    .await;

    let cancelled = outcomes
        .iter()
        .filter(|o| **o == LineOutcome::Cancelled)
        .count();
    let written = outcomes
        .iter()
        .filter(|o| matches!(o, LineOutcome::Written { .. }))
        .count();
    assert!(cancelled > 0, "expected cancelled lines: {outcomes:?}");
    assert!(written < 40, "cancellation did not stop the render");
    assert_eq!(cancelled + written, 40, "every line must have an outcome");
    let _ = std::fs::remove_dir_all(&dir);
}

/// FR-4.7: a render continues past a failing item and reports per-item outcome.
#[tokio::test]
async fn a_failing_line_does_not_abort_the_render() {
    let dir = tempdir("partial");
    let lines = vec![line("Good one"), line("   "), line("Good two")];

    let outcomes = render(
        request(&dir, lines),
        engines(2),
        Arc::new(Mutex::new(SynthesisCache::new(16))),
        Cancel::default(),
        |s: &str| s.to_string(),
        |_| {},
    )
    .await;

    assert!(matches!(outcomes[0], LineOutcome::Written { .. }));
    assert!(
        matches!(outcomes[1], LineOutcome::Skipped { .. }),
        "blank line: {:?}",
        outcomes[1]
    );
    assert!(
        matches!(outcomes[2], LineOutcome::Written { .. }),
        "render stopped early"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// Fault injection: a read-only export directory.
#[cfg(unix)]
#[tokio::test]
async fn read_only_export_dir_fails_with_an_actionable_message() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempdir("readonly");
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o555)).expect("chmod");

    let outcomes = render(
        request(&dir, vec![line("Cannot write this")]),
        engines(1),
        Arc::new(Mutex::new(SynthesisCache::new(4))),
        Cancel::default(),
        |s: &str| s.to_string(),
        |_| {},
    )
    .await;

    match &outcomes[0] {
        LineOutcome::Failed { error } => {
            assert!(
                error.contains("export folder") || error.contains("disk space"),
                "message must say what to do: {error}"
            );
        }
        other => panic!("expected a failure, got {other:?}"),
    }

    let _ = std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755));
    let _ = std::fs::remove_dir_all(&dir);
}

/// FR-4.9: an inter-line pause lengthens the rendered file.
#[tokio::test]
async fn pause_is_written_into_the_file() {
    let dir = tempdir("pause");
    let mut with_pause = line("Pause after me");
    with_pause.pause_after_ms = 500;

    render(
        request(&dir, vec![line("Pause after me"), with_pause]),
        engines(1),
        Arc::new(Mutex::new(SynthesisCache::new(4))),
        Cancel::default(),
        |s: &str| s.to_string(),
        |_| {},
    )
    .await;

    let mut lens: Vec<u32> = std::fs::read_dir(&dir)
        .expect("read")
        .flatten()
        .filter_map(|e| hound::WavReader::open(e.path()).ok().map(|r| r.len()))
        .collect();
    lens.sort_unstable();
    assert_eq!(lens.len(), 2);
    // 500 ms at 24 kHz is 12000 samples.
    assert_eq!(
        lens[1] - lens[0],
        12_000,
        "pause must be exactly 500 ms of silence"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn an_empty_script_finishes_cleanly() {
    let dir = tempdir("empty");
    let outcomes = render(
        request(&dir, vec![]),
        engines(2),
        Arc::new(Mutex::new(SynthesisCache::new(4))),
        Cancel::default(),
        |s: &str| s.to_string(),
        |_| {},
    )
    .await;
    assert!(outcomes.is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

/// The prepare hook is where the lexicon and normalisation plug in.
#[tokio::test]
async fn prepare_hook_is_applied_before_synthesis() {
    let dir = tempdir("prepare");
    let cache = Arc::new(Mutex::new(SynthesisCache::new(16)));

    render(
        request(&dir, vec![line("aaa")]),
        engines(1),
        Arc::clone(&cache),
        Cancel::default(),
        |_s: &str| "a much longer replacement".to_string(),
        |_| {},
    )
    .await;

    // MockEngine length tracks input length, so the substitution is observable.
    let files: Vec<u32> = std::fs::read_dir(&dir)
        .expect("read")
        .flatten()
        .filter_map(|e| hound::WavReader::open(e.path()).ok().map(|r| r.len()))
        .collect();
    assert!(
        files[0] > 3 * 2400,
        "prepare output was not used: {} samples",
        files[0]
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// Progress moves by estimated speech, segment by segment, and ends full.
#[tokio::test]
async fn segment_progress_reaches_the_whole_estimate() {
    let dir = tempdir("segments");
    let seen = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&seen);
    let long = "Most editors leave this setting on its default value. ".repeat(20);

    render(
        request(&dir, vec![line(&long), line("A short one.")]),
        engines(2),
        Arc::new(Mutex::new(SynthesisCache::new(16))),
        Cancel::default(),
        |s: &str| s.to_string(),
        move |p| sink.lock().expect("lock").push(p),
    )
    .await;

    let events = seen.lock().expect("lock");
    let planned = events.iter().find_map(|e| match e {
        Progress::Planned { segments, est_secs } => Some((*segments, *est_secs)),
        _ => None,
    });
    let (segments, est) = planned.expect("a planned event");
    assert!(segments > 2, "a long line should be several segments");

    let steps: Vec<(usize, f32)> = events
        .iter()
        .filter_map(|e| match e {
            Progress::Segment {
                done, done_secs, ..
            } => Some((*done, *done_secs)),
            _ => None,
        })
        .collect();
    assert_eq!(steps.len(), segments);
    assert!(
        steps
            .windows(2)
            .all(|w| w[1].0 > w[0].0 && w[1].1 >= w[0].1)
    );
    let last = steps.last().expect("steps").1;
    assert!((last - est).abs() < 0.01, "ended at {last} of {est}");
    let _ = std::fs::remove_dir_all(&dir);
}

fn wav_secs(path: &std::path::Path) -> f32 {
    let r = hound::WavReader::open(path).expect("wav");
    r.duration() as f32 / r.spec().sample_rate as f32
}

/// FR-4.14: one file holding every line and every gap, in order.
#[tokio::test]
async fn single_file_holds_the_whole_script() {
    let dir = tempdir("single");
    let out = dir.join("script.wav");
    let mut lines = vec![line("First line."), line("Second line."), line("Third.")];
    for l in &mut lines {
        l.pause_after_ms = 500;
    }
    let mut req = request(&dir, lines.clone());
    req.single_file = Some(out.clone());

    let outcomes = render(
        req,
        engines(2),
        Arc::new(Mutex::new(SynthesisCache::new(16))),
        Cancel::default(),
        |s: &str| s.to_string(),
        |_| {},
    )
    .await;

    assert!(
        outcomes
            .iter()
            .all(|o| matches!(o, LineOutcome::Written { .. }))
    );
    let files: Vec<_> = std::fs::read_dir(&dir).expect("read").flatten().collect();
    assert_eq!(files.len(), 1, "exactly one file");

    // MockEngine: 0.1 s per character. Three gaps of 0.5 s.
    let chars: usize = lines.iter().map(|l| l.text.len()).sum();
    let expected = chars as f32 * 0.1 + 1.5;
    assert!(
        (wav_secs(&out) - expected).abs() < 0.05,
        "{} s",
        wav_secs(&out)
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// A render that produces nothing leaves no empty file behind (FR-2.6).
#[tokio::test]
async fn single_file_with_no_audio_is_removed() {
    let dir = tempdir("single-empty");
    let out = dir.join("script.wav");
    let cancel = Cancel::default();
    cancel.cancel();
    let mut req = request(&dir, vec![line("Never spoken.")]);
    req.single_file = Some(out.clone());

    render(
        req,
        engines(1),
        Arc::new(Mutex::new(SynthesisCache::new(4))),
        cancel,
        |s: &str| s.to_string(),
        |_| {},
    )
    .await;
    assert!(!out.exists(), "an empty WAV was left behind");
    let _ = std::fs::remove_dir_all(&dir);
}

/// An existing file is not replaced without permission (FR-4.8).
#[tokio::test]
async fn single_file_refuses_to_clobber() {
    let dir = tempdir("single-clobber");
    let out = dir.join("script.wav");
    std::fs::write(&out, b"keep me").expect("seed");
    let mut req = request(&dir, vec![line("Hello.")]);
    req.overwrite = false;
    req.single_file = Some(out.clone());

    let outcomes = render(
        req,
        engines(1),
        Arc::new(Mutex::new(SynthesisCache::new(4))),
        Cancel::default(),
        |s: &str| s.to_string(),
        |_| {},
    )
    .await;
    assert!(matches!(outcomes[0], LineOutcome::Failed { .. }));
    assert_eq!(std::fs::read(&out).expect("read"), b"keep me");
    let _ = std::fs::remove_dir_all(&dir);
}
