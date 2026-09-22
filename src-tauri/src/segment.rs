//! Splitting a line into independently synthesisable pieces.
//!
//! # Why this exists
//!
//! `kokoro-en` already splits long input: `synth` runs G2P over the whole line,
//! chunks the phonemes at `MAX_PHONEME_CHARS` (510), then loops over the chunks
//! awaiting each in turn. Every one of those chunks runs on the same
//! `Arc<Mutex<Session>>`, so a long line is rendered strictly one piece after
//! another on a single engine no matter how many engines the pool holds.
//!
//! That is the whole reason a pasted paragraph feels slower than the same text
//! split across lines. The work was always divisible; it was just never divided
//! where the pool could see it.
//!
//! Splitting here, before synthesis, turns one long serial job into several
//! independent ones the pool can render at the same time.
//!
//! # Why sentences, and why merged
//!
//! Measured on this machine, a synthesis call costs about 0.53 s before it
//! renders anything, plus about 0.043 s per character. Splitting per sentence
//! would pay that fixed cost dozens of times over: a 3,400 character line as 64
//! sentences adds roughly 34 s of pure overhead to a 148 s job.
//!
//! So sentences are merged up to a budget. At 400 characters the overhead is
//! a few percent and the pieces still land under the 510 phoneme limit, so
//! `kokoro-en` does not split them again.

/// Target size for one segment, in characters.
///
/// Balances two costs pulling in opposite directions: per-call overhead, which
/// wants few large segments, and parallelism, which wants enough segments to
/// keep every engine busy. Kept under the 510 phoneme limit so a segment is not
/// chunked a second time inside `kokoro-en`.
const BUDGET: usize = 400;

/// Below this, a trailing fragment is merged back into the previous segment
/// rather than paying a whole synthesis call of its own.
const MIN_TAIL: usize = 80;

/// Split a line into pieces that can be synthesised independently and then
/// concatenated.
///
/// Returns one segment for anything at or under the budget, which is the common
/// case: ordinary script lines come back untouched and behave exactly as before.
pub fn segments(line: &str) -> Vec<String> {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    if trimmed.chars().count() <= BUDGET {
        return vec![trimmed.to_owned()];
    }

    // kokoro-en's own splitter, so segment boundaries agree with the
    // boundaries it would pick internally.
    let sentences = kokoro_en::split_sentences(trimmed);
    let sentences: Vec<String> = if sentences.is_empty() {
        vec![trimmed.to_owned()]
    } else {
        sentences
    };

    let mut out: Vec<String> = Vec::new();
    for sentence in sentences {
        let sentence = sentence.trim();
        if sentence.is_empty() {
            continue;
        }

        // A single sentence longer than the budget still has to be broken up,
        // or it defeats the point. Falling back to word boundaries keeps the
        // break somewhere a speaker could plausibly breathe.
        for piece in split_long(sentence) {
            match out.last_mut() {
                Some(last) if last.chars().count() + 1 + piece.chars().count() <= BUDGET => {
                    last.push(' ');
                    last.push_str(&piece);
                }
                _ => out.push(piece),
            }
        }
    }

    // A short leftover at the end costs a full synthesis call for very little
    // audio, so fold it back even though that pushes the last segment over.
    if out.len() > 1
        && let Some(tail) = out.last()
        && tail.chars().count() < MIN_TAIL
        && let Some(tail) = out.pop()
        && let Some(prev) = out.last_mut()
    {
        prev.push(' ');
        prev.push_str(&tail);
    }

    out
}

/// Break a single over-long sentence on word boundaries.
fn split_long(sentence: &str) -> Vec<String> {
    if sentence.chars().count() <= BUDGET {
        return vec![sentence.to_owned()];
    }

    let mut out = Vec::new();
    let mut current = String::new();
    for word in sentence.split_whitespace() {
        let extra = if current.is_empty() { 0 } else { 1 };
        if !current.is_empty() && current.chars().count() + extra + word.chars().count() > BUDGET {
            out.push(std::mem::take(&mut current));
        }
        if !current.is_empty() {
            current.push(' ');
        }
        current.push_str(word);
    }
    if !current.is_empty() {
        out.push(current);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blank_line_has_no_segments() {
        assert!(segments("").is_empty());
        assert!(segments("   \t ").is_empty());
    }

    #[test]
    fn ordinary_line_is_left_whole() {
        let line = "Welcome back to the channel. Today we are looking at render times.";
        assert_eq!(segments(line), vec![line]);
    }

    #[test]
    fn long_line_is_split() {
        let line = "Most editors leave this setting on its default value. ".repeat(20);
        let parts = segments(&line);
        assert!(parts.len() > 1, "expected a split, got {}", parts.len());
        for p in &parts {
            assert!(
                p.chars().count() <= BUDGET + MIN_TAIL,
                "segment of {} chars exceeds the budget",
                p.chars().count()
            );
        }
    }

    /// The one property that must hold: splitting must not drop or reorder a
    /// single word, or the rendered audio quietly differs from the script.
    #[test]
    fn splitting_preserves_every_word() {
        let line = "Most editors leave this setting on its default value. ".repeat(20);
        let from_segments: Vec<String> = segments(&line)
            .iter()
            .flat_map(|s| s.split_whitespace().map(str::to_owned).collect::<Vec<_>>())
            .collect();
        let original: Vec<String> = line.split_whitespace().map(str::to_owned).collect();
        assert_eq!(from_segments, original);
    }

    #[test]
    fn a_sentence_longer_than_the_budget_still_splits() {
        // No sentence-ending punctuation at all, so the sentence splitter
        // cannot help and the word-boundary fallback has to do the work.
        let line = "word ".repeat(300);
        let parts = segments(&line);
        assert!(parts.len() > 1);
        assert!(parts.iter().all(|p| p.chars().count() <= BUDGET + MIN_TAIL));
    }

    #[test]
    fn no_segment_is_empty() {
        let line = "One. Two. Three. ".repeat(60);
        assert!(segments(&line).iter().all(|s| !s.trim().is_empty()));
    }
}
