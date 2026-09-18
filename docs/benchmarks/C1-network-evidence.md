# C1 Network Evidence — Zero Network, Verified

| | |
|---|---|
| **Document ID** | TA-EV-C1 |
| **Date** | 18 September 2026 |
| **Status** | Pass |
| **Satisfies** | SRS NFR-3.1, NFR-3.2, NFR-3.7; constraint C1 |
| **Reproduce** | `./scripts/verify-offline.sh` |

C1 is the claim the product is sold on. This document is the evidence, not an
assurance. Every result below was produced by a command in this repository that
anyone can re-run.

---

## Why not a packet capture

SRS NFR-3.1 was written expecting `tcpdump`. A capture proves only that nothing
left during the window you watched. It cannot distinguish an application that
never reaches for the network from one that reached at a moment you were not
looking, or that would reach on a code path you did not exercise.

**The method used here is stronger.** The application is run inside an empty
network namespace: one interface, `lo`, and that one down. There is no route to
anywhere. Anything that depended on the network would fail loudly rather than
succeed unobserved.

The namespace is created with `unshare -rn`, which needs no root, so a sceptical
user can repeat this without trusting us with a privileged command.

---

## Results, 18 September 2026

Machine: Intel Core i7-1255U, 15 GiB, Fedora 44, kernel 7.2.5. Build: release.

### 1. Control — the namespace really does isolate

Establishing this first, because if the namespace leaked, everything after it
would prove nothing.

```
$ unshare -rn --map-user=1000 bash -c 'exec 3<>/dev/tcp/1.1.1.1/443'
bash: connect: Network is unreachable

$ exec 3<>/dev/tcp/1.1.1.1/443        # same command, outside the namespace
exit 0
```

Interfaces visible to the application:

```
lo               DOWN
```

### 2. Synthesis, headless — 94 tests, all passing with no network

The whole suite runs inside the namespace. It includes the paths that matter:

| Test binary | What it exercises |
|---|---|
| `real_engine.rs` | Loads the 325 MB fp32 model, synthesises, checks output is audible and deterministic |
| `batch_real.rs` | Renders a multi-line script through the worker pool |
| `lexicon_e2e.rs` | User pronunciation dictionary end to end |
| `normalization_e2e.rs` | Text normalisation end to end |
| `gauntlet_regression.rs` | The creator-vocabulary corpus |

```
running 3 tests
test unknown_voice_is_rejected_before_synthesis ... ok
test real_engine_produces_audible_speech ... ok
test output_is_deterministic ... ok
```

**94 passed, 0 failed.** No test is skipped or degraded for lack of a network.

### 3. The application itself, WebView included

The release binary launches inside the namespace and is still running after
20 seconds. A frontend reaching for a remote font, script or analytics endpoint
would stall or error here; NFR-3.6 (system fonts only, no webfonts) is what
makes this pass.

### 4. Static verification — readable, not inferred

C1 requires that a user can verify this by reading configuration rather than
trusting behaviour. `src-tauri/capabilities/default.json` grants:

```json
"permissions": [
  "core:default",
  "core:window:allow-start-dragging",
  "dialog:allow-open"
]
```

No `http:`, no `shell:`, no `upload:`. Tauri v2 denies a capability that is not
granted, so the permission cannot be exercised regardless of what the Rust or
JavaScript attempts. The assertion is control-tested: a manifest containing
`"http:default"` makes the check fail.

---

## Limits of this evidence

Stated plainly, because evidence with unstated limits is worse than none.

1. **Name resolution still answers inside the namespace.** `getent hosts` returns
   addresses, because `nss-resolve` reaches `systemd-resolved` over a unix
   socket, and a network namespace does not cut unix sockets. No IP packet from
   the application can leave, so no data can be sent this way, but a
   hypothetical exfiltration encoded into DNS *queries* to the local resolver
   would not be caught by this method. Nothing in the dependency tree performs
   name resolution; that is asserted separately by the no-network-crate check in
   `scripts/check.sh`.
2. **Linux only.** The same property is not verified on Windows, which has no
   equivalent unprivileged primitive. Windows is unbuilt and unmeasured
   (SRS A-5, risk R-11).
3. **This tests the shipped code paths**, not every possible future one. It is
   re-run per milestone, not once.
4. **Model weights are fetched over the network**, by `scripts/fetch-models.sh`,
   before the application ever runs, and verified against
   `scripts/models.sha256`. C1 governs the application, not the build. This is
   recorded in SRS C-3 as build-time procurement.

---

## Related build-time findings

Neither affects the results above, which concern the built application. Both
concern the build, and both were found while writing this document.

### D-7 is closed. The premise was wrong.

The Phase 0 plan recorded that `ort`'s `download-binaries` feature fetches
prebuilt ONNX Runtime from a CDN "with no SHA pinning". **It does pin.**
`ort-sys` ships `build/download/dist.tsv`, a table of target, feature set, URL
and SHA-256, and `build/main.rs` aborts the build on mismatch:

```
if calculated_hash[..] != download::hex_str_to_bytes(dist.hash) {
    ⚠️ The hash of the file downloaded from `{}` does not match the expected hash. ⚠️
```

The chain holds: `Cargo.lock` pins `ort-sys`'s own checksum, `dist.tsv` lives
inside that crate, and `dist.tsv` pins the ONNX Runtime archive. A compromised
CDN cannot substitute a different binary. What remains is an availability risk,
not an integrity one: `ort-sys` documents CDN 404 and 410 responses for
unsupported versions.

### A CUDA and TensorRT ONNX Runtime is being linked

`kokoro-en` v0.1.5 declares `ort` with `features = ["coreml", "cuda",
"directml", "lax-feature-matching"]`, **not behind any cargo feature**, so
`--no-default-features` does not remove them. The build log shows the result:

```
[ort-sys] [DEBUG] looking for prebuilt binaries matching feature set: coreml, cuda13, directml
[ort-sys] [DEBUG] falling back to dist with features 'cuda13, nvrtx, tensorrt' due to lax-feature-matching
```

The application therefore statically links a 110 MB CUDA/TensorRT-enabled
ONNX Runtime rather than the CPU-only build it needs, and four NVIDIA provider
shared objects are symlinked into `target/release`.

**The deb and rpm do not contain them** — verified with `dpkg-deb -c` and
`rpm -qlp`. Nothing non-permissive has shipped. But it is a C2 exposure sitting
one bundler-configuration change away, and it is tracked as its own Phase 3
item.
