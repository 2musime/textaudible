# Textaudible — Software Requirements Specification

| | |
|---|---|
| **Document ID** | TA-SRS-001 |
| **Version** | 1.1 |
| **Status** | Amended for Phase 4 (duration control, hardware target) |
| **Date** | 23 September 2026 (v1.0: 18 September 2026) |
| **Author** | David TUMUSIME |
| **Supersedes** | v0.2 (Piper sidecar architecture — withdrawn) |
| **Related** | TA-ADR-0001 (Synthesis Engine Selection), `docs/BUILD_PROMPT.md` |

---

## 1. Introduction

### 1.1 Purpose

Textaudible converts written scripts into spoken audio entirely on the user's own machine, with no network dependency and no third-party processing of input text. This document defines the requirements against which the software will be built, tested, and accepted.

### 1.2 Scope

**In scope (v1.0):** local neural text-to-speech; text normalisation; voice selection; a multi-line script workspace; single-line preview and batch `.wav` export; a user pronunciation dictionary; packaged installers for Windows and Linux.

**Out of scope, permanently:** cloud synthesis of any kind, telemetry, user accounts.

**Out of scope for v1.0:** speech-to-text transcription, voice cloning, macOS, mobile, multi-language beyond US English.

macOS was evaluated and rejected: it requires a Mac build machine, a paid Apple Developer account, notarisation tooling, and a second architecture — roughly a third of total packaging effort for a first release.

### 1.3 Product positioning

Textaudible does not compete on expressive range. The engine produces one register: steady, professional narration. It does not do emotion on demand, emphasis control, character voices, or dramatic delivery. Closing that gap requires a 350M+ parameter autoregressive model, which is not viable on CPU.

It competes on three things cloud TTS cannot offer:

1. **No per-character billing** — unlimited generation at a flat cost
2. **Scripts never leave the machine** — verifiable, not promised
3. **Works offline** — on a plane, during a power cut, on poor connectivity

Requirements in this document are written to serve that positioning. No requirement, UI string, or marketing claim may imply expressive capability the engine does not have.

### 1.4 Definitions

| Term | Meaning |
|---|---|
| G2P | Grapheme-to-phoneme — converts written words into phoneme sequences |
| OOV | Out-of-vocabulary — a word absent from the pronunciation dictionary |
| RTF | Real-Time Factor — synthesis wall time ÷ output audio duration; lower is faster |
| TTFA | Time To First Audio — request submitted to first audible sample |
| Preview | Synthesis of one line for immediate listening, not written to a user file |
| Render | Batch synthesis of a whole script to files, as a background job |
| Heteronym | A word whose pronunciation depends on context (*read*, *lead*, *live*, *bass*) |

### 1.5 References

- [Kokoro-82M](https://huggingface.co/hexgrad/Kokoro-82M) — Apache-2.0
- [`kokoro-en`](https://crates.io/crates/kokoro-en) — Apache-2.0, v0.1.5, August 2026
- [Aquila-Resolve](https://github.com/ionite34/Aquila-Resolve) — Apache-2.0
- [CMUdict](https://github.com/cmusphinx/cmudict) — unrestricted
- [Tauri v2](https://v2.tauri.app/)
- [CPU TTS benchmark](https://heyneo.com/blog/kokoro-supertonic-inflect-nano-pocket-tts-cpu-benchmark)

---

## 2. Overall Description

### 2.1 Product perspective

A standalone desktop client. No server component, no account system, no runtime dependency on any external service. All state is local: script text, voice choice, export path, user lexicon, generated audio.

### 2.2 User classes

| Class | Need |
|---|---|
| Podcaster / YouTuber | Fast iteration on short scripts; consistent voice across an episode series |
| Audiobook / course producer | Long-form batch render; chapter handling; unlimited volume without metered cost |
| Privacy-constrained writer (journalist, legal, medical, NDA work) | Verifiable absence of outbound traffic |

All three are assumed to be on ordinary laptops with no GPU.

**Target hardware, amended 23 September 2026:** 16 GB RAM and 4 CPU cores. Performance is designed and promised against this machine. On machines with more cores the application may use more of them where measurement shows a real gain. 8 GB machines are supported on a best-effort basis: the application must run, but no render time is promised there.

### 2.3 Operating environment

- **Windows:** 10 or later, x86_64, WebView2 runtime present
- **Linux:** Fedora Workstation (current and current −1) and equivalent glibc-era distributions, x86_64, WebKitGTK 4.1
- **Target hardware:** 16 GB RAM, 4 cores (see §2.2)
- **Minimum hardware:** 8 GB RAM, 2 GB free disk, best effort
- **Reference validation machine:** Intel Core i7-1255U (10 cores / 12 threads: 2 performance + 8 efficiency), 15 GiB RAM, no GPU, Fedora 44. Amended 18 September 2026; the previous 8 GB / 4-core reference was never available for testing. See R-9 for the consequence.

### 2.4 Assumptions and dependencies

Assumptions, not established facts. Each is validated at M0.

| ID | Assumption | Gate | Risk if false |
|---|---|---|---|
| A-1 | `kokoro-en --no-default-features` builds on Fedora and Windows with no espeak-ng in the dependency tree | M0 | Fall back to `ort` directly with hand-written Kokoro plumbing |
| A-2 | Aquila-Resolve exports to ONNX and loads from Rust | M0 | Neural G2P deferred to v1.1; ship CMUdict + user lexicon + letter-to-sound rules |
| A-3 | Parallel batch across cores brings effective RTF meaningfully below single-stream | M0 | Render times may be unacceptable; reconsider model (see ADR-0001 §Validation) |
| A-4 | Kokoro int8 quantisation holds acceptable quality | M0 | Ship fp32; larger bundle, slower |
| A-5 | Windows build parity via CI runner | M0 | Windows deferred to v1.1 |

### 2.5 Constraints

- **C-1 — Permissive licences only.** Every dependency, including transitive dependencies and default cargo features, must be MIT, Apache-2.0, BSD, or equivalent. No GPL, LGPL, CC-BY-NC, or OpenRAIL. A copyleft dependency makes the product unsellable and cannot be undone later.
- **C-2 — No network capability** is granted to the application at runtime.
- **C-3 — Models are procured at build time**, verified by SHA-256, and bundled. There is no runtime download path.
- **C-4 — Windows and Linux only** for v1.0.
- **C-5 — No hosted CI.** GitHub Actions is not available on this account. All
  gates run locally via `scripts/check.sh`, enforced by a `pre-push` hook
  (`git config core.hooksPath .githooks`). See R-11 for the packaging impact.

---

## 3. Functional Requirements

Priority: **M** must have, **S** should have, **C** could have, **W** won't have this release.

### 3.1 Text processing

| ID | Requirement | Pri | Verification |
|---|---|---|---|
| FR-1.1 | The system shall normalise numbers, currency, dates, times, ordinals, units, and common abbreviations into spoken form before phonemisation | M | Unit tests over a fixture corpus |
| FR-1.2 | The system shall distinguish acronyms spoken as words (NASA) from those spelled out (API), using a maintained exception list | M | Unit tests |
| FR-1.3 | The system shall handle URLs, email addresses, @handles and #hashtags without reading punctuation aloud character by character | M | Unit tests |
| FR-1.4 | The system shall segment input into sentences for independent synthesis | M | Unit tests |
| FR-1.5 | The system shall resolve phonemes by the chain: user lexicon → CMUdict → neural G2P | M | Integration test with a fixture at each layer |
| FR-1.6 | The system shall resolve heteronyms using sentence context | S | Test set of heteronym sentences |
| FR-1.7 | The system shall let the user add, edit, and remove pronunciation entries, persisted across sessions | M | Manual + integration test |
| FR-1.8 | The system shall let the user preview a lexicon entry's pronunciation before saving it | S | Manual test |

FR-1.1 to FR-1.3 carry disproportionate weight. Mishandled numbers and abbreviations are experienced by users as "it sounds robotic" even when synthesis is correct.

### 3.2 Synthesis

| ID | Requirement | Pri | Verification |
|---|---|---|---|
| FR-2.1 | The system shall synthesise entirely on the local machine, with no network call at any point | M | Packet capture (NFR-3.1) |
| FR-2.2 | The system shall load the model once at startup and keep it resident | M | Instrumented timing across sequential requests |
| FR-2.3 | The system shall access the engine only through a `SynthesisEngine` trait, so an alternative implementation can be substituted without changes to the command layer or frontend | M | Code review; a mock engine must satisfy the full test suite |
| FR-2.4 | The system shall synthesise sentences in parallel across available cores during batch render | M | Benchmark: parallel vs single-stream throughput |
| FR-2.5 | The system shall cache results keyed on a hash of (normalised text, voice, speed) and reuse cached audio on re-render | M | Integration test: second render of unchanged content performs no synthesis |
| FR-2.6 | The system shall surface engine failure as an actionable message, never as a silent failure or an empty output file | M | Fault-injection suite |
| FR-2.7 | The system shall allow cancellation of an in-progress preview or batch render | M | Integration test |
| FR-2.8 | The system shall produce byte-identical output for identical input | M | Repeat-run comparison |

FR-2.8 is a product requirement, not a technical nicety: a creator re-rendering line 40 of a 200-line script must not get a different delivery.

### 3.3 Voice management

| ID | Requirement | Pri | Verification |
|---|---|---|---|
| FR-3.1 | The system shall enumerate bundled voices and present them with human-readable names | M | Integration test |
| FR-3.2 | The system shall display the licence of the selected voice from a bundled manifest | M | Integration test |
| FR-3.3 | The system shall persist the last-selected voice across sessions | S | Manual test |
| FR-3.4 | The system shall not download voices over the network | M | Code review |

### 3.4 Workspace

| ID | Requirement | Pri | Verification |
|---|---|---|---|
| FR-4.1 | The system shall provide a multi-line script editor | M | Manual test |
| FR-4.2 | The system shall preview a single selected line without writing a file the user must manage | M | Manual test |
| FR-4.3 | The system shall provide playback controls: play, pause, stop, seek | M | Manual test |
| FR-4.4 | The system shall let the user set and persist an export directory via the native file picker | M | Manual test |
| FR-4.5 | The system shall render a script to `.wav`, either as one file per line or as a single file (FR-4.14), with deterministic, collision-safe filenames | M | Integration test |
| FR-4.6 | The system shall report per-item progress during render and remain responsive throughout | M | UI responsiveness test |
| FR-4.7 | The system shall continue a render past a failed item and present a per-item outcome summary | M | Fault-injection test |
| FR-4.8 | The system shall not overwrite an existing file without explicit confirmation | M | Integration test |
| FR-4.9 | The system shall allow per-line speed adjustment and inter-line pause insertion | S | Manual test |
| FR-4.10 | The system shall display a waveform preview with scrubbing | C | Manual test |
| FR-4.11 | The system shall support resuming an interrupted render | C | Integration test |
| FR-4.12 | The system shall let the user choose a maximum length of 1, 3 or 5 minutes, or the full text. The limit is a ceiling: output shall never exceed it, shall end at the last whole sentence that fits, and shall end sooner when the text runs out. Text beyond the limit shall be shown to the user before rendering and reported after | M | Integration test: output duration never exceeds the limit across lengths, speeds and gaps |
| FR-4.13 | The system shall estimate, before rendering, the duration of speech the script will produce and the time rendering will take on this machine | M | Accuracy test: estimated duration within ±10% of rendered duration over a varied corpus |
| FR-4.14 | The system shall export a render as a single file, with line gaps and the length limit applied | M | Integration test |

FR-4.9 is how the product compensates for limited expressive range. Cloud services offer more expression with less control; Textaudible offers less expression with full control.

### 3.5 Deferred

| ID | Requirement | Pri |
|---|---|---|
| FR-5.1 | Speech-to-text transcription | W |
| FR-5.2 | Voice cloning from user-supplied audio | W |
| FR-5.3 | Languages beyond US English | W |
| FR-5.4 | macOS support | W |

---

## 4. Non-Functional Requirements

### 4.1 Performance

Published measurements for Kokoro-82M on a 4-core Intel Xeon 8272CL with no GPU: **RTF 0.641 (ONNX), 0.665 (PyTorch)**, with 8.58 s latency on a 196-character input. On a weaker 2-core ARM Neoverse-N1 machine, RTF measured 0.91–0.93 — slower than the speech produced.

**These figures come from third-party benchmarks on cloud CPUs, not from our own testing on consumer hardware.** All targets below are provisional until M0 replaces them with measured values. No figure here may be quoted as a commitment.

#### 4.1.1 Targets

| ID | Metric | Provisional target |
|---|---|---|
| NFR-1.1 | Preview TTFA, ~20-word line, warm engine | ≤ 2 s |
| NFR-1.2 | Batch RTF, parallel across 4 cores | ≤ 0.25 effective |
| NFR-1.3 | Cold start to interactive — Linux | ≤ 3.0 s |
| NFR-1.4 | Cold start to interactive — Windows | ≤ 2.0 s |
| NFR-1.5 | Idle resident set, model loaded — Linux | measure at M0, then set |
| NFR-1.6 | Idle resident set, model loaded — Windows | measure at M0, then set |
| NFR-1.7 | Peak resident set, 50-line render | ≤ 2.5 GB on the 16 GB target (amended 23 Sep 2026; was 1.5 GB for 8 GB machines, and two engines were measured at 2.0 GB peak on a 4.4 minute render) |
| NFR-1.8 | No monotonic memory growth across 100 sequential syntheses | ≤ 10% above post-first-synthesis baseline |

"Interactive" means the editor accepts keyboard input and the voice list is populated.

#### 4.1.2 Baseline ratification

At M0 the team shall measure every metric above on the reference machine defined in §2.3 and on a reference Windows machine, record results in `docs/benchmarks/M0-baseline.md`, and replace each provisional target with a ratified one. A target the baseline shows unreachable shall be renegotiated in writing. Subsequent milestones re-run the suite; a regression beyond 15% against the ratified figure blocks the milestone.

Metrics not measured shall be recorded as "not measured". Estimates shall never be entered as results.

Every ratified figure shall carry the machine that produced it. Because the reference machine (§2.3) is more capable than the 8 GB laptop §2.2 positions the product for, no ratified figure may be quoted as a guarantee on user hardware. See R-9.

### 4.2 Usability and responsiveness

| ID | Requirement |
|---|---|
| NFR-2.1 | The UI thread shall never block on synthesis. All engine work runs on async tasks communicating by event. |
| NFR-2.2 | Preview and render shall be distinct interactions. Preview is immediate and ephemeral; render is a background job with progress, cancel, and per-item status. |
| NFR-2.3 | No UI string, tooltip, or marketing copy shall describe rendering as instant or real-time. |
| NFR-2.4 | Any operation exceeding 500 ms shall show a progress indicator within 500 ms of starting. |
| NFR-2.5 | Every error shall state what failed, why, and what the user can do. No stack traces, no bare exit codes. |
| NFR-2.6 | All primary actions shall be reachable by keyboard. |
| NFR-2.7 | No action shall leave the interface waiting without end. Every call to the engine shall complete, fail with an NFR-2.5 message, or time out with one, and every wait longer than a few seconds shall offer a way to stop it. |

### 4.3 Privacy and security

| ID | Requirement | Verification |
|---|---|---|
| NFR-3.1 | The application shall make no outbound network connection during any operation | Packet capture across a full scripted session; zero packets attributable to the process |
| NFR-3.2 | The Tauri capabilities manifest shall grant no HTTP or network permission | Automated assertion in `scripts/check.sh` against `capabilities/*.json` |
| NFR-3.3 | The application shall emit no telemetry, analytics, crash reporting, or usage tracking | Dependency audit and source review |
| NFR-3.4 | Export paths shall be validated against directory traversal; the application shall write only within the user-selected export directory | Unit tests with adversarial paths |
| NFR-3.5 | User script text shall never be written to logs, temporary files, or command-line arguments | Log review against a canary string; process-table inspection |
| NFR-3.6 | The bundled frontend shall load no remote asset — no CDN fonts, scripts, or stylesheets | Build-time asset audit |
| NFR-3.7 | The frontend shall hold no shell-execution permission | Capabilities manifest review |

NFR-3.1 and NFR-3.2 exist because "your scripts never leave your machine" is a product claim. It must be verifiable by a sceptical user reading the configuration, not merely asserted.

### 4.4 Compatibility and packaging

| ID | Requirement |
|---|---|
| NFR-4.1 | The application shall run on Windows 10/11 x86_64 and Fedora Workstation (current and current −1) x86_64 |
| NFR-4.2 | Windows distribution shall be MSI or NSIS; Linux distribution shall be AppImage, deb, and rpm |
| NFR-4.3 | Linux release artefacts shall be built on the oldest base that can build them, never on a current Fedora host, so binaries run on older user systems. Amended 23 Sep 2026: that base is Ubuntu 24.04, not 22.04 (R-15), giving glibc 2.39: Ubuntu 24.04+, Fedora 40+ |
| NFR-4.4 | Windows artefacts shall be built on a Windows CI runner; cross-compilation from Linux is not supported |
| NFR-4.5 | Installation shall require no manual dependency installation beyond the platform WebView runtime |
| NFR-4.6 | The installer shall run cleanly on a freshly provisioned 8 GB machine with no developer toolchain present |

### 4.5 Licensing and compliance

| ID | Requirement | Pri |
|---|---|---|
| NFR-5.1 | Every dependency, including transitive and default-feature dependencies, shall carry a permissive licence per C-1 | M |
| NFR-5.2 | The gate shall fail if espeak-ng, piper-phonemize, or any GPL/LGPL crate appears in the dependency tree | M |
| NFR-5.3 | The application shall bundle a third-party notices file listing every component, its licence, and its source | M |
| NFR-5.4 | Attribution shall be provided for Kokoro's CC BY training sources (Koniwa, SIWIS) and CMUdict's origin acknowledged | M |
| NFR-5.5 | No voice shall be bundled until its licence is retrieved, recorded in `docs/licences/voices.md`, and confirmed to permit commercial use | M |

> **Why NFR-5.5 exists.** The Piper voice catalogue was surveyed and found largely unusable commercially: `en_US-ryan-medium` is CC BY-NC-SA 4.0 (RyanSpeech), `en_US-hfc_female-medium` is CC BY-NC-SA 4.0 (Hi-Fi Captain), and voices fine-tuned from lessac inherit a Blizzard corpus licence restricting use to research and excluding commercialisation of voice synthesis products. Kokoro-82M avoids this entirely — Apache-2.0, trained on public-domain, permissively licensed, and synthetic audio. Any future voice addition must clear the same bar before it ships.

### 4.6 Maintainability

| ID | Requirement |
|---|---|
| NFR-6.1 | `cargo fmt --check` and `cargo clippy -D warnings` shall pass in the gate |
| NFR-6.2 | No `unwrap()` or `expect()` shall appear in any code path reachable from a user action |
| NFR-6.3 | Errors shall be typed with `thiserror` |
| NFR-6.4 | The application shall write a size-capped rotating local log, with a user-accessible "open log folder" action |
| NFR-6.5 | Application version, model version, and G2P version shall be visible in an About view |
| NFR-6.6 | The build shall be reproducible from a clean checkout by a documented script |
| NFR-6.7 | There is no auto-update mechanism; it would require network access. The distribution and upgrade procedure shall be documented before release |

---

## 5. Testing Requirements

| Level | Coverage |
|---|---|
| Unit (Rust) | Text normalisation fixtures, G2P lookup chain, path validation, filename generation, cache key derivation, `SynthesisEngine` trait contract against a mock |
| Unit (frontend) | State reducers, input validation, error rendering |
| Integration | Full synthesis round-trip producing a valid, non-silent `.wav`; cache hit/miss behaviour; lexicon persistence |
| Fault injection | Missing model, corrupt model, model/config mismatch, disk full, read-only export path, cancellation mid-render, engine timeout |
| Performance | The §4.1 suite, per milestone, against ratified baselines |
| Security | Network-isolation assertion (`scripts/verify-offline.sh`, recorded in `docs/benchmarks/C1-network-evidence.md`), capabilities-manifest assertion, adversarial path fixtures, log canary test, `cargo deny` licence check |
| Vocabulary | A creator-vocabulary gauntlet — names, brands, acronyms, product model numbers, prices, dates — with failures tracked as a regression corpus |
| Acceptance | Clean-machine install and first-run walkthrough on both platforms |

---

## 6. Milestones and Traceability

| Milestone | Requirements | Exit criteria |
|---|---|---|
| **M0 — Feasibility spike** | A-1 – A-5 | Standalone Rust binary synthesises to `.wav`; `cargo tree` shows no GPL; RTF measured single-stream and parallel on real 8 GB hardware; Aquila-Resolve ONNX export resolved or fallback chosen; vocabulary gauntlet run; results in `docs/benchmarks/M0-baseline.md`; **explicit go/no-go before M1** |
| **M1 — Core** | FR-2.1–2.3, FR-2.6, FR-3.1–3.4, FR-4.1–4.4, NFR-3.1–3.7 | Preview a line and hear it; voice selection works; export path persists; packet capture clean |
| **M2 — Text pipeline** | FR-1.1–1.8 | Normalisation fixture suite passes; lexicon UI works; gauntlet failures reduced against M0 baseline |
| **M3 — Studio** | FR-2.4, FR-2.5, FR-2.7, FR-2.8, FR-4.5–4.11, NFR-2.1–2.6 | 50-line render completes with no UI stall; cancellation works; re-render of unchanged lines performs no synthesis |
| **M4 — Packaging** | NFR-4.1–4.6, NFR-5.1–5.5, NFR-6.6–6.7 | Installers run clean on fresh 8 GB machines, both platforms; licence gate passes |

**M0 is a gate, not a formality.** Three of its five assumptions can change the architecture, and one (A-3) can change whether the product is viable at all.

---

## 7. Risk Register

| # | Risk | Likelihood | Impact | Mitigation |
|---|---|---|---|---|
| R-1 | Parallel batch fails to bring effective RTF acceptably low; render times remain minutes | Medium | High | Measure first at M0; levers are int8, thread tuning, chunk sizing; if exhausted, evaluate alternatives per ADR-0001 |
| R-2 | Aquila-Resolve will not export to ONNX | Medium | Medium | Timeboxed at M0; fallback is CMUdict + user lexicon + letter-to-sound rules, neural G2P to v1.1 |
| R-3 | A GPL dependency enters via a default cargo feature unnoticed | Medium | Critical | CI dependency-tree assertion (NFR-5.2) from the first commit, not added later |
| R-4 | Linux binaries built on Fedora fail on older user systems (glibc) | High if unmanaged | Medium | NFR-4.3 — release builds on Ubuntu 22.04 runner only |
| R-5 | Unsigned Windows installer triggers SmartScreen, damaging first-run experience | High | Medium | Accepted while free; budget a code-signing certificate before charging |
| R-6 | int8 quantisation degrades quality unacceptably | Low | Medium | A/B listening test at M0; fall back to fp32 |
| R-7 | Product is judged against ElevenLabs on expressiveness and found wanting | High | Medium | Positioning (§1.3); never claim expressive parity; compete on cost, privacy, offline, and control |
| R-8 | Upstream `kokoro-en` changes API between versions | Medium | Low | Pin the version; treat upgrades as deliberate changes with a regression run |
| R-9 | Ratified performance targets describe hardware more capable than the target user's | Certain | Medium | The §2.3 reference machine has 12 threads and 15 GiB against the 8 GB / 4-core laptop of §2.2. Every figure in `M0-baseline.md` is labelled with its machine and none is quoted as a user-hardware guarantee. The target was amended on 23 Sep 2026 to 16 GB / 4 cores (§2.2), and the constrained re-run is Phase 4 work: `scripts/bench-sizing.sh` measures two four-core layouts of the reference machine under `taskset`. A hybrid CPU pinned to four cores is still not a real four-core laptop, so figures stay labelled |
| R-11 | No hosted CI, so Windows artefacts have no build path | **Mitigated 29 Sep 2026** | High | NFR-4.4 assumed a Windows CI runner. Without one, Windows v1.0 needs a Windows machine or VM, a paid Actions plan, or deferral to v1.1. **Decision required before Phase 3**; does not block Phases 1–2. Amended 29 Sep 2026: Windows artefacts are built on a Windows 11 x64 virtual machine, from a clean clone in Git Bash, as `docs/WINDOWS.md` describes: the three fetch scripts, `scripts/fetch-vcruntime.sh`, `npm ci`, then `npm run tauri build`, with `scripts/check.sh` as the gate. This replaces the CI runner of NFR-4.4 by a documented manual build, so the residual risk is human: the build is only as reproducible as that procedure is followed. Timings measured on the VM are not user-hardware figures (R-9) |
| R-12 | A CUDA/TensorRT ONNX Runtime is linked into a CPU-only product, carrying non-permissive NVIDIA provider libraries into the build tree | **Closed 22 Sep 2026** | Medium | `kokoro-en` v0.1.5 declares `ort` with `coreml, cuda, directml, lax-feature-matching` outside any cargo feature, so `--no-default-features` cannot remove them. The deb and rpm were verified clean, so nothing non-permissive has shipped, but the exposure is one bundler change away. Fixed by pinning a CPU-only ONNX Runtime via `ORT_LIB_PATH` (`scripts/fetch-onnxruntime.sh`, `scripts/onnxruntime.sha256`), which also closes the D-7 vendoring item. `scripts/check.sh` now fails if a GPU provider library appears in `target/`. Measured faster as well: RTF 0.639 against 0.786. See `docs/benchmarks/C1-network-evidence.md` and the Phase 3 addendum in `docs/benchmarks/M0-baseline.md` |
| R-13 | `kokoro-en` is carried as a patched copy (`scripts/fetch-kokoro-en.sh`, `patches/kokoro-en-0.1.5.patch`), so upstream fixes no longer arrive by version bump | Certain | Low | The patch is small and reviewed: session threading options, the 508 phoneme ceiling, and no build of `en_ipa.c`. An upgrade means re-applying it and re-running the gate and benchmarks, which R-8 already requires |
| R-14 | `kokoro-en` compiles `src/transcription/en_ipa.c`, derived from GPL-3.0 espeak-ng, on every build regardless of features | **Closed 23 Sep 2026** | Critical if linked | Found while vendoring. No Rust code calls it, and the release binary carries none of its symbols (77,478 checked), so it never shipped. The patched copy no longer compiles it, and `scripts/check.sh` asserts its symbols stay absent |
| R-15 | The pinned CPU-only ONNX Runtime static library needs glibc 2.38 and a GCC 13 libstdc++, so it cannot link on Ubuntu 22.04 and the product cannot run there | Certain | Medium | Found building 1.0.0: `__isoc23_strtol` and `_M_replace_cold` undefined on 22.04. Release builds on Ubuntu 24.04 instead (glibc 2.39), and packages declare `libc6 (>= 2.39)` / `glibc >= 2.39` so older systems refuse cleanly rather than install a binary that cannot start. Ubuntu 22.04 support would need Microsoft's official shared ONNX Runtime (built for glibc 2.28) loaded dynamically: a separate change with its own testing |
| R-16 | Windows loads an `onnxruntime.dll` other than the pinned one, such as the older copy Windows ML keeps in `C:\Windows\System32` (version 1.17 on the build VM), or a build carrying GPU providers | Likely if unguarded | High | Found porting to Windows, 29 Sep 2026. Left alone, `ort`'s `load-dynamic` loads a bare `onnxruntime.dll` through the Windows search path. Mitigated in `src-tauri/src/onnxruntime.rs`: the DLL is loaded only from an absolute path in the installed resource folder, before any other ONNX Runtime call; a missing DLL is an error, never a search; and a DLL whose providers are anything but CPU, or CPU plus Azure, is refused. Microsoft's official CPU build of 1.28.0 lists the Azure provider inside the same DLL. It is never registered (`KOKORO_ORT_PROVIDER=cpu`), and the DLL imports no networking library (checked with `dumpbin /imports`). `scripts/check.sh` fails on any GPU provider DLL under `target/` and on a staged DLL that differs from the pinned one |
| R-17 | The Windows installer carries Microsoft's Visual C++ runtime DLLs, which are proprietary rather than permissively licensed | Certain | Low | `onnxruntime.dll` needs `msvcp140`, `msvcp140_1`, `vcruntime140` and `vcruntime140_1`, and a clean PC may lack them. They ship beside the application, copied unmodified from Visual Studio's `VC\redist` folder, which Microsoft lists as redistributable "Distributable Code". They are an operating-system runtime rather than a dependency in the sense of C-1, and are recorded in `THIRD_PARTY_LICENSES.md`. Pinned by hash in `scripts/vcruntime.sha256`. The Visual Studio edition used to build must be licensed for the builder's organisation: Community is restricted for larger companies |
| R-10 | User script text reaches the process table via `kokoro-en`'s espeak subprocess | Certain if unguarded | High | `guards::enforce_no_subprocess_g2p()` sets `KOKORO_ESPEAK_NG=0` before any G2P call; proven by the argv canary test in `spike/src/leaktest.rs`. Must be carried into production code at Phase 1 |

---

## 8. Open Items

1. What effective RTF does parallel batch actually achieve on consumer hardware? Blocks M1 (A-3, R-1).
2. Does Aquila-Resolve export to ONNX? Blocks the G2P design (A-2).
3. Which Kokoro voices ship in v1.0, and is the licence manifest complete? (NFR-5.5)
4. Is int8 or fp32 the shipping precision? (A-4)
5. What is the distribution and upgrade channel, given no auto-update? (NFR-6.7)
6. ~~Is Textaudible a company product or personally owned?~~ **Resolved 1 Dec 2026: personally owned, published by David TUMUSIME.** This replaces the decision of 23 Sep 2026; the written release of rights from the employer it was built under is tracked in `docs/legal/REVIEW-NOTES.md`. `LICENSE.md` is the Terms of Use v1.1: free personal and commercial use, unmodified installer shareable. Governing law is left for counsel; see `docs/legal/REVIEW-NOTES.md`..