//! TextAudible M0 feasibility spike.
//!
//! Standalone, no UI. Answers the Phase 0 gate questions and is then discarded:
//! nothing here is production code and nothing depends on it.

mod audio;
mod bench;
mod gauntlet;
mod guards;
// Fakes espeak-ng with a shell script and reads argv the Unix way.
#[cfg(unix)]
mod leaktest;
mod lenscan;
mod normprobe;
mod synth;

use anyhow::{Context, Result};
use kokoro_en::{G2pEspeakCapability, KokoroTts, Voice, g2p_espeak_capability};
use std::path::Path;

const MODEL_DIR: &str = "models";
const SAMPLE_RATE: u32 = 24_000;

#[tokio::main]
async fn main() -> Result<()> {
    let cmd = std::env::args().nth(1);

    // C5: must run before any G2P call, on every entry point. The `leaktest`
    // subcommand manages the variable itself, because its whole purpose is to
    // compare guarded against unguarded behaviour.
    if cmd.as_deref() != Some("leaktest") {
        guards::apply_all();
    }
    #[cfg(windows)]
    guards::load_cpu_onnxruntime();

    match cmd.as_deref() {
        Some("probe") => probe().await,
        Some("synth") => synth::run(std::path::Path::new("bench-out")).await,
        Some("gauntlet") => gauntlet::run(),
        Some("normprobe") => normprobe::run(),
        Some("lenscan") => lenscan::run().await,
        // One variant per process: RSS is only meaningful in a fresh address
        // space, because the allocator does not return freed engine memory to
        // the OS, which made the second variant's figures meaningless.
        Some("bench") => {
            bench::report_host();
            match std::env::args().nth(2).as_deref() {
                Some("int8") => bench::run("model_quantized.onnx", "int8").await,
                _ => bench::run("model.onnx", "fp32").await,
            }
        }
        #[cfg(unix)]
        Some("leaktest") => {
            leaktest::run(false, true)?;
            leaktest::run(false, false)?;
            leaktest::run(true, false)?;
            Ok(())
        }
        Some(other) => {
            eprintln!("unknown subcommand: {other}");
            eprintln!("usage: spike <probe|synth|bench|gauntlet|leaktest>");
            std::process::exit(2);
        }
        None => {
            eprintln!("usage: spike <probe|synth|bench|gauntlet|leaktest>");
            std::process::exit(2);
        }
    }
}

/// Reports the environment facts the M0 baseline has to record: which G2P mode
/// the build actually lands in, and whether the C5 guard had anything to defend
/// against on this machine.
async fn probe() -> Result<()> {
    println!("== TextAudible M0 spike: capability probe ==");

    let espeak_on_path = guards::system_espeak_present();
    println!("system espeak-ng on PATH ..... {espeak_on_path}");

    // Read back through kokoro-en's own capability check, so the recorded value
    // is the crate's view rather than our assumption about it.
    let capability = g2p_espeak_capability();
    let mode = match capability {
        G2pEspeakCapability::KokoroJsParity => "KokoroJsParity (espeak reachable)",
        G2pEspeakCapability::DegradedMisakiOnly => "DegradedMisakiOnly (OOV letter-spelled)",
    };
    println!("kokoro-en G2P capability ..... {mode}");

    if espeak_on_path && matches!(capability, G2pEspeakCapability::DegradedMisakiOnly) {
        println!("  -> guard effective: espeak-ng present but unreachable by the crate");
    }

    let model = Path::new(MODEL_DIR).join("model_quantized.onnx");
    let voices = std::path::PathBuf::from("voices");
    if !model.exists() {
        println!(
            "\nmodel not fetched yet ({}). Run scripts/fetch-models.sh.",
            model.display()
        );
        return Ok(());
    }

    // Both parameters share one generic `P`, so they must be the same type.
    let tts = KokoroTts::new(model.clone(), voices)
        .await
        .with_context(|| format!("loading Kokoro model from {}", model.display()))?;
    let (audio, took) = tts
        .synth("Probe.", Voice::new("af_heart"))
        .await
        .context("probe synthesis failed")?;
    println!(
        "\nengine loaded; probe synth {} samples ({:.2}s audio) in {:?}",
        audio.len(),
        audio.len() as f32 / SAMPLE_RATE as f32,
        took
    );
    Ok(())
}
