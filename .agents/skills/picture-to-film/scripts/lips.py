#!/usr/bin/env python3
"""The mouth of drawn animation for lines that are known: which drawing in which frame.

  lips.py VOICE.wav LINES.txt [--start 0] [--fps 30] [--hold 3] [--lead 2] [--out lips.json]

A mouth of three drawings (closed, half, open) that follows the loudness or the vowels of a recording goes wrong where
it matters: rests of music between two words open it, and short sounds make it flicker. So write down what is said.
LINES.txt has one line for every stretch without a pause, in syllables of Japanese, with the frames of the film
between which it is heard (speech.py shows them, a speech recognizer or your ear says what is what):

  33 45 wa ta shi
  59 93 to ku be tsu ni na ri ta i no

`n` alone is the nasal, `q` the held consonant, a vowel alone goes on. Within a line the network of the tool, which
knows the vowels, finds when each syllable begins. Between lines the mouth is closed: a pause of 8 frames or more
needs two lines. The drawings change --lead frames before the sound, as films do it, and stay --hold frames.
Prints the syllables with their frames, writes [[frame, 0 | 0.4 | 1, "step"], ...] for ParamMouthOpenY.
"""
import argparse
import json
import os
import sys
import wave

import numpy as np

REPO = os.path.join(os.path.dirname(os.path.abspath(__file__)), *[os.pardir] * 4)
sys.path.insert(0, f"{REPO}/tools/voice")
from feat import GATE, frames, voice_mean  # noqa: E402

VOWELS = "aiueo"
OPEN = {"a": 1.0, "e": 0.8, "o": 0.75, "i": 0.42, "u": 0.36, "n": 0.25, "q": 0.25}
LIPS = ("p", "b", "m")  # the lips touch
VALUES = [0, 0.4, 1]


def hear(file):
    """Shares of silence, a, i, u, e, o, 100 times per second. The same as crates/play/src/speech.rs."""
    with wave.open(file) as w:
        x = np.frombuffer(w.readframes(w.getnframes()), "<i2").reshape(-1, w.getnchannels()).mean(1) / 32768
        rate = w.getframerate()
    with open(f"{REPO}/crates/play/src/speech.txt") as f:
        rows = [np.array(line.split(), float) / 1000 for line in f if not line.startswith("#")]
    hidden, output = np.array(rows[:32]), np.array(rows[32:])
    levels, loud = frames(x, rate)
    mean, at = voice_mean(levels, loud), np.arange(len(levels))
    near = [levels[np.clip(at + d, 0, len(at) - 1)] / 10 for d in (-4, 0, 4)]
    seen = np.hstack([*near, np.broadcast_to(mean / 10, levels.shape)])
    units = np.tanh(hidden[:, 0] + seen @ hidden[:, 1:].T)
    z = np.exp(output[:, 0] + units @ output[:, 1:].T)
    shares = z / z.sum(1, keepdims=True)
    shares[loud < GATE] = np.eye(6)[0]
    return shares, loud


def split(syllable):
    """Consonant and vowel."""
    if syllable in ("n", "q"):
        return "", syllable
    if syllable[-1] not in VOWELS:
        sys.exit(f"{syllable!r} is no syllable: write it like `ka`, `shi`, `n` or `q`")
    return syllable[:-1], syllable[-1]


def align(shares, loud, syllables):
    """The beginnings of the syllables: each has its vowel where the network hears it, and none is very short."""
    count, whole = len(shares), len(shares) / len(syllables)
    known = np.log(shares + 0.03)
    soft = np.clip((np.percentile(loud, 90) - loud) / 10, 0, 1.5)
    best = np.full((len(syllables) + 1, count + 1), -np.inf)
    best[0, 0], back = 0, np.zeros(best.shape, int)
    for k, s in enumerate(syllables):
        consonant, vowel = split(s)
        # The nasal and the held consonant sound like no vowel; a vowel is loud
        voice = known[:, 1 + VOWELS.index(vowel)] - 0.5 * soft if vowel in VOWELS else soft - 1.5
        total = np.r_[0, np.cumsum(voice)]
        other = np.r_[0, np.cumsum(0.6 * soft - 1.2)]
        for end in range(1, count + 1):
            for length in range(max(4, int(0.45 * whole)), min(end, int(2.2 * whole)) + 1):
                a = end - length
                if best[k, a] == -np.inf:
                    continue
                c = a + min(int(0.35 * length), 7) if consonant else a
                score = best[k, a] + total[end] - total[c] + other[c] - other[a]
                score -= 0.5 * whole * np.log(length / whole) ** 2 * 4
                if score > best[k + 1, end]:
                    best[k + 1, end], back[k + 1, end] = score, a
    ends = [count]
    for k in range(len(syllables), 0, -1):
        ends.append(back[k, ends[-1]])
    return ends[::-1]


def drawings(wanted, hold):
    """The drawing of every frame, as near as possible to what is wanted, each at least `hold` frames long. An open
    mouth that stays looks frozen, so it goes on to the next drawing after five frames, best at a consonant."""
    count, goal = len(wanted), np.array([0, 0.4, 0.85])
    cost = np.vstack([np.zeros(3), np.cumsum(np.abs(np.asarray(wanted)[:, None] - goal), 0)])
    best, back = np.full((count + 1, 3), np.inf), {}
    best[0] = 0
    for end in range(1, count + 1):
        for s in range(3):
            for length in range(hold, (end if not s else min(end, 12)) + 1):
                a, still = end - length, 0.3 * max(length - 5, 0) * (s > 0)
                for before in range(3):
                    if a and before == s:
                        continue
                    c = best[a, before] + cost[end, s] - cost[a, s] + 0.1 + still
                    if c < best[end, s]:
                        best[end, s], back[end, s] = c, (a, before)
    out, end, s = [0] * count, count, int(best[count].argmin())
    while end:
        a, before = back[end, s]
        out[a:end] = [s] * (end - a)
        end, s = a, before
    return out


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("voice")
    p.add_argument("lines")
    p.add_argument("--start", type=int, default=0, help="frame of the film where the recording begins")
    p.add_argument("--fps", type=float, default=30)
    p.add_argument("--hold", type=int, default=3)
    p.add_argument("--lead", type=int, default=2)
    p.add_argument("--wide", type=float, default=1, help="value of the open drawing; less for a soft voice, see "
                   "\"bend\" in view.py")
    p.add_argument("--out", default="lips.json")
    a = p.parse_args()
    shares, loud = hear(a.voice)
    wanted = np.zeros(a.start + int(len(shares) / 100 * a.fps) + 60)
    with open(a.lines) as f:
        lines = [line.split() for line in f if line.strip() and not line.startswith("#")]
    for first, last, *syllables in lines:
        first, last = int(first), int(last)
        x, y = (int(round((v - a.start) / a.fps * 100)) for v in (first, last + 1))
        ends = align(shares[x:y], loud[x:y], syllables)
        at = [first + e / 100 * a.fps for e in ends]
        print(f"{first}-{last}:", *(f"{s}@{round(t)}" for s, t in zip(syllables, at)))
        for s, t, end in zip(syllables, at, at[1:]):
            consonant, vowel = split(s)
            for frame in range(round(t), max(round(end), round(t) + 1)):
                wide = OPEN[vowel]
                if consonant and frame - t < 0.35 * (end - t):
                    wide = 0 if consonant[0] in LIPS else min(wide, 0.4)
                wanted[max(frame - a.lead, 0)] = wide
        closing = round(at[-1])  # it closes after the last sound, not before
        wanted[closing - a.lead : closing + 2] = 0.4
    shown = drawings(wanted, a.hold)
    VALUES[2] = a.wide
    keys = [[f, VALUES[s], "step"] for f, s in enumerate(shown) if not f or shown[f - 1] != s]
    with open(a.out, "w") as f:
        json.dump(keys, f)
    print(f"{a.out}: {len(keys)} drawings;", " ".join(f"{f}:{'-oO'[VALUES.index(v)]}" for f, v, _ in keys))


if __name__ == "__main__":
    main()
