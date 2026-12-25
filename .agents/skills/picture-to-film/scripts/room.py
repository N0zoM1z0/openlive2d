#!/usr/bin/env python3
"""Make a background of a picture: out of focus, with soft light that comes and goes, and dust.

  room.py PICTURE.png FOLDER [--blur 7] [--beams X0,X1,X2,X3 ...] [--light FFF4DC] [--dust 26]
  room.py NIGHT.png FOLDER --bokeh 26 [--below 560] [--dust 0]

FOLDER gets room.svg with its pictures, room.json with the operations and room.cmo3, which is the
model for the scene: ParamSun 0..1 is the light, ParamDust -1..1 lets the dust drift. A beam goes from
X0..X1 at the top to X3..X2 at the bottom of a picture 1920 wide. A sharp background, and light with
sharp edges, take the eye away from the character.

--bokeh is for a city at night: a lens out of focus does not smear a lamp, it makes a clear disc of it. Every lamp
below the line --below becomes a disc of about this radius, most of them warm, on a dark ground; ParamTwinkle -1..1
lets some go up while others go down, ParamSun is the haze above the city.
"""
import argparse
import json
import os
import random
import subprocess
import sys

import numpy as np
from PIL import Image, ImageDraw, ImageFilter
from scipy import ndimage as nd

W, H = 1920, 1080


LAMPS = [((255, 176, 92), 0.30), ((255, 226, 178), 0.26), ((255, 112, 118), 0.16), ((120, 232, 226), 0.17),
         ((206, 226, 255), 0.11)]


def bokeh(i, folder, radius, below):
    """The dark ground, three pictures of discs and the haze."""
    rgb = np.asarray(i, np.float32)
    luma = nd.gaussian_filter(rgb @ np.float32([0.3, 0.59, 0.11]), 1.5)
    lamp = np.clip(luma - nd.gaussian_filter(luma, 14), 0, None)
    y = np.arange(H, dtype=np.float32)[:, None, None]
    city = np.clip((y - below - 10) / 130, 0, 1)
    ground = np.stack([nd.gaussian_filter(rgb[..., k], 34) for k in range(3)], -1) * [0.16, 0.34, 0.42]
    sky = np.stack([nd.gaussian_filter(rgb[..., k], 1.2) for k in range(3)], -1)
    Image.fromarray(np.clip(sky * (1 - city) + ground * city, 0, 255).astype(np.uint8)).save(f"{folder}/room.png")

    r = np.random.default_rng(8)
    # Lamps come in groups with dark between them; without that the discs look like confetti
    crowd = nd.gaussian_filter(np.minimum(lamp, 60) * (y[..., 0] > below), 2 * radius)
    crowd = np.clip(crowd / np.percentile(crowd[below:], 97), 0, 1) ** 1.15
    peaks = np.argwhere((lamp == nd.maximum_filter(lamp, 9)) & (lamp > 9))
    peaks = peaks[(peaks[:, 0] > below + 0.3 * radius)]
    at = tuple(peaks.T)
    peaks = peaks[np.argsort(-(lamp[at] + 60) * (0.1 + crowd[at]) * r.uniform(0.6, 1.4, len(peaks)))]
    taken, sheets = [], np.zeros((3, H, W, 3), np.float32)
    colors, weights = [np.float32(c) for c, _ in LAMPS], [w for _, w in LAMPS]
    for py, px in peaks:
        near = np.clip((py - below) / (H - below), 0, 1)  # lamps far away, below the horizon, are smaller
        size = radius * (0.62 + 0.5 * near) * r.uniform(0.85, 1.12)
        if any((py - a) ** 2 + (px - b) ** 2 < ((0.72 - 0.4 * crowd[py, px]) * max(size, c)) ** 2 for a, b, c in taken):
            continue
        taken.append((py, px, size))
        n = int(size) + 3
        y0, y1, x0, x1 = max(py - n, 0), min(py + n + 1, H), max(px - n, 0), min(px + n + 1, W)
        d = np.hypot(*np.mgrid[y0 - py:y1 - py, x0 - px:x1 - px])
        disc = np.clip(size - d + 0.5, 0, 1) * (0.78 + 0.3 * np.clip(1 - np.abs(d - size + 2.5) / 3, 0, 1))
        own = rgb[max(py - 2, 0):py + 3, max(px - 2, 0):px + 3].reshape(-1, 3).mean(0)
        color = 0.75 * colors[r.choice(len(colors), p=weights)] + 0.25 * own * 255 / max(own.max(), 1)
        power = np.interp(lamp[py, px], [9, 60, 120], [0.5, 0.8, 1.2]) * (0.12 + 0.6 * crowd[py, px]) * r.uniform(0.6, 1.25)
        sheets[r.integers(3), y0:y1, x0:x1] += disc[..., None] * color * power
        if len(taken) == 360:
            break
    names = []
    for k, sheet in enumerate(sheets):
        sheet = np.stack([nd.gaussian_filter(sheet[..., j], 0.8) for j in range(3)], -1)
        alpha = np.clip(sheet.max(-1), 4, 255)  # nowhere empty: the mesh would leave parts of lonely discs out
        color = np.minimum(sheet / alpha[..., None], 1) * 255
        names.append(f"Lamps{k}")
        Image.fromarray(np.dstack([color, alpha]).astype(np.uint8)).save(f"{folder}/{names[-1]}.png")
    haze = np.stack([nd.gaussian_filter(sheets.sum(0)[..., j], (45, 90)) for j in range(3)], -1)
    haze = haze * [0.5, 0.75, 0.85] + 0
    alpha = np.clip(haze.max(-1) * 0.8, 0, 255)
    Image.fromarray(np.dstack([haze / np.maximum(haze.max(-1, keepdims=True), 1e-3) * 255, alpha]).astype(np.uint8)
                    ).save(f"{folder}/beams.png")
    print(f"{len(taken)} lamps")
    return names


def beams(a):
    """Slanted light from above."""
    light = Image.new("L", (W, H))
    for beam in a.beams:
        x0, x1, x2, x3 = (int(v) for v in beam.split(","))
        one = Image.new("L", (W, H))
        ImageDraw.Draw(one).polygon([(x0, -80), (x1, -80), (x2, H + 80), (x3, H + 80)], fill=70)
        one = one.filter(ImageFilter.GaussianBlur(45))
        light = Image.composite(Image.new("L", (W, H), 90), light, one)
    fade = Image.linear_gradient("L").resize((W, H)).point(lambda v: 255 - v * 3 // 4)
    picture = Image.new("RGB", (W, H), "#" + a.light)
    picture.putalpha(Image.composite(light, Image.new("L", (W, H)), fade))
    picture.save(f"{a.folder}/beams.png")


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("picture")
    p.add_argument("folder")
    p.add_argument("--blur", type=float, default=7)
    p.add_argument("--beams", nargs="*", default=["0,520,1120,340", "640,960,1520,1140"])
    p.add_argument("--light", default="FFF4DC")
    p.add_argument("--dust", type=int, default=26)
    p.add_argument("--bokeh", type=float, default=0, help="radius of a lamp in pixels of the 1920 wide picture")
    p.add_argument("--below", type=int, default=H // 2, help="the horizon: lamps are only below it")
    a = p.parse_args()
    os.makedirs(a.folder, exist_ok=True)

    i = Image.open(a.picture).convert("RGB")
    m = round(i.width / 400)  # generated pictures often have a dark rim
    i = i.crop((m, m, i.width - m, i.height - m))
    scale = max(W / i.width, H / i.height)
    i = i.resize((round(i.width * scale), round(i.height * scale)), Image.LANCZOS)
    x, y = (i.width - W) // 2, (i.height - H) // 2
    i, lamps = i.crop((x, y, x + W, y + H)), []
    if a.bokeh:
        lamps = bokeh(i, a.folder, a.bokeh, a.below)
    else:
        i.filter(ImageFilter.GaussianBlur(a.blur)).save(f"{a.folder}/room.png")
        beams(a)

    plus = 'style="mix-blend-mode: plus-lighter"'
    r, groups = random.Random(5), "".join(
        f'<g id="{n}" {plus}><image href="{n}.png" x="0" y="0" width="{W}" height="{H}"/></g>\n' for n in lamps)
    dust = ("DustNear", "DustFar") if a.dust else ()
    for name in dust:
        big = 7 if name == "DustNear" else 4
        dots = "".join(f'<circle cx="{r.uniform(60, W - 60):.0f}" cy="{r.uniform(60, H - 60):.0f}" '
                       f'r="{r.uniform(0.6, 1) * big:.1f}" fill="url(#dot)" opacity="{r.uniform(0.3, 0.8):.2f}"/>'
                       for _ in range(a.dust // 2))
        groups += f'<g id="{name}" {plus}>{dots}</g>\n'
    with open(f"{a.folder}/room.svg", "w") as f:
        f.write(f'''<svg xmlns="http://www.w3.org/2000/svg" width="{W}" height="{H}" viewBox="0 0 {W} {H}">
<defs><radialGradient id="dot"><stop offset="0" stop-color="#fff"/>
<stop offset="0.45" stop-color="#{a.light}" stop-opacity="0.55"/>
<stop offset="1" stop-color="#{a.light}" stop-opacity="0"/></radialGradient></defs>
<g id="Picture"><image href="room.png" x="0" y="0" width="{W}" height="{H}"/></g>
<g id="Light" {plus}><image href="beams.png" x="0" y="0" width="{W}" height="{H}"/></g>
{groups}</svg>
''')
    script = [
        {"do": "create_parameter", "id": "ParamSun", "name": "Light", "min": 0, "max": 1, "default": 0.7},
        {"do": "add_keys", "object": "Light", "parameter": "ParamSun", "at": [0, 1]},
        {"do": "change_forms", "object": "Light", "at": {"ParamSun": 0}, "opacity": 0.35},
        {"do": "create_parameter", "id": "ParamDust", "name": "Dust", "min": -1, "max": 1, "default": 0}]
    if lamps:
        script += [{"do": "create_parameter", "id": "ParamTwinkle", "name": "Twinkle", "min": -1, "max": 1, "default": 0}]
        for name, at in zip(lamps, ((1, 0.8, 0.6), (0.6, 0.8, 1), (0.95, 0.7, 0.95))):
            script += [{"do": "add_keys", "object": name, "parameter": "ParamTwinkle", "at": [-1, 0, 1]}]
            script += [{"do": "change_forms", "object": name, "at": {"ParamTwinkle": v}, "opacity": o}
                       for v, o in zip((-1, 0, 1), at)]
    for name, side in zip(dust, (14, -8)):
        script += [{"do": "create_warp", "objects": [name], "id": f"{name}Warp", "name": name, "columns": 4, "rows": 4},
                   {"do": "sway", "warp": f"{name}Warp", "parameter": "ParamDust", "side": side, "lift": 10,
                    "decay": 1}]
    with open(f"{a.folder}/room.json", "w") as f:
        f.write("[\n" + ",\n".join("  " + json.dumps(o) for o in script) + "\n]\n")

    l2d = os.environ.get("L2D", "l2d")
    for command in (["import", "room.svg", "room.cmo3"], ["edit", "room.cmo3", "room.cmo3", "room.json"]):
        done = subprocess.run([l2d, *command, "--replace"], cwd=a.folder, capture_output=True, text=True)
        if done.returncode:
            sys.exit(done.stdout + done.stderr)
    print(f"{a.folder}/room.cmo3")


if __name__ == "__main__":
    main()
