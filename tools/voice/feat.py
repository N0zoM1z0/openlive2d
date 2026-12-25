"""What the network hears; the same as in crates/play/src/speech.rs."""

import numpy as np

BANDS = 20
LO, HI = 100.0, 5500.0
HOP = 0.01
WIN = 0.03
mel = lambda f: 1127 * np.log(1 + f / 700)
inv = lambda m: 700 * (np.exp(m / 1127) - 1)
_c = {}


def bands(rate):
    if rate not in _c:
        n = int(round(WIN * rate))
        size = 1
        while size < n:
            size *= 2
        f = np.arange(size // 2 + 1) * rate / size
        c = inv(np.linspace(mel(LO), mel(HI), BANDS + 2))
        W = []
        for i in range(1, BANDS + 1):
            l = min(c[i - 1], c[i] - 150)
            r = max(c[i + 1], c[i] + 150)
            w = np.maximum(0, np.minimum((f - l) / (c[i] - l), (r - f) / (r - c[i])))
            W.append(w / w.sum())
        _c[rate] = (n, size, np.hanning(n + 2)[1:-1], np.array(W))
    return _c[rate]


def frames(x, rate):
    """Per 10 ms: 20 band levels in dB around their mean, and the level in dB."""
    n, size, win, W = bands(rate)
    hop = HOP * rate
    count = int(np.ceil(len(x) / hop - 1e-9))
    pad = n
    y = np.concatenate([np.zeros(pad), x, np.zeros(pad + int(hop) + 1)])
    at = np.floor((np.arange(count) + 0.5) * hop - n / 2 + pad).astype(int)
    F = np.lib.stride_tricks.sliding_window_view(y, n)[at]
    rms = 10 * np.log10((F**2).mean(1) + 1e-12)
    P = np.abs(np.fft.rfft(F * win, size, axis=1)) ** 2
    B = P @ W.T
    B = B + 1e-5 * B.max(1, keepdims=True) + 1e-14
    D = 10 * np.log10(B)
    return D - D.mean(1, keepdims=True), rms


GATE = -40.5


def voice_mean(D, rms):
    top = rms.max()
    k = (rms > max(GATE, top - 20)) & (D[:, :10].mean(1) > D[:, 10:].mean(1))
    return D[k].mean(0) if k.any() else np.zeros(D.shape[1])
