#!/usr/bin/env python3
"""When somebody speaks in a recording: the acting is written around these frames.

  speech.py VOICE.wav [--fps 30] [--start 0] [--quiet 16]

`quiet` means the same as in the operation `motion_sync`: sound that many decibels below the loudest
moment is breath or noise. The frames are those of the film if --start is the start of the sound in it.
"""
import argparse
import wave

import numpy as np


def loudness(file, fps):
    with wave.open(file) as w:
        if w.getsampwidth() != 2:
            raise SystemExit(f"{file}: 16 bit samples are needed (ffmpeg -i IN -c:a pcm_s16le OUT.wav)")
        x = np.frombuffer(w.readframes(w.getnframes()), "<i2").reshape(-1, w.getnchannels()).mean(1) / 32768
        n = w.getframerate() / fps
    ends = [(int(i * n), int((i + 1) * n)) for i in range(int(np.ceil(len(x) / n)))]
    return np.array([20 * np.log10(max(np.sqrt((x[a:b] ** 2).mean()) if b > a else 0, 1e-6)) for a, b in ends])


def words(db, fps, quiet):
    """[first, last] of everything that is spoken; short pauses belong to it, clicks do not."""
    loud = np.flatnonzero(db >= db.max() - quiet)
    if not len(loud):
        return []
    out = [[loud[0], loud[0]]]
    for i in loud[1:]:
        if i - out[-1][1] - 1 <= 0.2 * fps:
            out[-1][1] = i
        else:
            out.append([i, i])
    return [[int(a), int(b)] for a, b in out if b - a + 1 > 0.1 * fps]


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("voice")
    p.add_argument("--fps", type=float, default=30)
    p.add_argument("--start", type=int, default=0)
    p.add_argument("--quiet", type=float, default=16)
    a = p.parse_args()
    db = loudness(a.voice, a.fps)
    print(f"{len(db)} frames, loudest {db.max():.1f} dB")
    for q in sorted({12, 14, 16, 18, 20, 24, a.quiet}):
        w = [[x + a.start, y + a.start] for x, y in words(db, a.fps, q)]
        print(f"{'->' if q == a.quiet else '  '} quiet {q:g}: {w}")
    # The number of words stays the same where the limit lies between voice and noise
    counts = {q: len(words(db, a.fps, q)) for q in range(8, 27)}
    runs = [[q for q in counts if low <= q <= high] for low in counts for high in counts
            if low <= high and len({counts[q] for q in range(low, high + 1)}) == 1 and counts[low] > 1]
    if runs:
        best = max(runs, key=len)
        print(f"From {best[0]} to {best[-1]} it is always {counts[best[0]]} words: take {best[len(best) // 2]}")
    print("Take a value whose neighbours give the same words. If a pause that you hear is missing, take a smaller one.")
