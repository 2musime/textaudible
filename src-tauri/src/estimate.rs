//! Speech length predicted from text, before any synthesis runs (FR-4.13).
//!
//! # Model
//!
//! `audio = secs_per_phoneme * phonemes + secs_per_call * calls`, with both
//! constants fitted per voice by `examples/calibrate.rs` (23 Sep 2026, ten
//! varied scripts, leave-one-out error). Phonemes, not characters: across the
//! six voices the phoneme model missed by 2.5 to 7.2% on average against 10.6
//! to 11.7% for characters, mostly because digits and currency expand inside
//! G2P, long after any character count is taken.
//!
//! # A correction
//!
//! Earlier docs gave 23.3 characters per second of audio. That figure came
//! from `spike lenscan`, which divided by the synthesis time `kokoro-en`
//! returns rather than by the audio's length. Measured from real WAV files,
//! prose runs near 16 to 17 characters per second.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

/// Fitted per voice: seconds per phoneme, seconds per synthesis call.
const RATES: &[(&str, f32, f32)] = &[
    ("af_bella", 0.05819, 0.658),
    ("af_heart", 0.05571, 0.557),
    ("am_adam", 0.05348, 0.712),
    ("am_michael", 0.06158, 0.718),
    ("bf_emma", 0.05196, 0.794),
    ("bm_george", 0.05905, 0.851),
];

/// Characters per second assumed where only a cheap bound is needed, such as
/// time limits. Slower than every measured voice, so bounds err long.
pub const ROUGH_CHARS_PER_SEC: f32 = 14.0;

/// Characters of spoken text one synthesis call usually holds, so a line's
/// call count can be estimated before it is segmented (`segment::BUDGET`).
const CHARS_PER_CALL: usize = 400;

/// Render speed assumed before this machine has been measured: wall seconds
/// per second of audio. Replaced by the first real render (state.rs).
///
/// Two engines on four cores measured 0.29 to 0.57 across layouts and load
/// (bench-sizing, 23 Sep 2026). The busy end is the honest default, since
/// people render with other apps open.
pub const DEFAULT_RENDER_RTF: f32 = 0.55;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VoiceRate {
    pub secs_per_phoneme: f32,
    pub secs_per_call: f32,
}

/// Constants for a voice. An unknown voice gets the mean of the known ones.
pub fn rate(voice: &str) -> VoiceRate {
    match RATES.iter().find(|(v, _, _)| *v == voice) {
        Some((_, p, c)) => VoiceRate {
            secs_per_phoneme: *p,
            secs_per_call: *c,
        },
        None => {
            let n = RATES.len() as f32;
            VoiceRate {
                secs_per_phoneme: RATES.iter().map(|r| r.1).sum::<f32>() / n,
                secs_per_call: RATES.iter().map(|r| r.2).sum::<f32>() / n,
            }
        }
    }
}

/// Phonemes in text as the engine will speak it, after normalisation.
///
/// G2P costs milliseconds per sentence, and the estimate reruns on every pause
/// in typing, so counts are remembered per sentence. Memory only: nothing
/// here reaches disk (C5).
pub fn phonemes(text: &str) -> usize {
    static SEEN: LazyLock<Mutex<HashMap<String, usize>>> = LazyLock::new(Default::default);
    const MAX_SEEN: usize = 8192;

    let spoken = crate::normalize::normalize(text);
    let spoken = spoken.trim();
    if spoken.is_empty() {
        return 0;
    }
    if let Some(n) = SEEN.lock().ok().and_then(|m| m.get(spoken).copied()) {
        return n;
    }
    let n = kokoro_en::g2p(spoken, false)
        .map(|p| p.chars().count())
        // Prose runs close to one phoneme per character.
        .unwrap_or_else(|_| spoken.chars().count());
    if let Ok(mut m) = SEEN.lock() {
        if m.len() >= MAX_SEEN {
            m.clear();
        }
        m.insert(spoken.to_owned(), n);
    }
    n
}

/// Seconds of speech for a sentence, excluding per-call overhead.
pub fn sentence_secs(text: &str, voice: &str, speed: f32) -> f32 {
    rate(voice).secs_per_phoneme * phonemes(text) as f32 / speed.max(0.1)
}

/// Overhead of the synthesis calls a line of `chars` spoken characters needs.
pub fn line_overhead_secs(chars: usize, voice: &str, speed: f32) -> f32 {
    if chars == 0 {
        return 0.0;
    }
    let calls = chars.div_ceil(CHARS_PER_CALL);
    rate(voice).secs_per_call * calls as f32 / speed.max(0.1)
}

/// Seconds of speech for a whole piece of text spoken as one line.
pub fn speech_secs(text: &str, voice: &str, speed: f32) -> f32 {
    let chars = text.trim().chars().count();
    sentence_secs(text, voice, speed) + line_overhead_secs(chars, voice, speed)
}

/// A cheap upper bound, for time limits where G2P would be wasted effort.
pub fn rough_secs(text: &str, speed: f32) -> f32 {
    text.trim().chars().count() as f32 / ROUGH_CHARS_PER_SEC / speed.max(0.1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_text_is_no_speech() {
        assert_eq!(speech_secs("   ", "af_heart", 1.0), 0.0);
    }

    #[test]
    fn faster_speech_is_shorter() {
        let t = "Most editors leave this setting on its default value.";
        assert!(speech_secs(t, "af_heart", 2.0) < speech_secs(t, "af_heart", 1.0));
    }

    #[test]
    fn digits_count_as_they_are_spoken() {
        // The character model could not see this; phonemes can.
        assert!(phonemes("1234567") > phonemes("abcdefg"));
    }

    #[test]
    fn a_minute_of_prose_estimates_near_a_minute() {
        // ~16.7 characters per second, measured from real WAV files.
        let sentence = "Most editors leave this setting on its default value. ";
        let text = sentence.repeat(1000 / sentence.len() + 1);
        let secs = speech_secs(&text, "af_heart", 1.0);
        let expected = text.len() as f32 / 16.7;
        assert!(
            (secs - expected).abs() / expected < 0.2,
            "{secs:.1} s against {expected:.1} s"
        );
    }

    #[test]
    fn unknown_voices_get_a_middle_rate() {
        let r = rate("nobody");
        assert!(r.secs_per_phoneme > 0.05 && r.secs_per_phoneme < 0.062);
    }
}
