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
use textaudible::engine::KokoroEngine;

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
