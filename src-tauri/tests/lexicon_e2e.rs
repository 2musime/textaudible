//! The G2P chain end to end (FR-1.5): user lexicon → CMUdict → letter rules.
//!
//! Uses the six terms still failing the gauntlet after normalisation, which are
//! the cases the lexicon exists to fix.

use textaudible::lexicon::Lexicon;
use textaudible::normalize::normalize;

fn phonemes_with(lex: &Lexicon, text: &str) -> String {
    textaudible::guards::apply_all();
    // Same order as the command layer: lexicon first, then normalisation.
    let spoken = normalize(&lex.apply(text));
    kokoro_en::g2p(&spoken, false).unwrap_or_default()
}

fn looks_letter_spelled(spoken: &str, phonemes: &str) -> bool {
    let letters = spoken.chars().filter(|c| c.is_ascii_alphabetic()).count();
    letters >= 3 && phonemes.chars().count() >= letters * 2
}

#[test]
fn lexicon_fixes_the_remaining_gauntlet_failures() {
    // Respellings verified by ear against the real engine.
    let fixes = [
        ("TikTok", "Tick Tock"),
        ("Patreon", "Pay tree on"),
        ("Shopify", "Shop if eye"),
        ("Spotify", "Spot if eye"),
        ("Huberman", "Hoo ber man"),
        // Composed of real words: "Kah"/"Cahn"/"Kaanuh" are all letter-spelled
        // because they are not words the dictionary knows.
        ("Kahneman", "Con uh man"),
    ];

    let mut lex = Lexicon::default();
    for (w, r) in fixes {
        lex.set(w, r).expect("valid entry");
    }

    let mut still_failing = Vec::new();
    for (word, respelling) in fixes {
        let before = phonemes_with(&Lexicon::default(), word);
        let after = phonemes_with(&lex, word);

        assert_ne!(before, after, "lexicon did not change {word}");

        if looks_letter_spelled(respelling, &after) {
            still_failing.push(format!("  {word:<10} -> {respelling:<14} {after}"));
        } else {
            println!("  fixed: {word:<10} -> {respelling:<14} {after}");
        }
    }

    assert!(
        still_failing.is_empty(),
        "respellings that still letter-spell:\n{}",
        still_failing.join("\n")
    );
}

#[test]
fn lexicon_overrides_win_over_built_in_normalisation() {
    let mut lex = Lexicon::default();
    // A user who wants "km" read as "kay em" must get it, even though
    // normalisation would otherwise say "kilometres".
    lex.set("km", "kay em").expect("entry");
    let out = phonemes_with(&lex, "a 5 km run");
    assert!(
        !out.contains("kˈɪləmˌiːɾɚz"),
        "built-in rule overrode the user: {out}"
    );
}

#[test]
fn an_empty_lexicon_changes_nothing() {
    let plain = phonemes_with(&Lexicon::default(), "An ordinary sentence.");
    textaudible::guards::apply_all();
    let direct = kokoro_en::g2p(&normalize("An ordinary sentence."), false).unwrap_or_default();
    assert_eq!(plain, direct);
}
