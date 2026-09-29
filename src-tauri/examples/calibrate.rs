//! Calibrate the speech duration estimate against real renders.
//!
//! For each voice, renders a varied corpus one line per call, then fits
//! `audio_secs = a * units + b * calls` for two choices of unit: characters of
//! normalised text and phonemes. Reports the fitted constants and the per-script
//! error of each, which is what decides the model `estimate.rs` ships.
//!
//!     calibrate [voice ...]      # default: every installed voice

use std::path::PathBuf;
use textaudible::engine::{KokoroEngine, SynthesisEngine, SynthesisRequest};
use textaudible::{normalize, segment};

/// Scripts chosen to disagree with each other: plain prose, numbers and
/// prices, short punchy lines, questions, lists, and names.
const CORPUS: &[&[&str]] = &[
    &[
        "Welcome back to the channel. Today we are looking at three ways to cut your render times.",
        "The first one is the least obvious, and most people never find it.",
    ],
    &[
        "The plan costs 49 dollars a month, or 490 dollars a year.",
        "That works out at about 1.35 dollars a day for 20,000 words.",
    ],
    &["Stop.", "Breathe.", "Now try again, slowly this time."],
    &[
        "Have you ever wondered why your exports take so long?",
        "What if the answer was a single checkbox?",
    ],
    &[
        "First, open the settings. Second, find the export tab. Third, change the encoder.",
        "Finally, save the preset so you never have to do this again.",
    ],
    &[
        "On 17 September 2026 at 9:30, the team shipped version 2.4 to 3,000 users.",
        "By the 3rd of October, 85 percent had upgraded.",
    ],
    &[
        "Daniel Kahneman described two systems of thinking, one fast and one slow.",
        "Most of our editing decisions come from the fast one, which is why they feel so confident.",
    ],
    &[
        "Microphone placement matters more than the microphone itself. \
         Move it closer, angle it slightly off axis, and keep it there. \
         Your listeners will not know why it sounds better, only that it does.",
    ],
    &[
        "Good morning.",
        "This is a short update on the project.",
        "Everything is on schedule, and the next review is on Friday.",
    ],
    &[
        "Compression is not a volume knob. It narrows the gap between the loudest and quietest \
         parts of a recording, so that speech sits at a steady level without constant riding of \
         the fader. Used well, nobody notices it. Used badly, everything sounds tired.",
    ],
];

struct Sample {
    script: usize,
    chars: f64,
    phonemes: f64,
    audio: f64,
}

/// Least squares fit of `y = a * x + b * calls` over whole scripts.
fn fit(rows: &[(f64, f64, f64)]) -> (f64, f64) {
    let (mut sxx, mut sxc, mut scc, mut sxy, mut scy) = (0.0, 0.0, 0.0, 0.0, 0.0);
    for &(x, c, y) in rows {
        sxx += x * x;
        sxc += x * c;
        scc += c * c;
        sxy += x * y;
        scy += c * y;
    }
    let det = sxx * scc - sxc * sxc;
    ((sxy * scc - scy * sxc) / det, (sxx * scy - sxc * sxy) / det)
}

/// Error is leave-one-out: each script is predicted by a fit that never saw
/// it, so the figure says how the model does on a script it has not met.
fn report(label: &str, per_script: &[(f64, f64, f64)]) {
    let (a, b) = fit(per_script);
    let errors: Vec<f64> = (0..per_script.len())
        .map(|i| {
            let rest: Vec<_> = per_script
                .iter()
                .enumerate()
                .filter(|&(j, _)| j != i)
                .map(|(_, r)| *r)
                .collect();
            let (ai, bi) = fit(&rest);
            let (x, c, y) = per_script[i];
            ((ai * x + bi * c) - y) / y * 100.0
        })
        .collect();
    let mean_abs = errors.iter().map(|e| e.abs()).sum::<f64>() / errors.len() as f64;
    let worst = errors.iter().fold(0.0f64, |m, e| m.max(e.abs()));
    println!(
        "  {label:<9} secs/unit={a:.5} units/sec={:.2} secs/call={b:.3} \
         mean_abs_err={mean_abs:.1}% worst={worst:.1}%",
        1.0 / a
    );
}

#[tokio::main]
async fn main() {
    textaudible::guards::apply_all();
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .map(PathBuf::from)
        .unwrap_or_default();
    #[cfg(windows)]
    textaudible::onnxruntime::set_library_path(textaudible::onnxruntime::vendor_dll(&root));
    let engine = KokoroEngine::load(&root.join("models/model.onnx"), &root.join("voices"))
        .await
        .unwrap_or_else(|e| panic!("load failed: {e}"));

    let mut voices: Vec<String> = std::env::args().skip(1).collect();
    if voices.is_empty() {
        voices = engine.voices();
    }

    for voice in voices {
        let mut samples = Vec::new();
        for (script, lines) in CORPUS.iter().enumerate() {
            for line in *lines {
                let spoken = normalize::normalize(line);
                let phonemes: usize = segment::segments(line)
                    .iter()
                    .filter_map(|s| kokoro_en::g2p(s, false).ok())
                    .map(|p| p.chars().count())
                    .sum();
                let audio = engine
                    .synthesize(&SynthesisRequest::new(*line, voice.as_str()))
                    .await
                    .unwrap_or_else(|e| panic!("{voice}: {e}"));
                samples.push(Sample {
                    script,
                    chars: spoken.trim().chars().count() as f64,
                    phonemes: phonemes as f64,
                    audio: audio.duration_secs() as f64,
                });
            }
        }

        let by_script = |unit: fn(&Sample) -> f64| -> Vec<(f64, f64, f64)> {
            (0..CORPUS.len())
                .map(|i| {
                    let rows: Vec<&Sample> = samples.iter().filter(|s| s.script == i).collect();
                    (
                        rows.iter().map(|s| unit(s)).sum(),
                        rows.len() as f64,
                        rows.iter().map(|s| s.audio).sum(),
                    )
                })
                .collect()
        };

        let total: f64 = samples.iter().map(|s| s.audio).sum();
        println!("voice={voice} audio_total_s={total:.1}");
        report("chars", &by_script(|s| s.chars));
        report("phonemes", &by_script(|s| s.phonemes));
    }
}
