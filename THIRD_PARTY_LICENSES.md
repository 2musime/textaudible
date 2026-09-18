# Third-Party Licences

TextAudible bundles third-party components. This file lists each one, its
licence, and its source, satisfying SRS **NFR-5.3**.

> **Status: scaffold.** This file is populated during Phase 0 (M0) as the
> dependency tree stabilises, and regenerated on every dependency change.
> It must be complete and accurate before any release build ships.

## How this file is regenerated

```sh
cargo deny check licenses    # fails the build on any non-permissive licence
cargo about generate about.hbs > THIRD_PARTY_LICENSES.md
```

The `cargo deny` gate in CI is authoritative: it fails the build if a GPL,
LGPL, AGPL, CC-BY-NC, or OpenRAIL component enters the tree, whether directly
or transitively, or through a default cargo feature. See `deny.toml`.

## Licence policy

Permitted: MIT, Apache-2.0, BSD-2-Clause, BSD-3-Clause, ISC, Unicode-3.0, Zlib,
and equivalently permissive terms.

Prohibited without exception (SRS C-1): GPL, LGPL, AGPL, CC-BY-NC, OpenRAIL.
A copyleft dependency makes the product unsellable and cannot be undone after
distribution.

---

## Rust crates

_Populated by `cargo about`. Not yet generated._

---

## Models and data

| Component | Licence | Source | Obligation |
|---|---|---|---|
| Kokoro-82M ONNX | Apache-2.0 | https://huggingface.co/hexgrad/Kokoro-82M | Licence text + NOTICE |
| CMUdict | Unrestricted | https://github.com/cmusphinx/cmudict | Acknowledge origin |
| Aquila-Resolve | Apache-2.0 | https://github.com/ionite34/Aquila-Resolve | Licence text + NOTICE |

### Attribution required (SRS NFR-5.4)

Kokoro-82M's training data includes CC BY licensed sources requiring
attribution, specifically **Koniwa** and **SIWIS**. CMUdict requests
acknowledgement of its origin. Per-voice licence provenance is recorded
separately in `docs/licences/voices.md`; **no voice ships until its entry
there is complete and confirmed to permit commercial use** (SRS NFR-5.5).

### Recorded residual risk

Kokoro's training data includes synthetic audio from closed commercial TTS
providers, whose terms may prohibit using outputs to train competing models.
Apache-2.0 is the model author's grant, not an indemnity against upstream
claims. Noted rather than resolved; see ADR-0001 §Compliance.

---

_This file is an engineering record, not legal advice. Distribution terms
should be confirmed by qualified counsel before commercial release._
