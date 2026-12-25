"""Rows of vowels in Japanese sentences that are not in the training."""

import numpy as np
import pyopenjtalk
from feat import frames, voice_mean, GATE

N = np.load("net.npz")


def probs(x, r):
    D, rms = frames(x, r)
    n = len(D)
    m = voice_mean(D, rms)
    I = (
        np.concatenate(
            [D[np.clip(np.arange(n) + d, 0, n - 1)] for d in N["ctx"]]
            + [np.broadcast_to(m, D.shape)],
            1,
        )
        / 10
    )
    z = np.tanh(I @ N["W1"] + N["b1"]) @ N["W2"] + N["b2"]
    z -= z.max(1, keepdims=True)
    q = np.exp(z)
    q /= q.sum(1, keepdims=True)
    q[rms <= GATE] = [1, 0, 0, 0, 0, 0]
    return q


def smooth(q, k=2):
    p = np.pad(q, ((k, k), (0, 0)), "edge")
    w = np.array([1, 2, 3, 2, 1.0]) if k == 2 else np.ones(2 * k + 1)
    return sum(p[i : len(q) + i] * w[i] for i in range(2 * k + 1)) / w.sum()


T = [
    "あいうえお。",
    "さくらがさいた。とてもきれいですね。",
    "今日はいい天気なので、散歩に行きましょう。",
    "私の名前はまだない。",
    "家の上に青い鳥がいる。",
    "こんにちは、お元気ですか。",
    "海へ泳ぎに行く。駅まで歩いて行こう。",
    "昔々、あるところに、おじいさんとおばあさんが住んでいました。",
    "ありがとうございます。",
    "アニメのキャラクターが喋っています。",
    "雨が降っても、風が吹いても、あの人は毎日ここに来る。",
]


def edit(a, b):
    d = np.zeros((len(a) + 1, len(b) + 1), int)
    d[:, 0] = range(len(a) + 1)
    d[0] = range(len(b) + 1)
    for i in range(1, len(a) + 1):
        for j in range(1, len(b) + 1):
            d[i, j] = min(
                d[i - 1, j] + 1,
                d[i, j - 1] + 1,
                d[i - 1, j - 1] + (a[i - 1] != b[j - 1]),
            )
    return d[-1, -1]


if __name__ == "__main__":
    e = n = 0
    C = np.zeros((6, 6), int)
    for t in T:
        for sh in (0, 4, -5):
            x, r = pyopenjtalk.tts(t, half_tone=sh)
            x = np.asarray(x, float) / 32768
            x *= 0.12 / np.sqrt((x**2).mean())
            q = smooth(probs(x, r))
            c = q.argmax(1)
            want = [
                " aiueo".index(p) for p in pyopenjtalk.g2p(t).split() if p in "aiueo"
            ]
            w = [v for i, v in enumerate(want) if i == 0 or want[i - 1] != v]
            run = []
            for v in c:
                if run and run[-1][0] == v:
                    run[-1][1] += 1
                else:
                    run.append([v, 1])
            got = [v for v, l in run if v > 0 and l >= 3]
            got = [v for i, v in enumerate(got) if i == 0 or got[i - 1] != v]
            e += edit(w, got)
            n += len(w)
            if sh == 0:
                print(
                    t[:14],
                    "".join("_aiueo"[v] for v in w),
                    "|",
                    "".join("_aiueo"[v] for v in got),
                )
    print("errors", e, "of", n)
    for v, k in zip("あいうえお", range(1, 6)):
        x, r = pyopenjtalk.tts(v + "ーーー")
        x = np.asarray(x, float) / 32768
        x *= 0.12 / np.sqrt((x**2).mean())
        q = smooth(probs(x, r))
        s = q[len(q) // 4 : -len(q) // 4].mean(0)
        print(v, np.round(s, 2))
