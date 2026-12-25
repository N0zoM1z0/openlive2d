#!/usr/bin/env python3
"""Pictures and numbers that show whether a model is still the picture it was made of.

  look.py MODEL.cmo3 MASTER.png LAYERS OUT

LAYERS is the folder of cut.py: the areas of the face come from it. OUT gets

  rest-body.png, rest-head.png, rest-face.png   the master | the model at rest | the difference x 3
  head.png, eyes.png, mouth.png                 poses side by side, one row each

It also lists the areas that differ, largest first, with their place in the master. Edges always differ by
a line, that is harmless. An area is a missing tip, a hole or a wrong layer.

Look at every picture. The numbers do not see a wrong shape.
"""
import os
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor

import numpy as np
from PIL import Image
from scipy import ndimage as nd

GREEN = "7DDC8A"
HEAD = ["", "ParamAngleX=-30", "ParamAngleX=30", "ParamAngleY=30", "ParamAngleY=-30",
        "ParamAngleZ=20,ParamHairSide=1,ParamHairBack=1"]
EYES = ["", "ParamEyeLOpen=0.7,ParamEyeROpen=0.7", "ParamEyeLOpen=0.4,ParamEyeROpen=0.4",
        "ParamEyeLOpen=0,ParamEyeROpen=0", "ParamEyeLOpen=0,ParamEyeROpen=0,ParamEyeLSmile=1,ParamEyeRSmile=1",
        "ParamEyeBallX=1", "ParamEyeBallX=-1,ParamEyeBallY=-1"]
MOUTH = ["", "ParamMouthOpenY=0.06", "ParamMouthOpenY=0.12", "ParamMouthOpenY=0.3",
         "ParamMouthOpenY=0.6,ParamMouthForm=0.4", "ParamMouthOpenY=0.9,ParamMouthForm=-0.4", "ParamMouthForm=1",
         "ParamMouthForm=-1"]


def extent(layers, names, margin):
    boxes = [Image.open(f"{layers}/{n}.png").getchannel("A").point(lambda v: 255 * (v > 20)).getbbox() for n in names]
    a, b = np.min([b[:2] for b in boxes], 0) - margin, np.max([b[2:] for b in boxes], 0) + margin
    return [int(v) for v in (*np.maximum(a, 0), *b)]


def areas(different, scale):
    """The places where more than a line is different: (x, y, pixels), all in pixels of the master."""
    r = 1.5 * scale
    y, x = np.mgrid[-int(r):int(r) + 1, -int(r):int(r) + 1]
    thick = nd.binary_opening(different, x * x + y * y <= r * r + 1)
    names, _ = nd.label(nd.binary_dilation(thick, iterations=round(r)))
    found = []
    for k, (rows, columns) in enumerate(nd.find_objects(names), 1):
        size = (thick[rows, columns] & (names[rows, columns] == k)).sum() / scale ** 2
        found.append((round((columns.start + columns.stop) / 2 / scale), round((rows.start + rows.stop) / 2 / scale),
                      round(size)))
    return sorted(found, key=lambda f: -f[2])


def main(model, master, layers, out):
    os.makedirs(out, exist_ok=True)
    l2d = os.environ.get("L2D", "l2d")

    def render(name, *options, background="FFFFFF"):
        r = subprocess.run([l2d, "render", model, f"{out}/{name}.png", "--background", background, *options],
                           capture_output=True, text=True)
        if r.returncode:
            sys.exit(r.stdout + r.stderr)

    def sheet(name, box, width, poses):
        x0, y0, x1, y1 = box
        render(name, "--width", str(width), "--area", f"{x0},{y0},{x1 - x0},{y1 - y0}",
               *(v for p in poses for v in ("--pose", p)))

    size = Image.open(f"{layers}/Skin.png").size
    face = extent(layers, ["Skin"], 20)
    eyes = {s: extent(layers, ["EyeWhite" + s, "LashUpper" + s, "Brow" + s], 14) for s in "RL"}
    mouth = extent(layers, ["MouthLine"], 26)
    mouth[3] += 40
    head = extent(layers, ["HairFront", "Skin"], 60)
    with ThreadPoolExecutor(3) as pool:
        for job in (pool.submit(render, "rest", "--width", str(size[0]), background=GREEN),
                    pool.submit(sheet, "head", head, 420, HEAD), pool.submit(sheet, "eyes-R", eyes["R"], 380, EYES),
                    pool.submit(sheet, "eyes-L", eyes["L"], 380, EYES), pool.submit(sheet, "mouth", mouth, 330, MOUTH)):
            job.result()

    m = Image.open(master).convert("RGB")
    scale = size[0] / m.width
    m = m.resize(size, Image.BICUBIC)
    rest = Image.open(f"{out}/rest.png").convert("RGB")
    d = np.abs(np.asarray(m, int) - np.asarray(rest, int)).max(-1)
    x0, y0, x1, y1 = face
    for what, part in (("whole", d), ("face", d[y0:y1, x0:x1])):
        print(f"{what}: mean difference {part.mean():.2f} of 255, more than 40 at {100 * (part > 40).mean():.2f}%")
    found = areas(d > 40, scale)
    print(f"areas that differ: {len(found)}")
    for x, y, pixels in found[:20]:
        where = "face or hair around it" if x0 <= x * scale < x1 and y0 <= y * scale < y1 else "elsewhere"
        print(f"  at {x},{y}: {pixels} pixels, {where}")
    shown = Image.fromarray(np.clip(d * 3, 0, 255).astype(np.uint8)).convert("RGB")
    for name, box in (("body", (0, face[3], *size)), ("head", head), ("face", face)):
        w = 640
        h = round((box[3] - box[1]) * w / (box[2] - box[0]))
        side = Image.new("RGB", (3 * w, h))
        for k, i in enumerate((m, rest, shown)):
            side.paste(i.crop(box).resize((w, h), Image.LANCZOS), (k * w, 0))
        side.save(f"{out}/rest-{name}.png")


if __name__ == "__main__":
    if len(sys.argv) != 5:
        sys.exit(__doc__)
    main(*sys.argv[1:])
