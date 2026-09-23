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
/// keep every engine busy. This is a target, not a guarantee: the guarantee is
/// [`MAX_PHONEMES`], enforced afterwards.
const BUDGET: usize = 400;

/// Hard ceiling on the phoneme string handed to one synthesis call.
///
/// # Why 508 and not 510
///
/// A Kokoro voice pack is 510 style vectors, one per token length, and
/// `kokoro-en` selects one with `pack[tokens.len() - 1]`. `get_token_ids` wraps
/// the phonemes in a leading and a trailing `0`, so a phoneme string of N
/// characters becomes N + 2 tokens. N = 509 therefore indexes 510 into a
/// 510-element vector and panics:
///
/// ```text
/// index out of bounds: the len is 510 but the index is 510
/// ```
///
/// Upstream chunks phonemes at 510 characters, two past what its own data
/// supports, so any line long enough to be chunked can crash the app depending
/// on where the greedy packer lands the split. 508 is the largest value that
/// cannot. This is a real upstream defect in kokoro-en 0.1.5, which is the
/// latest published version, so we keep our own text inside the safe range
/// rather than wait for a fix.
const MAX_PHONEMES: usize = 508;

/// Below this many characters, skip the phoneme check.
///
/// The expansion from characters to phonemes is nowhere near 1:1 and cannot be
/// judged by eye. Measured:
///
/// | Text | Ratio |
/// |---|---|
/// | `"I I I I"` | 0.12 |
/// | ordinary prose | 0.99 |
/// | prose with prices and dates | 1.58 |
/// | `"1234567890123456789"` | **10.3** |
/// | `"W"` (said "double u") | 10.0 |
///
/// Long digit runs are the worst case, because normalisation spells them out
/// and then G2P expands every word of that. At the measured ceiling of 10.3,
/// anything under 49 characters is safe; 32 holds even at 15.9, which leaves
/// room for inputs nobody has tried yet.
///
/// The threshold is an optimisation, not the guarantee. Everything above it is
/// measured properly, at 25.7 ms per G2P call, which is small beside the 0.53 s
/// a synthesis call costs before it renders anything.
const SKIP_G2P_BELOW: usize = 32;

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
    // Short lines still go through the phoneme check below: "1234567890"
    // repeated is only 54 characters and produces 536 phonemes, well past what
    // a synthesis call can take. Length alone never settles it.
    if trimmed.chars().count() <= BUDGET {
        return enforce_phoneme_budget(vec![trimmed.to_owned()]);
    }

    // kokoro-en's own splitter, so segment boundaries agree with the
    // boundaries it would pick internally.
    let sentences = kokoro_en::split_sentences(trimmed);
    if sentences.is_empty() {
        return pack(vec![trimmed.to_owned()]);
    }
    pack(sentences)
}

/// Merge sentences, in order, into segments up to the budget, and guarantee
/// the phoneme ceiling on every one. Used directly by the length planner,
/// which chooses its own sentence runs.
pub fn pack(sentences: Vec<String>) -> Vec<String> {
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

    enforce_phoneme_budget(out)
}

/// Guarantee no segment exceeds [`MAX_PHONEMES`], splitting further where it
/// does.
///
/// The character budget above is a heuristic; this is the part that has to be
/// right, because being wrong crashes the process rather than sounding odd.
fn enforce_phoneme_budget(candidates: Vec<String>) -> Vec<String> {
    let mut out = Vec::with_capacity(candidates.len());
    for candidate in candidates {
        push_within_budget(&mut out, candidate, 0);
    }
    out
}

/// Halve a segment until its phonemes fit, or until there is nothing left to
/// halve.
///
/// `depth` bounds the recursion. A single word that phonemises past the ceiling
/// cannot be split any further, and no ordinary word comes close, so hitting
/// the bound means the input was pathological rather than long. It is kept
/// rather than dropped: losing the user's words silently would be worse than
/// the failure upstream turns it into, which our caller reports as a failed
/// line.
fn push_within_budget(out: &mut Vec<String>, text: String, depth: usize) {
    if depth >= 8 || phonemes_fit(&text) {
        out.push(text);
        return;
    }
    let Some((left, right)) = split_in_half(&text) else {
        out.push(text);
        return;
    };
    push_within_budget(out, left, depth + 1);
    push_within_budget(out, right, depth + 1);
}

/// Does this text phonemise to something a synthesis call can accept?
fn phonemes_fit(text: &str) -> bool {
    if text.chars().count() < SKIP_G2P_BELOW {
        return true;
    }
    match kokoro_en::g2p(text, false) {
        Ok(phonemes) => phonemes.chars().count() <= MAX_PHONEMES,
        // G2P failed here, but synthesis will run it again and fail the same
        // way, reporting a real error. Treat only short text as fitting so a
        // long line is still broken up rather than sent whole.
        Err(_) => text.chars().count() <= SKIP_G2P_BELOW,
    }
}

/// Split on the word boundary nearest the middle.
fn split_in_half(text: &str) -> Option<(String, String)> {
    let words: Vec<&str> = text.split_whitespace().collect();
    if words.len() < 2 {
        return None;
    }
    let mid = words.len() / 2;
    Some((words[..mid].join(" "), words[mid..].join(" ")))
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
