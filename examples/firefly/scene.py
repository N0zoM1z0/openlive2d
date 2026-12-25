#!/usr/bin/env python3
"""The scene: a firefly comes, she sees it, and it sits down on her hand.

    scene.py FOLDER [VOICE.wav]      writes scene.json, a script for `l2d new`

The voice begins at frame 14; without one her mouth only smiles.
"""
import json
import math
import os
import sys

WIDTH, HEIGHT, LENGTH = 1920, 1200, 285
folder = sys.argv[1] if len(sys.argv) > 1 else "."
voice = sys.argv[2] if len(sys.argv) > 2 else None
script = []


def do(what, **arguments):
    script.append({"do": what, **arguments})


def wave(size, period, shift=0, middle=0, step=15):
    """Keys that go up and down for the whole scene."""
    return [[f, round(middle + size * math.sin((f / period + shift) * 2 * math.pi), 3)]
            for f in range(0, LENGTH, step)]


do("create_scene", name="firefly", size=[WIDTH, HEIGHT], fps=30, length=LENGTH)
for name in ("Night", "Fox", "Firefly"):  # the last one is on top
    do("add_model", file=f"{name.lower()}.cmo3", name=name)
do("set_values", track="Night", values={"xy": [WIDTH / 2, HEIGHT / 2], "scalex": 100, "scaley": 100})
do("set_values", track="Fox", values={"xy": [1120, 690], "scalex": 66, "scaley": 66, "ParamNight": 1,
                                      "ParamMouthForm": 0.6})
do("set_values", track="Firefly", values={"scalex": 72, "scaley": 72})

# The night moves on its own.
night = {"ParamStars1": wave(0.5, 70, 0, 0.5), "ParamStars2": wave(0.5, 55, 0.4, 0.5),
         "ParamLamp1": wave(0.6, 130), "ParamLamp2": wave(0.7, 110, 0.3),
         "ParamLamp3": wave(0.6, 140, 0.6), "ParamGrass": wave(0.4, 100, 0.2)}
for i in (1, 2, 3):
    night[f"ParamSpeck{i}"] = wave(0.5, 60 + i * 13, i * 0.3, 0.5, 10)
    night[f"ParamDrift{i}"] = wave(1, 220 + i * 30, i * 0.2, 0, 20)
do("set_keys", track="Night", keys=night)

# The firefly comes from the left, passes her face and goes down on her hand at frame 190.
way = [(0, -150, 560), (28, 60, 470), (52, 330, 400), (76, 640, 430), (98, 860, 600), (116, 1010, 700),
       (136, 1270, 640), (154, 1470, 470), (172, 1520, 560), (190, 1452, 742), (204, 1420, 790),
       (225, 1400, 770), (250, 1420, 790), (284, 1405, 775)]
do("set_keys", track="Firefly", keys={
    "xy": [[f, [x, y]] for f, x, y in way],
    "ParamGlow": [[f, 0.45 if f // 14 % 2 else 1] for f in range(0, 190, 14)]
    + [[200, 1], [225, 0.75], [250, 1], [284, 0.8]],
    "ParamWing": [[f, -1 if f // 2 % 2 else 1, "linear"] for f in range(0, 193, 2)]
    + [[198, -0.2], [230, 0.2], [284, -0.1]]})

# What she does herself.
eyes = [[0, 1], [204, 1], [211, 0], [236, 0], [243, 1]]
smile = [[0, 0], [200, 0], [210, 1], [238, 1], [248, 0.2]]
brows = [[0, 0], [54, 0], [62, 0.9], [120, 0.5], [190, 0.3], [215, 0.7], [284, 0.2]]
do("set_keys", track="Fox", keys={
    "ParamAngleX": [[0, 0], [20, 3], [40, 2]], "ParamAngleY": [[0, 2], [20, -8], [32, 4], [40, 3]],
    "ParamAngleZ": [[0, -4], [22, 5], [40, 2]], "ParamBreath": wave(0.5, 95, 0.75, 0.5, 12),
    "ParamBodyAngleY": [[0, 0], [20, -4], [38, 0], [60, 3], [120, 0], [160, 5], [200, -2], [284, 0]],
    "ParamBodyAngleZ": [[0, -1], [40, 1], [72, -3], [112, -1], [165, 4], [220, 3], [284, 2]],
    "ParamEyeLOpen": eyes, "ParamEyeROpen": eyes, "ParamEyeLSmile": smile, "ParamEyeRSmile": smile,
    "ParamBrowLY": brows, "ParamBrowRY": brows, "ParamCheek": [[0, 0], [170, 0.1], [205, 1], [284, 0.9]],
    # The light on her, as near as the firefly is.
    "ParamLight": [[0, 0], [70, 0.05], [98, 0.55], [116, 0.85], [136, 0.75], [156, 0.35], [190, 0.9], [284, 1]],
    "ParamArmLA": [[0, 8], [130, 8], [165, -6]], "ParamArmLB": [[0, 30], [60, 26], [130, 28], [165, 0]],
    "ParamHandL": [[0, -10], [130, -10], [170, 6], [284, 4]],
    "ParamHandLOpen": [[0, 0.45], [140, 0.45], [168, 1], [196, 1], [212, 0.8], [284, 0.85]],
    "ParamArmR": [[0, 2], [70, 8], [120, 4], [200, 10], [284, 6]], "ParamHandR": wave(0.5, 120),
    "ParamTail1": wave(0.6, 64), "ParamTail2": wave(0.7, 64, -0.12), "ParamTail3": wave(0.8, 64, -0.26)})
do("look_at", track="Fox", follows_track="Firefly", frames=[52, 284])
do("blink", track="Fox", frames=[0, 195], pause=[1.4, 2.6], seed=5)
if voice:
    do("add_sound", file=voice, name="Voice", start=14)
    do("motion_sync", track="Fox")

# Her palm goes to the light, and stays there.
do("set_controller", track="Firefly", name="Light", mesh="Core", at=[200, 222])
do("set_controller", track="Fox", name="Palm", mesh="HandL", at=[1352, 1246], follows="Light",
   follows_track="Firefly", parameters=["ParamArmLA", "ParamArmLB"], weight=[[0, 0], [142, 0], [186, 1]])

# When it sits down her fingers give way a little. There is no parameter for this.
do("set_form", track="Fox", object="HandL", frame=188, reset=True)
do("set_form", track="Fox", object="HandL", frame=196,
   brush={"centre": [1430, 1256], "radius": 90, "hardness": 0.3, "shift": [-2, 16]})
do("set_form", track="Fox", object="HandL", frame=212, reset=True)

with open(os.path.join(folder, "scene.json"), "w") as out:
    json.dump(script, out, indent=1)
