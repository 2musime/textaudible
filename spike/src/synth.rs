//! ADR-0001 Validation check 3: synthesise a paragraph to a valid .wav.
//!
//! Also gathers the evidence for FR-2.8 (determinism) and A-4/R-6 (int8 vs
//! fp32 quality), since both need the same engine loads.

use crate::audio;
use anyhow::{Context, Result};
use kokoro_en::{KokoroTts, Voice};
use std::path::{Path, PathBuf};
use std::time::Instant;

pub const PARAGRAPH: &str = "TextAudible turns written scripts into spoken audio on your own \
machine. Nothing you type is uploaded, and there is no per-character billing. \
The engine produces one steady narration register, suited to explainers, \
audiobooks and course material.";

pub struct Variant {
    pub label: &'static str,
    pub file: &'static str,
}

pub const VARIANTS: [Variant; 2] = [
    Variant {
        label: "int8",
        file: "model_quantized.onnx",
    },
    Variant {
        label: "fp32",
        file: "model.onnx",
    },
];

pub fn model_path(file: &str) -> PathBuf {
    Path::new("models").join(file)
}

pub fn voices_dir() -> PathBuf {
    PathBuf::from("voices")
}

pub async fn load(file: &str) -> Result<(KokoroTts, f64)> {
    let model = model_path(file);
    let voices = voices_dir();
    let t0 = Instant::now();
    let tts = KokoroTts::new(model.as_path(), voices.as_path())
        .await
        .with_context(|| format!("loading {}", model.display()))?;
    Ok((tts, t0.elapsed().as_secs_f64()))
}

pub async fn run(out_dir: &Path) -> Result<()> {
    println!("== M0 synthesis check ==");
    println!("text: {} chars\n", PARAGRAPH.len());

    for variant in &VARIANTS {
        let path = model_path(variant.file);
        if !path.exists() {
            println!(
                "{}: MISSING {} - run scripts/fetch-models.sh",
                variant.label,
                path.display()
            );
            continue;
        }

        let (tts, load_secs) = load(variant.file).await?;
        println!("{}: model loaded in {:.2}s", variant.label, load_secs);

        let (audio_a, took) = tts
            .synth(PARAGRAPH, Voice::new("af_heart"))
            .await
            .with_context(|| format!("{} synthesis", variant.label))?;

        audio::assert_audible(&audio_a, variant.label)?;

        let secs = audio::duration_secs(&audio_a);
        let rtf = took.as_secs_f32() / secs;
        println!(
            "{}: {} samples, {:.2}s audio in {:.2}s  ->  RTF {:.3}",
            variant.label,
            audio_a.len(),
            secs,
            took.as_secs_f32(),
            rtf
        );
        println!(
            "{}: RMS {:.4}, peak {:.4}",
            variant.label,
            audio::rms(&audio_a),
            audio::peak(&audio_a)
        );

        // FR-2.8: a creator re-rendering line 40 of a 200-line script must not
        // get a different delivery. Compare a second run sample-for-sample.
        let (audio_b, _) = tts.synth(PARAGRAPH, Voice::new("af_heart")).await?;
        let identical = audio_a.len() == audio_b.len()
            && audio_a
                .iter()
                .zip(&audio_b)
                .all(|(x, y)| x.to_bits() == y.to_bits());
        println!("{}: deterministic across runs: {identical}", variant.label);

        let wav = out_dir.join(format!("m0-{}.wav", variant.label));
        audio::write_wav(&wav, &audio_a)?;
        println!("{}: wrote {}\n", variant.label, wav.display());
    }

    // A/B listening material for the int8-vs-fp32 decision (A-4, R-6).
    println!(
        "A/B samples written to {} for the int8 vs fp32 quality call.",
        out_dir.display()
    );
    Ok(())
}
