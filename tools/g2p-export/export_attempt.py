import functools, torch, numpy as np
torch.load = functools.partial(torch.load, weights_only=False)
from Aquila_Resolve import G2p
m = G2p().infer.model.predictor.model; m.eval()

class Wrap(torch.nn.Module):
    def __init__(s, m): super().__init__(); s.m = m
    def forward(s, text, start_index):
        out, _ = s.m.generate({"text": text, "start_index": start_index}, max_len=20)
        return out

text = torch.randint(1, 40, (1, 12), dtype=torch.long)
start = torch.zeros(1, dtype=torch.long)

torch.onnx.export(
    Wrap(m), (text, start), "c.onnx", opset_version=17,
    input_names=["text", "start_index"], output_names=["phonemes"],
    dynamic_axes={"text": {1: "src_len"}, "phonemes": {1: "out_len"}},
    dynamo=False,
)
import onnxruntime as ort
s = ort.InferenceSession("c.onnx", providers=["CPUExecutionProvider"])
print("inputs :", [(i.name, i.shape) for i in s.get_inputs()])
print("outputs:", [(o.name, o.shape) for o in s.get_outputs()])

rng = np.random.default_rng(0); ok = bad = 0
for t in range(6):
    L = int(rng.integers(4, 16))
    tx = rng.integers(1, 40, size=(1, L)).astype(np.int64)
    st = np.zeros((1,), dtype=np.int64)
    with torch.no_grad():
        ref, _ = m.generate({"text": torch.from_numpy(tx), "start_index": torch.from_numpy(st)}, max_len=20)
    ref = ref.numpy()
    try:
        got = s.run(None, {"text": tx, "start_index": st})[0]
    except Exception as e:
        print(f"  trial {t}: len={L:2d} ORT ERROR {str(e)[:90]}"); bad += 1; continue
    same = ref.shape == got.shape and np.array_equal(ref, got)
    ok += same; bad += (not same)
    print(f"  trial {t}: len={L:2d} ref{list(ref.shape)}={ref.tolist()[0][:8]} onnx{list(got.shape)}={got.tolist()[0][:8]} {'OK' if same else 'MISMATCH'}")
print(f"\nagree {ok}/6, fail {bad}/6")
