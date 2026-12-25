#!/usr/bin/env python3
"""A model of one drawn view: a profile, a close-up of an eye, the picture in the middle of a turn.

  view.py SPEC.json FOLDER [--rig]        with --rig only the movements are made anew, the layers stay

Such a view does not turn. Like in drawn animation, eyes and mouth change by showing another drawing;
hair sways, the head nods, everything breathes. SPEC, with paths next to it and coordinates in pixels of
the master:

  {"master": "art/side_master.png",             the finished picture on flat green
   "bare": "art/side_bare.png",                 the same without any hair, the face stays (not needed without "hair")
   "scale": 2,                                  layers are that much larger; default 1
   "hair": [{"plate": "art/side_back_hair.png", "name": "HairBack", "behind": true,
             "side": 9, "wind": 16, "root": "top", "columns": 6, "rows": 8}, ...],    from back to front; with
                                                 "box" only this part of a plate, which other entries then lack:
                                                 a lock behind the chin, drawn on the plate of the hair in front
   "states": {"Mouth": {"parameter": "ParamMouthOpenY", "box": [300, 330, 380, 400],
                        "pictures": [["bare", 0], ["art/side_mouth_half.png", 0.12], ["art/side_mouth_open.png", 0.35]]},
              "Eye": {"parameter": "ParamEyeLOpen", "box": [...],
                      "pictures": [["art/side_eyes_closed.png", 0], ["bare", 0.4]]}},
   "moves": {"Iris": {"parameter": "ParamEyeBallX", "oval": [700, 420, 90, 120], "by": [6, 0]}},
   "neck": {"at": [430, 420], "nod": 5,          joint of the head; ParamAngleY and ParamAngleZ turn it by that angle
            "body": "art/side_bare.png"},        if hair of the bare plate hangs over the neck: the same body without it
   "turn": {"points": "turn.json", "is": 0},     this view is one end of a turn of the head, see below
   "grade": ["grade.py:cool", "light.py:night"], functions that color the layers and the master (array in, array out)
   "rim": 5}                                     width of the light on the outline, in pixels of the master (light.py)

Pictures of a state are drawn from the bare plate: the same picture, only the mouth is open. Each is shown from
its value on until the next one. Only what differs inside of the box is taken from them, and it is moved by a few
pixels if that fits better. "bend": {"2": [[787, 621, 0, -20], ...]} in a state: that
picture (counted from 0) begins with these points moved and is as drawn at the end of the parameter. A drawn cry
becomes the mouth of a soft voice; points that stay, around it, have 0, 0. A move takes an oval (center, half width, half height) with a soft edge along: for
the trembling light of an eye, a few pixels.

A turn between two views, a profile and a look back, needs what lies between them. turn.json is a list of
[x, y, x2, y2]: the same thing (eye, ear, chin, tip of a lock) in the first and in the second master; name also what
stays, like the bun and the shoulders. ParamTurn bends the head from the first (0) to the second (1), each view shows
its own drawing where it "is". Both get the same keys and change in the middle of the way, in closed eyes: a
cut from one frame to the next, as drawn films do it, not a dissolve, which shows two faces. So nothing may appear in
that moment that was not there before: what only the other view has, like the hair on the far side of the face, is lent:

  "turn": {..., "lend": [{"name": "FarLock", "from": "look", "layer": "Bare",
                          "around": [[792, 420], ...], "under": [[750, 420], ...],
                          "hide": [[830, 400, -100, 0], ...], "come": [0.1, 0.5],
                          "joins": {"HairFar": [[688, 764, 47, -12], ...]}}]}

"from" is the finished FOLDER of the other view, "around" a polygon on its master, "under" another one: the place beside
it, under the face, that becomes hair as well, or the sky would shine through between them. "hide": how far these points are pushed away while nobody should see them, behind the face;
between the two values of "come" (share of the way) it slides out. "joins": what this view shows of the same thing,
tips below the chin, goes along until it is one with it (points of its own master and their ways). Do not let one of
them fade into the other: the sky shines through both.

The drawing in between, which films have for such a turn: a third view with "is": 0.5 and the same points, eyes closed,
seen for three frames. It is drawn over a picture of the two others in the middle of their way, so its eye and chin lie
halfway. Have it drawn without the ponytail and give only "bare" and the "hair" that lies behind, no "master": the
ponytail is then the same layer in all three views and does not jump.

ParamShow 0..1 fades the whole figure as one picture; the opacity of a track would show what is below the hair.

FOLDER gets model.cmo3, layers/ and look/: rest.png (master | model |
difference x 3) and states.png. Look at both.
"""
import importlib.util
import json
import os
import subprocess
import sys
from types import SimpleNamespace

import numpy as np
from PIL import Image, ImageDraw
from scipy import ndimage as nd
from scipy.interpolate import RBFInterpolator
from scipy.spatial import ConvexHull

import light

from cutout import Cutter, blur, clip01, disk, grow, luma, soft
from look import areas

GREEN = (125, 220, 138)


def feather(m, r):
    """1 deep inside of the mask, 0 at its edge."""
    return clip01(nd.distance_transform_edt(m) / r).astype(np.float32)


def hull(m):
    """The convex shape around a mask. The white of an eye is almost as pale as the lid that replaces it, so
    the colors alone do not say what belongs to the drawing."""
    points = np.argwhere(m & ~nd.binary_erosion(m))[:, ::-1]
    i = Image.new("1", m.shape[::-1])
    if len(points) > 2 and np.ptp(points, 0).min():
        ImageDraw.Draw(i).polygon([tuple(map(int, points[v])) for v in ConvexHull(points).vertices], fill=1)
    return np.array(i) | m


def shifted(c, to, sure, r):
    """Colors `c` with the soft difference to `to`, known at the sure places, taken away everywhere."""
    n = np.maximum(nd.gaussian_filter(sure.astype(np.float32), r), 1e-3)
    return np.clip(c + blur((to - c) * sure[..., None], r) / n[..., None], 0, 255)


def restore(c, order):
    """What is seen of a layer gets the pixels of the master. order: from front to back."""
    over = np.zeros((c.H, c.W), np.float32)
    for name in order:
        rgb, a = c.layers[name]
        top = nd.maximum_filter(over, 7) < 0.01
        sure = top & (nd.minimum_filter(a, 3) > 0.99) & (np.abs(c.master - rgb).max(-1) < 60)
        out = shifted(rgb, c.master, sure, 12 * c.S)
        c.layers[name][0] = np.where(sure[..., None], c.master, np.where((a > 0.5)[..., None], out, rgb))
        over = np.maximum(over, a)


def fitted(picture, own, box, r):
    """The generator draws the same picture a little beside its place. Around the box both show the same."""
    (rgb, a), y, x = picture, np.flatnonzero(box.any(1)), np.flatnonzero(box.any(0))
    edge = 3 * r  # as far as it can be moved
    y0, y1 = max(y[0] - edge, r), min(y[-1] + edge, a.shape[0] - r)
    x0, x1 = max(x[0] - edge, r), min(x[-1] + edge, a.shape[1] - r)
    there = ~box[y0:y1, x0:x1]
    seen = own[0][y0:y1, x0:x1] * own[1][y0:y1, x0:x1, None]
    full = rgb * a[..., None]
    if not there.any():
        return picture, (0, 0)
    off = {}
    for dy in range(-r, r + 1):
        for dx in range(-r, r + 1):
            d = np.abs(full[y0 - dy:y1 - dy:2, x0 - dx:x1 - dx:2] - seen[::2, ::2]).max(-1)
            off[dy, dx] = np.minimum(d, 80)[there[::2, ::2]].mean()
    dy, dx = min(off, key=off.get)
    if off[dy, dx] > 0.9 * off[0, 0]:
        return picture, (0, 0)
    return (np.roll(rgb, (dy, dx), (0, 1)), np.roll(a, (dy, dx), (0, 1))), (dx, dy)


def state(c, name, spec, bare, mattes):
    """The layers of one state: a patch for each drawing. Answers [(layer, from, to)]."""
    s, (plate, plate_a), (own, own_a) = c.S, bare, c.layers["Bare"]
    box = c.box(*spec["box"])
    values = [v for _, v in spec["pictures"]] + [None]
    inner, masks, holes = {}, {}, np.zeros_like(box)
    mattes = dict(mattes)
    for file, _ in spec["pictures"]:
        if file == "bare":
            continue
        mattes[file], by = fitted(mattes[file], bare, box, 6 * s)
        if any(by):
            print(f"{file}: moved by {by[0] / s:g},{by[1] / s:g} pixels")
        rgb, a = mattes[file]
        other = (np.abs(rgb - plate).max(-1) > 40) & (a > 0.5) & (plate_a > 0.5) | (np.abs(a - plate_a) > 0.4)
        other = nd.binary_opening(other, disk(1))
        beyond = other & ~box & grow(box, 8 * s) & grow(other & box, 3 * s)
        if beyond.sum() > 12 * s * s:
            y, x = np.argwhere(beyond).mean(0) / s
            print(f"{file}: goes on beyond the box of {name}, about {x:.0f},{y:.0f}. MAKE THE BOX LARGER")
        other &= box
        if not other.any():
            sys.exit(f"{file} shows nothing else than the bare plate inside of the box of {name}")
        inner[file] = hull(other)
        masks[file] = grow(inner[file], 6 * s)
        holes |= other & (plate_a > 0.5) & (a < 0.5)
    if holes.any():  # the outline moves: what the drawing lacks must not be there underneath
        around = grow(holes, 7 * s)
        masks = {file: m | around for file, m in masks.items()}
        masks["bare"] = around
        c.put(f"{name}0", own, own_a * feather(around, 3 * s))
        c.layers["Bare"][1] = own_a * (1 - soft(grow(holes, 2 * s)))
    shown = []
    for k, (file, _) in enumerate(spec["pictures"]):
        if file not in masks:
            continue
        layer = f"{name}{k}"
        if file == "bare":
            c.layers[layer] = c.layers.pop(f"{name}0") if layer != f"{name}0" else c.layers[layer]
        else:
            rgb, a = mattes[file]
            sure = ~grow(inner[file], 2 * s) & (np.abs(own - rgb).max(-1) < 30) & (a > 0.99) & (own_a > 0.99)
            c.put(layer, shifted(rgb, own, sure, 8 * s), a * feather(masks[file], 3 * s))
        shown.append((layer, values[k], values[k + 1]))
    return shown


def lend(spec, here, out, order):
    """Layers that a view has only while the head turns, cut out of the finished layers of the other view."""
    S = spec.get("scale", 1)
    for one in spec.get("turn", {}).get("lend", []):
        with Image.open(f"{here}/{one['from']}/layers/{one['layer']}.png") as i:
            layer = np.array(i.convert("RGBA"))

        def inside(polygon):
            area = Image.new("1", layer.shape[1::-1])
            ImageDraw.Draw(area).polygon([(x * S, y * S) for x, y in polygon], fill=1)
            return np.array(area)

        under = inside(one["under"]) if "under" in one else np.zeros(layer.shape[:2], bool)
        own = inside(one["around"]) & ~under
        near = nd.distance_transform_edt(~(own & (layer[..., 3] > 250)), return_distances=False, return_indices=True)
        layer[under] = layer[tuple(near[:, under])]
        layer[..., 3] = layer[..., 3] * (own | under)
        Image.fromarray(layer).save(f"{out}/layers/{one['name']}.png")
        if one["name"] not in order:
            order.insert(order.index("Body" if "Body" in order else "Bare"), one["name"])


def bend(here, there, c):
    """How far every point of a view goes until it is where another view has it."""
    edge = np.array([(x, y) for x in (0, c.W / 2, c.W) for y in (0, c.H / 2, c.H) if x != c.W / 2 or y != c.H / 2])
    way = RBFInterpolator(np.vstack([here, edge]) / c.W, np.vstack([there - here, 0 * edge]), smoothing=2e-4)
    return lambda points: way(points / c.W)


def rig(spec, c, shown, body, heads, order):
    """The operations: one list for `l2d edit`."""
    script, lattice = [], 12

    def do(what, **arguments):
        script.append({"do": what, **arguments})

    for layer, id, first, end in shown:
        # Beyond its last key an object is not shown at all, so the keys go up to the end of the parameter
        at = {v: o for v, o in ((first and first - 0.01, 0), (first or 0, 1), (end and end - 0.01, 1), (end, 0),
                                (1, int(end is None)))
              if v is not None and v >= 0}
        do("add_keys", object=layer, parameter=id, at=sorted(at))
        for v, o in at.items():
            do("change_forms", object=layer, at={id: v}, opacity=o)
    for layer, m in spec.get("moves", {}).items():
        do("create_warp", objects=[layer], id=f"{layer}Move", name=f"{layer} Move", columns=2, rows=2)
        do("add_keys", object=f"{layer}Move", parameter=m["parameter"], at=[-1, 0, 1])
        for v in (-1, 1):
            do("change_forms", object=f"{layer}Move", at={m["parameter"]: v}, move=[v * d * c.S for d in m["by"]])
    grid = np.array([(x, y) for y in np.linspace(0, c.H, lattice + 1) for x in np.linspace(0, c.W, lattice + 1)])
    for name, s in spec.get("states", {}).items():
        for k, points in s.get("bend", {}).items():
            layer, first = f"{name}{k}", s["pictures"][int(k)][1]
            points = np.array(points, np.float64) * c.S
            # The lattice is as large as the mouth, not as the picture
            (left, top), (right, bottom) = points[:, :2].min(0), points[:, :2].max(0)
            near = np.array([(x, y) for y in np.linspace(top, bottom, 9) for x in np.linspace(left, right, 9)])
            way = RBFInterpolator(points[:, :2] / c.W, points[:, 2:], smoothing=1e-5)(near / c.W)
            do("create_warp", objects=[layer], id=f"{layer}Bend", name=f"{layer} Bend", columns=8, rows=8)
            do("add_keys", object=f"{layer}Bend", parameter=s["parameter"], at=[0, first, 1])
            for v in (0, first):
                do("distort", object=f"{layer}Bend", at={s["parameter"]: v}, grid=[8, 8],
                   frame=[left, top, right - left, bottom - top], to=np.round(near + way, 2).tolist())
            heads = [f"{layer}Bend" if n == layer else n for n in heads]
    hair = spec.get("hair", [])
    if hair:
        do("create_parameter", id="ParamWind", name="Wind", min=-1, max=1, default=0)
    tops = {h["name"]: h["name"] for h in hair}
    for h in hair:
        id, size = h["name"], dict(columns=h.get("columns", 6), rows=h.get("rows", 8))
        root = h.get("root", "top")
        do("create_parameter", id=f"Param{id}Sway", name=f"{id} Sway", min=-1, max=1, default=0)
        for kind, parameter, side in (("Sway", f"Param{id}Sway", h.get("side", 6)),
                                      ("Wind", "ParamWind", h.get("wind", 8))):
            do("create_warp", objects=[id], id=f"{id}{kind}", name=f"{id} {kind}", **size)
            do("sway", warp=f"{id}{kind}", parameter=parameter, side=side, lift=side / 4, root=root,
               decay=h.get("decay", 2.2))
        tops[id] = f"{id}Sway"  # the first one is around the second
        # Physics takes ways below 0.1 for nothing: a short pendulum would not feel a small nod
        do("create_pendulum", name=id,
           vertices=[{"mobility": 0.95, "delay": 0.8 if h.get("behind") else 0.95, "acceleration": 1.5, "length": 15}],
           inputs=[{"parameter": p, "type": "angle", "weight": 100} for p in ("ParamAngleY", "ParamAngleZ")],
           outputs=[{"parameter": f"Param{id}Sway", "vertex": 1, "scale": 1}])
    everything = [f"{n}Move" if n in spec.get("moves", {}) else n for n in heads] + list(tops.values())
    if "turn" in spec:
        own = spec["turn"].get("is", 0)
        pairs = np.array(spec["turn"]["points"], np.float64).reshape(-1, 2, 2) * c.S
        here = pairs[:, 0] * (1 - own) + pairs[:, 1] * own
        do("create_parameter", id="ParamTurn", name="Turn", min=0, max=1, default=own)
        do("create_warp", objects=everything, id="Turn", name="Turn", columns=20, rows=20)
        do("add_keys", object="Turn", parameter="ParamTurn", at=sorted({0, own, 1}))
        for end in {0, 1} - {own}:
            do("distort", object="Turn", at={"ParamTurn": end}, grid=[lattice, lattice], frame=[0, 0, c.W, c.H],
               to=np.round(grid + bend(here, pairs[:, end], c)(grid), 2).tolist())
        everything = ["Turn"]
        for one in spec["turn"].get("lend", []):
            id, (first, last) = one["name"], one["come"]
            hide = np.array(one["hide"], np.float64) * c.S
            away = RBFInterpolator(hide[:, :2] / c.W, hide[:, 2:], kernel="linear")(grid / c.W)
            home = bend(pairs[:, 1 - own], pairs[:, own], c)(grid)
            # Shares of the way: hidden and not drawn, hidden, there, and at the other end
            shares = {0: (1, 0), round(first / 2, 4): (1, 0), first: (1, 1), last: (0, 1), 1: (0, 1)}
            at = {abs(own - share): v for share, v in shares.items()}
            do("create_warp", objects=[id], id=f"{id}Turn", name=f"{id} Turn", columns=20, rows=20)
            do("add_keys", object=f"{id}Turn", parameter="ParamTurn", at=sorted(at))
            do("add_keys", object=id, parameter="ParamTurn", at=sorted(at))
            for v, (hidden, seen) in at.items():
                do("distort", object=f"{id}Turn", at={"ParamTurn": v}, grid=[lattice, lattice], frame=[0, 0, c.W, c.H],
                   to=np.round(grid + abs(1 - own - v) * home + hidden * away, 2).tolist())
                do("change_forms", object=id, at={"ParamTurn": v}, opacity=seen)
            for other, ways in one.get("joins", {}).items():
                ways = np.array(ways, np.float64) * c.S
                along = RBFInterpolator(ways[:, :2] / c.W, ways[:, 2:], kernel="linear")(grid / c.W)
                do("create_warp", objects=[tops[other]], id=f"{other}Join", name=f"{other} Join", columns=20, rows=20)
                do("add_keys", object=f"{other}Join", parameter="ParamTurn", at=sorted(at))
                for v, (hidden, _) in at.items():
                    do("distort", object=f"{other}Join", at={"ParamTurn": v}, grid=[lattice, lattice],
                       frame=[0, 0, c.W, c.H], to=np.round(grid + (1 - hidden) * along, 2).tolist())
            everything.append(f"{id}Turn")
    if "neck" in spec:
        origin, nod = [v * c.S for v in spec["neck"]["at"]], spec["neck"].get("nod", 4)
        do("create_rotation", objects=everything, id="HeadJoint", name="Head", origin=origin)
        for id in ("ParamAngleY", "ParamAngleZ"):
            do("add_keys", object="HeadJoint", parameter=id, at=[-30, 0, 30])
            for v in (-30, 30):
                do("change_forms", object="HeadJoint", at={id: v}, rotate=nod * v / 30, about=origin)
        everything = ["HeadJoint"]
    # The chest fills: the shoulders rise and carry the head, what is farther down moves less
    do("create_warp", objects=[*everything, *body], id="Breath", name="Breath", columns=2, rows=4)
    do("add_keys", object="Breath", parameter="ParamBreath", at=[0, 1])
    up = spec.get("breath", 5) * c.S
    do("distort", object="Breath", at={"ParamBreath": 1}, grid=[1, 2], frame=[0, 0, c.W, c.H],
       to=[[x, y * c.H - part * up] for y, part in ((0, 1), (0.5, 0.95), (1, 0.4)) for x in (0, c.W)])
    # Everything on a picture of its own, so that it fades as a whole
    do("create_part", name="Whole", id="PartWhole", objects=order[::-1])
    do("change_object", object="PartWhole", offscreen=True)
    do("create_parameter", id="ParamShow", name="Show", min=0, max=1, default=1)
    do("add_keys", object="PartWhole", parameter="ParamShow", at=[0, 1])
    do("change_forms", object="PartWhole", at={"ParamShow": 0}, opacity=0)
    if hair:
        do("fit_physics")
    return script


def together(spec, here, out):
    """The finished picture of a view that was drawn without what lies behind it."""
    behind = [h["plate"] for h in spec.get("hair", []) if h.get("behind")]
    green, picture = np.float32(spec.get("green", GREEN)), None
    for file in [*behind, spec["bare"]]:
        with Image.open(f"{here}/{file}") as i:
            own = np.asarray(i.convert("RGB"), np.float32)
        a = clip01(np.abs(own - green).max(-1) / 60 - 0.2)[..., None]
        picture = own if picture is None else picture * (1 - a) + own * a
    path = f"{out}/look/together.png"
    Image.fromarray(picture.round().astype(np.uint8)).save(path)
    return os.path.relpath(path, here)


def cut(spec, here, out):
    """The layers, and what the rig has to know of them."""
    hair, states = spec.get("hair", []), spec.get("states", {})

    def name(path):
        return os.path.splitext(path)[0]

    with Image.open(f"{here}/{spec['master']}") as i:
        size = i.size
    c = Cutter(here, name(spec["master"]), scale=spec.get("scale", 1), green=tuple(spec.get("green", GREEN)),
               face=(0, 0, *size))
    bare = spec.get("bare", spec["master"])
    drawn = {p for s in states.values() for p, _ in s["pictures"] if p != "bare"}
    drawn |= {spec["neck"]["body"]} if "body" in spec.get("neck", {}) else set()
    files = [spec["master"], bare, *(h["plate"] for h in hair), *sorted(drawn)]
    for f in files:
        with Image.open(f"{here}/{f}") as i:
            if i.size != size:
                sys.exit(f"{f}: {i.size[0]} x {i.size[1]}, not the size of the master")
    mattes = dict(zip(files, c.mattes([(name(f), ()) for f in files])))

    c.put("Bare", *mattes[bare])
    for h in hair:
        rgb, a = mattes[h["plate"]]
        own = c.box(*h["box"]) if "box" in h else np.ones_like(a, bool)
        for other in hair:
            if "box" in other and other is not h and other["plate"] == h["plate"]:
                own = own & ~c.box(*other["box"])
        c.put(h["name"], rgb, a * own)
    for h in hair:
        c.match(*mattes[spec["master"]], h["name"], add=h.get("behind", False))
    if hair:
        c.match(*mattes[spec["master"]], "Bare")
    front = [h["name"] for h in hair if not h.get("behind")]
    behind = [h["name"] for h in hair if h.get("behind")]
    restore(c, [*front[::-1], "Bare", *behind[::-1]])
    for layer, m in spec.get("moves", {}).items():
        x, y, rx, ry = m["oval"]
        rgb, a = c.layers["Bare"]
        inside = 1 - np.hypot((c.X - x) / rx, (c.Y - y) / ry)
        c.put(layer, rgb, a * clip01(inside * min(rx, ry) / 5))
    shown = [(layer, s["parameter"], a, b) for n, s in states.items()
             for layer, a, b in state(c, n, s, mattes[bare], mattes)]
    patches = [layer for layer, *_ in shown]
    patches = [*spec.get("moves", {}), *patches]
    body, heads = [], ["Bare", *patches]
    if "neck" in spec:  # the head fades out over a neck that goes on behind it
        rgb, a = c.layers["Bare"]
        y = spec["neck"]["at"][1]
        keep = clip01((y + 10 - c.Y) / 20)
        under, under_a = rgb, a
        if "body" in spec["neck"]:  # tips of hair in front of the neck belong to the head
            under, under_a = mattes[spec["neck"]["body"]]
            tips = (np.minimum(luma(under), 255 * under_a) - luma(rgb) > 60) & (a > 0.5) & (c.Y > y - 40)
            keep = np.maximum(keep, soft(grow(nd.binary_opening(tips, disk(c.S)), 1.5 * c.S)))
        c.put("Body", under, under_a * (c.Y > y - 26))
        c.layers["Bare"][1] = a * keep
        body = ["Body"]

    painted = {**c.layers, " master": [c.master, np.max([a for _, a in c.layers.values()], 0)]}
    painted |= {" green": [np.float32(c.green)[None, None], None]}
    for grade in functions(spec.get("grade", []), here):
        for layer in painted.values():
            layer[0] = np.asarray(grade(layer[0]), np.float32)
    if spec.get("rim"):
        edges(c.layers, {n: [layer for layer in patches if layer.rstrip("0123456789") == n] for n in states},
              [layer for layer, id, first, _ in shown
               if any(f == "bare" and v == (first or 0) and s["parameter"] == id
                      for s in states.values() for f, v in s["pictures"])], spec["rim"] * c.S)
        rgb, a = painted[" master"]
        light.lit({"": painted[" master"]}, spec["rim"] * c.S)
        painted[" master"][0] = np.where((a > 0.5)[..., None], painted[" master"][0], rgb)
    c.save(f"{out}/layers")
    Image.fromarray(np.clip(painted[" master"][0], 0, 255).astype(np.uint8)).save(f"{out}/look/master.png")
    green = "%02X%02X%02X" % tuple(np.clip(painted[" green"][0][0, 0], 0, 255).astype(int))
    return dict(size=[c.W, c.H], order=[*behind, *body, "Bare", *patches, *front], shown=shown, body=body,
                heads=heads, green=green)


def functions(names, here):
    """The functions of "file.py:name", the files next to SPEC or next to this script."""
    for one in [names] if isinstance(names, str) else names:
        path, function = one.split(":")
        folder = here if os.path.exists(f"{here}/{path}") else os.path.dirname(os.path.abspath(__file__))
        sys.path.insert(0, folder)
        module = importlib.util.spec_from_file_location(os.path.splitext(os.path.basename(path))[0], f"{folder}/{path}")
        code = importlib.util.module_from_spec(module)
        module.loader.exec_module(code)
        yield getattr(code, function)


def edges(layers, states, at_rest, width):
    """The light on the outline. Every drawing of a state has its own outline, so each state goes for itself."""
    drawn = {layer for own in states.values() for layer in own}
    for k, own in enumerate(states.values() or [[]]):
        some = {n: v if n in own or not k else list(v) for n, v in layers.items() if n in own or n not in drawn}
        light.lit(some, width, own, next((n for n in own if n in at_rest), None))


def bind(spec, out, l2d, size, order, shown, body, heads, green):
    """The model of the layers, and pictures to look at."""
    (W, H), S = size, spec.get("scale", 1)
    hair, states = spec.get("hair", []), spec.get("states", {})
    with open(f"{out}/model.svg", "w") as f:
        f.write(f'<svg xmlns="http://www.w3.org/2000/svg" width="{W}" height="{H}" viewBox="0 0 {W} {H}">\n')
        for n in order:
            f.write(f'<g id="{n}"><image href="layers/{n}.png" x="0" y="0" width="{W}" height="{H}"/></g>\n')
        f.write("</svg>\n")
    with open(f"{out}/rig.json", "w") as f:
        script = rig(spec, SimpleNamespace(W=W, H=H, S=S), shown, body, heads, order)
        f.write("[\n" + ",\n".join(json.dumps(o) for o in script) + "\n]\n")

    def tool(*command):
        r = subprocess.run([l2d, *map(str, command)], capture_output=True, text=True)
        if r.returncode:
            sys.exit(f"l2d {command[0]}: {r.stdout}{r.stderr}")
        return r.stdout

    model = f"{out}/model.cmo3"
    notes = json.loads(tool("import", f"{out}/model.svg", model, "--replace"))["notes"]
    print("import notes:", notes)
    tool("edit", model, model, f"{out}/rig.json", "--replace")

    rest = {s["parameter"]: v for s in states.values() for p, v in s["pictures"] if p == "bare"}
    pose = [f"{k}={v}" for k, v in rest.items()]
    poses = [",".join(pose)]
    poses += [f"{s['parameter']}={v}" for s in states.values() for p, v in s["pictures"] if p != "bare"]
    poses += [f"{m['parameter']}={v}" for m in spec.get("moves", {}).values() for v in (-1, 1)]
    poses += ["ParamWind=1", "ParamWind=-1"] * bool(hair) + ["ParamAngleY=30", "ParamAngleY=-30"] * ("neck" in spec)
    if "turn" in spec:
        own = spec["turn"].get("is", 0)
        poses += [f"ParamTurn={v}" for v in ((0.3, 0.5, 0.7) if 0 < own < 1 else [abs(own - v) for v in (0.25, 0.5, 0.75)])]
    # Also at the end of a parameter: an open mouth has to be there at the loudest sound
    poses += [f"{id}=1" for id in rest]
    tool("render", model, f"{out}/look/rest.png", "--width", W, "--background", green,
         *(v for p in pose for v in ("--param", p)))
    tool("render", model, f"{out}/look/states.png", "--width", 480, "--background", "FF00FF",
         *(v for p in poses for v in ("--pose", p)))
    seen = np.asarray(Image.open(f"{out}/look/rest.png").convert("RGB"), np.float32)
    master = np.asarray(Image.open(f"{out}/look/master.png").convert("RGB"), np.float32)
    d = np.abs(master - seen).max(-1)
    print(f"whole: mean difference {d.mean():.2f} of 255, more than 40 at {100 * (d > 40).mean():.2f}%")
    found = areas(d > 40, S)
    print(f"areas that differ: {len(found)}", *(f"  at {x},{y}: {n} pixels" for x, y, n in found[:12]), sep="\n")
    side = np.hstack([master, seen, np.repeat(d[..., None] * 3, 3, -1)])
    Image.fromarray(np.clip(side, 0, 255).astype(np.uint8)).save(f"{out}/look/rest.png")



def main(file, out, again=False):
    with open(file) as f:
        spec = json.load(f)
    here, l2d = os.path.dirname(os.path.abspath(file)), os.environ.get("L2D", "l2d")
    hair, states = spec.get("hair", []), spec.get("states", {})
    numbers = [(f"box of {n}", s.get("box")) for n, s in states.items()]
    numbers += [(f"oval of {n}", m.get("oval")) for n, m in spec.get("moves", {}).items()]
    missing = [n for n, v in numbers + [("neck", spec.get("neck", {"at": 1}).get("at"))] if not v]
    if missing:
        sys.exit(f"{file}: no numbers for {', '.join(missing)}. Read them off an enlargement (plates.py zoom)")
    if isinstance(spec.get("turn", {}).get("points"), str):
        with open(f"{here}/{spec['turn']['points']}") as f:
            spec["turn"]["points"] = json.load(f)

    os.makedirs(f"{out}/look", exist_ok=True)
    saved = f"{out}/look/parts.json"
    if again:
        with open(saved) as f:
            parts = json.load(f)
    else:
        if "master" not in spec:
            spec["master"] = together(spec, here, out)
        parts = cut(spec, here, out)
        with open(saved, "w") as f:
            json.dump(parts, f)
    lend(spec, here, out, parts["order"])
    bind(spec, out, l2d, **parts)


if __name__ == "__main__":
    if len(sys.argv) not in (3, 4) or sys.argv[3:] not in ([], ["--rig"]):
        sys.exit(__doc__)
    os.makedirs(sys.argv[2], exist_ok=True)
    main(sys.argv[1], sys.argv[2], len(sys.argv) == 4)
