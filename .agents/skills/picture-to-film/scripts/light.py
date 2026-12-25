#!/usr/bin/env python3
"""Night light on the layers of a character: dark hair, dim cool skin, a bright rim where lights are behind.

  light.py LAYERS_FOLDER OUT_FOLDER [--rim 5] [--from 1,0.5]

A character that is painted by day and stands before a night sky looks pasted on: in the drawn original the
hair is almost black, the skin is a third darker than in the light, and the outline towards the lights glows
instead of being black. `view.py` does the same with "grade": "light.py:night" and "rim": 5 in its SPEC; this
command is for the layers of `cut.py`, before `l2d import`.
"""
import argparse
import os
import sys

import numpy as np
from PIL import Image
from scipy import ndimage as nd

LUMA = np.array([0.299, 0.587, 0.114], np.float32)
# What the night leaves of red, green and blue, by brightness: shadows get bluer than what is lit
SHADE = ([40, 130, 190], [[0.62, 0.86, 1.3], [0.72, 0.8, 1.06], [0.81, 0.835, 0.905]])
RIM = np.array([205, 232, 255], np.float32)
# How bright things stay, by their own brightness: ink and hair go down, light in the eyes stays
CURVE = ([0, 45, 75, 115, 165, 246, 254], [0.25, 0.27, 0.42, 0.74, 0.95, 1.0, 1.16])


def night(rgb):
    """The colors of a picture (0 to 255) at night. Strong violet and blue, the eyes, stay brighter."""
    rgb = np.asarray(rgb, np.float32)
    luma = rgb @ LUMA
    gain = np.interp(luma, *CURVE)
    vivid = np.clip((rgb[..., 2] - rgb[..., 1] - 45) / 40, 0, 1)
    gain = gain * (1 - vivid) + np.maximum(gain, 0.98) * vivid
    shade = np.stack([np.interp(luma, SHADE[0], one) for one in zip(*SHADE[1])], -1)
    return np.clip(rgb * gain[..., None] * shade, 0, 255).astype(np.float32)


def rim(alpha, width, towards=(1, 0.5), color=RIM, strength=0.95):
    """How much light the edge of a silhouette gets, 0 to 1: most where the edge looks `towards` the lights
    (x to the right, y down). The border of the picture is no edge."""
    w = int(np.ceil(4 * width))
    a = np.pad(alpha, w, mode="edge")
    solid = a > 0.5
    inside = nd.distance_transform_edt(solid)
    wide = nd.gaussian_filter(a, 1.6 * width)
    gy, gx = np.gradient(wide)
    n = np.maximum(np.hypot(gx, gy), 1e-6)
    t = np.array(towards, np.float32) / np.hypot(*towards)
    facing = np.clip(0.42 + 0.75 * -(gx * t[0] + gy * t[1]) / n, 0.12, 1)
    ramp = np.clip(1.25 - inside / width, 0, 1) * solid + (~solid)
    out = strength * facing * ramp
    return out[w:-w, w:-w].astype(np.float32)


def lit(layers, width, states=(), rest=None, **light):
    """Put the rim into layers {name: [rgb, alpha]}. The drawings of a state (a closed and an open mouth) have
    outlines of their own; only the one named `rest` belongs to the silhouette of the others."""
    others = [a for n, (_, a) in layers.items() if n not in states or n == rest]
    whole = np.max(others, axis=0)
    always = [a for n, (_, a) in layers.items() if n not in states]
    base = np.max(always, axis=0) if always else whole
    common = rim(whole, width, **light)
    for name, layer in layers.items():
        r = common if name not in states or name == rest else rim(np.maximum(base, layer[1]), width, **light)
        layer[0] = layer[0] + (RIM - layer[0]) * r[..., None]


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("folder")
    p.add_argument("out")
    p.add_argument("--rim", type=float, default=5, help="width in pixels of the layers, 0 for none")
    p.add_argument("--from", dest="towards", default="1,0.5", help="where the lights are, x to the right, y down")
    a = p.parse_args()
    os.makedirs(a.out, exist_ok=True)
    layers, whole = {}, None
    for f in sorted(f for f in os.listdir(a.folder) if f.endswith(".png")):
        with Image.open(f"{a.folder}/{f}") as i:
            layers[f] = i.convert("RGBA")
        alpha = np.asarray(layers[f].getchannel("A"))
        if whole is not None and alpha.shape != whole.shape:
            sys.exit(f"{f}: not the size of the other layers")
        whole = alpha.copy() if whole is None else np.maximum(whole, alpha)
    edge = None
    if a.rim:
        edge = rim(whole / np.float32(255), a.rim, tuple(float(v) for v in a.towards.split(",")))
    for f, i in layers.items():
        x0, y0, x1, y1 = box = i.getbbox() or (0, 0, 1, 1)
        v = np.array(i.crop(box))
        rgb = night(v[..., :3])
        if a.rim:
            rgb += (RIM - rgb) * edge[y0:y1, x0:x1, None]
        v[..., :3] = np.clip(rgb + 0.5, 0, 255)
        i.paste(Image.fromarray(v), box)
        i.save(f"{a.out}/{f}", compress_level=3)
    print(f"{a.out}: {len(layers)} layers")


if __name__ == "__main__":
    main()
