"""Find out when each sound of a recorded text is spoken."""

import numpy as np
import pickle
from nn import Net
from feat import voice_mean
from phones import fine

E = pickle.load(open("espeak.pkl", "rb"))
D_, R_, P_, S_ = pickle.load(open("libri.pkl", "rb"))


def ctx(D, rms):
    m = voice_mean(D, rms)
    n = len(D)
    at = lambda d: np.clip(np.arange(n) + d, 0, n - 1)
    top = np.percentile(rms, 95)
    l = np.clip((rms - top) / 10, -6, 1)[:, None]
    return np.concatenate(
        [
            D[at(-3)] / 10,
            D / 10,
            D[at(3)] / 10,
            np.broadcast_to(m / 10, D.shape),
            l[at(-3)],
            l,
            l[at(3)],
        ],
        1,
    ).astype("f4")


XE = np.concatenate([ctx(D, r) for D, r, *_ in E])
YE = np.concatenate([y for _, _, y, _, _ in E])
XL = [ctx(D, r) for D, r in zip(D_, R_)]


def states(p):
    out = [("", 0, 1)]
    for w in p.split():
        for s in w.split("_"):
            for ph, c in fine(s):
                out.append((ph, c, 0))
        out.append(("", 0, 1))  # maybe a pause
    return out


SEQ = [states(p) for p in P_]


def viterbi(lp, seq):
    # chains of least lengths; pauses may be left out
    S = []
    first = []
    for i, (ph, c, opt) in enumerate(seq):
        first.append(len(S))
        S += [i] * (1 if opt else 3 if c in range(1, 6) else 2)
    n = len(S)
    S = np.array(S)
    cls = np.array([seq[i][1] for i in S])
    opt = np.array([seq[i][2] for i in S])
    T = len(lp)
    e = lp[:, cls]
    sc = np.full(n, -1e9)
    sc[0] = e[0, 0]
    if n > 1:
        sc[1] = e[0, 1]
    back = np.zeros((T, n), np.int8)
    skip = np.zeros(n, bool)
    skip[2:] = opt[1:-1] == 1
    for t in range(1, T):
        a = sc
        b = np.r_[-1e9, sc[:-1]]
        c = np.where(skip, np.r_[-1e9, -1e9, sc[:-2]], -1e9)
        M = np.stack([a, b, c])
        k = M.argmax(0)
        back[t] = k
        sc = M[k, np.arange(n)] + e[t]
    j = n - 1 if sc[n - 1] >= sc[n - 2] else n - 2
    path = np.zeros(T, int)
    for t in range(T - 1, -1, -1):
        path[t] = S[j]
        j -= int(back[t, j])
    return path, sc.max() / T


if __name__ == "__main__":
    net = Net(XE.shape[1], 64, 11)
    k = np.random.default_rng(0).permutation(len(YE))[:200000]
    net.train(XE[k], YE[k], 8)
    print("espeak acc", (net.fwd(XE[::7])[1].argmax(1) == YE[::7]).mean())
    for it in range(4):
        prior = (
            np.full(11, 1 / 11)
            if it == 0
            else np.bincount(np.concatenate(Y), minlength=11) / sum(map(len, Y))
        )
        Y = []
        PA = []
        tot = 0
        for X, s in zip(XL, SEQ):
            q = net.fwd(X)[1]
            lp = np.log(q + 0.003) - 0.6 * np.log(prior + 0.01)
            pa, sc = viterbi(lp, s)
            PA.append(pa)
            tot += sc
            Y.append(np.array([s[i][1] for i in pa]))
        Ya = np.concatenate(Y)
        Xa = np.concatenate(XL)
        print(
            "round",
            it,
            "score %.3f" % (tot / len(Y)),
            "agrees %.3f"
            % np.mean(np.concatenate([net.fwd(X)[1].argmax(1) for X in XL]) == Ya),
            np.bincount(Ya),
        )
        net = Net(XE.shape[1], 64, 11, it + 1)
        net.train(Xa, Ya, 7)
    pickle.dump((PA, SEQ), open("aligned.pkl", "wb"))
