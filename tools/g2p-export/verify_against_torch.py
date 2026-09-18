import functools, torch, numpy as np
torch.load = functools.partial(torch.load, weights_only=False)
from Aquila_Resolve import G2p
import onnxruntime as ort

g = G2p(); m = g.infer.model.predictor.model; m.eval()
sess = ort.InferenceSession("a.onnx", providers=["CPUExecutionProvider"])
print("ONNX inputs :", [(i.name, i.shape) for i in sess.get_inputs()])
print("ONNX outputs:", [(o.name, o.shape) for o in sess.get_outputs()])

rng = np.random.default_rng(0)
vocab = 40  # conservative: stay inside the text-symbol range
mismatch = agree = 0
for trial in range(8):
    L = int(rng.integers(4, 12))
    text = rng.integers(1, vocab, size=(1, L)).astype(np.int64)
    start = np.zeros((1,), dtype=np.int64)

    with torch.no_grad():
        ref, _ = m.generate({"text": torch.from_numpy(text),
                             "start_index": torch.from_numpy(start)}, max_len=20)
    ref = ref.numpy()
    got = sess.run(None, {"text": text, "start_index": start})[0]

    same = ref.shape == got.shape and np.array_equal(ref, got)
    agree += same; mismatch += (not same)
    print(f"  trial {trial}: len={L:2d} ref={ref.tolist()} onnx={got.tolist()} {'OK' if same else 'MISMATCH'}")

print(f"\nagree {agree}/8, mismatch {mismatch}/8")
