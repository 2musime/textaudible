//! WAV writing and signal checks for the spike.
//!
//! Kokoro emits mono f32 PCM at 24 kHz. We write 16-bit PCM because that is
//! what creators' editing tools expect, and because a malformed-but-valid
//! header is a failure mode worth catching early: a silent WAV of the right
//! length passes a naive "file exists" check while being useless.

use anyhow::{Context, Result, bail};
use std::path::Path;

pub const SAMPLE_RATE: u32 = 24_000;

/// Amplitude below which we treat output as silence. Kokoro speech sits well
/// above this; digital silence and near-silence sit below it.
const SILENCE_RMS_FLOOR: f32 = 1e-4;

pub fn write_wav(path: &Path, samples: &[f32]) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).context("creating output directory")?;
    }
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: SAMPLE_RATE,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut writer = hound::WavWriter::create(path, spec)
        .with_context(|| format!("creating {}", path.display()))?;
    for &s in samples {
        // Clamp before scaling: Kokoro can overshoot [-1, 1] slightly, and
        // wrapping instead of clipping turns a loud peak into a loud click.
        let clamped = s.clamp(-1.0, 1.0);
        writer
            .write_sample((clamped * i16::MAX as f32) as i16)
            .context("writing sample")?;
    }
    writer.finalize().context("finalising WAV")?;
    Ok(())
}

pub fn rms(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let sum: f64 = samples.iter().map(|&s| (s as f64) * (s as f64)).sum();
    ((sum / samples.len() as f64).sqrt()) as f32
}

pub fn peak(samples: &[f32]) -> f32 {
    samples.iter().fold(0.0f32, |m, &s| m.max(s.abs()))
}

pub fn duration_secs(samples: &[f32]) -> f32 {
    samples.len() as f32 / SAMPLE_RATE as f32
}

/// Rejects the "valid WAV containing nothing" failure mode (SRS FR-2.6).
pub fn assert_audible(samples: &[f32], label: &str) -> Result<()> {
    if samples.is_empty() {
        bail!("{label}: engine returned zero samples");
    }
    let r = rms(samples);
    if r < SILENCE_RMS_FLOOR {
        bail!("{label}: output is silent (RMS {r:.3e} below floor {SILENCE_RMS_FLOOR:.0e})");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn silence_is_rejected() {
        assert!(assert_audible(&[0.0; 1000], "test").is_err());
        assert!(assert_audible(&[], "test").is_err());
    }

    #[test]
    fn speech_like_signal_is_accepted() {
        let tone: Vec<f32> = (0..2400).map(|i| (i as f32 * 0.26).sin() * 0.3).collect();
        assert!(assert_audible(&tone, "test").is_ok());
        assert!(rms(&tone) > 0.1);
        assert!(peak(&tone) <= 1.0);
    }

    #[test]
    fn duration_matches_sample_rate() {
        assert!((duration_secs(&vec![0.0; SAMPLE_RATE as usize]) - 1.0).abs() < 1e-6);
    }
}
