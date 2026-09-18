//! TextAudible M0 feasibility spike.
//!
//! Standalone, no UI. Answers the Phase 0 gate questions and is then discarded:
//! nothing here is production code and nothing depends on it.

mod espeak_guard;
mod leaktest;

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
        espeak_guard::enforce_no_subprocess_g2p();
    }

    match cmd.as_deref() {
        Some("probe") => probe().await,
        Some("leaktest") => {
            leaktest::run(false, true)?;
            leaktest::run(false, false)?;
            leaktest::run(true, false)?;
            Ok(())
        }
        Some(other) => {
            eprintln!("unknown subcommand: {other}");
            eprintln!("usage: spike <probe|leaktest>");
            std::process::exit(2);
        }
        None => {
            eprintln!("usage: spike <probe|leaktest>");
            std::process::exit(2);
        }
    }
}

/// Reports the environment facts the M0 baseline has to record: which G2P mode
/// the build actually lands in, and whether the C5 guard had anything to defend
/// against on this machine.
async fn probe() -> Result<()> {
    println!("== TextAudible M0 spike: capability probe ==");

    let espeak_on_path = espeak_guard::system_espeak_present();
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

    let model = Path::new(MODEL_DIR).join("model.onnx");
    let voices = Path::new(MODEL_DIR).join("voices");
    if !model.exists() {
        println!(
            "\nmodel not fetched yet ({}). Run scripts/fetch-models.sh.",
            model.display()
        );
        return Ok(());
    }

    let tts = KokoroTts::new(&model, &voices)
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
