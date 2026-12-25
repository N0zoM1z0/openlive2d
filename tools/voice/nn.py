"""A network with one hidden layer, trained with Adam."""

import numpy as np


class Net:
    def __init__(s, n, h, o, seed=0):
        r = np.random.default_rng(seed)
        s.r = r
        s.P = [
            r.normal(0, 1 / np.sqrt(n), (n, h)),
            np.zeros(h),
            r.normal(0, 0.3 / np.sqrt(h), (h, o)),
            np.zeros(o),
        ]
        s.P = [p.astype("f4") for p in s.P]

    def fwd(s, X):
        h = np.tanh(X @ s.P[0] + s.P[1])
        z = h @ s.P[2] + s.P[3]
        z = z - z.max(1, keepdims=True)
        e = np.exp(z)
        return h, e / e.sum(1, keepdims=True)

    def train(
        s, X, Y, epochs, lr0=0.004, B=512, noise=0.1, w=None, smooth=0.05, l2=2e-5
    ):
        o = s.P[2].shape[1]
        cw = (
            np.sqrt(len(Y) / o / np.maximum(1, np.bincount(Y, minlength=o)))
            .astype("f4")
            .clip(0, 4)
        )
        w = cw[Y] if w is None else cw[Y] * w
        m = [np.zeros_like(p) for p in s.P]
        v = [np.zeros_like(p) for p in s.P]
        t = 0
        n = X.shape[1]
        for ep in range(epochs):
            p = s.r.permutation(len(Y))
            lr = lr0 * 0.5 * (1 + np.cos(np.pi * ep / epochs)) + 1e-5
            for i in range(0, len(p) - B // 2, B):
                k = p[i : i + B]
                x = X[k] + s.r.normal(0, noise, (len(k), n)).astype("f4")
                h, q = s.fwd(x)
                g = q - smooth / o
                g[np.arange(len(k)), Y[k]] -= 1 - smooth
                g *= w[k][:, None] / len(k)
                gh = (g @ s.P[2].T) * (1 - h * h)
                G = [x.T @ gh + l2 * s.P[0], gh.sum(0), h.T @ g + l2 * s.P[2], g.sum(0)]
                t += 1
                for j in range(4):
                    m[j] = 0.9 * m[j] + 0.1 * G[j]
                    v[j] = 0.999 * v[j] + 0.001 * G[j] ** 2
                    s.P[j] -= (
                        lr
                        * (m[j] / (1 - 0.9**t))
                        / (np.sqrt(v[j] / (1 - 0.999**t)) + 1e-8)
                    ).astype("f4")
