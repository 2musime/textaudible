# Voice Licence Register

Satisfies **SRS NFR-5.5**: no voice ships in a release until its licence has
been retrieved, recorded here, and confirmed to permit commercial use.

This register exists because the Piper voice catalogue failed exactly this
check. ADR-0001 Gate 3 found `en_US-ryan-medium` and `en_US-hfc_female-medium`
to be CC BY-NC-SA 4.0 (non-commercial), and lessac-derived voices to inherit a
Blizzard corpus licence restricting use to research. The problem was structural,
not a matter of picking different files. Every voice added to TextAudible clears
this bar first.

## Provenance

| | |
|---|---|
| **Distribution repo** | [onnx-community/Kokoro-82M-v1.0-ONNX](https://huggingface.co/onnx-community/Kokoro-82M-v1.0-ONNX) |
| **Repo licence** | Apache-2.0 (verified via HF API, 18 Sep 2026) |
| **Base model** | [hexgrad/Kokoro-82M](https://huggingface.co/hexgrad/Kokoro-82M) |
| **Base licence** | Apache-2.0 (verified via HF API, 18 Sep 2026) |
| **Pinned at** | revision `main`; per-file SHA-256 in `scripts/models.sha256` |

Unlike the Piper catalogue, Kokoro voices are not separately licensed per
speaker. They are style vectors distributed under the model's own Apache-2.0
grant, so one licence covers the set. That is the property that made Kokoro
viable where Piper was not.

## Voices fetched for M0

Fetched for the spike. **Inclusion here is not a shipping decision** — the v1.0
shipping set is chosen after the Phase 0 quality comparison, and SRS open item 3
remains open.

| Voice file | Region | Licence | Commercial use | Status |
|---|---|---|---|---|
| `af_heart.bin` | US, female | Apache-2.0 | Permitted | M0 default |
| `af_bella.bin` | US, female | Apache-2.0 | Permitted | M0 comparison |
| `am_michael.bin` | US, male | Apache-2.0 | Permitted | M0 comparison |
| `am_adam.bin` | US, male | Apache-2.0 | Permitted | M0 comparison |
| `bf_emma.bin` | UK, female | Apache-2.0 | Permitted | M0 comparison |
| `bm_george.bin` | UK, male | Apache-2.0 | Permitted | M0 comparison |

The upstream repo carries 55 voice files spanning several languages. v1.0 is
US English only (SRS FR-5.3 is **W**), so the rest are deliberately not fetched.

## Attribution obligations

Carried into `THIRD_PARTY_LICENSES.md` and required in the shipped bundle:

- Apache-2.0 licence text and NOTICE for the model.
- Kokoro's training data includes CC BY sources — **Koniwa** and **SIWIS** —
  requiring attribution (SRS NFR-5.4).

## Recorded residual risk

Kokoro's training data includes synthetic audio from closed commercial TTS
providers whose terms may prohibit using outputs to train competing models.
Apache-2.0 is the model author's grant, not an indemnity against upstream
claims. Noted rather than resolved, per ADR-0001 §Compliance; there is no
practical alternative that avoids it.

---

_Engineering record, not legal advice. Confirm distribution terms with
qualified counsel before commercial release._
