//! Batch rendering against the real engine.
//!
//! Skipped when weights are absent. Confirms the two-engine pool works with
//! real inference, that the cache removes the second render's cost entirely,
//! and reports the effective RTF the user actually experiences.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Instant;
use textaudible::batch::{BatchRequest, Cancel, LineOutcome, LineSpec, render};
use textaudible::cache::SynthesisCache;
use textaudible::engine::{KokoroEngine, SynthesisEngine};

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .map(PathBuf::from)
        .unwrap_or_default()
}

async fn pool(n: usize) -> Option<Vec<Arc<KokoroEngine>>> {
    let model = workspace_root().join("models/model.onnx");
    let voices = workspace_root().join("voices");
    if !model.exists() || !voices.is_dir() {
        eprintln!("SKIPPING: weights absent — run scripts/fetch-models.sh");
        return None;
    }
    let mut v = Vec::new();
    for _ in 0..n {
        match KokoroEngine::load(&model, &voices).await {
            Ok(e) => v.push(Arc::new(e)),
            Err(e) => panic!("engine failed to load: {e}"),
        }
    }
    Some(v)
}

const SCRIPT: [&str; 8] = [
    "Welcome back to the channel.",
    "Today we are cutting render times.",
    "The first technique is the least obvious.",
    "Most editors leave this on its default.",
    "That default suited older hardware.",
    "Changing it takes about ten seconds.",
    "The second one needs a little setup.",
    "Let me show you what that looks like.",
];

#[tokio::test]
async fn real_batch_renders_and_then_caches() {
    let Some(engines) = pool(2).await else { return };

    let dir = std::env::temp_dir().join(format!("ta-batch-real-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");

    let lines: Vec<LineSpec> = SCRIPT
        .iter()
        .map(|t| LineSpec {
            text: (*t).into(),
            speed: 1.0,
            pause_after_ms: 0,
        })
        .collect();

    let cache = Arc::new(Mutex::new(SynthesisCache::new(64)));
    let req = || BatchRequest {
        lines: lines.clone(),
        voice: "af_heart".into(),
        export_dir: dir.clone(),
        overwrite: true,
        limit_secs: None,
        single_file: None,
    };

    let t0 = Instant::now();
    let first = render(
        req(),
        engines.clone(),
        Arc::clone(&cache),
        Cancel::default(),
        |s: &str| s.to_string(),
        |_| {},
    )
    .await;
    let cold = t0.elapsed().as_secs_f64();

    assert!(
        first
            .iter()
            .all(|o| matches!(o, LineOutcome::Written { cached: false, .. })),
        "first render should synthesise everything: {first:?}"
    );

    // Total audio produced, for an effective RTF the user would recognise.
    let audio_secs: f64 = std::fs::read_dir(&dir)
        .expect("read")
        .flatten()
        .filter_map(|e| hound::WavReader::open(e.path()).ok())
        .map(|r| r.len() as f64 / r.spec().sample_rate as f64)
        .sum();

    let t1 = Instant::now();
    let second = render(
        req(),
        engines,
        Arc::clone(&cache),
        Cancel::default(),
        |s: &str| s.to_string(),
        |_| {},
    )
    .await;
    let warm = t1.elapsed().as_secs_f64();

    assert!(
        second
            .iter()
            .all(|o| matches!(o, LineOutcome::Written { cached: true, .. })),
        "second render must hit cache for every line: {second:?}"
    );

    println!("  lines .............. {}", SCRIPT.len());
    println!("  audio produced ..... {audio_secs:.1}s");
    println!(
        "  cold render ........ {cold:.2}s  (effective RTF {:.3})",
        cold / audio_secs
    );
    println!(
        "  warm render ........ {warm:.2}s  (cache hit, {:.0}x faster)",
        cold / warm.max(0.001)
    );

    // FR-2.5 exists to make re-rendering cheap; anything less than a large
    // margin means the cache is not doing its job.
    assert!(
        warm < cold / 5.0,
        "cached render was not materially faster: {warm:.2}s vs {cold:.2}s"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

/// Does splitting a long line across the pool actually make it faster?
///
/// This is the measurement behind `segment.rs`. One long paragraph used to run
/// on a single engine while the rest of the pool idled, because `kokoro-en`
/// splits it internally and renders the pieces in sequence. Ignored by default
/// because it costs minutes of real inference:
///
///     cargo test --release --test batch_real long_line -- --ignored --nocapture
#[tokio::test]
#[ignore]
async fn long_line_uses_the_whole_pool() {
    let Some(engines) = pool(2).await else { return };

    // Every sentence must be distinct. A repeated sentence makes every segment
    // hash to the same cache key, so the later segments come back free and the
    // measurement reports the cache rather than the renderer.
    let paragraph: String = (0..24)
        .map(|i| format!("Point number {i} is the one that most editors overlook entirely. "))
        .collect();
    let dir = std::env::temp_dir().join(format!("ta-longline-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");

    let run = |engines: Vec<Arc<KokoroEngine>>, dir: PathBuf, text: String| async move {
        let cache = Arc::new(Mutex::new(SynthesisCache::new(64)));
        let request = BatchRequest {
            lines: vec![LineSpec {
                text,
                speed: 1.0,
                pause_after_ms: 0,
            }],
            voice: "af_heart".into(),
            export_dir: dir,
            overwrite: true,
            limit_secs: None,
            single_file: None,
        };
        let started = Instant::now();
        let out = render(
            request,
            engines,
            cache,
            Cancel::default(),
            textaudible::batch::passthrough(),
            |_| {},
        )
        .await;
        (started.elapsed().as_secs_f64(), out)
    };

    // One engine is the old behaviour: no pool to spread across.
    let one = vec![Arc::clone(&engines[0])];
    let (solo_secs, solo) = run(one, dir.clone(), paragraph.clone()).await;
    assert!(
        matches!(solo[0], LineOutcome::Written { .. }),
        "{:?}",
        solo[0]
    );

    let (pool_secs, pooled) = run(engines, dir.clone(), paragraph.clone()).await;
    assert!(
        matches!(pooled[0], LineOutcome::Written { .. }),
        "{:?}",
        pooled[0]
    );

    let chars = paragraph.chars().count();
    eprintln!("\n  long line, {chars} chars");
    eprintln!("  one engine ....... {solo_secs:.2}s");
    eprintln!("  two engines ...... {pool_secs:.2}s");
    eprintln!("  speedup .......... {:.2}x\n", solo_secs / pool_secs);

    let _ = std::fs::remove_dir_all(&dir);
}

/// The input that used to crash the app, rendered end to end.
///
/// `kokoro-en` panics on a phoneme string of 509 characters or more. Digit runs
/// are the fastest way there: normalisation spells them out, G2P expands that,
/// and the ratio reaches 10x. Before `segment.rs` enforced a phoneme ceiling
/// this killed the worker thread, and the line was never reported at all.
#[tokio::test]
async fn digit_heavy_text_renders_instead_of_panicking() {
    let Some(engines) = pool(2).await else { return };

    let dir = std::env::temp_dir().join(format!("ta-digits-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");

    let lines: Vec<LineSpec> = [
        "1234567890 1234567890 1234567890 1234567890 1234567890 1234567890 1234567890",
        "The API costs 0.30 dollars per 1000 characters, which is 20000 words a month.",
        "Most editors leave this setting on its default value. "
            .repeat(12)
            .as_str(),
    ]
    .iter()
    .map(|t| LineSpec {
        text: (*t).into(),
        speed: 1.0,
        pause_after_ms: 0,
    })
    .collect();

    let outcomes = render(
        BatchRequest {
            lines,
            voice: "af_heart".into(),
            export_dir: dir.clone(),
            overwrite: true,
            limit_secs: None,
            single_file: None,
        },
        engines,
        Arc::new(Mutex::new(SynthesisCache::new(64))),
        Cancel::default(),
        |s: &str| textaudible::normalize::normalize(s),
        |_| {},
    )
    .await;

    for (i, outcome) in outcomes.iter().enumerate() {
        assert!(
            matches!(outcome, LineOutcome::Written { .. }),
            "line {i} did not render: {outcome:?}"
        );
    }

    let _ = std::fs::remove_dir_all(&dir);
}

/// FR-4.12 on the real engine: a one minute limit over a script roughly twice
/// that long. Output must fit, should fill most of the minute, and the
/// estimate for what was spoken should be close to what was written.
///
///     cargo test --release --test batch_real one_minute -- --ignored --nocapture
#[tokio::test]
#[ignore]
async fn one_minute_limit_on_real_speech() {
    let Some(engines) = pool(2).await else { return };

    const TOPICS: [&str; 8] = [
        "export settings",
        "audio levels",
        "colour grading",
        "project folders",
        "keyboard shortcuts",
        "render queues",
        "backup routines",
        "caption styles",
    ];
    // Distinct sentences, including numbers, so G2P expansion is exercised.
    let lines: Vec<LineSpec> = TOPICS
        .iter()
        .enumerate()
        .map(|(i, t)| LineSpec {
            text: format!(
                "Most creators leave the {t} alone, and it costs them {} minutes a week. \
                 Once you understand the {t}, the rest of the workflow gets simpler. \
                 Spend ten minutes on the {t} today and you will feel it tomorrow.",
                (i + 2) * 7
            ),
            speed: 1.0,
            pause_after_ms: 300,
        })
        .collect();

    let dir = std::env::temp_dir().join(format!("ta-real-limit-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");

    let started = Instant::now();
    let outcomes = render(
        BatchRequest {
            lines,
            voice: "af_heart".into(),
            export_dir: dir.clone(),
            overwrite: true,
            limit_secs: Some(60.0),
            single_file: None,
        },
        engines,
        Arc::new(Mutex::new(SynthesisCache::new(256))),
        Cancel::default(),
        |s: &str| s.to_string(),
        |_| {},
    )
    .await;
    let wall = started.elapsed().as_secs_f32();

    let mut written = 0.0;
    for o in &outcomes {
        if let LineOutcome::Written { path, .. } = o {
            let r = hound::WavReader::open(path).expect("wav");
            written += r.duration() as f32 / r.spec().sample_rate as f32;
        }
    }
    let _ = std::fs::remove_dir_all(&dir);

    eprintln!("wrote {written:.1} s of speech in {wall:.1} s, outcomes {outcomes:?}");
    assert!(written <= 60.0, "exceeded the limit: {written:.2} s");
    assert!(
        written >= 50.0,
        "stopped well short of the limit: {written:.1} s"
    );
}

/// FR-4.13 on the real engine: the estimate for a whole script against the
/// audio actually written, for every voice.
///
///     cargo test --release --test batch_real estimate_matches -- --ignored --nocapture
#[tokio::test]
#[ignore]
async fn estimate_matches_real_speech() {
    let Some(engines) = pool(2).await else { return };
    let lines: Vec<LineSpec> = [
        "Good morning, and welcome to the weekly update.",
        "Revenue was 48,500 dollars, up 12 percent on last month.",
        "The team shipped three features and fixed 27 bugs.",
        "Next week we start on the mobile release, planned for the 14th of October.",
        "Questions go to the usual channel. Thanks for listening, and see you on Friday.",
    ]
    .iter()
    .map(|t| LineSpec {
        text: (*t).into(),
        speed: 1.0,
        pause_after_ms: 0,
    })
    .collect();

    for voice in engines[0].voices() {
        let estimated = textaudible::plan::survey(
            &lines,
            None,
            |t| t.to_string(),
            |t, s| textaudible::estimate::sentence_secs(t, &voice, s),
            |c, s| textaudible::estimate::line_overhead_secs(c, &voice, s),
        )
        .full_secs;

        let dir = std::env::temp_dir().join(format!("ta-est-{voice}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("temp dir");
        let outcomes = render(
            BatchRequest {
                lines: lines.clone(),
                voice: voice.clone(),
                export_dir: dir.clone(),
                overwrite: true,
                limit_secs: None,
                single_file: None,
            },
            engines.clone(),
            Arc::new(Mutex::new(SynthesisCache::new(64))),
            Cancel::default(),
            |s: &str| s.to_string(),
            |_| {},
        )
        .await;
        let mut real = 0.0;
        for o in &outcomes {
            if let LineOutcome::Written { path, .. } = o {
                let r = hound::WavReader::open(path).expect("wav");
                real += r.duration() as f32 / r.spec().sample_rate as f32;
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
        let err = (estimated - real) / real * 100.0;
        eprintln!("{voice}: estimated {estimated:.1} s, real {real:.1} s, error {err:+.1}%");
        assert!(err.abs() <= 10.0, "{voice} off by {err:.1}%");
    }
}
