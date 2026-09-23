//! Speech length predicted from text, before any synthesis runs.
//!
//! Used to bound work up front: how long a preview may be, and how long one
//! synthesis call may take before it is treated as stuck.

/// Characters of spoken text per second of audio at speed 1.0.
///
/// Measured 22 Sep 2026: 3,456 characters of prose produced 148.2 s with
/// `af_heart`. See the capacity table in `docs/benchmarks/M0-baseline.md`.
pub const CHARS_PER_SEC: f32 = 23.3;

/// Estimated seconds of speech for `text` at `speed`.
///
/// Counts the text after our normalisation. Plain digits and currency are
/// expanded later, inside kokoro-en's G2P, so a digit-heavy line is under
/// estimated here. That matters for accuracy, not safety: timeouts carry a
/// 30 s floor and a 4x margin.
pub fn speech_secs(text: &str, speed: f32) -> f32 {
    let spoken = crate::normalize::normalize(text);
    spoken.trim().chars().count() as f32 / CHARS_PER_SEC / speed.max(0.1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_text_is_no_speech() {
        assert_eq!(speech_secs("   ", 1.0), 0.0);
    }

    #[test]
    fn faster_speech_is_shorter() {
        let t = "Most editors leave this setting on its default value.";
        assert!(speech_secs(t, 2.0) < speech_secs(t, 1.0));
    }

    #[test]
    fn a_minute_of_prose_estimates_near_a_minute() {
        let t = "a".repeat(CHARS_PER_SEC as usize * 60);
        assert!((speech_secs(&t, 1.0) - 60.0).abs() < 1.0);
    }
}
