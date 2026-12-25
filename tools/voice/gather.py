"""Sentences in many languages by the voices of espeak-ng, with the times of their sounds."""

import pickle
import numpy as np
from espeak import say, rate
from feat import frames

rng = np.random.default_rng(1)
T = {
    "ja": [
        "あいうえお。",
        "さくらがさいた。とてもきれいですね。",
        "きょうはいいてんきなので、さんぽにいきましょう。",
        "わたしのなまえはまだない。どこでうまれたかとんとけんとうがつかぬ。",
        "いえのうえにあおいとりがいる。",
        "こんにちは、おげんきですか。",
        "うみへおよぎにいく。えきまであるいていこう。",
        "むかしむかし、あるところに、おじいさんとおばあさんがすんでいました。",
    ],
    "es": [
        "La casa es muy bonita y tiene un jardín grande.",
        "Me gusta el chocolate, pero no como mucho.",
        "Uno, dos, tres, cuatro, cinco, seis, siete.",
        "El perro corre por la calle oscura.",
        "Mi hermana estudia música en la universidad.",
    ],
    "it": [
        "Buongiorno, come stai oggi?",
        "La luna illumina il mare tranquillo.",
        "Vorrei un gelato alla fragola, per favore.",
        "Il gatto dorme sul divano rosso.",
    ],
    "de": [
        "Guten Morgen, wie geht es dir?",
        "Der Hund läuft über die grüne Wiese.",
        "Ich trinke gern Tee mit Zitrone und Honig.",
        "Das Buch liegt auf dem Tisch.",
    ],
    "en-us": [
        "The quick brown fox jumps over the lazy dog.",
        "She sells sea shells by the sea shore.",
        "Good morning, how are you feeling today?",
        "We were away a year ago, all along the river.",
        "Please call me when you get home.",
    ],
    "pl": [
        "Dzień dobry, jak się masz?",
        "Lubię czytać książki wieczorem.",
        "Pogoda jest dzisiaj piękna.",
    ],
    "id": [
        "Selamat pagi, apa kabar?",
        "Saya suka makan nasi goreng di rumah.",
        "Hari ini cuaca sangat cerah.",
    ],
    "fi": [
        "Hyvää huomenta, mitä kuuluu?",
        "Talvella järvi on jäässä ja lunta on paljon.",
    ],
    "ko": ["안녕하세요, 만나서 반갑습니다.", "오늘은 날씨가 아주 좋아요."],
    "cmn": ["你好，今天天气很好。", "我喜欢喝茶，也喜欢看书。"],
    "ru": ["Доброе утро, как у вас дела?", "Сегодня хорошая погода."],
}
V = [
    "",
    "m1",
    "m2",
    "m3",
    "m4",
    "m5",
    "m6",
    "m7",
    "m8",
    "f1",
    "f2",
    "f3",
    "f4",
    "f5",
    "klatt",
    "klatt2",
    "klatt4",
    "Andy",
    "Annie",
    "Alicia",
    "Gene",
    "Lee",
    "Michael",
    "Mario",
    "belinda",
    "boris",
    "david",
    "ed",
    "edward",
    "grandma",
    "grandpa",
    "john",
    "linda",
    "max",
    "miguel",
    "paul",
    "sandro",
    "shelby",
    "steph",
    "zac",
    "Denis",
    "quincy",
    "victor",
    "travis",
    "adam",
    "antonio",
    "caleb",
    "iven2",
    "marcelo",
    "pablo",
    "norbert",
    "robert",
    "aunty",
    "ian",
    "Diogo",
    "Jacky",
]
HELD = {"f3", "m5", "Annie", "klatt2", "victor", "linda", "grandpa", "pablo"}


def augment(x, r):
    # another room and microphone: a gentle equalizer, some noise, another level
    n = len(x)
    X = np.fft.rfft(x)
    f = np.fft.rfftfreq(n, 1 / r)
    k = np.array([0, 200, 500, 1000, 2000, 4000, 8000, 16000.0])
    g = np.cumsum(rng.normal(0, 2.2, 8))
    g -= g.mean()
    X *= 10 ** (np.interp(f, k, g) / 20)
    y = np.fft.irfft(X, n)
    if rng.random() < 0.3:
        d = int(rng.uniform(0.01, 0.05) * r)
        e = y.copy()
        a = rng.uniform(0.1, 0.35)
        for j in range(1, 5):
            e[d * j :] += y[: -d * j] * a**j * rng.choice([-1, 1])
        y = e
    y *= 10 ** (rng.uniform(-24, -10) / 20) / np.sqrt((y**2).mean() + 1e-9)
    y += rng.normal(0, 10 ** (rng.uniform(-75, -48) / 20), n)
    return y


from phones import fine


def main():
    out = []
    for v in V:
        for lang, texts in T.items():
            for t in texts:
                if lang != "ja" and rng.random() < 0.45:
                    continue
                r = say(
                    t,
                    f"{lang}+{v}" if v else lang,
                    pitch=rng.integers(15, 90),
                    speed=rng.integers(110, 230),
                    rng=rng.integers(20, 80),
                )
                if r is None:
                    continue
                x, ev = r
                if len(x) < 4000 or np.abs(x).max() < 0.01:
                    continue
                x = augment(x, rate)
                D, rms = frames(x, rate)
                y = np.zeros(len(D), int)
                seq = []
                for (s, p), (e, _) in zip(ev, ev[1:]):
                    i0, i1 = int(round(s / rate * 100)), int(round(e / rate * 100))
                    parts = fine(p)
                    for j, (ph, c) in enumerate(parts):
                        a = i0 + (i1 - i0) * j // len(parts)
                        b = i0 + (i1 - i0) * (j + 1) // len(parts)
                        seq.append((ph, c, a, b))
                        y[a:b] = c
                out.append((D.astype("f4"), rms.astype("f4"), y, seq, v in HELD))
    pickle.dump(out, open("espeak.pkl", "wb"))
    print(len(out), np.bincount(np.concatenate([o[2] for o in out])))


main()
