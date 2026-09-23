//! Integration checks against the real Kokoro model.
//!
//! Skipped when weights are absent, so a clean checkout still passes the gate
//! (weights are gitignored under C4 and fetched by scripts/fetch-models.sh).

use std::path::PathBuf;
use textaudible::engine::{KokoroEngine, SynthesisEngine, SynthesisRequest};

/// Cargo runs test binaries with CWD set to the package directory, not the
/// workspace root, so relative model paths would resolve under src-tauri/ and
/// silently skip every test. Anchor to the workspace root instead.
fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

fn model_path() -> PathBuf {
    workspace_root().join("models/model.onnx")
}

fn voices_dir() -> PathBuf {
    workspace_root().join("voices")
}

async fn load() -> Option<KokoroEngine> {
    if !model_path().exists() || !voices_dir().is_dir() {
        eprintln!(
            "SKIPPING: weights absent at {} — run scripts/fetch-models.sh",
            model_path().display()
        );
        return None;
    }
    match KokoroEngine::load(&model_path(), &voices_dir()).await {
        Ok(e) => Some(e),
        // Do not swallow a real load failure into a skip: that would let a
        // broken engine report as a passing test.
        Err(e) => panic!("model present but failed to load: {e}"),
    }
}

#[tokio::test]
async fn real_engine_produces_audible_speech() {
    let Some(engine) = load().await else { return };

    assert!(!engine.voices().is_empty(), "voices must be enumerated");

    let req = SynthesisRequest::new("Speech synthesis is working.", "af_heart");
    let audio = match engine.synthesize(&req).await {
        Ok(a) => a,
        Err(e) => panic!("synthesis failed: {e}"),
    };

    assert!(audio.is_audible(), "output must not be silent");
    assert!(
        audio.duration_secs() > 0.5,
        "got {:.2}s",
        audio.duration_secs()
    );
}

/// FR-2.8: a creator re-rendering line 40 of a 200-line script must not get a
/// different delivery.
#[tokio::test]
async fn output_is_deterministic() {
    let Some(engine) = load().await else { return };
    let req = SynthesisRequest::new("Determinism check.", "af_heart");

    let (Ok(a), Ok(b)) = (engine.synthesize(&req).await, engine.synthesize(&req).await) else {
        panic!("synthesis failed");
    };

    assert_eq!(
        a.samples.len(),
        b.samples.len(),
        "length differs between runs"
    );
    assert!(
        a.samples
            .iter()
            .zip(&b.samples)
            .all(|(x, y)| x.to_bits() == y.to_bits()),
        "samples differ between runs"
    );
}

#[tokio::test]
async fn unknown_voice_is_rejected_before_synthesis() {
    let Some(engine) = load().await else { return };
    let req = SynthesisRequest::new("Hello.", "definitely_not_a_voice");
    match engine.synthesize(&req).await {
        Err(e) => assert!(e.to_string().contains("definitely_not_a_voice"), "{e}"),
        Ok(_) => panic!("unknown voice must be rejected"),
    }
}

/// The input that used to leave preview stuck on "Listening...": a pasted,
/// digit-heavy paragraph. Preview now segments it under the phoneme ceiling,
/// so it must come back as audio rather than a panic or no reply.
#[tokio::test]
async fn preview_path_speaks_a_digit_heavy_paragraph() {
    use std::sync::Arc;
    use textaudible::batch::Cancel;
    use textaudible::pipeline;

    let Some(engine) = load().await else { return };
    let engine = Arc::new(engine);
    let text = "1234567890 1234567890 1234567890 1234567890 1234567890 1234567890. \
                The plan costs 49 dollars a month for 20000 words.";
    pipeline::check_preview_length(text, "af_heart", 1.0).expect("short enough to preview");

    let audio = pipeline::speak(&engine, text, "af_heart", 1.0, &Cancel::default(), |t| {
        pipeline::timeout_for(t, 1.0)
    })
    .await
    .unwrap_or_else(|e| panic!("preview path failed: {e}"));
    assert!(audio.is_audible());
}
