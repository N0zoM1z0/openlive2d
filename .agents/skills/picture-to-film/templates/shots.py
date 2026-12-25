#!/usr/bin/env python3
"""A film of several shots: `python3 shots.py` writes shots.json for `l2d new`. Copy it and change the tables.

Every line of TRACKS is one view in one shot, from its first to its last frame; later lines are in front. The cut is
where one line ends and the next begins; two lines of one shot are a change of the drawing, hidden in closed eyes in
the middle of a turn. A view that is used in two shots has two lines: each has its own pose long before it is seen, so
no hair swings because of a cut.
All frames are those of the film. The numbers here belong to a finished film of 19.2 seconds.
"""
import json
import math
import os
import subprocess
import sys

FILM = {"name": "film", "size": [1920, 1080], "fps": 30, "length": 576}
# The voice, the frame where it begins, and what is only breath in it: ask speech.py, the value differs
VOICE, START, QUIET = "audio/voice.wav", 4, 16
# The model, and how many pixels of its canvas are one pixel of the master ("scale" in view.py and cut.py)
MODELS = {"Room": ("room/room.cmo3", 1), "Side": ("side/model.cmo3", 2), "Look": ("look/model.cmo3", 2),
          "Mid": ("mid/model.cmo3", 2), "Front": ("night/model.cmo3", 2), "Eye": ("eye/model.cmo3", 1)}


# Small tools for keys -------------------------------------------------------------------------------
def blink(*frames, open=1.0):
    """Down in 2 frames, closed for 2, up in 4. Each number is the frame where it begins."""
    return [k for f in frames for k in ([f, open], [f + 2, 0], [f + 4, 0], [f + 8, open])]


def wave(low, high, seconds, shift=0.0):
    middle, half, last = (low + high) / 2, (high - low) / 2, FILM["length"] - 1
    return [[f, round(middle + half * math.sin(2 * math.pi * (f / FILM["fps"] / seconds + shift)), 3)]
            for f in [*range(0, last, 12), last]]


def turn(*changes):
    """ParamTurn, from 0. Each change: the frame in which the other view takes over, and where the turn ends (0 or 1).
    It starts 8 frames before, is fastest at the change, which hides it, and comes to rest within 14 frames."""
    keys = [[0, 0]]
    for change, to in changes:
        way = [(f, 0.5 * ((f + 8) / 8) ** 1.8) for f in range(-8, 1)]
        way += [(f, 1 - 0.5 * (1 - f / 14) ** 3.15) for f in range(1, 15)]
        keys += [[change + f, round(share if to else 1 - share, 4), "linear"] for f, share in way]
    return keys


def both(name, keys):
    return {name.replace("?", s): keys for s in "LR"}


# Wind and light belong to the place, so they are the same in every shot. A gust goes with the turn of the head
WIND = [[0, 0.35], [40, 0.6], [84, 0.2], [99, 0.0], [113, 0.8], [128, 0.4], [138, 0.25], [152, 0.6], [180, 0.3],
        [215, 0.55], [245, 0.5], [278, 0.95], [310, 0.6], [338, 1.0], [375, 0.5], [420, 0.3], [470, 0.55], [520, 0.35],
        [575, 0.5]]
AIR = {"ParamBreath": wave(0, 1, 4.2), "ParamWind": WIND}
LIGHT = {"ParamSun": wave(0.3, 0.75, 8), "ParamDust": wave(-0.9, 0.9, 11), "ParamTwinkle": wave(-1, 1, 5)}

# A point of each master and a length in it, in pixels of the master. For people: the eye, and from there down to
# the chin. Side and Look show the same body, so they have the same numbers: it must not move while the head turns
MEASURES = {"Room": ((960, 540), 1920), "Side": ((432, 270), 118), "Look": ((432, 270), 118),
            "Mid": ((432, 270), 118), "Front": ((432, 270), 118), "Eye": ((768, 432), 1536)}
FULL = ("Room", "Eye")  # pictures that have to fill the screen

# The turn of the first shot: one table for both views. They change from one frame to the next, in the middle of the
# way and in closed eyes (no dissolve: it shows two faces). She speaks until 93, looks at us, and turns back
# BETWEEN = 1: a third view, drawn in the middle of the turn, is seen in the frame of the change and one before and after
OVER, BACK, BETWEEN = 100, 139, 0
TURN = AIR | {
    "ParamTurn": turn((OVER, 1), (BACK, 0)),
    "ParamEyeLOpen": [[0, 1], *blink(14, 50), [OVER - 4, 1, "step"], [OVER - 3, 0, "step"], [OVER + 3, 1, "step"],
                      [BACK - 4, 1, "step"], [BACK - 3, 0, "step"], [BACK + 3, 1, "step"]],
    "ParamAngleY": [[0, 0], [26, 0], [38, 3.5], [52, 0], [66, 3], [80, 0], [OVER - 8, 0], [OVER, 3.5], [OVER + 12, -1],
                    [OVER + 22, 0], [BACK - 8, 0], [BACK, 3.5], [BACK + 12, 0]]}
NEAR = [(0, (666, 486), 258), (150, (672, 490), 272)]

# Track: (view, first and last frame, camera, mouth, keys, fade). Camera: [(frame, where the point is on the screen,
# how long the length is there), ...]. Mouth: 0 is silent, 1 follows the vowels of VOICE (a mouth that moves smoothly),
# "lips.json" shows drawn mouths ("states" of view.py) in the frames that lips.py found for the known words. Fade: that
# many frames to come over the tracks before it, or with a minus to go and leave them; it needs ParamShow in the model,
# 0 is a cut
TRACKS = {
    # 1. She looks at the lights below and speaks, turns to us, and back. The body does not move
    "Room1": ("Room", 0, 148, [(0, (960, 540), 1920), (150, (962, 541), 1960)], 0, LIGHT, 0),
    "Look1": ("Look", OVER + 2 * BETWEEN, BACK - 1 - BETWEEN, NEAR, 0, TURN, 0),
    "Side1": ("Side", 0, OVER - 1 - BETWEEN, NEAR, "lips.json", TURN, 0),
    **({"Mid1": ("Mid", OVER - 1, OVER + 1, NEAR, 0, TURN, 0), "Mid2": ("Mid", BACK - 1, BACK + 1, NEAR, 0, TURN, 0)}
       if BETWEEN else {}),
    "Back1": ("Side", BACK + 2 * BETWEEN, 148, NEAR, 0, TURN, 0),
    # 2. Close, from the side: the cut lies in the end of the turn, the movement goes on over it
    "Room2": ("Room", 149, 251, [(149, (1400, 506), 3260), (251, (1390, 506), 3320)], 0, LIGHT, 0),
    "Side2": ("Side", 149, 251, [(149, (780, 486), 448), (251, (768, 490), 470)], "lips.json", AIR | {
        "ParamTurn": TURN["ParamTurn"],
        "ParamEyeLOpen": [[0, 1], *blink(180), [228, 1], [231, 0], [251, 0]],
        "ParamAngleY": [[BACK, 3.5], [BACK + 12, 0], [164, 2.5], [178, 0], [196, 0], [205, 3], [216, 0.5], [226, 2], [251, 7]]}, 0),
    # 3. Nobody speaks: wind. Closed eyes become closed eyes, she looks up and over to us; and without a cut the
    # camera comes close for the sentence that counts. The head moves little then, the eyes do not leave us
    "Room3": ("Room", 236, 501, [(236, (960, 540), 1940), (352, (944, 540), 2000), (440, (790, 540), 2560),
                                 (501, (780, 540), 2640)], 0, LIGHT, 16),
    "Front3": ("Front", 236, 501, [(236, (1180, 500), 206), (352, (1156, 507), 220), (440, (960, 462), 304),
                                   (501, (960, 464), 318)], 1, AIR | {
        **both("ParamEye?Open", [[0, 0], [282, 0], [292, 0.9], [326, 0.95], *blink(337, open=0.95), [396, 1],
                                 *blink(400, 453), [501, 1]]),
        **both("ParamEye?Smile", [[0, 0], [372, 0], [386, 0.2], [400, 0.2], [414, 0]]),
        "ParamEyeBallX": [[282, 0.7], [334, 0.6], [342, -0.3], [366, 0], [501, 0]],
        "ParamEyeBallY": [[282, 0.3], [334, 0.3], [344, 0], [501, 0]],
        "ParamAngleX": [[0, 20], [272, 20], [304, 24], [334, 24], [364, -3], [382, 0], [416, -2], [436, 0], [462, 0],
                        [478, 3], [501, 2]],
        "ParamAngleY": [[0, -8], [258, -8], [298, 10], [332, 10], [348, -3], [372, 1], [412, -2], [424, 1], [437, -3.5],
                        [452, -2], [468, 1], [482, -4], [501, -2]],
        "ParamAngleZ": [[0, 7], [272, 7], [334, 5], [366, -2], [412, -1], [474, 1.5], [501, 1]],
        "ParamBodyAngleX": [[0, 6], [330, 6], [372, 0], [440, -1], [501, 1]],
        "ParamBodyAngleY": [[0, -2], [260, -2], [302, 4], [352, 1], [404, 0], [501, 0]],
        "ParamCheek": [[0, 0.15], [340, 0.15], [380, 0.35], [501, 0.25]],
        "ParamMouthForm": [[0, 0.3], [340, 0.3], [378, 0.7], [398, 0.6], [416, 0], [488, 0], [501, 0.3]],
        **both("ParamBrow?Y", [[0, 0.1], [282, 0.1], [300, 0.4], [390, 0.25], [416, -0.4], [501, -0.4]]),
        **both("ParamBrow?Angle", [[0, 0], [390, 0], [416, -0.55], [501, -0.5]]),
        **both("ParamBrow?Form", [[0, 0.5], [390, 0.5], [416, -0.65], [501, -0.6]])}, 16),
    # 4. Only the eye, while the last words are heard
    "Room4": ("Room", 490, 575, [(490, (1970, 804), 4220), (575, (1960, 804), 4300)], 0, LIGHT, 12),
    "Eye4": ("Eye", 490, 575, [(490, (960, 540), 2020), (575, (960, 540), 2110)], 0, AIR | {
        "ParamEyeLOpen": [[0, 1], *blink(511), [575, 1]],
        "ParamEyeBallX": [[490, 0], [515, 0], [522, 0.8], [526, 0.5], [534, 0.7], [543, 0.45], [554, 0.65],
                          [575, 0.5]]}, 12),
}


def script():
    l2d, first, notes = os.environ.get("L2D", "l2d"), [{"do": "create_scene", **FILM}], []
    then = [{"do": "add_sound", "file": VOICE, "name": "Voice", "start": START}]
    size, has = {}, {}
    missing = [name for name, m in MEASURES.items() if not m]
    if missing:
        sys.exit(f"no MEASURES for {', '.join(missing)}. Read them off the masters (plates.py zoom)")
    for name in {t[0] for t in TRACKS.values()}:
        r = subprocess.run([l2d, "info", MODELS[name][0]], capture_output=True, text=True)
        if r.returncode:
            sys.exit(f"{MODELS[name][0]}: {r.stdout}{r.stderr}")
        model = json.loads(r.stdout)["model"]
        size[name], has[name] = model["canvas"], {p["id"] for p in model["parameters"]}
    seen = [0] * FILM["length"]
    for track, (view, start, end, camera, mouth, keys, fade) in TRACKS.items():
        (file, k), (point, own) = MODELS[view], MEASURES[view]

        def place(at, length):
            """Middle of the canvas on the screen, and its scale. The picture must not end on the screen."""
            zoom = length / own
            left, top = (a - p * zoom for a, p in zip(at, point))
            right, bottom = (v + s / k * zoom for v, s in zip((left, top), size[view]))
            spare = 4 * zoom if view != "Room" else 0  # it breathes
            if bottom < FILM["size"][1] + spare or view in FULL and (left > 0 or top > 0 or right < FILM["size"][0]):
                notes.append(f"{track}: THE PICTURE ENDS ON THE SCREEN, it goes from {left:.0f},{top:.0f} to "
                             f"{right:.0f},{bottom:.0f}")
            return [round((left + right) / 2, 2), round((top + bottom) / 2, 2)], round(100 * zoom / k, 3)

        first.append({"do": "add_model", "file": file, "name": track})
        there = [(f, *place(at, length)) for f, at, length in camera]
        _, xy, scale = there[0]
        first.append({"do": "set_values", "track": track, "values": {"xy": xy, "scalex": scale, "scaley": scale}})
        for id in sorted(keys.keys() - has[view]):
            notes.append(f"{track}: {file} has no {id}, left out")
        keys = {id: v for id, v in keys.items() if id in has[view]}
        if len(there) > 1:
            keys["xy"] = [[f, xy] for f, xy, _ in there]
            keys |= {c: [[f, scale] for f, _, scale in there] for c in ("scalex", "scaley")}
        if fade:  # the opacity of a track would show the bare head below the hair; a background has nothing below
            if view != "Room" and "ParamShow" not in has[view]:
                notes.append(f"{track}: {file} has no ParamShow, it CANNOT FADE")
            ramp = [[start - 1, 0, "linear"], [start - 1 + fade, 1]]
            if fade < 0:
                ramp = [[end + fade, 1, "linear"], [end + 1, 0]]
            keys["opacity" if view == "Room" else "ParamShow"] = ramp
        first.append({"do": "set_keys", "track": track, "keys": keys})
        first.append({"do": "change_track", "track": track, "start": start, "length": end - start + 1})
        if mouth == 1:
            then.append({"do": "motion_sync", "track": track, "sound": "Voice", "quiet": QUIET})
        elif mouth:
            if not os.path.exists(mouth):
                sys.exit(f"{track}: no {mouth}. Write down the lines and run lips.py")
            with open(mouth) as f:
                then.append({"do": "set_keys", "track": track, "keys": {"ParamMouthOpenY": json.load(f)}})
        zoom = max(length for *_, length in camera) / own
        if view != "Room":
            for f in range(start + max(fade, 0), end + 1 + min(fade, 0)):
                seen[f] += 1
            if zoom > 2:
                notes.append(f"{track}: {zoom:.2g} pixels of the screen for one of the master, that gets soft. "
                             "Up to 2 is sharp")
    for f, n in enumerate(seen):
        if not n and (f == 0 or seen[f - 1]):
            notes.append(f"from frame {f} on NO view is seen")
    return first + then, notes


if __name__ == "__main__":
    operations, notes = script()
    with open("shots.json", "w") as f:
        f.write("[\n" + ",\n".join("  " + json.dumps(o) for o in operations) + "\n]\n")
    print(*dict.fromkeys(notes), f"shots.json: {len(TRACKS)} tracks", sep="\n")
