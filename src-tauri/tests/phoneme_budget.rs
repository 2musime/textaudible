//! The phoneme ceiling, and the crash it exists to prevent.
//!
//! `kokoro-en` 0.1.5 selects a voice style vector with `pack[tokens.len() - 1]`
//! against a pack of exactly 510 rows, while `get_token_ids` adds a leading and
//! a trailing token. A phoneme string of 509 characters therefore indexes 510
//! into 510 rows:
//!
//! ```text
//! index out of bounds: the len is 510 but the index is 510
//! ```
//!
//! Upstream chunks at 510 phoneme characters, two past its own data, so the
//! crash is reachable from ordinary long text. These tests pin the arithmetic
//! and prove `segment::segments` keeps every piece inside the safe range.

use textaudible::normalize;
use textaudible::segment;

/// Longest phoneme string that cannot panic. Mirrors `segment::MAX_PHONEMES`,
/// restated here so a change to that constant has to be deliberate.
const SAFE_PHONEMES: usize = 508;

fn phoneme_len(text: &str) -> usize {
    kokoro_en::g2p(text, false)
        .map(|p| p.chars().count())
        .unwrap_or(0)
}

/// The pack really is 510 rows, so the ceiling is arithmetic, not taste.
#[test]
fn a_voice_pack_has_exactly_510_style_rows() {
    let voices = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .map(|p| p.join("voices/af_heart.bin"))
        .unwrap_or_default();
    let Ok(meta) = std::fs::metadata(&voices) else {
        eprintln!("SKIPPING: voices absent, run scripts/fetch-models.sh");
        return;
    };
    // 510 rows x 256 f32 x 4 bytes.
    assert_eq!(meta.len(), 510 * 256 * 4);
}

/// Characters are a poor proxy for phonemes, which is why the budget cannot be
/// a character count alone.
#[test]
fn expansion_from_characters_to_phonemes_is_not_one_to_one() {
    let digits = "0.30 1000 20000 17/09/2026 3:45pm 99.95 ".repeat(6);
    let spoken = normalize::normalize(&digits);
    let ratio = phoneme_len(&spoken) as f64 / spoken.chars().count().max(1) as f64;
    eprintln!("  digit-dense ratio {ratio:.2}");
    assert!(
        ratio > 2.0,
        "expected heavy expansion on digits, got {ratio:.2}"
    );
}

/// The property that keeps the app alive.
#[test]
fn no_segment_exceeds_the_phoneme_ceiling() {
    let cases: Vec<String> = vec![
        // Prose long enough to be chunked upstream.
        "Most editors leave this setting on its default value. ".repeat(40),
        // Digit-dense, where expansion is worst.
        "0.30 1000 20000 17/09/2026 3:45pm 99.95 ".repeat(30),
        // Acronyms, which normalisation spells out letter by letter.
        "NASA USB API HTTP JSON SQL HTML CSS GPU CPU RAM SSD ".repeat(20),
        // No sentence punctuation at all, so only the word-boundary fallback
        // can break it up.
        "alpha bravo charlie delta echo foxtrot golf hotel ".repeat(40),
        // One enormous unbroken run of figures.
        "1234567890 ".repeat(60),
    ];

    for case in &cases {
        let spoken = normalize::normalize(case);
        let parts = segment::segments(&spoken);
        assert!(!parts.is_empty(), "no segments for a non-empty line");

        for (i, part) in parts.iter().enumerate() {
            let n = phoneme_len(part);
            assert!(
                n <= SAFE_PHONEMES,
                "segment {i} of {} phonemes exceeds the {SAFE_PHONEMES} ceiling \
                 and would panic in kokoro-en: {:?}",
                n,
                &part[..part.len().min(60)]
            );
        }
        eprintln!(
            "  {:>5} chars -> {:>3} segments, longest {:>3} phonemes",
            spoken.chars().count(),
            parts.len(),
            parts.iter().map(|p| phoneme_len(p)).max().unwrap_or(0)
        );
    }
}

/// Splitting must never lose or reorder words, however deep it recurses.
#[test]
fn enforcing_the_ceiling_preserves_the_script() {
    let line = "0.30 1000 20000 17/09/2026 3:45pm 99.95 ".repeat(30);
    let spoken = normalize::normalize(&line);
    let rejoined: Vec<String> = segment::segments(&spoken)
        .iter()
        .flat_map(|s| s.split_whitespace().map(str::to_owned).collect::<Vec<_>>())
        .collect();
    let original: Vec<String> = spoken.split_whitespace().map(str::to_owned).collect();
    assert_eq!(rejoined, original);
}
