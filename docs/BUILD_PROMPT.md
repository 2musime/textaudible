# TextAudible — Build Prompt

| | |
|---|---|
| **Document ID** | TA-BP-001 |
| **Status** | Active — supersedes prior stack decisions |
| **Date** | 18 September 2026 |
| **Related** | TA-SRS-001, TA-ADR-0001 |

> Committed verbatim because `docs/SRS.md` and `docs/ADR-0001-synthesis-engine.md`
> both cite this path in their *Related* field. See the note at the end for the
> one correction found when the referenced documents were checked.

## 1. Role

Build TextAudible, an offline text-to-speech desktop application, in small,
reviewable increments. Where a decision is ambiguous, state the options and a
recommendation, then ask. Push back when the brief is wrong.

## 2. What we are building

A desktop app turning written scripts into natural-sounding speech, entirely on
the user's own machine.

**Users:** content creators — podcasters, YouTubers, audiobook producers, course
makers — on ordinary laptops, often 8 GB RAM, no GPU.

**Why not ElevenLabs:**

1. No per-character billing — unlimited generation for a flat cost
2. Scripts never leave their machine — real for journalists, legal, medical, NDA work
3. Works offline — on a plane, during a power cut, on bad hotel wifi

**Not competing on:** raw expressive range. One steady, professional narration
register. No emotion on demand, character voices, or dramatic delivery. No
feature or UI copy may imply otherwise.

**Scope for v1.0:** text-to-speech only. No transcription, no voice cloning, no
cloud anything.

## 3. Hard constraints

- **C1 — Zero network.** No outbound connection, ever. No telemetry, analytics,
  crash reporting, update check, CDN fonts or remote assets. The Tauri
  capabilities manifest grants no HTTP permission. Verifiable by reading the
  config, not by trusting the code.
- **C2 — Permissive licences only.** MIT, Apache-2.0, BSD or equivalent. No GPL,
  LGPL, CC-BY-NC, OpenRAIL. Check transitive dependencies and default cargo
  features, not just top-level crates.
- **C3 — The UI thread never blocks.** All synthesis on async tasks communicating
  by event.
- **C4 — No model weights in git.** Fetched by script, SHA-256 verified,
  gitignored.
- **C5 — User text never touches disk** except in files the user explicitly asked
  for. Not in temp files, not in logs, not in command-line arguments.

## 4. Approved stack

| Layer | Component | Licence |
|---|---|---|
| Shell | Tauri v2 + React + TypeScript | MIT / Apache-2.0 |
| Backend | Rust | — |
| Inference | `kokoro-en`, **`--no-default-features`** | Apache-2.0 |
| Runtime | ONNX Runtime via `ort` | MIT |
| Model | Kokoro-82M ONNX, int8 preferred | Apache-2.0 |
| G2P | Aquila-Resolve exported to ONNX | Apache-2.0 |
| Dictionary | CMUdict + user lexicon | Unrestricted |
| Normalisation | Our own Rust code | ours |
| Parallelism | `rayon` | MIT / Apache-2.0 |
| Audio | `hound` (WAV), `rodio` (playback) | MIT / Apache-2.0 |
| Packaging | Tauri bundler | — |

`--no-default-features` on `kokoro-en` is mandatory: the default build bundles
espeak-ng, which is GPL-3.0. If espeak, espeak-ng or piper-phonemize appears in
`cargo tree`, stop and report — that is a release blocker, not a build detail.

## 5. Forbidden without asking first

- Any crate that makes network requests
- espeak-ng, piper-phonemize, or anything GPL/LGPL
- Telemetry, analytics or crash reporting
- Committing `.onnx`, `.bin` or `.pt` files
- Writing user script text to logs or temp files
- Quoting a performance number not measured on this machine
- UI for a feature whose performance is unverified
- `unwrap()` or `expect()` in any path reachable from a user action

## 6. Architecture

```
React frontend
   │  typed Tauri commands only — the frontend holds NO shell permission
   ▼
Rust backend (src-tauri/src/)
   ├─ commands.rs    Tauri command surface, thin
   ├─ normalize.rs   numbers, currency, dates, units, abbreviations, acronyms
   ├─ g2p.rs         user lexicon → CMUdict → neural G2P
   ├─ engine.rs      SynthesisEngine trait + Kokoro implementation
   ├─ batch.rs       fan-out, progress events, cancellation
   ├─ cache.rs       keyed on hash(text, voice, speed)
   └─ audio.rs       WAV write, playback
```

Keep the engine behind `SynthesisEngine` so a different model can be swapped in
without touching the command layer or frontend.

Text normalisation is a first-class module. Creator scripts are full of
`$49.99`, `1,250`, `17/09/2026`, `Dr.`, `e.g.`, `5km`, `3GB`, `3rd`, `NASA`,
`API`, URLs and `@handles`. Users experience mishandling as "it sounds robotic"
even when the voice is fine.

## 7. Work sequence

**Phase 0 — Spike.** Standalone Rust binary, no UI. Build `kokoro-en` with
`--no-default-features` and confirm no espeak; fetch Kokoro-82M ONNX with
SHA-256 verification; synthesise a paragraph to `.wav`; measure RTF int8 vs fp32
single-stream; measure again fanning 20 sentences across cores; export
Aquila-Resolve to ONNX (highest risk, timeboxed); run a 50-word creator
vocabulary gauntlet. Results to `docs/benchmarks/M0-baseline.md`, real
measurements only.

**Phase 0 gate — stop and report.** Measured single-stream and parallel RTF with
hardware; whether Aquila-Resolve exports; the OOV failure list; bundle size;
a recommendation. Published figures put Kokoro at RTF ~0.64 single-stream on a
4-core Xeon; under ~0.25 effective in parallel batch is a good product. Do not
start Phase 1 without a go.

If Aquila-Resolve will not export, the fallback is CMUdict + user lexicon +
letter-to-sound rules, neural G2P deferred to v1.1. A degraded feature, not a
blocked release.

**Phase 1 — Core.** Tauri shell, single-line synthesis, playback, voice
selection, export path. Engine loaded once at startup and kept resident.

**Phase 1.5 — Text pipeline** (SRS M2). `normalize.rs` and `g2p.rs` with fixture
suites; lexicon UI; gauntlet re-run against the Phase 0 baseline.

**Phase 2 — Studio.** Multi-line editor, cancellable batch render with per-item
progress, caching, per-line speed and pause, user pronunciation dictionary UI.

**Phase 3 — Packaging.** NSIS/MSI via `windows-latest`; AppImage + deb + rpm via
**`ubuntu-22.04`**, never `ubuntu-latest` — newer glibc produces binaries that
fail on older user systems. Tauri does not cross-compile to Windows from Linux.

## 8. Performance targets

Provisional until Phase 0 replaces them with measured values. Never quote as
commitments.

| Metric | Provisional target |
|---|---|
| Single-line preview, ~20 words | ≤ 2 s |
| Batch RTF, parallel across cores | ≤ 0.25 effective |
| Idle RAM, model resident | measure first, then set |
| Cold start to interactive | ≤ 3 s Linux, ≤ 2 s Windows |

Preview and render are two different interactions, not one button. Never imply
"instant" anywhere in the UI.

## 9. Code standards

- `cargo fmt` and `cargo clippy -D warnings` must pass
- Errors typed with `thiserror`; every user-facing error says what failed, why,
  and what to do next
- Unit tests for normalisation, G2P lookup, path validation, filename generation
- Fault-injection tests: missing model, corrupt model, disk full, read-only
  export path, cancellation mid-batch
- Conventional commits; small PRs; CI green before merge
- Comments explain *why*, not *what*

## 10. Reporting

After each unit of work: what you did; what you measured (numbers, not
impressions); what surprised you; what you need decided. A blocker raised at
hour two is cheap; the same blocker at Phase 3 is expensive.

## 11. Known-thin areas

`kokoro-en` (v0.1.5, August 2026) and the Aquila-Resolve ONNX export are too new
to be well represented in training data. Read their source rather than trusting
generated API calls.

## 12. Correction on record

The original brief stated that `docs/SRS.md` and `docs/ADR-0001` predate the
current stack, with the SRS assuming a Piper sidecar and ADR-0001 choosing a
frozen GPL Python engine. **Both were already current when checked on
18 September 2026.** SRS v1.0 records *"Supersedes: v0.2 (Piper sidecar
architecture — withdrawn)"*, and ADR-0001 is at revision 2, documenting the
reversal of the revision 1 `piper1-gpl` sidecar decision. The brief described
states those documents already supersede. No post-gate reconciliation was
needed; the genuine contradictions were smaller and are listed in the Phase 0
plan.
