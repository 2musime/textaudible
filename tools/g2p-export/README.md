# Aquila-Resolve ONNX export — attempt and outcome

**Outcome: does not export usably. SRS assumption A-2 fails; take the R-2
fallback.** Neural G2P is deferred to v1.1. This directory preserves the
attempt so the conclusion is reproducible and does not have to be rediscovered.

## Result

| Step | Result |
|---|---|
| Install on Fedora 44 with the pinned `torch>=1.11,<1.13` | **fails** — `libtorch_cpu.so: cannot enable executable stack` |
| Install with `--no-deps` + `torch 2.14.0+cpu` | works; the upstream pin is conservative |
| Load checkpoint under torch ≥2.6 | needs `weights_only=False` (checkpoint predates the default flip) |
| `torch.onnx.export`, dynamo exporter | fails — no traceable `forward` |
| `torch.onnx.export`, legacy TorchScript exporter | **exports**, 85 MB |
| `torch.jit.script` then export | fails — `aten::format` unsupported at opset 17 |
| Numerical agreement with the PyTorch reference | **0 / 6 inputs** |

## Why the export is unusable

`AutoregressiveTransformer` implements no `forward` at all — only
`generate(batch, max_len)`, a Python decode loop decorated `@torch.jit.export`
for TorchScript.

The legacy exporter produces a file, which is the trap: it loads in ONNX
Runtime and looks healthy. But tracing bakes the traced sequence length into
the encoder's self-attention reshapes, so any other input length fails:

```
Reshape node '/encoder/layers.0/self_attn/Reshape_4'
  Input shape:{14,1,512}, requested shape:{12,4,128}
```

Adding `dynamic_axes` makes the *input* dynamic but does not fix the baked
reshapes, and the output stays pinned to the traced length. Every test input
whose length differed from the trace failed. An export that loads but is wrong
is more dangerous than one that fails outright, which is why the verification
step compares against the PyTorch reference rather than just checking the file
loads.

## What making it work would cost

Rewriting the model's attention to be shape-generic, exporting encoder and a
single decoder step as separate graphs, and reimplementing autoregressive
decoding in Rust — effectively forking an unmaintained 2022 package. Out of
scope for v1.0.

## Fallback (SRS A-2 / R-2)

User lexicon → CMUdict → letter-to-sound rules. A degraded feature, not a
blocked release. Note that `kokoro-en` already bundles `cmudict-fast` and
Misaki's tiers, so the fallback starts from a working base rather than nothing.

## Reproducing

```sh
uv python install 3.10
uv venv --python 3.10 .venv
uv pip install --python .venv/bin/python --no-deps "Aquila-Resolve==0.1.4"
uv pip install --python .venv/bin/python "torch>=2.0" --index-url https://download.pytorch.org/whl/cpu
uv pip install --python .venv/bin/python onnx onnxscript onnxruntime nltk tqdm inflect pywordsegment
.venv/bin/python -c "import nltk; nltk.download('averaged_perceptron_tagger_eng')"
.venv/bin/python export_attempt.py        # exports, then fails verification
```

Build-time tooling only. Nothing here ships, and the application keeps no
Python dependency.
