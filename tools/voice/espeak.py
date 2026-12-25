"""espeak-ng with the times of the sounds."""

import ctypes as C
import numpy as np
import espeakng_loader


class Ev(C.Structure):
    class U(C.Union):
        _fields_ = [("number", C.c_int), ("name", C.c_char_p), ("string", C.c_char * 8)]

    _fields_ = [
        ("type", C.c_int),
        ("uid", C.c_uint),
        ("text", C.c_int),
        ("length", C.c_int),
        ("audio", C.c_int),
        ("sample", C.c_int),
        ("user", C.c_void_p),
        ("id", U),
    ]


class Voice(C.Structure):
    _fields_ = [
        ("name", C.c_char_p),
        ("languages", C.c_char_p),
        ("identifier", C.c_char_p),
        ("gender", C.c_ubyte),
        ("age", C.c_ubyte),
        ("variant", C.c_ubyte),
        ("x", C.c_ubyte),
        ("score", C.c_int),
        ("spare", C.c_void_p),
    ]


L = C.CDLL(espeakng_loader.get_library_path())
CB = C.CFUNCTYPE(C.c_int, C.POINTER(C.c_short), C.c_int, C.POINTER(Ev))
import os

rate = L.espeak_Initialize(
    2,
    200,
    (
        os.path.dirname(espeakng_loader.get_data_path()).encode()
        if not os.path.isdir(espeakng_loader.get_data_path())
        else espeakng_loader.get_data_path().encode()
    ),
    3,
)
assert rate > 0, rate
buf = []
ev = []


def cb(w, n, e):
    if w and n:
        buf.append(np.ctypeslib.as_array(w, (n,)).copy())
    i = 0
    while e[i].type != 0:
        if e[i].type == 7:
            ev.append(
                (
                    e[i].sample,
                    bytes(e[i].id.string).split(b"\0")[0].decode("utf8", "replace"),
                )
            )
        i += 1
    return 0


cbf = CB(cb)
L.espeak_SetSynthCallback(cbf)


def say(text, voice, pitch=50, speed=160, rng=50):
    buf.clear()
    ev.clear()
    if L.espeak_SetVoiceByName(voice.encode()) != 0:
        return None
    L.espeak_SetParameter(1, int(speed), 0)
    L.espeak_SetParameter(3, int(pitch), 0)
    L.espeak_SetParameter(4, int(rng), 0)
    t = text.encode("utf8")
    L.espeak_Synth(t, len(t) + 1, 0, 0, 0, 1, None, None)
    L.espeak_Synchronize()
    x = (
        np.concatenate(buf).astype(np.float32) / 32768
        if buf
        else np.zeros(0, np.float32)
    )
    return x, list(ev)


if __name__ == "__main__":
    for v, t in (
        ("ja", "あいうえお。さくらがさいた。"),
        ("ja+f2", "こんにちは"),
        ("es", "La casa es bonita."),
        ("en-us+m3", "Hello world"),
        ("de+f4", "Guten Tag"),
    ):
        x, e = say(t, v)
        print(rate, v, len(x) / rate, e)
