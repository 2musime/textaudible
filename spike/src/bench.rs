//! SRS A-3 / A-4 and ADR-0001 Validation check 5: does batching across cores
//! bring effective RTF meaningfully below single-stream?
//!
//! Design note, and the reason this file is shaped the way it is: `KokoroTts`
//! holds `model: Arc<Mutex<Session>>` (a tokio mutex). One instance therefore
//! serialises every inference no matter how many tasks call it, so fanning work
//! across a shared instance cannot speed anything up. Measuring only that would
//! have produced a false no-go on A-3. Both shapes are measured:
//!
//!   shared    N concurrent tasks over ONE engine  - expected flat
//!   per-task  N concurrent tasks over N engines   - real parallelism, N x RAM
//!
//! The memory column is the point of the second shape: RAM is what decides
//! whether it is usable on the 8 GB laptops the product targets.

use crate::{audio, synth};
use anyhow::Result;
use kokoro_en::{KokoroTts, Voice};
use std::sync::Arc;
use std::time::Instant;

/// Short, independent sentences, as a creator script would be segmented.
const CORPUS: [&str; 12] = [
    "Welcome back to the channel.",
    "Today we are looking at three ways to cut your render times.",
    "The first one is the least obvious.",
    "Most editors leave this setting on its default.",
    "That default was chosen for older hardware.",
    "Changing it costs nothing and takes about ten seconds.",
    "The second technique needs a little more setup.",
    "You will want your source files on a local drive.",
    "Network storage is where most of the delay comes from.",
    "The third one is my favourite.",
    "It only works if you plan your project structure in advance.",
    "Let me show you what that looks like.",
];

fn rss_mb() -> f64 {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| {
            s.lines()
                .find(|l| l.starts_with("VmRSS:"))
                .and_then(|l| l.split_whitespace().nth(1))
                .and_then(|kb| kb.parse::<f64>().ok())
        })
        .map(|kb| kb / 1024.0)
        .unwrap_or(0.0)
}

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    if v.is_empty() {
        return 0.0;
    }
    let m = v.len() / 2;
    if v.len().is_multiple_of(2) {
        (v[m - 1] + v[m]) / 2.0
    } else {
        v[m]
    }
}

async fn audio_secs_of_corpus(tts: &KokoroTts) -> Result<f32> {
    let mut total = 0.0;
    for line in CORPUS {
        let (a, _) = tts.synth(line, Voice::new("af_heart")).await?;
        total += audio::duration_secs(&a);
    }
    Ok(total)
}

pub async fn run(variant_file: &str, label: &str) -> Result<()> {
    println!("\n=== {label} ({variant_file}) ===");

    let rss_before = rss_mb();
    let (tts, load_secs) = synth::load(variant_file).await?;
    let rss_loaded = rss_mb();
    println!("model load ............. {load_secs:.2}s");
    println!("RSS before / after load  {rss_before:.0} MB / {rss_loaded:.0} MB");
    println!("resident model cost .... {:.0} MB", rss_loaded - rss_before);

    // Warm-up: first inference pays lazy allocation and is never representative.
    let _ = tts.synth("Warm up.", Voice::new("af_heart")).await?;

    let corpus_audio_secs = audio_secs_of_corpus(&tts).await?;
    println!(
        "corpus ................. {} lines, {corpus_audio_secs:.1}s audio",
        CORPUS.len()
    );

    // --- Single stream, 3 repeats, median ---
    let mut singles = Vec::new();
    for _ in 0..3 {
        let t0 = Instant::now();
        for line in CORPUS {
            let _ = tts.synth(line, Voice::new("af_heart")).await?;
        }
        singles.push(t0.elapsed().as_secs_f64());
    }
    let single_med = median(singles.clone());
    let single_rtf = single_med / corpus_audio_secs as f64;
    println!(
        "\nsingle-stream .......... median {single_med:.2}s  RTF {single_rtf:.3}  \
         (runs: {})",
        singles
            .iter()
            .map(|s| format!("{s:.2}"))
            .collect::<Vec<_>>()
            .join(", ")
    );

    // --- Shared engine, N concurrent tasks (expected: no gain, mutex-bound) ---
    println!("\nshared engine (one Arc<Mutex<Session>>):");
    println!(
        "  {:>7}  {:>9}  {:>7}  {:>9}",
        "tasks", "median s", "RTF", "speedup"
    );
    let shared = Arc::new(tts);
    for &n in &[2usize, 4, 8, 12] {
        let mut runs = Vec::new();
        for _ in 0..2 {
            let t0 = Instant::now();
            let mut handles = Vec::new();
            for chunk in CORPUS.chunks(CORPUS.len().div_ceil(n)) {
                let engine = Arc::clone(&shared);
                let lines: Vec<String> = chunk.iter().map(|s| s.to_string()).collect();
                handles.push(tokio::spawn(async move {
                    for l in lines {
                        let _ = engine.synth(l.as_str(), Voice::new("af_heart")).await;
                    }
                }));
            }
            for h in handles {
                let _ = h.await;
            }
            runs.push(t0.elapsed().as_secs_f64());
        }
        let med = median(runs);
        println!(
            "  {n:>7}  {med:>9.2}  {:>7.3}  {:>8.2}x",
            med / corpus_audio_secs as f64,
            single_med / med
        );
    }
    drop(shared);

    // --- One engine per worker: real parallelism, measured against RAM ---
    println!("\nper-worker engines (N independent sessions):");
    println!(
        "  {:>7}  {:>9}  {:>7}  {:>9}  {:>9}",
        "workers", "median s", "RTF", "speedup", "RSS MB"
    );
    for &n in &[2usize, 4, 8] {
        let mut engines = Vec::new();
        for _ in 0..n {
            let (e, _) = synth::load(variant_file).await?;
            let _ = e.synth("Warm up.", Voice::new("af_heart")).await?;
            engines.push(Arc::new(e));
        }
        let rss_n = rss_mb();

        let mut runs = Vec::new();
        for _ in 0..2 {
            let t0 = Instant::now();
            let mut handles = Vec::new();
            for (i, chunk) in CORPUS.chunks(CORPUS.len().div_ceil(n)).enumerate() {
                let engine = Arc::clone(&engines[i % n]);
                let lines: Vec<String> = chunk.iter().map(|s| s.to_string()).collect();
                handles.push(tokio::spawn(async move {
                    for l in lines {
                        let _ = engine.synth(l.as_str(), Voice::new("af_heart")).await;
                    }
                }));
            }
            for h in handles {
                let _ = h.await;
            }
            runs.push(t0.elapsed().as_secs_f64());
        }
        let med = median(runs);
        println!(
            "  {n:>7}  {med:>9.2}  {:>7.3}  {:>8.2}x  {rss_n:>9.0}",
            med / corpus_audio_secs as f64,
            single_med / med
        );
        drop(engines);
    }

    println!("\nRSS at end ............. {:.0} MB", rss_mb());
    Ok(())
}

pub fn report_host() {
    println!("== M0 benchmark ==");
    println!(
        "host ... {} logical CPUs",
        std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(0)
    );
}
