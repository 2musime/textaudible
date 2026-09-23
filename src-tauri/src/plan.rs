//! Planning a render against a length limit (FR-4.12, FR-4.13).
//!
//! Runs before any synthesis. Splits the script into sentences, estimates
//! each, and decides which text is worth rendering and where the cut will
//! probably fall, so the user sees it before committing to the wait.
//!
//! The plan is an estimate and is not trusted for the guarantee. The render
//! enforces the limit on the real audio (`batch.rs`), which is why the plan
//! renders a little past the estimated cut and gives the sentences near it a
//! synthesis call each: the real cut can then land on any of them.

use crate::batch::LineSpec;
use crate::segment;

/// Render this much past the estimated cut, so a script that speaks faster
/// than estimated still fills the limit instead of running out early.
pub const OVERSHOOT: f32 = 0.12;

/// Sentences within this fraction below the estimated cut are synthesised one
/// per call, so the real cut is accurate to a sentence rather than to a
/// ~400 character segment (roughly 17 s of speech).
const FINE_WINDOW: f32 = 0.15;

/// One sentence of the script, located in the text the user typed.
#[derive(Debug, Clone, PartialEq)]
pub struct Sentence {
    pub line: usize,
    /// Byte offset of the sentence in the original line.
    pub start: usize,
    pub end: usize,
    /// The text the engine will speak, after the lexicon.
    pub spoken: String,
    pub est_secs: f32,
}

/// One synthesis call's worth of text.
#[derive(Debug, Clone, PartialEq)]
pub struct Segment {
    pub line: usize,
    pub text: String,
    pub est_secs: f32,
}

/// Where the limit is expected to cut the script.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Cut {
    /// Line holding the first sentence that will not be spoken.
    pub line: usize,
    /// Byte offset in that line where unspoken text begins.
    pub offset: usize,
    /// Words from the cut to the end of the script.
    pub words_left: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    /// Segments to render, in script order.
    pub segments: Vec<Segment>,
    /// Estimated speech of the whole script, gaps included, ignoring the limit.
    pub full_secs: f32,
    /// Estimated speech of what the output will hold, capped at the limit.
    pub output_secs: f32,
    /// Estimated speech for each line, gaps included.
    pub line_secs: Vec<f32>,
    pub cut: Option<Cut>,
}

/// Sentences of one line with their byte offsets in it.
fn sentences_of(line: &str) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut pos = 0;
    for s in kokoro_en::split_sentences(line) {
        let s = s.trim();
        if s.is_empty() {
            continue;
        }
        // The splitter returns trimmed substrings, so a forward search finds
        // each in turn. Should it ever rewrite text, fall back to the cursor
        // so offsets stay ordered even if not exact.
        let start = line[pos..].find(s).map(|i| pos + i).unwrap_or(pos);
        let end = (start + s.len()).min(line.len());
        out.push((start, end));
        pos = end;
    }
    if out.is_empty() && !line.trim().is_empty() {
        let start = line.len() - line.trim_start().len();
        out.push((start, line.trim_end().len()));
    }
    out
}

/// The estimate without the segments: what the UI shows while the user types.
#[derive(Debug, Clone, PartialEq)]
pub struct Survey {
    pub sentences: Vec<Sentence>,
    pub full_secs: f32,
    pub output_secs: f32,
    pub line_secs: Vec<f32>,
    pub cut: Option<Cut>,
}

/// Estimate a script against a limit. Text work only: no synthesis and no
/// G2P, so it is cheap to rerun on every pause in typing.
///
/// `prepare` is the lexicon, applied per sentence so offsets still point into
/// the user's text. `estimate(spoken, speed)` returns seconds of speech for a
/// sentence; `overhead(chars, speed)` the fixed cost of the synthesis calls a
/// line of that many spoken characters needs, charged to its first sentence.
pub fn survey(
    lines: &[LineSpec],
    limit_secs: Option<f32>,
    prepare: impl Fn(&str) -> String,
    estimate: impl Fn(&str, f32) -> f32,
    overhead: impl Fn(usize, f32) -> f32,
) -> Survey {
    let mut sentences: Vec<Sentence> = Vec::new();
    let mut line_secs = vec![0.0; lines.len()];
    for (i, line) in lines.iter().enumerate() {
        let mut spoken_any = false;
        let first = sentences.len();
        let mut chars = 0;
        for (start, end) in sentences_of(&line.text) {
            let spoken = prepare(&line.text[start..end]);
            if spoken.trim().is_empty() {
                continue;
            }
            let est_secs = estimate(&spoken, line.speed);
            line_secs[i] += est_secs;
            chars += spoken.chars().count();
            spoken_any = true;
            sentences.push(Sentence {
                line: i,
                start,
                end,
                spoken,
                est_secs,
            });
        }
        if spoken_any {
            let fixed = overhead(chars, line.speed);
            sentences[first].est_secs += fixed;
            line_secs[i] += fixed + line.pause_after_ms as f32 / 1000.0;
        }
    }
    let full_secs: f32 = line_secs.iter().sum();
    let cut = limit_secs.and_then(|l| expected_cut(lines, &sentences, l));
    let output_secs = limit_secs.map_or(full_secs, |l| full_secs.min(l));
    Survey {
        sentences,
        full_secs,
        output_secs,
        line_secs,
        cut,
    }
}

/// Plan a render: the survey, plus the segments to synthesise.
pub fn plan(
    lines: &[LineSpec],
    limit_secs: Option<f32>,
    prepare: impl Fn(&str) -> String,
    estimate: impl Fn(&str, f32) -> f32,
    overhead: impl Fn(usize, f32) -> f32,
) -> Plan {
    let Survey {
        sentences,
        full_secs,
        output_secs,
        line_secs,
        cut,
    } = survey(lines, limit_secs, prepare, estimate, overhead);

    // Walk the script in order, tracking where each sentence starts and ends
    // in estimated time. A line's gap counts after its last sentence.
    let mut keep = vec![true; sentences.len()];
    let mut fine = vec![false; sentences.len()];
    if let Some(limit) = limit_secs {
        let render_to = limit * (1.0 + OVERSHOOT);
        let fine_from = limit * (1.0 - FINE_WINDOW);
        let mut t = 0.0;
        for (k, s) in sentences.iter().enumerate() {
            let start = t;
            t += s.est_secs;
            let last_of_line = sentences.get(k + 1).is_none_or(|n| n.line != s.line);
            if last_of_line {
                t += lines[s.line].pause_after_ms as f32 / 1000.0;
            }
            if start >= render_to {
                keep[k] = false;
                continue;
            }
            fine[k] = t > fine_from;
        }
    }

    // Pack sentences into segments line by line. Coarse runs merge up to the
    // segment budget; fine sentences get a call each.
    let mut segments = Vec::new();
    let mut k = 0;
    while k < sentences.len() {
        if !keep[k] {
            k += 1;
            continue;
        }
        let line = sentences[k].line;
        let mut run = Vec::new();
        let mut run_secs = 0.0;
        let run_fine = fine[k];
        while k < sentences.len() && keep[k] && sentences[k].line == line && fine[k] == run_fine {
            run.push(sentences[k].spoken.clone());
            run_secs += sentences[k].est_secs;
            k += 1;
            if run_fine {
                break;
            }
        }
        let texts = segment::pack(run);
        let total_chars: usize = texts
            .iter()
            .map(|t| t.chars().count())
            .sum::<usize>()
            .max(1);
        for text in texts {
            let share = text.chars().count() as f32 / total_chars as f32;
            segments.push(Segment {
                line,
                est_secs: run_secs * share,
                text,
            });
        }
    }

    Plan {
        segments,
        full_secs,
        output_secs,
        line_secs,
        cut,
    }
}

/// First sentence whose end, in estimated time, passes the limit.
fn expected_cut(lines: &[LineSpec], sentences: &[Sentence], limit: f32) -> Option<Cut> {
    let mut t = 0.0;
    for (k, s) in sentences.iter().enumerate() {
        t += s.est_secs;
        if t > limit {
            let words_left = sentences[k..]
                .iter()
                .map(|r| {
                    lines[r.line].text[r.start..r.end]
                        .split_whitespace()
                        .count()
                })
                .sum();
            return Some(Cut {
                line: s.line,
                offset: s.start,
                words_left,
            });
        }
        let last_of_line = sentences.get(k + 1).is_none_or(|n| n.line != s.line);
        if last_of_line {
            t += lines[s.line].pause_after_ms as f32 / 1000.0;
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(text: &str) -> LineSpec {
        LineSpec {
            text: text.into(),
            speed: 1.0,
            pause_after_ms: 0,
        }
    }

    /// One second per word keeps the arithmetic readable.
    fn per_word(s: &str, _speed: f32) -> f32 {
        s.split_whitespace().count() as f32
    }

    fn none(_chars: usize, _speed: f32) -> f32 {
        0.0
    }

    fn id(s: &str) -> String {
        s.to_string()
    }

    #[test]
    fn no_limit_renders_everything() {
        let lines = vec![line("One two three. Four five."), line("Six seven.")];
        let p = plan(&lines, None, id, per_word, none);
        assert_eq!(p.full_secs, 7.0);
        assert_eq!(p.output_secs, 7.0);
        assert!(p.cut.is_none());
        let words: usize = p
            .segments
            .iter()
            .map(|s| s.text.split_whitespace().count())
            .sum();
        assert_eq!(words, 7);
    }

    #[test]
    fn text_shorter_than_the_limit_has_no_cut() {
        let p = plan(&[line("Short line here.")], Some(60.0), id, per_word, none);
        assert!(p.cut.is_none());
        assert_eq!(p.output_secs, 3.0);
    }

    #[test]
    fn the_cut_points_at_the_first_sentence_that_does_not_fit() {
        // Ten sentences of two words: 20 s. A 9 s limit fits four sentences
        // (8 s); the fifth ends at 10 s.
        let text = "Aa bb. ".repeat(10);
        let p = plan(&[line(text.trim())], Some(9.0), id, per_word, none);
        let cut = p.cut.expect("a cut");
        assert_eq!(cut.line, 0);
        assert_eq!(&text[cut.offset..cut.offset + 6], "Aa bb.");
        assert_eq!(cut.offset, 4 * 7);
        assert_eq!(cut.words_left, 12);
    }

    #[test]
    fn rendering_stops_a_little_past_the_estimated_cut() {
        let text = "Aa bb. ".repeat(50);
        let p = plan(&[line(text.trim())], Some(20.0), id, per_word, none);
        let rendered: f32 = p.segments.iter().map(|s| s.est_secs).sum();
        assert!(rendered >= 20.0, "must cover the limit, got {rendered}");
        assert!(
            rendered <= 20.0 * (1.0 + OVERSHOOT) + 2.0,
            "rendered {rendered}"
        );
    }

    #[test]
    fn sentences_near_the_cut_get_their_own_call() {
        let text = "Aa bb. ".repeat(50);
        let p = plan(&[line(text.trim())], Some(40.0), id, per_word, none);
        let singles = p
            .segments
            .iter()
            .filter(|s| s.text.split_whitespace().count() == 2)
            .count();
        assert!(
            singles >= 3,
            "expected per-sentence segments near the cut: {:?}",
            p.segments
        );
        // Early text is still merged, so the render does not pay per-call
        // overhead for every sentence.
        assert!(p.segments[0].text.split_whitespace().count() > 2);
    }

    #[test]
    fn gaps_count_toward_the_limit() {
        let mut a = line("Aa bb.");
        a.pause_after_ms = 5000;
        let lines = vec![a, line("Cc dd.")];
        // 2 s + 5 s gap + 2 s = 9 s; a 8 s limit cuts the second line.
        let p = plan(&lines, Some(8.0), id, per_word, none);
        assert_eq!(p.full_secs, 9.0);
        assert_eq!(p.cut.map(|c| c.line), Some(1));
    }

    #[test]
    fn offsets_survive_the_lexicon_changing_length() {
        let lexicon = |s: &str| s.replace("Shopify", "Shop if eye");
        // "Shop if eye is big." is 5 s; the second sentence ends at 7 s.
        let p = plan(
            &[line("Shopify is big. Then more.")],
            Some(6.0),
            lexicon,
            per_word,
            none,
        );
        let cut = p.cut.expect("cut");
        assert_eq!(cut.offset, "Shopify is big. ".len());
    }

    #[test]
    fn blank_lines_contribute_nothing() {
        let p = plan(&[line("  "), line("Aa bb.")], None, id, per_word, none);
        assert_eq!(p.line_secs, vec![0.0, 2.0]);
        assert!(p.segments.iter().all(|s| s.line == 1));
    }
}
