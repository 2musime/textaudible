//! End-to-end: does normalisation actually fix the phonemes?
//!
//! The unit tests in `normalize` prove the text transforms. These prove the
//! transform reaches the phonemiser and changes what is spoken, which is the
//! thing the user hears. Each case was observed failing in the M0 probe.

use textaudible::normalize::normalize;

/// Phonemise the way the engine does, with the same guards applied.
fn phonemes(text: &str) -> String {
    textaudible::guards::apply_all();
    kokoro_en::g2p(&normalize(text), false).unwrap_or_default()
}

fn raw_phonemes(text: &str) -> String {
    textaudible::guards::apply_all();
    kokoro_en::g2p(text, false).unwrap_or_default()
}

/// Compare on the consonant skeleton. Misaki varies vowel symbols (ə/ᵻ, t/ɾ,
/// ɚ/əɹ) between contexts, so asserting exact IPA makes tests brittle without
/// making them stricter.
fn skeleton(ipa: &str) -> String {
    ipa.chars()
        .filter(|c| c.is_alphabetic())
        .filter(|c| !"aeiouəɪʊɛɔɑæʌɜɚɐᵻoiu".contains(*c))
        .collect()
}

fn says(ipa: &str, expected_ipa: &str) -> bool {
    skeleton(ipa).contains(&skeleton(expected_ipa))
}

#[test]
fn ordinals_no_longer_spell_their_suffix() {
    // Was: "one sunt, two ND and three RD".
    let out = phonemes("The 1st, 2nd and 3rd");
    assert!(out.contains("fˈɜːst"), "expected 'first' in {out}");
    assert!(!out.contains("ˌɛndˈiː"), "still spelling 'ND': {out}");
    assert!(!out.contains("ˌɑːɹdˈiː"), "still spelling 'RD': {out}");
}

#[test]
fn units_are_words_not_letters() {
    let out = phonemes("A 5km run");
    assert!(says(&out, "kˈɪləmˌiːɾɚz"), "expected kilometres: {out}");
    assert!(!out.contains("kˌeɪˈɛm"), "still spelling K M: {out}");
}

#[test]
fn negative_numbers_keep_their_sign() {
    let out = phonemes("-5 degrees");
    assert!(out.contains("mˈaɪnəs"), "expected 'minus': {out}");
}

#[test]
fn degree_symbol_is_spoken() {
    let out = phonemes("Set to 20°C");
    assert!(
        out.contains("dᵻɡɹˈiːz") || out.contains("dɪɡɹˈiːz"),
        "expected 'degrees': {out}"
    );
}

#[test]
fn versus_is_not_viz() {
    let out = phonemes("Rust vs. Go");
    assert!(says(&out, "vˈɜːsᵻz"), "expected 'versus': {out}");
    assert!(!out.starts_with("vˈiz"), "still reading 'viz': {out}");
}

#[test]
fn handles_are_no_longer_letter_spelled() {
    let before = raw_phonemes("Follow @creatorhandle");
    let after = phonemes("Follow @creatorhandle");
    assert!(
        after.len() < before.len(),
        "expected fewer phonemes\nbefore: {before}\nafter:  {after}"
    );
    assert!(
        after.contains("æɾ") || after.contains("æt"),
        "expected 'at': {after}"
    );
    // The handle itself is now words, not letters.
    assert!(
        says(&after, "kɹiːˈeɪɾɚ hˈændəl"),
        "expected 'creator handle': {after}"
    );
}

#[test]
fn domains_say_dot_com() {
    let out = phonemes("Visit textaudible.com now");
    assert!(
        out.contains("dˈɑːt") || out.contains("dˈɒt"),
        "expected 'dot': {out}"
    );
}

#[test]
fn dates_gain_a_spoken_month() {
    let out = phonemes("On 17/09/2026 we ship.");
    assert!(says(&out, "sɛptˈɛmbəɹ"), "expected 'September': {out}");
}

/// Guards the decision recorded in normalize: things already correct upstream
/// must not be disturbed.
#[test]
fn currency_still_works_after_normalisation() {
    let out = phonemes("It costs $49.99 today.");
    assert!(out.contains("dˈɑːlɚz"), "expected 'dollars': {out}");
    assert!(out.contains("sˈɛnts"), "expected 'cents': {out}");
}

#[test]
fn acronyms_are_unchanged() {
    let out = phonemes("NASA and the API");
    assert!(out.contains("nˈæsə"), "NASA must stay a word: {out}");
}
