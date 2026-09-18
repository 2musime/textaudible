# Textaudible

Offline text-to-speech for content creators. Turns written scripts into spoken
audio entirely on your own machine.

- **No per-character billing.** Unlimited generation at a flat cost.
- **Scripts never leave your machine.** Verifiable in the configuration, not
  merely promised: the application is granted no network permission at all.
- **Works offline.** On a plane, during a power cut, on bad hotel wifi.

## Scope

v1.0 is **text-to-speech only**, US English, Windows and Linux.

Not in v1.0: transcription, voice cloning, other languages, macOS.
Never: cloud synthesis, telemetry, user accounts.

## What it does not do

Textaudible does not compete on expressive range. The engine produces one
register — steady, professional narration. It does not do emotion on demand,
character voices, or dramatic delivery. Closing that gap needs a 350M+
parameter autoregressive model, which is not viable on CPU.

It competes on cost, privacy, offline operation, and control.

## Status

Pre-release. Phase 0 (M0 feasibility spike) complete; see
[`docs/benchmarks/M0-baseline.md`](docs/benchmarks/M0-baseline.md) for measured
performance and the gate decision.

## Documentation

| Document | Purpose |
|---|---|
| [`docs/SRS.md`](docs/SRS.md) | Requirements baseline |
| [`docs/ADR-0001-synthesis-engine.md`](docs/ADR-0001-synthesis-engine.md) | Engine selection and licence analysis |
| [`docs/BUILD_PROMPT.md`](docs/BUILD_PROMPT.md) | Build brief and constraints |
| [`docs/benchmarks/M0-baseline.md`](docs/benchmarks/M0-baseline.md) | Measured baseline |
| [`docs/licences/voices.md`](docs/licences/voices.md) | Voice licence register |

## Building

```sh
scripts/fetch-models.sh     # weights, SHA-256 verified; never committed
cargo build --release
```

Licence: proprietary. See [`LICENSE.md`](LICENSE.md).
