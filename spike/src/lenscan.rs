//! How does synthesis cost scale with the length of a single line?
//!
//! The product renders one line as one `synthesize` call. Nothing splits a
//! line into sentences. So a user who pastes a paragraph, or a whole chapter,
//! as one line gets one enormous inference. This measures what that costs.
//!
//! What matters is not the absolute time but whether RTF stays flat as the
//! line grows. Flat means length is free and splitting would buy nothing.
//! Rising means long lines are punished and the fix is to split them.

use crate::synth;
use anyhow::Result;
use kokoro_en::Voice;
use std::time::Instant;

/// One sentence, repeated to build lines of increasing length. Using the same
/// sentence throughout keeps vocabulary and phoneme mix constant, so the only
/// thing changing between rows is length.
const UNIT: &str = "Most editors leave this setting on its default value. ";

pub async fn run() -> Result<()> {
    let (tts, load_secs) = synth::load("model.onnx").await?;
    println!("model load ............. {load_secs:.2}s\n");

    println!(
        "{:>6}  {:>7}  {:>9}  {:>8}  {:>7}  {:>9}",
        "copies", "chars", "synth (s)", "audio (s)", "RTF", "s/char"
    );
    println!("{}", "-".repeat(56));

    let mut baseline_rtf = 0.0_f64;

    for copies in [1usize, 2, 4, 8, 16, 32, 64] {
        let text = UNIT.repeat(copies);
        let chars = text.chars().count();

        let started = Instant::now();
        let result = tts
            .synth(text.as_str(), Voice::new("af_heart".to_owned()))
            .await;
        let elapsed = started.elapsed().as_secs_f64();

        // A long line may not synthesise at all. That is itself a finding, so
        // report it in the table rather than aborting the scan.
        // The second value is kokoro-en's own synthesis time, not the audio
        // length. Reading it as audio made every RTF here 1.001 and put
        // speech at 23.3 chars/s; real WAVs measure ~16.7 (23 Sep 2026).
        let (samples, _took) = match result {
            Ok(v) => v,
            Err(e) => {
                println!("{copies:>6}  {chars:>7}  FAILED: {e}");
                continue;
            }
        };

        let audio_secs = samples.len() as f64 / crate::SAMPLE_RATE as f64;
        let rtf = if audio_secs > 0.0 {
            elapsed / audio_secs
        } else {
            f64::NAN
        };
        if copies == 1 {
            baseline_rtf = rtf;
        }

        println!(
            "{:>6}  {:>7}  {:>9.2}  {:>8.2}  {:>7.3}  {:>9.5}",
            copies,
            chars,
            elapsed,
            audio_secs,
            rtf,
            elapsed / chars as f64
        );
    }

    println!(
        "\nbaseline RTF at one sentence: {baseline_rtf:.3}\n\
         Flat RTF down the column means length costs nothing extra and\n\
         splitting long lines would only buy parallelism. Rising RTF means\n\
         long lines are penalised and splitting is a real speedup."
    );
    Ok(())
}
