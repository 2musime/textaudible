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

Pre-release. Phase 4 in progress: length limits of 1, 3 or 5 minutes, an
estimate of speech and waiting time before rendering, single-file export, and
an engine pool sized to the machine. Measurements are in
[`docs/benchmarks/M0-baseline.md`](docs/benchmarks/M0-baseline.md).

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
scripts/fetch-models.sh        # weights, SHA-256 verified; never committed
scripts/fetch-onnxruntime.sh   # CPU-only ONNX Runtime, SHA-256 verified
scripts/fetch-kokoro-en.sh     # kokoro-en, verified and patched (SRS R-13)
npm install
npm run tauri build            # embeds the frontend; plain cargo does not
```

Licence: proprietary. See [`LICENSE.md`](LICENSE.md).
