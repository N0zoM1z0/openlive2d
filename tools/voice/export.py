"""Write the network as crates/play/src/speech.txt."""

import numpy as np

N = np.load("net.npz")
Q = lambda a: np.round(a * 1000).astype(int)
out = [
    "# A small network that hears vowels: 80 inputs (levels of 20 bands 40 ms before,",
    "# at and 40 ms after a moment, and their mean over the voice, all in 10 dB), 32 tanh",
    "# units, 6 outputs (silence, a, i, u, e, o). Thousandths. Trained by ourselves on",
    "# synthetic voices and LibriSpeech (CC BY 4.0), see tools/voice.",
]
W1, b1, W2, b2 = [Q(N[k]) for k in ("W1", "b1", "W2", "b2")]
for u in range(W1.shape[1]):
    out.append(" ".join(map(str, [b1[u], *W1[:, u]])))
for o in range(6):
    out.append(" ".join(map(str, [b2[o], *W2[:, o]])))
open("speech.txt", "w").write("\n".join(out) + "\n")
