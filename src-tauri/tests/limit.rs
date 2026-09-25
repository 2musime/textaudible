//! FR-4.12: a length limit is a ceiling the output never passes.
//!
//! The planner works from an estimate, so these engines deliberately speak
//! slower than, faster than, and exactly at the estimated rate. Whatever the
//! estimate gets wrong, the written audio must still fit.

use std::sync::{Arc, Mutex};
use textaudible::batch::{BatchRequest, Cancel, LineOutcome, LineSpec, Progress, render};
use textaudible::cache::SynthesisCache;
use textaudible::engine::{Audio, SAMPLE_RATE, SynthesisEngine, SynthesisRequest};
use textaudible::error::EngineError;
use textaudible::estimate;

/// Speaks for `factor` times what the estimate predicts. 1.0 is an engine the
/// estimate describes exactly; other values are the estimate being wrong.
struct RateEngine(f32);

impl SynthesisEngine for RateEngine {
    fn voices(&self) -> Vec<String> {
        vec!["af_heart".into()]
    }

    async fn synthesize(&self, r: &SynthesisRequest) -> Result<Audio, EngineError> {
        let secs = estimate::speech_secs(&r.text, &r.voice, r.speed) * self.0;
        let n = (secs * SAMPLE_RATE as f32) as usize;
        Ok(Audio {
            samples: (0..n).map(|i| (i as f32 * 0.05).sin() * 0.25).collect(),
        })
    }
}

const SENTENCES: [&str; 8] = [
    "Most creators leave the export settings alone, and that costs them time.",
    "Once you understand the audio levels, the rest gets simpler.",
    "Colour grading is where small changes make the biggest difference.",
    "Project folders deserve more thought than they usually get.",
    "Keyboard shortcuts pay for themselves inside a single week.",
    "Render queues let the machine work while you sleep.",
    "Backups are boring until the day they are not.",
    "Caption styles decide whether people keep watching.",
];

/// A script of distinct sentences, `lines` long, four sentences a line.
fn script(lines: usize, speed: f32, pause_ms: u32) -> Vec<LineSpec> {
    (0..lines)
        .map(|i| LineSpec {
            text: (0..4)
                .map(|j| {
                    format!(
                        "Part {} {}",
                        i * 4 + j,
                        SENTENCES[(i + j) % SENTENCES.len()]
                    )
                })
                .collect::<Vec<_>>()
                .join(" "),
            speed,
            pause_after_ms: pause_ms,
        })
        .collect()
}

struct Run {
    outcomes: Vec<LineOutcome>,
    file_secs: f32,
    reported_secs: f32,
    limit_reached: bool,
}

async fn run(rate: f32, lines: Vec<LineSpec>, limit: Option<f32>) -> Run {
    run_as(rate, lines, limit, false).await
}

async fn run_as(rate: f32, lines: Vec<LineSpec>, limit: Option<f32>, single: bool) -> Run {
    let dir = std::env::temp_dir().join(format!("ta-limit-{}-{}", std::process::id(), rand_tag()));
    std::fs::create_dir_all(&dir).expect("temp dir");
    let finished = Arc::new(Mutex::new(None));
    let sink = Arc::clone(&finished);

    let outcomes = render(
        BatchRequest {
            lines,
            voice: "af_heart".into(),
            export_dir: dir.clone(),
            overwrite: true,
            limit_secs: limit,
            single_file: single.then(|| dir.join("script.wav")),
        },
        vec![Arc::new(RateEngine(rate)), Arc::new(RateEngine(rate))],
        Arc::new(Mutex::new(SynthesisCache::new(256))),
        Cancel::default(),
        |s: &str| s.to_string(),
        move |p| {
            if let Progress::Finished {
                output_secs,
                limit_reached,
                ..
            } = p
            {
                *sink.lock().expect("lock") = Some((output_secs, limit_reached));
            }
        },
    )
    .await;

    // Every file in the folder, so a single file is counted once.
    let mut file_secs = 0.0;
    for entry in std::fs::read_dir(&dir).expect("read").flatten() {
        let r = hound::WavReader::open(entry.path()).expect("wav");
        file_secs += r.duration() as f32 / SAMPLE_RATE as f32;
    }
    let _ = std::fs::remove_dir_all(&dir);
    let (reported_secs, limit_reached) = finished.lock().expect("lock").expect("finished event");
    Run {
        outcomes,
        file_secs,
        reported_secs,
        limit_reached,
    }
}

fn rand_tag() -> u64 {
    use std::hash::{BuildHasher, RandomState};
    RandomState::new().hash_one(std::time::SystemTime::now())
}

#[tokio::test]
async fn output_never_exceeds_the_limit() {
    // Longer than the estimate, shorter, and exact.
    for rate in [1.6, 0.7, 1.0] {
        for (limit, speed, pause) in [
            (20.0, 1.0, 0),
            (30.0, 1.0, 400),
            (45.0, 1.3, 250),
            (60.0, 0.8, 0),
        ] {
            let r = run(rate, script(12, speed, pause), Some(limit)).await;
            assert!(
                r.file_secs <= limit + 1e-3,
                "rate {rate} limit {limit}: wrote {:.3} s",
                r.file_secs
            );
            assert!((r.reported_secs - r.file_secs).abs() < 0.01);
            assert!(
                r.limit_reached,
                "rate {rate} limit {limit} should hit the limit"
            );
        }
    }
}

/// With an accurate estimate, the output should fill the limit to within
/// about a sentence, not stop far short.
#[tokio::test]
async fn an_accurate_estimate_fills_the_limit() {
    let r = run(1.0, script(12, 1.0, 0), Some(40.0)).await;
    assert!(r.file_secs > 40.0 - 5.0, "only {:.1} s of 40", r.file_secs);
}

#[tokio::test]
async fn text_shorter_than_the_limit_is_spoken_in_full() {
    let r = run(1.0, script(2, 1.0, 0), Some(300.0)).await;
    assert!(!r.limit_reached);
    assert!(
        r.outcomes
            .iter()
            .all(|o| matches!(o, LineOutcome::Written { trimmed: false, .. }))
    );
}

#[tokio::test]
async fn lines_after_the_cut_are_reported_not_dropped_silently() {
    let r = run(1.0, script(12, 1.0, 0), Some(20.0)).await;
    assert_eq!(r.outcomes.len(), 12);
    let beyond = r
        .outcomes
        .iter()
        .filter(|o| matches!(o, LineOutcome::Skipped { reason } if reason.contains("limit")))
        .count();
    assert!(beyond > 0, "{:?}", r.outcomes);
    // Nothing written after the first skipped line.
    let first_skip = r
        .outcomes
        .iter()
        .position(|o| matches!(o, LineOutcome::Skipped { .. }))
        .expect("a skipped line");
    assert!(
        r.outcomes[first_skip..]
            .iter()
            .all(|o| !matches!(o, LineOutcome::Written { .. }))
    );
}

#[tokio::test]
async fn no_limit_renders_everything() {
    let r = run(1.0, script(4, 1.0, 0), None).await;
    assert!(!r.limit_reached);
    assert!(
        r.outcomes
            .iter()
            .all(|o| matches!(o, LineOutcome::Written { .. }))
    );
}

#[tokio::test]
async fn a_single_file_never_exceeds_the_limit_either() {
    for rate in [1.6, 0.7, 1.0] {
        let r = run_as(rate, script(12, 1.0, 300), Some(30.0), true).await;
        assert!(
            r.file_secs <= 30.0 + 1e-3,
            "rate {rate}: {:.3} s",
            r.file_secs
        );
        assert!(r.limit_reached);
    }
}
