# M0 Baseline — Phase 0 Feasibility Spike

| | |
|---|---|
| **Document ID** | TA-BM-M0 |
| **Date** | 18 September 2026 |
| **Status** | Complete — awaiting gate decision |
| **Related** | TA-SRS-001 §4.1.2, TA-ADR-0001 §Validation |

**Every figure here was measured on the machine named below.** Anything not
measured is written "not measured". No estimate appears as a result.

---

## Reference machine

| | |
|---|---|
| CPU | Intel Core i7-1255U — 10 cores / 12 threads (2 performance + 8 efficiency), 4.70 GHz max |
| RAM | 15 GiB |
| OS | Fedora 44, kernel 7.2.5 |
| Toolchain | rustc 1.98.1, cargo 1.98.1 |
| Build | `--release`, `lto = "thin"`, `opt-level = 3` |
| Conditions | System otherwise idle. Warm-up discarded, 3 repeats, median reported. |

> **R-9 applies to every figure below.** This machine has 12 threads and 15 GiB
> against the 8 GB / 4-core laptop the product is positioned for (SRS §2.2).
> Real-world performance on user hardware will be worse. No figure here is a
> guarantee on user hardware. A constrained re-run (`taskset` to 4 cores, 8 GiB
> cgroup cap) remains available and would cost roughly half a day.

---

## 1. Licence gate — SRS A-1, ADR-0001 check 1

**PASS on Linux.**

| Build | espeak in `cargo tree` |
|---|---|
| `--no-default-features` | **absent** |
| default features | `espeak-rs 0.1.9` → `espeak-rs-sys 0.1.9` |

The control proves `--no-default-features` is what removes it, rather than it
being absent for an unrelated reason.

**Finding — a licence-only gate cannot catch espeak.** `espeak-rs` and
`espeak-rs-sys` both declare `license = "MIT"` in Cargo.toml while vendoring and
linking GPL-3.0 espeak-ng. With default features restored, `cargo deny` reports:

```
bans FAILED, licenses ok
```

This is ADR-0001's Gate 2 conclusion — "Piper's MIT header does not launder
espeak-ng's GPL" — appearing in crate metadata. The explicit `[bans]` list in
`deny.toml` is therefore the load-bearing control for NFR-5.2, not a redundant
second opinion. CI additionally greps `cargo tree` for crate names.

Two licences allowed after review, rationale recorded in `deny.toml`:

| Licence | Crate | Ships? | Assessment |
|---|---|---|---|
| WTFPL | `language-tokenizer 0.1.0` (via misaki-rs) | **yes, runtime** | FSF Free/Libre, no conditions — more permissive than MIT, but no warranty disclaimer. **Flagged for the product owner.** |
| CDLA-Permissive-2.0 | `webpki-root-certs` (via ort-sys) | no, build-only | Absent from `cargo tree -e normal` |

---

## 2. C5 — user text and the process table

**Finding: `--no-default-features` does not close the espeak path.** It removes
only the linked GPL espeak. `kokoro-en` compiles `src/g2p/espeak_cli.rs`
**unconditionally** — the module is not feature-gated — and at runtime shells out
to any `espeak-ng` on PATH. espeak-ng 1.52.0 is installed on this machine, so
the path was live.

Two of its code paths put user text in argv: `segment_ipa()` falls back to
`.arg(text)` when the local espeak-ng lacks `--stdin`, and `word_ipa()` always
uses `.arg()`. Anything in argv is readable by any local process via
`/proc/<pid>/cmdline`.

Demonstrated rather than asserted (`spike/src/leaktest.rs`), substituting a fake
espeak-ng that records its own argv and running a canary string through G2P:

| Scenario | Subprocess spawned | Canary in argv |
|---|---|---|
| Unguarded, espeak supports `--stdin` | yes | no (passed via stdin) |
| Unguarded, espeak lacks `--stdin` | yes | **YES — leaked** |
| Guarded | **no** | no |

`guards::enforce_no_subprocess_g2p()` sets `KOKORO_ESPEAK_NG=0` before any G2P
call and closes both paths. Recorded as **SRS R-10**; must be carried into
production code at Phase 1.

Note the cost: with no espeak backend, `kokoro-en` runs in `DegradedMisakiOnly`
mode and letter-spells out-of-vocabulary words. C5 compliance and OOV quality are
in direct tension, which is what makes §5 below matter.

---

## 3. Synthesis — ADR-0001 check 3

**PASS.** Valid, non-silent 24 kHz mono WAV from both variants. Output is
**byte-identical across runs** for both, so SRS FR-2.8 holds.

---

## 4. Performance — SRS A-3, A-4; ADR-0001 check 5

Corpus: 12 independent sentences, 37.2 s of audio, voice `af_heart`,
CPU execution provider.

### 4.1 Single stream

| Variant | RTF | Median | Runs | Model load | Resident |
|---|---|---|---|---|---|
| **fp32** | **0.367** | 13.69 s | 13.69, 13.56, 14.55 | 0.95 s | **428 MB** |
| int8 | 1.342 | 49.74 s | 50.11, 49.74, 47.06 | 1.76 s | 180 MB |

**Finding — int8 is 3.66× SLOWER than fp32**, inverting the "int8 preferred"
assumption in ADR-0001 and the build brief. Reproduced with the CUDA path
disabled, so it is not provider-fallback noise. The trade-off is not "smaller and
faster" but **smaller and much slower**:

| | fp32 | int8 |
|---|---|---|
| RTF | 0.367 | 1.342 |
| Resident RAM | 428 MB | 180 MB |
| Model on disk | 325 MB | 92 MB |

fp32 at 0.367 also beats the published 0.641 on a 4-core Xeon, which is the
figure ADR-0001 planned against.

### 4.2 Concurrency — fp32

**Shared engine** (one `Arc<Mutex<Session>>`):

| Tasks | RTF | Speedup |
|---|---|---|
| 2 | 0.388 | 0.95× |
| 4 | 0.392 | 0.94× |
| 8 | 0.399 | 0.92× |
| 12 | 0.377 | 0.98× |

**One engine per worker:**

| Workers | RTF | Speedup | RSS |
|---|---|---|---|
| **2** | **0.269** | **1.37×** | **1027 MB** |
| 4 | 0.299 | 1.23× | 1785 MB |
| 8 | 0.271 | 1.35× | 3277 MB |

**Finding — a shared engine cannot parallelise at all.** `KokoroTts` holds
`model: Arc<Mutex<Session>>`, so concurrent calls serialise regardless of task
count. Measuring only this shape would have produced a **false no-go on A-3**,
which is why both shapes were measured.

**Finding — real parallelism plateaus immediately.** Two engines give 1.37×;
four and eight give no more while costing 1.8–3.3 GB. ONNX Runtime already
spreads a single inference across cores via intra-op threading, so task-level
concurrency mostly fragments work that is already parallel. Non-monotonic results
across worker counts put run-to-run spread at roughly ±10%.

**Finding — `rayon` is the wrong tool.** `kokoro-en` is async and its mutex is a
tokio mutex. `batch.rs` should use tokio tasks over a small pool of engines, not
a rayon fan-out over one. This contradicts the stack table in the build brief.

### 4.3 Against the provisional targets

| Metric | Provisional target | Measured | Verdict |
|---|---|---|---|
| Batch RTF, parallel | ≤ 0.25 effective | **0.269** (2 engines, ~1 GB) | Just short |
| Idle RAM, model resident | measure then set | 428 MB engine alone; **603 MB** whole app (release) | Ratify 603 MB |
| Cold start to interactive | ≤ 3 s Linux | **0.78 s** (release, Phase 1) | **PASS** |
| Single-line preview ~20 words | ≤ 2 s | not measured — see note | Phase 2 |

A 246-character paragraph rendered 16.25 s of audio in 9.99 s, so a ~20-word line
should sit comfortably inside 2 s, but that is an inference from a longer sample
rather than a measurement of the stated case.

### 4.3.1 Phase 1 addendum — measured on the release app

Taken after the Tauri shell existed, on the same machine, system idle.

| Metric | Measured |
|---|---|
| Release binary (ONNX Runtime statically linked) | 81.1 MB |
| Cold start to engine resident | 0.78 s |
| Idle resident, whole app with model | 603 MB |
| Debug-build equivalent, for reference | 592 MB |

The window paints before the engine finishes loading, so user-perceived
interactivity is earlier than 0.78 s. NFR-1.3 (≤ 3 s Linux) passes with room.

**Bearing on Phase 2:** a second engine adds ~428 MB, giving ~1031 MB against
the NFR-1.7 budget of 1.5 GB peak for a 50-line render. A two-engine pool is
therefore viable, which is the configuration M0 §4.2 found optimal (1.37×; four
and eight engines buy nothing). R-9 still applies — this is a 15 GiB machine.

### 4.4 Bundle size — ADR-0001 check 7

| Component | Size |
|---|---|
| Release binary (ONNX Runtime statically linked) | 70.1 MB |
| fp32 model | 325 MB |
| int8 model | 92 MB |
| Voices (6) | 3.0 MB |
| **Estimated Linux bundle, fp32** | **~400 MB** |
| **Estimated Linux bundle, int8** | ~165 MB |

Windows: **not measured** — no Windows runner or machine available this phase.

---

## 5. G2P — SRS A-2, ADR-0001 check 4

**FAIL. Aquila-Resolve does not export to ONNX usably. Take the R-2 fallback.**

| Step | Result |
|---|---|
| Install with pinned `torch>=1.11,<1.13` | fails — `libtorch_cpu.so: cannot enable executable stack` |
| Install `--no-deps` with torch 2.14.0+cpu | works; the upstream pin is conservative |
| Load checkpoint under torch ≥2.6 | needs `weights_only=False` |
| `torch.onnx.export`, dynamo | fails — no `forward`, only `generate()`, a Python decode loop |
| `torch.onnx.export`, legacy TorchScript | **exports**, 85 MB |
| `torch.jit.script` then export | fails — `aten::format` unsupported at opset 17 |
| **Numerical agreement with PyTorch reference** | **0 / 6 inputs** |

The exported file is the trap: it loads cleanly in ONNX Runtime and looks
healthy, but tracing bakes the traced sequence length into the encoder's
self-attention reshapes.

```
Reshape '/encoder/layers.0/self_attn/Reshape_4'
  Input shape:{14,1,512}, requested shape:{12,4,128}
```

`dynamic_axes` makes the input dynamic but does not fix the baked reshapes, and
output length stays pinned to the trace. Every input whose length differed from
the trace failed.

Making it work means rewriting attention to be shape-generic, splitting encoder
and decoder-step into separate graphs, and reimplementing autoregressive decoding
in Rust — forking an unmaintained 2022 package. Out of scope for v1.0.

**Fallback:** user lexicon → CMUdict → letter-to-sound rules, neural G2P deferred
to v1.1. It starts from a working base: `kokoro-en` already bundles
`cmudict-fast` and the Misaki tiers. Reproduction steps in
`tools/g2p-export/README.md`.

---

## 6. Creator-vocabulary gauntlet

58 terms. **7 auto-detected failures (12%)**, plus 3 of 6 model-number terms
wrong on inspection — roughly **10/58 (17%) genuine**.

| Term | Category | Output |
|---|---|---|
| TikTok | brand | `tˈɪk tˈi ˈoʊ kˈeɪ` |
| Patreon | brand | `pˈi ɐ tˈiː ˈɑːɹ ˈiːɑːn` |
| Shopify | brand | `ʃˈɑːp ˈaɪ ˈɛf wˈaɪ` |
| Spotify | brand | `spˈɑːt ˈaɪ ˈɛf wˈaɪ` |
| Huberman | name | `hˈʌb ˈiː ˈɑːɹ ˈɛm ɐ ˈɛn` |
| Kahneman | name | `kˈA ɐ ˈeɪtʃ nˈɛmən` |
| @creatorhandle | handle | fully letter-spelled |
| iPhone 16 Pro | model-number | `ˈaɪ pˈi hˈoʊn …` ("I P hone") |
| DJI Mini 4 | model-number | `dˈi ʤˈA ˌI …` |
| A7 IV | model-number | `ɐ sˈɛvən ɹˈoʊmən` ("roman") |

**Measurement correction.** The first version judged letter-spelling uniformly
and reported 34%. That was wrong: FR-1.2 *requires* API, USB and CPU to be
spelled out, so counting those as failures inflated the rate. Expectation is now
derived from category.

**What already works, and was not expected to:** currency (`$49.99`), thousands
separators (`1,250`), dates (`17/09/2026`), ordinals (`3rd`), units (`5km`,
`3GB`), percentages, multipliers, URLs, email addresses, and all five heteronyms
passed. Acronym-word terms (NASA, JPEG, SaaS, SCUBA) are correctly spoken rather
than spelled.

Misaki handles more normalisation than assumed, which **reduces the scope
`normalize.rs` must cover**. The failures cluster narrowly in proper nouns,
brands and handles — precisely what a user lexicon addresses.

---

## 7. `kokoro-en` API notes

Read from source (`kokoro-en` v0.1.5), per brief §11.

```rust
KokoroTts::new<P: AsRef<Path>>(model_path: P, voices_path: P)  // async
KokoroTts::new_from_bytes(model, voices)                        // async
KokoroTts::synth(text, voice) -> Result<(Vec<f32>, Duration)>   // async, self-timing
KokoroTts::stream(voice) -> (SynthSink, SynthStream)
Voice::new(name).with_speed(f32)
```

- Output is mono f32 at **24 kHz**. `synth` returns its own elapsed `Duration`.
- `Voice::with_speed()` covers **FR-4.9** natively.
- Voices are `<name>.bin` style vectors loaded from a directory.
- Both `new` parameters share one generic `P`, so they must be the same type.
- `misaki-lean` is a **no-op feature**: declared `misaki-lean = []` and referenced
  only in a doc comment, with no `cfg(feature = "misaki-lean")` anywhere in the
  source. Enabling it does nothing, though the crate docs suggest it.
- `kokoro-en` pins `ort` with `cuda`, `directml` and `coreml` features
  **hardcoded, not optional**, and defaults to `KOKORO_ORT_PROVIDER=auto`, which
  tries CUDA first and prints a raw `ONNXRuntimeError` to stderr when absent.
  `guards::force_cpu_provider()` pins `cpu`.
- It writes these lines with `eprintln!`, not `log`, so the Phase 1 GUI must
  **capture stderr** rather than rely on a log filter.

---

## 8. Assumption outcomes

| ID | Assumption | Outcome |
|---|---|---|
| A-1 | `kokoro-en --no-default-features` builds with no espeak | **PASS (Linux).** Windows **not measured** |
| A-2 | Aquila-Resolve exports to ONNX | **FAIL.** R-2 fallback taken |
| A-3 | Parallel batch brings RTF meaningfully below single-stream | **PARTIAL.** 1.37× at 2 engines, then flat |
| A-4 | int8 holds acceptable quality | **Superseded.** int8 is 3.66× slower; ruled out on speed before quality |
| A-5 | Windows build parity via CI | **NOT MEASURED** — deferred to Phase 1 by decision |

---

## 9. Recommendation: **proceed**, with three changes

The product is viable. fp32 single-stream RTF 0.367 beats the 0.641 ADR-0001
planned against, and 0.269 effective with two engines is within ~8% of the ≤0.25
target on a ~1 GB budget.

1. **Ship fp32, not int8.** int8 is 3.66× slower for a 233 MB disk saving. The
   ADR and brief both assume the opposite and should be amended. If bundle size
   later forces the issue, revisit — but not for speed.
2. **Replace the rayon fan-out with tokio tasks over a pool of two engines.**
   A shared engine cannot parallelise; more than two engines buys nothing and
   costs GB. Update the §6 architecture and the stack table.
3. **Carry the C5 guard into production code at Phase 1**, before any G2P call.
   This is the single highest-severity finding: without it, user script text
   reaches the process table on any machine with espeak-ng installed.

### Open, carried into Phase 1

- **A-5 Windows build parity** — first CI run closes it.
- **WTFPL in the shipped binary** (`language-tokenizer`) — product owner call.
- **Memory on 8 GB hardware.** 428 MB resident plus a second engine plus Tauri's
  WebView needs validating against NFR-1.7 (≤1.5 GB peak) on real target
  hardware, not this machine (R-9).
- **`ort` downloads prebuilt ONNX Runtime at build time** via `ureq` with no SHA
  pinning we control. Build-only, so C1 is intact, but it weakens the
  "verifiable by reading the config" story. Pin or vendor at Phase 3.
- **int8 concurrency sweep** — not measured; int8 was ruled out on single-stream
  speed.
- **CI had never run.** `ci.yml` and `release.yml` were 0-byte files from the
  initial commit. GitHub registers workflows from the default branch, so those
  invalid files failed every Actions run at startup, on every branch, before any
  job began. Fixed by PR #2. Until the first green run, the licence gate was
  verified only locally.

---

## Phase 3 addendum: measured 22 September 2026

Same machine. **Not idle.** Load average 7.9, with a browser, an editor and
this session running. That difference turns out to matter more than anything
else recorded here, so it is stated first.

### RTF on a working desktop against RTF on an idle one

| Condition | Single-stream RTF |
|---|---|
| Idle, 18 Sep (section 4.1) | 0.367 |
| Loaded desktop, 22 Sep | **0.639** |

Same corpus, same code, same machine. The gap is contention, not regression.
CPU clocks during inference were sampled at 2.9 to 3.8 GHz mean against a
4.7 GHz P-core rating, so the `powersave` governor is boosting and is not the
main cause.

**The 0.639 figure is the one to design and promise against.** A creator
renders a script with a browser open. R-9 said our hardware flatters the user's;
this says our conditions do too.

### ONNX Runtime: CPU-only against the CUDA build

Linking the CPU-only build was not just a licence and size fix. It is faster.

| Linked runtime | Single-stream RTF |
|---|---|
| CUDA/TensorRT dist (what ort-sys chose) | 0.786 |
| **CPU-only dist (pinned by us)** | **0.639** |

| | Before | After |
|---|---|---|
| Build-time download | 183 MB | 10 MB |
| Static library | 110 MB | 101 MB |
| NVIDIA provider `.so` in `target/` | 4 | 0 |
| Release binary | 85.3 MB | 83.9 MB |

### Long single lines

The product rendered one line as one call. `kokoro-en` splits a long line into
510-phoneme chunks internally and then renders them one after another on a
single session, so a pasted paragraph used one engine while the pool idled.

How cost scales with the length of one line (`spike lenscan`, fp32, loaded):

| chars | synth (s) | audio (s) | RTF |
|---|---|---|---|
| 54 | 2.84 | 2.24 | 1.267 |
| 108 | 4.23 | 4.23 | 1.002 |
| 432 | 15.62 | 15.60 | 1.001 |
| 1728 | 61.10 | 61.04 | 1.001 |
| 3456 | 148.34 | 148.21 | 1.001 |

> **Corrected 23 Sep 2026.** The "audio (s)" column above is wrong: `spike
> lenscan` read the second value `synth` returns, which is kokoro-en's own
> synthesis time, as the audio length. Every RTF here is therefore synthesis
> time over itself. The "synth (s)" column, and the 0.53 s per call plus
> 0.043 s per character of compute derived from it, still stand. See the
> Phase 4 addendum for real audio lengths.

**RTF is flat at 1.001.** Length itself costs nothing extra, so there is no
penalty to recover by splitting: the only thing splitting can buy is
parallelism. A linear fit gives roughly **0.53 s fixed cost per synthesis call**
plus 0.043 s per character, which is why `segment.rs` merges sentences up to
400 characters rather than rendering one call per sentence.

Splitting a 1526-character line across the two-engine pool, three runs:

| Run | One engine | Two engines | Speedup |
|---|---|---|---|
| 1 | 41.17 s | 37.69 s | 1.09x |
| 2 | 40.51 s | 32.06 s | 1.26x |
| 3 | 48.66 s | 34.93 s | 1.39x |

**Median 1.26x.** Real, consistent in direction, and well short of 2x. Spread is
wide because the machine is loaded.

Reproduce: `cargo test --release --test batch_real long_line -- --ignored --nocapture`

### Why there is no large parallelism win left

ONNX Runtime already spreads a single inference across every core. Adding
engines mostly re-divides work that is already divided, and oversubscribes the
CPU while doing it. Two supporting measurements:

- **Pinning to the two P-cores made it slower**, 16.30 s against 13.12 s on all
  twelve. The eight E-cores are contributing, so the cores are genuinely busy.
- Per-worker engines on the 12-line corpus gave 1.39x at two workers and 1.63x
  at four, against 1.37x and no gain at four when measured idle. Under load the
  ceiling moves slightly, but it stays a ceiling.

Four engines would need roughly 1.8 GB against the 1.5 GB NFR-1.7 budget, so
`POOL_SIZE` stays at two until that target is renegotiated.

**Conclusion for the roadmap.** Synthesis is compute-bound and the CPU is
already saturated. Meaningful further speed needs a smaller or faster model, not
more concurrency. Within v1.0 the honest levers are the 1.26x above, the cache,
and making the wait legible rather than shorter.

### A measurement trap worth recording

The first version of the long-line test built its paragraph by repeating one
sentence. Every segment then hashed to the same cache key, so all but the first
came back free and two engines measured *slower* than one, because both raced to
compute the same segment before either had cached it. The corpus now uses
distinct sentences. A cache is very good at making a benchmark meaningless.

---

## How much text, and how long: the capacity table

Added 22 September 2026 after a crash report. Two separate questions were
tangled together: how much text the app *can* take before it breaks, and how
much it *should* take to stay inside a tolerable wait.

### The hard limit, which was undocumented and crashed

A Kokoro voice pack is 510 style vectors, one per token length, selected with
`pack[tokens.len() - 1]`. `get_token_ids` wraps the phonemes in a leading and a
trailing token, so N phoneme characters become N + 2 tokens.

| Phoneme characters | Tokens | Index used | Result |
|---|---|---|---|
| 508 | 510 | 509 | last valid row |
| **509** | **511** | **510** | **panic: len is 510 but the index is 510** |
| 510 | 512 | 511 | panic |

`kokoro-en` chunks phonemes at 510 characters, two past what its own data
supports. Any line long enough to be chunked could therefore crash the process,
depending on where the greedy packer happened to land the split. Confirmed
against `voices/af_heart.bin`, which is 522,240 bytes, exactly 510 x 256 x 4.

This is an upstream defect in kokoro-en 0.1.5, the latest published version.
`segment.rs` now keeps every piece at or under **508 phoneme characters**, and
`batch.rs` runs each synthesis in its own task so that if anything upstream
panics anyway it fails one line rather than silently losing it.

### Why characters are not a usable limit

There is no character count that maps to a phoneme count. Measured:

| Text | Ratio, phonemes per character |
|---|---|
| `"I I I I I"` | 0.12 |
| ordinary prose | 0.99 |
| prose with prices and dates | 1.58 |
| `"W"`, said "double u" | 10.0 |
| `"1234567890123456789"` | **10.3** |

Digit runs are the worst case: normalisation spells them out and G2P then
expands every word of that. `"1234567890"` repeated five times is 54 characters
and produces 536 phonemes, over the ceiling. A character budget alone cannot
catch that, which is why the check phonemises anything over 32 characters
instead of trusting length. G2P costs 25.7 ms per call, against the 0.53 s a
synthesis call spends before it renders anything.

### The practical limit: how much text fits in a given wait

> **Superseded 23 Sep 2026.** This table rests on the lenscan error noted
> above. Real speech runs at about 16.7 characters per second, not 23.3, so
> every "speech produced" figure below is about 40% too high. Use the Phase 4
> addendum instead.

Derived from measurement, not assumed. Speech runs at **23.3 characters per
second of audio** (3,456 characters produced 148.2 s). Effective RTF across the
two engine pool is **0.53** on a machine also running a browser and an editor.
Together: about **44 characters rendered per second**.

Checked against a real render: 1,526 characters took 32 to 38 s, and this
predicts 35 s.

| Wait | Characters | Roughly words | Speech produced |
|---|---|---|---|
| **60 seconds** | ~2,600 | ~450 | ~1.9 min |
| **3 minutes** | ~7,900 | ~1,350 | ~5.7 min |
| **5 minutes** | ~13,200 | ~2,250 | ~9.4 min |

On an idle machine, multiply by about 1.8. Closing the browser buys more than
any change made to the code this phase.

**Recommendation for the product.** A script over roughly 13,000 characters
should be rendered in parts rather than in one sitting, and the interface should
say so before the user commits to the wait. The render estimate in `Studio.tsx`
was rebuilt on these constants: it previously assumed 14 characters per second
of audio and RTF 0.565, which over-stated the wait by about 1.8x.

---

## Phase 4 addendum: measured 23 September 2026

Same machine, i7-1255U. **Not idle**: load average 3 to 10 throughout, with a
browser and editor open. Two passes of every configuration; where they
disagree, both are shown, because the spread is itself the finding.

### Speech length per character, corrected

Real WAV durations, not synthesis times. The engine sizing corpus is 2,369
characters of prose and produced 141.6 s: **16.7 characters per second**.

| Speech | Characters | Words, roughly |
|---|---|---|
| 1 minute | ~1,000 | ~170 |
| 3 minutes | ~3,000 | ~510 |
| 5 minutes | ~5,000 | ~850 |

### Duration estimate (FR-4.13)

`examples/calibrate.rs` renders ten deliberately varied scripts per voice
(prose, prices, dates, short lines, questions, lists, names) and fits
`audio = a * units + b * calls`. Errors are leave-one-out: each script is
predicted by a fit that never saw it.

| Voice | Chars: mean error | Phonemes: mean error | Phonemes: worst |
|---|---|---|---|
| af_bella | 10.6% | 6.6% | 26.5% |
| af_heart | 11.7% | 7.2% | 31.9% |
| am_adam | 11.2% | 4.1% | 14.7% |
| am_michael | 11.4% | 4.6% | 20.5% |
| bf_emma | 11.3% | 2.8% | 7.5% |
| bm_george | 11.7% | 2.5% | 7.5% |

**Phonemes win for every voice**, mostly because digits and currency expand
inside G2P where no character count can see them. `estimate.rs` ships the
phoneme model with these per-voice constants.

Checked on a fresh five-line script (numbers, dates, prose) rendered with the
real engine, not used for fitting:

| Voice | Estimated | Real | Error |
|---|---|---|---|
| af_bella | 25.3 s | 24.5 s | +3.4% |
| af_heart | 23.9 s | 22.6 s | +5.7% |
| am_adam | 23.8 s | 22.8 s | +4.6% |
| am_michael | 26.9 s | 25.6 s | +5.2% |
| bf_emma | 23.7 s | 23.0 s | +3.1% |
| bm_george | 26.6 s | 25.6 s | +3.9% |

All inside the ±10% target, all slightly long, which is the safe side for a
ceiling. The worst leave-one-out cases (up to 32%) are scripts of very short
lines, where per-call silence dominates; treat estimates for those loosely.

Reproduce: `cargo test --release --test batch_real estimate_matches -- --ignored --nocapture`

### Length limit on the real engine (FR-4.12)

A one minute limit over a script roughly twice that long, two engines, voice
`af_heart`: **59.7 s written, limit 60.0 s**, in 19.6 s of wall time. The
mock-engine suite (`tests/limit.rs`) additionally holds the ceiling across
engines 60% longer and 30% shorter than the estimate, four limits, three
speeds and three gap settings, for per-line and single-file output.

Reproduce: `cargo test --release --test batch_real one_minute -- --ignored --nocapture`

### Engine sizing (`scripts/bench-sizing.sh`)

RTF of a 141.6 s render through the production batch path. Lower is faster.
Four-core layouts are the hybrid CPU pinned with `taskset`, which is not a
real four-core laptop; figures stay labelled with the machine.

| Layout | 1 engine, default | 1 engine, explicit | 2 engines, default | 2 engines, explicit | 3 x 4 |
|---|---|---|---|---|---|
| 4 E-cores (4-7) | 0.74 / 0.93 | 1.09 / 1.74 (x8) | **0.31 / 0.57** | 0.62 / 1.20 (x4) | |
| 2 P + 2 E (0,2,4,5) | 0.68 / 0.92 | 0.69 / 0.76 (x8) | **0.29 / 0.48** | 0.31 / 0.49 (x4) | |
| All 12 threads | 0.44 / 0.73 | 0.38 / 0.44 (x12) | 0.33 / 0.49 | **0.28 / 0.52** (x6) | 0.29 / 0.49 |

| Engines | Peak RSS |
|---|---|
| 1 | ~970 MB |
| 2 | ~1,780 MB |
| 3 | ~2,410 MB |

Conclusions that held in both passes:

- **Two engines beat one on every layout.**
- **On four cores, ONNX Runtime's default thread count beats an explicit one**,
  by up to 2x. Explicit counts only help when there are cores to divide.
- **On twelve threads, 2 x 6 matches or beats two engines at the default.** A
  third engine gains nothing measurable and costs ~630 MB.
- **Pass-to-pass spread reaches 1.8x** at identical settings. Other load on the
  machine moves render time more than any setting does.

`profile.rs` encodes this: two engines at 7 GB of RAM or more, runtime default
threads up to eight logical CPUs, cores split evenly above that. A "use all
cores" switch was planned and dropped: the data shows nothing for it to buy.

Spinning (`session.intra_op.allow_spinning`) was probed and made no difference.

### What a user can expect, 16 GB / 4 cores

| Speech | Wait, typical | Wait, busy desktop |
|---|---|---|
| 1 minute | ~20 s | ~35 s |
| 3 minutes | ~55 s | ~1 min 45 s |
| 5 minutes | ~1 min 30 s | ~3 min |

From RTF 0.29 to 0.57 above. The app starts from 0.55 and replaces it with
this machine's own measured speed after the first render of 15 s or more.

### Found along the way

- **The 4x timeout was too tight.** One healthy call on four E-cores ran at
  RTF 2.4 and was cut off. Now 10x a cheap upper bound, two minute floor.
- **`kokoro-en` compiles `src/transcription/en_ipa.c`**, derived from GPL-3.0
  espeak-ng, on every build. Nothing links it (no symbols in the release
  binary), and the patched copy no longer builds it. SRS R-14.
