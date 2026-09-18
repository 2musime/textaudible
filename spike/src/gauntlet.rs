//! Creator-vocabulary gauntlet — brief §7 item 7.
//!
//! Runs the fixture through kokoro-en's G2P and reports what it gets wrong.
//! No model is needed: `kokoro_en::g2p` is text-to-phonemes only.
//!
//! The failure signal is letter-spelling. With the C5 guard applied there is no
//! espeak backend, so kokoro-en runs in DegradedMisakiOnly mode and spells
//! unknown words letter by letter. Detecting that tells us exactly which terms
//! need the user lexicon, CMUdict or a neural G2P to handle.

use anyhow::{Context, Result};
use std::collections::BTreeMap;

const FIXTURE: &str = include_str!("../tests/fixtures/gauntlet.tsv");

pub struct Entry {
    pub term: String,
    pub category: String,
    pub note: String,
}

pub fn load_fixture() -> Vec<Entry> {
    FIXTURE
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter_map(|l| {
            let mut parts = l.split('\t');
            Some(Entry {
                term: parts.next()?.trim().to_string(),
                category: parts.next().unwrap_or("").trim().to_string(),
                note: parts.next().unwrap_or("").trim().to_string(),
            })
        })
        .collect()
}

/// What letter-spelling means for a given category.
///
/// Letter-spelling is not failure by itself: FR-1.2 requires API and USB to be
/// spelled out. Judging it uniformly counted every correct spell-out as a
/// failure and inflated the failure rate from 19% to 34%.
#[derive(PartialEq)]
enum Expect {
    /// Spelling out is the correct answer (API, SEO, USB).
    SpellIsCorrect,
    /// Spelling out means the G2P gave up (brands, names, handles).
    SpellIsFailure,
    /// Mixed letters and digits; correctness needs a human ear.
    NeedsReview,
}

fn expectation(category: &str) -> Expect {
    match category {
        "acronym-spelled" => Expect::SpellIsCorrect,
        "model-number" | "mixed" => Expect::NeedsReview,
        _ => Expect::SpellIsFailure,
    }
}

/// Heuristic for "the G2P gave up and spelled it out".
///
/// `letters_to_ipa` emits each letter as its own name, so a spelled result has
/// roughly as many stress-marked groups as the input has letters. A genuinely
/// phonemised word is much shorter than its spelling.
fn looks_letter_spelled(term: &str, phonemes: &str) -> bool {
    let letters = term.chars().filter(|c| c.is_ascii_alphabetic()).count();
    if letters < 3 {
        return false;
    }
    // Each spelled letter contributes its own vowel nucleus, so phoneme length
    // grows with letter count instead of syllable count.
    phonemes.chars().count() >= letters * 2
}

pub fn run() -> Result<()> {
    let entries = load_fixture();
    println!("== creator-vocabulary gauntlet ==");
    println!("terms: {}\n", entries.len());

    let mut by_category: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    let mut failures: Vec<(String, String, String, String)> = Vec::new();

    for e in &entries {
        let phonemes = kokoro_en::g2p(&e.term, false)
            .with_context(|| format!("G2P failed outright for {:?}", e.term))
            .unwrap_or_else(|_| String::new());

        let spelled = looks_letter_spelled(&e.term, &phonemes);
        let empty = phonemes.trim().is_empty();
        let expect = expectation(&e.category);
        let failed = empty
            || (spelled && expect == Expect::SpellIsFailure)
            || (!spelled && expect == Expect::SpellIsCorrect);
        let review = expect == Expect::NeedsReview;

        let slot = by_category.entry(e.category.clone()).or_insert((0, 0));
        slot.0 += 1;
        if failed {
            slot.1 += 1;
            failures.push((
                e.term.clone(),
                e.category.clone(),
                phonemes.clone(),
                e.note.clone(),
            ));
        }

        let mark = if failed {
            "   <-- FAIL"
        } else if review {
            "   (review)"
        } else {
            ""
        };
        println!("  {:<16} {:<18} {}{}", e.term, e.category, phonemes, mark);
    }

    println!("\n-- by category --");
    println!(
        "  {:<18} {:>6} {:>6} {:>7}",
        "category", "terms", "fail", "rate"
    );
    for (cat, (total, failed)) in &by_category {
        println!(
            "  {cat:<18} {total:>6} {failed:>6} {:>6.0}%",
            100.0 * *failed as f64 / *total as f64
        );
    }

    let total: usize = by_category.values().map(|(t, _)| t).sum();
    let failed: usize = by_category.values().map(|(_, f)| f).sum();
    println!(
        "\n  OVERALL: {failed}/{total} failing ({:.0}%)",
        100.0 * failed as f64 / total as f64
    );

    println!("\n-- OOV failure list --");
    for (term, cat, ph, note) in &failures {
        println!("  {term:<18} [{cat}] -> {ph}   ({note})");
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixture_parses() {
        let e = load_fixture();
        assert!(
            e.len() >= 50,
            "gauntlet should hold at least 50 terms, got {}",
            e.len()
        );
        assert!(e.iter().all(|x| !x.term.is_empty()));
        assert!(e.iter().any(|x| x.category == "acronym-word"));
        assert!(e.iter().any(|x| x.category == "heteronym"));
    }

    #[test]
    fn spelling_is_judged_against_category_expectation() {
        // Spelling out an initialism is the required behaviour, not a failure.
        assert!(expectation("acronym-spelled") == Expect::SpellIsCorrect);
        // Spelling out a brand name means the G2P gave up.
        assert!(expectation("brand") == Expect::SpellIsFailure);
        assert!(expectation("model-number") == Expect::NeedsReview);
    }

    #[test]
    fn spelling_heuristic_discriminates() {
        // Letter-spelled output is long relative to the word.
        assert!(looks_letter_spelled(
            "TikTok",
            "tˈiː ˈaɪ kˈeɪ tˈiː ˈoʊ kˈeɪ"
        ));
        // A real phonemisation is short.
        assert!(!looks_letter_spelled("hello", "həlˈoʊ"));
    }
}
