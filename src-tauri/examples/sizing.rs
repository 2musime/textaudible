//! Engine sizing benchmark: how many engines, how many threads each.
//!
//! Renders a fixed ~2 minute script (30 distinct sentences) through the production batch path, so
//! segmenting, the pool and the cache behave exactly as in the app. One
//! configuration per process, because RSS only means something in a fresh
//! address space. Run under `taskset` to model a smaller machine; see
//! `scripts/bench-sizing.sh`.
//!
//!     sizing <engines> <threads|default> [spin|nospin]

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Instant;
use textaudible::batch::{BatchRequest, Cancel, LineOutcome, LineSpec, render};
use textaudible::cache::SynthesisCache;
use textaudible::engine::{EngineOptions, KokoroEngine, SynthesisEngine, SynthesisRequest};

const TOPICS: [&str; 10] = [
    "export settings",
    "audio levels",
    "colour grading",
    "project folders",
    "keyboard shortcuts",
    "render queues",
    "backup routines",
    "caption styles",
    "thumbnail layouts",
    "microphone placement",
];

const FRAMES: [&str; 3] = [
    "Most creators leave the {} alone, and that costs them time every week.",
    "Once you understand the {}, the rest of the workflow gets simpler.",
    "The {} are where small changes make the biggest difference.",
];

/// Thirty distinct sentences, three to a line. Distinct matters: repeated text
/// hits the cache and makes more engines look slower than fewer.
fn script() -> Vec<LineSpec> {
    let sentences: Vec<String> = FRAMES
        .iter()
        .flat_map(|f| TOPICS.iter().map(move |t| f.replace("{}", t)))
        .collect();
    sentences
        .chunks(3)
        .map(|c| LineSpec {
            text: c.join(" "),
            speed: 1.0,
            pause_after_ms: 0,
        })
        .collect()
}

fn status_mb(key: &str) -> f64 {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| {
            s.lines()
                .find(|l| l.starts_with(key))
                .and_then(|l| l.split_whitespace().nth(1))
                .and_then(|kb| kb.parse::<f64>().ok())
        })
        .map(|kb| kb / 1024.0)
        .unwrap_or(0.0)
}

fn parse_opt<T: std::str::FromStr>(s: Option<String>) -> Option<T> {
    s.filter(|v| v != "default").and_then(|v| v.parse().ok())
}

#[tokio::main]
async fn main() {
    textaudible::guards::apply_all();
    let mut args = std::env::args().skip(1);
    let engines: usize = args.next().and_then(|v| v.parse().ok()).unwrap_or(1);
    let threads: Option<usize> = parse_opt(args.next());
    let spinning = match args.next().as_deref() {
        Some("spin") => Some(true),
        Some("nospin") => Some(false),
        _ => None,
    };

    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .map(PathBuf::from)
        .unwrap_or_default();
    let (model, voices) = (root.join("models/model.onnx"), root.join("voices"));
    #[cfg(windows)]
    textaudible::onnxruntime::set_library_path(textaudible::onnxruntime::vendor_dll(&root));
    let options = EngineOptions {
        intra_threads: threads,
        intra_spinning: spinning,
    };

    let loaded = Instant::now();
    let mut pool = Vec::new();
    for _ in 0..engines {
        let e = KokoroEngine::load_with(&model, &voices, options)
            .await
            .unwrap_or_else(|e| panic!("load failed: {e}"));
        // First inference pays lazy allocation; keep it out of the timing.
        let _ = e
            .synthesize(&SynthesisRequest::new("Warm up.", "af_heart"))
            .await;
        pool.push(Arc::new(e));
    }
    let load_secs = loaded.elapsed().as_secs_f64();

    let dir = std::env::temp_dir().join(format!("ta-sizing-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("temp dir");

    let started = Instant::now();
    let outcomes = render(
        BatchRequest {
            lines: script(),
            voice: "af_heart".into(),
            export_dir: dir.clone(),
            overwrite: true,
            limit_secs: None,
            single_file: None,
        },
        pool,
        Arc::new(Mutex::new(SynthesisCache::new(256))),
        Cancel::default(),
        |s: &str| s.to_string(),
        |_| {},
    )
    .await;
    let wall = started.elapsed().as_secs_f64();

    let (mut audio, mut failed) = (0.0, 0);
    for o in &outcomes {
        match o {
            LineOutcome::Written { path, .. } => {
                let r = hound::WavReader::open(path).expect("wav");
                audio += r.duration() as f64 / r.spec().sample_rate as f64;
            }
            _ => failed += 1,
        }
    }
    let _ = std::fs::remove_dir_all(&dir);

    let load = std::fs::read_to_string("/proc/loadavg")
        .ok()
        .and_then(|s| s.split_whitespace().next().map(str::to_owned))
        .unwrap_or_default();
    println!(
        "engines={engines} threads={} spin={} load_s={load_secs:.2} wall_s={wall:.2} \
         audio_s={audio:.1} failed={failed} rtf={:.3} peak_rss_mb={:.0} loadavg={load}",
        threads.map_or("default".into(), |t| t.to_string()),
        spinning.map_or("default".into(), |s| s.to_string()),
        wall / audio,
        status_mb("VmHWM:"),
    );
}
