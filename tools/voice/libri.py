"""LibriSpeech dev-clean-2 (in the folder libri): features, and sounds of the texts."""

import glob
import subprocess
import ctypes as C
import numpy as np
import pathlib
from espeak import L
from feat import frames

L.espeak_TextToPhonemes.restype = C.c_char_p
L.espeak_TextToPhonemes.argtypes = [C.POINTER(C.c_char_p), C.c_int, C.c_int]
L.espeak_SetVoiceByName(b"en-us")


def ph(t):
    p = C.c_char_p(t.encode())
    out = []
    while p.value:
        out.append(
            (
                L.espeak_TextToPhonemes(C.byref(p), 1, 2 | (ord("_") << 8)) or b""
            ).decode()
        )
    return " ".join(out)


text = {}
for f in glob.glob("libri/**/*.trans.txt", recursive=True):
    for l in open(f):
        k, t = l.strip().split(" ", 1)
        text[k] = t.lower()
rng = np.random.default_rng(5)
spk = {}
for f in sorted(glob.glob("libri/**/*.flac", recursive=True)):
    spk.setdefault(pathlib.Path(f).stem.split("-")[0], []).append(f)
D_, R_, P_, S_ = [], [], [], []
for s, fs in spk.items():
    for f in rng.permutation(fs)[:22]:
        x = np.frombuffer(
            subprocess.run(
                [
                    "ffmpeg",
                    "-v",
                    "error",
                    "-nostdin",
                    "-threads",
                    "1",
                    "-i",
                    f,
                    "-f",
                    "f32le",
                    "-ac",
                    "1",
                    "-ar",
                    "16000",
                    "-",
                ],
                capture_output=True,
            ).stdout,
            "f4",
        ).astype(float)
        if len(x) > 16000 * 14:
            continue
        x *= 0.1 / np.sqrt((x**2).mean() + 1e-9)
        D, rms = frames(x, 16000)
        D_.append(D.astype("f4"))
        R_.append(rms.astype("f4"))
        P_.append(ph(text[pathlib.Path(f).stem]))
        S_.append(s)
print(len(spk), "speakers", len(D_), "sentences", sum(map(len, D_)) / 100, "seconds")
print(P_[0][:200])
import pickle

pickle.dump((D_, R_, P_, S_), open("libri.pkl", "wb"))
