"""Sentences by the Japanese voice of Open JTalk, aligned like recordings."""

import numpy as np
import pickle
import pyopenjtalk
from feat import frames
from align import ctx, viterbi, Net, XE, YE, XL

S = """朝ごはんはパンと牛乳でした。|新しい靴を買ってもらった。|電車が遅れているようです。|友達と映画を見に行く約束をした。|窓を開けると涼しい風が入ってきた。|彼女は歌がとても上手です。|明日の会議は午後三時からです。|猫が屋根の上で寝ている。|この本は面白くて一気に読んでしまった。|冬になると雪がたくさん積もります。|駅前に大きなビルが建った。|先生、質問があります。|お腹が空いたので何か食べよう。|夏休みは祖母の家で過ごした。|赤いりんごと青いりんごがあります。|静かな湖のほとりを歩く。|パソコンが急に動かなくなった。|もう一度言ってください。|誕生日おめでとう。|えええ、本当ですか。|うわあ、すごいね。|おはよう。いい朝だね。|魚を焼く匂いがする。|月が雲に隠れて見えない。|地図を見ながら知らない町を歩いた。|子供たちは公園で遊んでいる。|鉛筆を削って絵を描く。|遠くから太鼓の音が聞こえる。|兄は医者で姉は教師です。|温かいお茶をどうぞ。|雷が鳴って犬が吠えた。|机の上に手紙が置いてある。|橋を渡ると古い寺がある。|世界で一番高い山はどこですか。|急いで走ったけれど間に合わなかった。|ねえ、聞いて聞いて。|うん、わかった。|いいえ、違います。|おおきいおうちだなあ。|笑い声が廊下まで響いた。""".split(
    "|"
)
rng = np.random.default_rng(4)


def c_of(p):
    if p in "aiueo":
        return " aiueo".index(p)
    if p in ("pau", "cl", "sil"):
        return 0
    if p in "AIUEO":
        return 9
    if p in ("m", "n", "N", "my", "ny"):
        return 7
    if p in ("r", "w", "y", "ry"):
        return 8
    if p[0] in "ptk" and p not in ("ts",):
        return 0
    if p[0] in "sfhc" or p == "ts":
        return 9
    return 10


def seq(t):
    out = [("", 0, 1)]
    for p in pyopenjtalk.g2p(t).split():
        ph = {"N": "ŋ", "cl": "t", "pau": ""}.get(p, p[0])
        out.append((ph, c_of(p), 1 if p == "pau" else 0))
    return out + [("", 0, 1)]


def main():
    items = []
    net = Net(XE.shape[1], 64, 11, 7)
    PA, SEQ = pickle.load(open("aligned.pkl", "rb"))
    YL = np.concatenate([np.array([s[i][1] for i in p]) for p, s in zip(PA, SEQ)])
    k = rng.permutation(len(YE))[:150000]
    net.train(
        np.concatenate([np.concatenate(XL), XE[k]]), np.concatenate([YL, YE[k]]), 7
    )
    for rnd in range(3):
        if rnd == 0:
            for t in S:
                for _ in range(4):
                    x, r = pyopenjtalk.tts(
                        t,
                        half_tone=float(rng.uniform(-7, 6)),
                        speed=float(rng.uniform(0.8, 1.3)),
                    )
                    x = np.asarray(x, float)
                    x *= 10 ** (rng.uniform(-24, -14) / 20) / np.sqrt((x**2).mean())
                    x += rng.normal(0, 10 ** (rng.uniform(-75, -55) / 20), len(x))
                    D, rms = frames(x, r)
                    items.append((D.astype("f4"), rms.astype("f4"), seq(t)))
        Y = []
        PJ = []
        sc = 0
        X = [ctx(D, r) for D, r, _ in items]
        for x, (D, r, s) in zip(X, items):
            pa, v = viterbi(np.log(net.fwd(x)[1] + 0.003), s)
            PJ.append(pa)
            Y.append(np.array([s[i][1] for i in pa]))
            sc += v
        Y = np.concatenate(Y)
        print(
            rnd,
            sc / len(items),
            np.mean(np.concatenate([net.fwd(x)[1].argmax(1) for x in X]) == Y),
            np.bincount(Y),
        )
        net = Net(XE.shape[1], 64, 11, 8 + rnd)
        net.train(np.concatenate(X), Y, 12)
    pickle.dump(
        ([i[0] for i in items], [i[1] for i in items], PJ, [i[2] for i in items]),
        open("jtalk.pkl", "wb"),
    )


main()
