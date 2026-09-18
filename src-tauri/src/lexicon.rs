//! User pronunciation dictionary (SRS FR-1.5, FR-1.7).
//!
//! First link in the G2P chain: user lexicon → CMUdict → letter-to-sound rules.
//! CMUdict and the rules come from `kokoro-en`'s bundled Misaki tiers; this is
//! the layer the user controls.
//!
//! # Why respellings, not IPA
//!
//! `kokoro-en` has its own lexicon (`KOKORO_G2P_LEXICON`), but it takes IPA and
//! is read once through a `LazyLock`, so edits need a restart. Neither suits the
//! product: content creators do not write IPA, and a pronunciation fix should
//! take effect immediately.
//!
//! Instead an entry stores a plain-English respelling — "Shopify" → "Shop if
//! eye" — substituted before phonemisation. Measured against the M0 gauntlet
//! failures:
//!
//! ```text
//! TikTok    tˈɪk tˈi ˈoʊ kˈeɪ      ->  Tick Tock    tˈɪk tˈɑːk
//! Patreon   pˈi ɐ tˈiː ˈɑːɹ ˈiːɑːn ->  Pay tree on  pˈeɪ tɹˈiː ˌɔn
//! Huberman  hˈʌb ˈiː ˈɑːɹ ˈɛm ɐ ˈɛn -> Hoo ber man  hˈuː bˈɜː mˈæn
//! ```
//!
//! A respelling works when it is built from words the dictionary already knows.
//! "Kah", "Cahn" and "Kaanuh" are all letter-spelled because they are not
//! words; "Con uh man" succeeds because "Con" is. That is why FR-1.8 lets the
//! user hear an entry before saving it, and why the UI tells them to use real
//! words.
//!
//! # C5
//!
//! The lexicon file holds words the user explicitly chose to save. That is a
//! file they asked for, which C5 permits. Script text never reaches it.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Entry {
    /// As the user typed it, for display.
    pub word: String,
    /// Plain-English respelling spoken in its place.
    pub respelling: String,
}

/// Keyed on the lowercased word so lookup is case-insensitive; `BTreeMap` keeps
/// the UI list stable between renders.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Lexicon {
    entries: BTreeMap<String, Entry>,
}

impl Lexicon {
    /// A missing file is an empty lexicon, not an error: first run is the
    /// normal case. A corrupt file IS an error, so a typo in a hand-edited
    /// file does not silently discard every entry.
    pub fn load(path: &Path) -> Result<Self, String> {
        if !path.exists() {
            return Ok(Self::default());
        }
        let raw = std::fs::read_to_string(path).map_err(|e| {
            format!(
                "Could not read your pronunciation list at {}.\n{e}",
                path.display()
            )
        })?;
        if raw.trim().is_empty() {
            return Ok(Self::default());
        }
        serde_json::from_str(&raw).map_err(|e| {
            format!(
                "Your pronunciation list at {} could not be read; it may have been edited by hand.\n\
                 Fix or delete the file to start fresh.\nDetails: {e}",
                path.display()
            )
        })
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("Could not create {}.\n{e}", parent.display()))?;
        }
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| format!("Could not encode the pronunciation list.\n{e}"))?;
        std::fs::write(path, json)
            .map_err(|e| format!("Could not save to {}.\n{e}", path.display()))
    }

    pub fn set(&mut self, word: &str, respelling: &str) -> Result<(), String> {
        let word = word.trim();
        let respelling = respelling.trim();
        if word.is_empty() {
            return Err("Enter the word you want to fix.".into());
        }
        if respelling.is_empty() {
            return Err("Enter how the word should sound, spelled out in ordinary letters.".into());
        }
        if word.split_whitespace().count() > 1 {
            return Err("Add one word at a time.".into());
        }
        self.entries.insert(
            word.to_lowercase(),
            Entry {
                word: word.to_string(),
                respelling: respelling.to_string(),
            },
        );
        Ok(())
    }

    pub fn remove(&mut self, word: &str) -> bool {
        self.entries.remove(&word.trim().to_lowercase()).is_some()
    }

    pub fn entries(&self) -> Vec<Entry> {
        self.entries.values().cloned().collect()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Substitute every known word, matching case-insensitively on whole words
    /// only so "cat" does not rewrite "category".
    pub fn apply(&self, text: &str) -> String {
        if self.entries.is_empty() {
            return text.to_string();
        }

        let mut out = String::with_capacity(text.len());
        let mut token = String::new();

        let flush = |token: &mut String, out: &mut String| {
            if !token.is_empty() {
                match self.entries.get(&token.to_lowercase()) {
                    Some(e) => out.push_str(&e.respelling),
                    None => out.push_str(token),
                }
                token.clear();
            }
        };

        for ch in text.chars() {
            // Apostrophes stay inside a token so "Shopify's" is one word.
            if ch.is_alphanumeric() || ch == '\'' || ch == '\u{2019}' {
                token.push(ch);
            } else {
                flush(&mut token, &mut out);
                out.push(ch);
            }
        }
        flush(&mut token, &mut out);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lex(pairs: &[(&str, &str)]) -> Lexicon {
        let mut l = Lexicon::default();
        for (w, r) in pairs {
            l.set(w, r).expect("valid entry");
        }
        l
    }

    #[test]
    fn substitutes_whole_words_only() {
        let l = lex(&[("cat", "kat")]);
        assert_eq!(l.apply("the cat sat"), "the kat sat");
        assert_eq!(l.apply("category"), "category");
        assert_eq!(l.apply("concat"), "concat");
    }

    #[test]
    fn matching_ignores_case_but_output_is_the_respelling() {
        let l = lex(&[("Shopify", "Shop if eye")]);
        assert_eq!(
            l.apply("SHOPIFY and shopify"),
            "Shop if eye and Shop if eye"
        );
    }

    #[test]
    fn punctuation_is_preserved() {
        let l = lex(&[("TikTok", "Tick Tock")]);
        assert_eq!(
            l.apply("Use TikTok, then stop."),
            "Use Tick Tock, then stop."
        );
        assert_eq!(l.apply("(TikTok)"), "(Tick Tock)");
    }

    #[test]
    fn possessives_are_treated_as_one_token() {
        let l = lex(&[("Shopify", "Shop if eye")]);
        // "Shopify's" is not "Shopify", so it is left alone rather than
        // producing "Shop if eye's" from a partial match.
        assert_eq!(l.apply("Shopify's store"), "Shopify's store");
    }

    #[test]
    fn empty_lexicon_is_a_no_op() {
        assert_eq!(
            Lexicon::default().apply("anything at all"),
            "anything at all"
        );
    }

    #[test]
    fn entries_are_validated_with_actionable_messages() {
        let mut l = Lexicon::default();
        assert!(l.set("", "x").is_err());
        assert!(l.set("word", "").is_err());
        let err = l.set("two words", "x").unwrap_err();
        assert!(err.contains("one word at a time"), "{err}");
    }

    #[test]
    fn set_replaces_rather_than_duplicates() {
        let mut l = lex(&[("TikTok", "Tick Tock")]);
        l.set("tiktok", "Teek Tok").expect("update");
        assert_eq!(l.len(), 1);
        assert_eq!(l.apply("TikTok"), "Teek Tok");
    }

    #[test]
    fn remove_reports_whether_anything_went() {
        let mut l = lex(&[("TikTok", "Tick Tock")]);
        assert!(l.remove("TIKTOK"));
        assert!(!l.remove("TIKTOK"));
        assert!(l.is_empty());
    }

    #[test]
    fn roundtrips_through_disk() {
        let dir = std::env::temp_dir().join(format!("ta-lex-{}", std::process::id()));
        let path = dir.join("lexicon.json");

        // Missing file is an empty lexicon, not a failure.
        assert!(Lexicon::load(&path).expect("missing is ok").is_empty());

        let l = lex(&[("TikTok", "Tick Tock"), ("Patreon", "Pay tree on")]);
        l.save(&path).expect("save");

        let back = Lexicon::load(&path).expect("load");
        assert_eq!(back.len(), 2);
        assert_eq!(
            back.apply("TikTok and Patreon"),
            "Tick Tock and Pay tree on"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn corrupt_file_is_reported_not_silently_discarded() {
        let dir = std::env::temp_dir().join(format!("ta-lexbad-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("dir");
        let path = dir.join("lexicon.json");
        std::fs::write(&path, "{ not json").expect("write");

        let err = Lexicon::load(&path).expect_err("corrupt file must be an error");
        assert!(err.contains("could not be read"), "{err}");

        let _ = std::fs::remove_dir_all(&dir);
    }
}
