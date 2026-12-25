#!/usr/bin/env python3
"""Speak the text of the scene with Open JTalk: voice.py OUT.wav

Needs `pip install numpy pyopenjtalk-plus`.
"""
import sys
import wave

import numpy
import pyopenjtalk

# Seconds of silence before it, text, speed.
TEXT = ((0.0, "こんばんは。", 0.95), (0.45, "ほら、見て？", 0.9), (0.5, "蛍が、来てくれたよ。", 0.88))

parts = []
for pause, text, speed in TEXT:
    sound, rate = pyopenjtalk.tts(text, speed=speed, half_tone=2.5)
    parts += [numpy.zeros(int(pause * rate)), numpy.asarray(sound, float)]
sound = numpy.concatenate(parts)
sound *= 0.8 * 32767 / abs(sound).max()
with wave.open(sys.argv[1], "wb") as out:
    out.setnchannels(1)
    out.setsampwidth(2)
    out.setframerate(rate)
    out.writeframes(sound.astype("<i2").tobytes())
