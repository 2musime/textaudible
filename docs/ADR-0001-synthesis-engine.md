# ADR-0001: Speech Synthesis Engine and Integration Strategy

| | |
|---|---|
| **Status** | Accepted — conditional on M0 spike outcome |
| **Date** | 18 September 2026 |
| **Deciders** | David Tumusime, Sokrab Information Technology |
| **Related** | TA-SRS-001, `docs/BUILD_PROMPT.md` |

**Revision history**

| Rev | Date | Change |
|---|---|---|
| 1 | 17 Sep 2026 | Chose a frozen `piper1-gpl` Python sidecar. **Reversed before any code was written** — see §Reversal. |
| 2 | 18 Sep 2026 | Chose Kokoro-82M in-process via Rust. Current. |

---

## Context

Textaudible requires a neural text-to-speech engine that runs entirely offline on Windows and Linux x86_64, invoked from a Tauri v2 Rust backend, on 8 GB laptops with no GPU, and — because the product will be sold — free of copyleft and non-commercial licence terms.

Three constraints interact, and they are not independent:

1. **Compute.** CPU-only, 8 GB, no GPU
2. **Licence.** Permissive throughout, including transitive dependencies
3. **Quality.** Natural enough that content creators will use it for published work

Investigation established that the licence constraint is not one gate but three, and that most people building local TTS only check the first.

### Gate 1 — the inference engine

`rhasspy/piper`, the obvious starting point, was **archived by its owner on 6 October 2025**. Its final release, `2023.11.14-2`, dates from November 2023. It is MIT-licensed, but unmaintained.

Its maintained successor, `OHF-Voice/piper1-gpl`, is actively released — v1.8.0 in September 2026, with four releases in the preceding two months — but is **GPL-3.0** and ships **Python wheels only**, no standalone executables for any platform.

So the engine choice was: an abandoned MIT binary, or a maintained GPL Python package.

### Gate 2 — the phonemizer

The gate nobody sees coming. **espeak-ng is GPL-3.0**, and it sits inside nearly every local TTS pipeline as the grapheme-to-phoneme layer. Piper links it via `piper-phonemize`.

Critically, **Piper's MIT header does not launder espeak-ng's GPL**: a compiled artefact combining MIT code with GPL code must be distributed under GPL terms. The archived MIT binary is therefore not the clean commercial escape it appears to be.

This is a known industry problem, not our discovery. sherpa-onnx (Apache-2.0) has an open issue to remove espeak-ng and piper-phonemize on the stated grounds that "espeak-ng is licensed under GPL, it introduces license constraints that are incompatible with the Apache-2.0 license," scheduled as a breaking change for v2.0.0.

### Gate 3 — the voice model and its training data

The hardest gate, and systemic rather than per-voice:

| Voice | Dataset | Status |
|---|---|---|
| `en_US-ryan-medium` | RyanSpeech | CC BY-NC-SA 4.0 — **non-commercial** |
| `en_US-hfc_female-medium` | Hi-Fi Captain | CC BY-NC-SA 4.0 — **non-commercial** |
| `en_US-amy-medium` | fine-tuned from lessac | Inherits Blizzard corpus — **research only** |
| Many `en_US` voices | lessac-derived | Same inheritance |
| `libritts`, `libritts_r` | LibriTTS(-R) | CC BY 4.0 — usable with attribution, though sherpa-onnx maintainers have flagged ambiguity |

A large share of Piper's English catalogue are lessac fine-tunes, whose upstream corpus licence is reported to restrict use to research purposes and explicitly exclude commercialisation of voice synthesis products. Piper's own documentation states the intent plainly: *"Piper is intended for personal use and text to speech research only."*

Both voices in the original project plan were therefore unusable, and the problem was structural rather than a matter of picking different files.

### Measured CPU performance

Independent benchmarking on a 4-core Intel Xeon 8272CL, 15.6 GB RAM, no GPU:

| Model | Params | Licence | RTF | UTMOS |
|---|---|---|---|---|
| Kokoro-82M (ONNX) | 82M | Apache-2.0 | 0.641 | **4.45** — "human-like, natural prosody" |
| Supertonic-3 (5-step) | ~99M | OpenRAIL-M | 0.240 | 4.32 — "usable, slightly flat" |
| Pocket TTS | ~100M | MIT | 0.714 | 4.10 — "clean, well-modulated" |
| Inflect-Nano-v1 | 4.63M | Apache-2.0 | 0.145 | not rated; ~15 s output cap |
| Supertonic-3 (2-step) | ~99M | OpenRAIL-M | 0.121 | 1.53 — "robotic, words blur" |

A separate test on a 2-core ARM Neoverse-N1 measured Kokoro at RTF 0.91–0.93 — slower than the speech produced — against Piper at 8.1–8.5× real time on the same hardware.

**Kokoro is simultaneously the quality leader and the slowest of the credible options.** That is the central trade-off this decision resolves.

---

## Decision

**Use Kokoro-82M, in-process in Rust, with a permissive neural G2P — no sidecar, no Python, no GPL.**

| Layer | Component | Licence |
|---|---|---|
| Inference | `kokoro-en` crate, **`--no-default-features`** | Apache-2.0 |
| Runtime | ONNX Runtime via `ort` | MIT |
| Model | Kokoro-82M ONNX, int8 preferred | Apache-2.0 |
| G2P (neural) | Aquila-Resolve exported to ONNX | Apache-2.0 |
| G2P (dictionary) | CMUdict | Unrestricted commercial use |
| Normalisation | Own Rust implementation | ours |

Concretely:

1. `kokoro-en` is built with `--no-default-features`. The crate's "slim Misaki-only" build excludes the bundled espeak-ng that its default feature set pulls in via CMake. **This flag is what clears Gate 2.**
2. All engine access sits behind a `SynthesisEngine` trait, so an alternative model can be substituted without touching the command layer or frontend.
3. Batch synthesis fans sentences across cores with `rayon`. Kokoro is non-autoregressive, so sentences are independent.
4. Results are cached on a hash of (normalised text, voice, speed).
5. CI asserts that espeak-ng, piper-phonemize, and any GPL or LGPL crate are absent from the dependency tree, and fails the build if one appears.

**This decision is conditional** on the M0 spike confirming SRS assumptions A-1 through A-5.

---

## Reversal of revision 1

Revision 1 of this ADR chose to freeze `piper1-gpl` into a native executable and run it as a Tauri sidecar. That decision was made before Gate 3 had been surveyed and before CPU benchmarks were available. It was reversed for three reasons, in order of weight:

1. **The voices were unusable.** No engine choice fixes a non-commercial voice catalogue. Gate 3 invalidated the whole Piper family for a commercial product, regardless of how the engine was packaged.
2. **The GPL was avoidable.** Revision 1 accepted GPL-3.0 on the reasoning that process separation keeps it at arm's length — a widely relied-upon but not universally settled position that would have required legal review before any distribution. Kokoro makes the question moot.
3. **The architecture was worse.** A frozen Python sidecar meant a build pipeline the team owns, a Windows build host, tens of megabytes of bundle per platform, interpreter startup on every spawn, and IPC between processes. In-process Rust inference removes all of it.

No code was written against revision 1. The cost of the reversal was one day of analysis.

---

## Options Considered

### Option A — Kokoro-82M in-process in Rust *(chosen)*

**For:** clears all three gates. Apache-2.0 throughout, so the product can be sold, open-sourced, dual-licensed, or changed later — the decision preserves every commercial option rather than foreclosing them. Highest measured quality of any CPU-viable model (UTMOS 4.45). Single binary, no subprocess, no Python, no freeze pipeline, lowest achievable startup and memory. Non-autoregressive, so output is deterministic and batch parallelises cleanly.

**Against:** the slowest of the fast options at RTF 0.641 single-stream — roughly 8.5 minutes of compute for a 13-minute script before parallelism. Requires ONNX export of Aquila-Resolve, which is undocumented upstream. Two dependencies (`kokoro-en` v0.1.5, August 2026, and the G2P export path) are new enough to be thinly documented.

### Option B — Supertonic-3

2.7× faster than Kokoro at nearly the same measured quality (RTF 0.240, UTMOS 4.32 at 5 steps). On performance alone it would win.

**Rejected on licence.** OpenRAIL-M is not a permissive licence: it carries behavioural use restrictions that flow downstream to users of a product that embeds it. It is not OSI-approved and is not equivalent to Apache-2.0. It fails constraint C-1.

Reconsider only if M0 shows Kokoro's parallel throughput is unacceptable *and* counsel confirms the OpenRAIL-M terms are compatible with our distribution model.

### Option C — Pocket TTS

MIT, ~100M parameters, UTMOS 4.10, and the only benchmarked model offering zero-shot voice cloning from roughly five seconds of audio — which would dissolve Gate 3 entirely by letting users supply their own voices.

**Rejected for v1.0** on measured speed: RTF 0.714, slower than Kokoro, with lower quality. The voice-cloning capability is genuinely interesting and is noted as a v2.0 candidate, but it carries its own consent and misuse considerations that v1.0 should not take on.

### Option D — Frozen `piper1-gpl` sidecar

Revision 1's decision. Rejected — see §Reversal.

### Option E — Archived MIT Piper binary

Fastest of all measured options (8–9× real time) and MIT-licensed. Rejected on three counts: the upstream has been archived since October 2025 with no security maintenance; it links GPL espeak-ng, so the distributed artefact is GPL-encumbered regardless of Piper's own licence (Gate 2); and the voice catalogue problem remains unsolved (Gate 3). Quality is also a generation behind Kokoro.

---

## Consequences

### Positive

- Every component is permissively licensed. The product can be sold, open-sourced, or dual-licensed, and that choice can be deferred and revisited.
- Highest measured quality available on CPU.
- One binary per platform. No sidecar, no Python, no freeze pipeline, no IPC, no `espeak-ng-data` bundling.
- Deterministic output — a requirement for iterative script editing (SRS FR-2.8).
- Non-autoregressive generation makes batch parallelism straightforward, which is the main performance lever.

### Negative

- **Textaudible is a render tool, not a live-preview tool.** At RTF 0.641, a 13-minute script takes roughly 8.5 minutes single-stream. The UX must separate fast single-line preview from a background batch render with progress and cancel, and must never imply instant synthesis.
- Parallel batch throughput is unmeasured. No published benchmark covers it, because no one has built the tool. This is both the largest risk and the clearest opportunity.
- Two thin dependencies (`kokoro-en`, Aquila-Resolve ONNX export) require reading source rather than relying on documentation.
- Expressive range is limited to one steady narration register. Not fixable within the CPU constraint.

### Compliance

No GPL, LGPL, CC-BY-NC, or OpenRAIL component is present. Obligations that remain are attribution, not restriction:

- Kokoro-82M's training data includes CC BY sources (Koniwa, SIWIS) requiring attribution
- CMUdict requests acknowledgement of its origin
- Apache-2.0 requires the licence text and a NOTICE file

One residual risk worth recording: Kokoro's training data includes synthetic audio from closed commercial TTS providers, whose terms may prohibit using outputs to train competing models. Apache-2.0 is the model author's grant, not an indemnity against upstream claims. This is noted rather than resolved; it is not a blocker and there is no practical alternative that avoids it.

*This document is an engineering record, not legal advice. Distribution terms should be confirmed by qualified counsel before commercial release.*

---

## Validation

The M0 spike confirms or overturns this decision.

| # | Check | Overturns if |
|---|---|---|
| 1 | `kokoro-en --no-default-features` builds on Fedora; `cargo tree` shows no espeak-ng | Fails → use `ort` directly with hand-written Kokoro plumbing |
| 2 | Same on Windows | Fails → Windows deferred to v1.1 |
| 3 | Synthesises a paragraph to valid `.wav` from Rust | Fails → investigate before proceeding |
| 4 | Aquila-Resolve exports to ONNX and loads from Rust | Fails → CMUdict + user lexicon + letter-to-sound rules; neural G2P to v1.1. **Degraded feature, not a blocked release** |
| 5 | Parallel batch across cores brings effective RTF meaningfully below 0.641 | Fails → revisit Option B, contingent on OpenRAIL-M legal review |
| 6 | int8 quality acceptable in A/B listening | Fails → ship fp32 |
| 7 | Bundle size per platform acceptable after stripping unused ONNX providers | Excessive → investigate quantisation and provider pruning |

Check 5 is the one that can change the product rather than the implementation. Everything else has a known fallback.

---

## Sources

- [rhasspy/piper](https://github.com/rhasspy/piper) · [releases](https://github.com/rhasspy/piper/releases) · [voice licensing discussion](https://github.com/rhasspy/piper/discussions/271)
- [OHF-Voice/piper1-gpl](https://github.com/OHF-Voice/piper1-gpl) · [releases](https://github.com/OHF-Voice/piper1-gpl/releases) · [VOICES.md](https://github.com/OHF-Voice/piper1-gpl/blob/main/docs/VOICES.md)
- [sherpa-onnx issue #3731 — removing espeak-ng](https://github.com/k2-fsa/sherpa-onnx/issues/3731) · [issue #3947 — voice licence terms](https://github.com/k2-fsa/sherpa-onnx/issues/3947)
- [en_US-ryan-medium MODEL_CARD](https://huggingface.co/rhasspy/piper-voices/raw/main/en/en_US/ryan/medium/MODEL_CARD) · [en_US-hfc_female MODEL_CARD](https://huggingface.co/rhasspy/piper-voices/blob/v1.0.0/en/en_US/hfc_female/medium/MODEL_CARD)
- [Kokoro-82M](https://huggingface.co/hexgrad/Kokoro-82M) · [`kokoro-en` crate](https://crates.io/crates/kokoro-en) · [pguso/kokoro](https://github.com/pguso/kokoro) · [misaki](https://github.com/hexgrad/misaki)
- [Aquila-Resolve](https://github.com/ionite34/Aquila-Resolve) · [CMUdict](https://github.com/cmusphinx/cmudict)
- [CPU TTS benchmark](https://heyneo.com/blog/kokoro-supertonic-inflect-nano-pocket-tts-cpu-benchmark) · [Kokoro vs Piper RTF on ARM](https://dev.to/obole/kokoro-82m-computed-slower-than-it-spoke-piper-tts-was-87-to-93-times-faster-3lgh)