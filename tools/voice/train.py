"""Train the network and count how often it is right on voices it has not heard."""

import numpy as np
import pickle
import sys
from nn import Net
from feat import voice_mean, GATE, frames
import synth

HID = int(sys.argv[1])
CTX = [int(v) for v in sys.argv[2].split(",")]
E = pickle.load(open("espeak.pkl", "rb"))
D_, R_, P_, S_ = pickle.load(open("libri.pkl", "rb"))
PA, SEQ = pickle.load(open("aligned.pkl", "rb"))
CLOSED = set("ptkmbfvsʃhθçxfqʔ")


def inp(D, rms, m=None):
    m = voice_mean(D, rms) if m is None else m
    n = len(D)
    at = lambda d: np.clip(np.arange(n) + d, 0, n - 1)
    return (
        np.concatenate(
            [D[at(d)] for d in CTX] + [np.broadcast_to(m, D.shape)], 1
        ).astype("f4")
        / 10
    )


def mark(y, ph, c, a, b):
    n = b - a
    if 1 <= c <= 5:
        lo, hi = (0.2, 0.85) if n > 4 else (0, 1)
    elif c == 0 or ph in CLOSED:
        c = 0
        lo, hi = (0.2, 0.8) if ph else (0.1, 0.9)
    else:
        return
    y[a + int(np.floor(n * lo)) : a + int(np.ceil(n * hi))] = c


def lab_e(D, rms, seq):
    y = np.full(len(D), -1)
    for ph, c, a, b in seq:
        mark(y, ph, c, a, min(b, len(y)))
    y[(y > 0) & (rms < GATE)] = -1
    return y


def lab_l(D, rms, pa, seq):
    y = np.full(len(D), -1)
    e = np.r_[0, np.flatnonzero(np.diff(pa)) + 1, len(pa)]
    for a, b in zip(e, e[1:]):
        ph, c, _ = seq[pa[a]]
        mark(y, ph, c, a, b)
    y[(y > 0) & (rms < GATE)] = -1
    return y


if __name__ == "__main__":
    held = sorted(set(S_))[::4]
    tr = []
    te = []
    ev = []
    r = np.random.default_rng(8)

    def thin(y, rms):  # pauses are easy
        return (y >= 0) & ~((y == 0) & (rms < GATE) & (r.random(len(y)) < 0.9))

    for D, rms, y, seq, h in E:
        y = lab_e(D, rms, seq)
        k = thin(y, rms)
        (ev if h else tr).append((inp(D, rms)[k], y[k], np.full(k.sum(), 0.5, "f4")))
    for D, rms, pa, seq, s in zip(D_, R_, PA, SEQ, S_):
        for g in ([0] if s in held else [0, 1]):
            if g:  # another microphone
                eq = np.interp(np.arange(20), [0, 5, 10, 15, 19], r.normal(0, 2.5, 5))
                D = D + eq - eq.mean()
            y = lab_l(D, rms, pa, seq)
            k = thin(y, rms)
            (te if s in held else tr).append(
                (inp(D, rms)[k], y[k], np.full(k.sum(), 1, "f4"))
            )
    for D, rms, pa, seq in zip(*pickle.load(open("jtalk.pkl", "rb"))):
        y = lab_l(D, rms, pa, seq)
        k = thin(y, rms)
        tr.append((inp(D, rms)[k], y[k], np.full(k.sum(), 1, "f4")))

    def rows(seed, n):
        rg = np.random.default_rng(seed)
        out = []
        for _ in range(n):
            scale = np.exp(rg.uniform(np.log(0.92), np.log(1.42)))
            f0 = np.clip(110 * scale**3.2 * np.exp(rg.normal(0, 0.25)), 75, 520)
            k = rg.choice([1, 2, 5, 6], p=[0.35, 0.2, 0.2, 0.25])
            cs = rg.permutation([1, 2, 3, 4, 5])[:k] if k < 6 else rg.integers(1, 6, 6)
            x = [synth.vowel(rg, c, rg.uniform(0.12, 0.3), scale, f0) for c in cs]
            L = [len(v) for v in x]
            x = np.concatenate(x) * 10 ** (rg.uniform(-30, -8) / 20)
            x += rg.normal(0, 10 ** (rg.uniform(-80, -50) / 20), len(x))
            D, rms = frames(x, 16000)
            y = np.full(len(D), -1)
            a = 0
            for c, l in zip(cs, L):
                y[int(a / 160) + 3 : int((a + l) / 160) - 3] = c
                a += l
            k = y > 0
            out.append((inp(D, rms)[k], y[k], np.full(k.sum(), 0.5, "f4")))
        for _ in range(n // 6):
            m = 4000
            x = rg.normal(0, 1, m)
            f = np.fft.rfftfreq(m, 1 / 16000)
            c = rg.uniform(0, 7000)
            w = rg.uniform(800, 9000)
            x = np.fft.irfft(np.fft.rfft(x) * np.exp(-(((f - c) / w) ** 2) * 4), m)
            x /= np.sqrt((x**2).mean())
            x *= 10 ** (rg.uniform(-35, -8) / 20)
            D, rms = frames(x, 16000)
            out.append(
                (
                    inp(D, rms)[3:-3],
                    np.zeros(len(D) - 6, int),
                    np.full(len(D) - 6, 0.5, "f4"),
                )
            )
        return out

    tr += rows(1, 1500)
    own_ = rows(2, 250)
    cat = lambda l, i: np.concatenate([v[i] for v in l])
    X, Y, W = cat(tr, 0), cat(tr, 1), cat(tr, 2)
    print(X.shape, np.bincount(Y))
    net = Net(X.shape[1], HID, 6, 1)
    net.train(X, Y, 24, w=W, noise=0.12)
    for n, s in (
        ("recorded, new speakers", te),
        ("synthetic, new voices", ev),
        ("own vowels", own_),
    ):
        x, y = cat(s, 0), cat(s, 1)
        q = net.fwd(x)[1].argmax(1)
        C = np.zeros((6, 6), int)
        np.add.at(C, (y, q), 1)
        print(
            n,
            "all %.3f vowels %.3f" % ((q == y).mean(), (q == y)[y > 0].mean()),
            " ".join("%.2f" % (C[i, i] / max(1, C[i].sum())) for i in range(6)),
        )
        if n[0] == "r":
            print(C)
    np.savez(
        "net.npz", W1=net.P[0], b1=net.P[1], W2=net.P[2], b2=net.P[3], ctx=np.array(CTX)
    )
