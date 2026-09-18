//! Creator-vocabulary regression corpus (SRS §5, M2 exit criterion).
//!
//! The M0 baseline measured 7/58 auto-detected failures with no normalisation.
//! This asserts the count does not regress, and prints the current list so the
//! remaining gaps are visible rather than merely counted.
//!
//! The fixture is the same one the M0 spike used, moved here because the
//! corpus outlives the spike.

use textaudible::normalize::normalize;

const FIXTURE: &str = include_str!("fixtures/gauntlet.tsv");

/// M0 baseline, measured 18 September 2026 with no normalisation.
/// Composition then: 4 brands, 2 names, 1 handle.
const M0_FAILURES: usize = 7;

#[derive(PartialEq)]
enum Expect {
    SpellIsCorrect,
    SpellIsFailure,
    NeedsReview,
}

fn expectation(category: &str) -> Expect {
    match category {
        // FR-1.2 requires these spelled out; spelling is the right answer.
        "acronym-spelled" => Expect::SpellIsCorrect,
        "model-number" | "mixed" => Expect::NeedsReview,
        _ => Expect::SpellIsFailure,
    }
}

/// Heuristic for "the G2P gave up and spelled it out".
///
/// Measured against the NORMALISED text, not the raw term: normalisation
/// legitimately expands input ("hello@example.com" becomes five spoken words),
/// and judging that against the original letter count flags a correct result
/// as a failure.
fn looks_letter_spelled(spoken: &str, phonemes: &str) -> bool {
    let letters = spoken.chars().filter(|c| c.is_ascii_alphabetic()).count();
    if letters < 3 {
        return false;
    }
    phonemes.chars().count() >= letters * 2
}

#[test]
fn gauntlet_does_not_regress_against_m0() {
    textaudible::guards::apply_all();

    let mut failures = Vec::new();
    let mut total = 0;

    for line in FIXTURE.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut parts = line.split('\t');
        let (Some(term), Some(category)) = (parts.next(), parts.next()) else {
            continue;
        };
        let term = term.trim();
        let category = category.trim();
        total += 1;

        let spoken = normalize(term);
        let ph = kokoro_en::g2p(&spoken, false).unwrap_or_default();

        let expect = expectation(category);

        // Where a normalisation rule fired, the term legitimately expands into
        // several words and the length heuristic misfires — it flagged
        // "17/09/2026" and "hello@example.com" as failures when both were
        // correct. Those cases are asserted properly in normalization_e2e.rs,
        // so this corpus judges only what normalisation left untouched.
        let normalised = spoken != term;
        let spelled = !normalised && looks_letter_spelled(&spoken, &ph);
        let failed = ph.trim().is_empty()
            || (spelled && expect == Expect::SpellIsFailure)
            || (!spelled && expect == Expect::SpellIsCorrect);

        if failed {
            failures.push(format!("  {term:<18} [{category}] -> {ph}"));
        }
    }

    println!(
        "gauntlet: {}/{} failing (M0 baseline {M0_FAILURES})",
        failures.len(),
        total
    );
    for f in &failures {
        println!("{f}");
    }

    assert!(
        failures.len() <= M0_FAILURES,
        "gauntlet regressed: {} failures against the M0 baseline of {M0_FAILURES}\n{}",
        failures.len(),
        failures.join("\n")
    );
}
