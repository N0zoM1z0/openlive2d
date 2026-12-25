"""Vowels from pulses and resonators."""

import numpy as np

F = {
    1: (760, 1250, 2600, 3600),
    2: (290, 2250, 3000, 3700),
    3: (330, 1150, 2350, 3500),
    4: (480, 1900, 2550, 3600),
    5: (490, 850, 2500, 3500),
}
R = 16000


def res(x, f, b):
    r = np.exp(-np.pi * b / R)
    a1 = 2 * r * np.cos(2 * np.pi * f / R)
    a2 = -r * r
    g = 1 - a1 - a2
    # by its response, fast enough and stable
    n = len(x)
    w = np.exp(-2j * np.pi * np.fft.rfftfreq(2 * n))
    return np.fft.irfft(np.fft.rfft(x, 2 * n) * g / (1 - a1 * w - a2 * w * w))[:n]


def vowel(rng, c, sec, scale, f0):
    n = int(sec * R)
    t = np.arange(n) / R
    p = (
        f0
        * (1 + 0.03 * np.sin(2 * np.pi * rng.uniform(3, 6) * t + rng.uniform(0, 6)))
        * np.linspace(1, rng.uniform(0.85, 1.15), n)
    )
    ph = np.cumsum(p / R) + rng.random()
    s = np.diff(np.floor(ph), prepend=0).clip(0, 1)
    # softer or harder voices
    s = res(s, 0, rng.uniform(60, 400))
    if rng.random() < 0.5:
        s = res(s, 0, rng.uniform(800, 4000))
    s = np.diff(s, prepend=0)
    s += rng.normal(0, rng.uniform(0, 0.05) * np.abs(s).max() / 3, n)
    f = list(F[c])
    if c == 3:
        f[1] *= rng.choice([0.72, 1, 1.15])
    for i in range(4):
        f[i] *= scale * np.exp(rng.normal(0, (0.07, 0.05, 0.04, 0.04)[i]))
        if f[i] < 7500:
            s = res(
                s,
                max(f[i], f0 * 1.02 if i == 0 else 0),
                (70, 100, 140, 220)[i] * rng.uniform(0.6, 1.8),
            )
    return s / np.sqrt((s**2).mean() + 1e-12)
