#!/usr/bin/env python3
"""A model for a page: pack.py MODEL.model3.json FOLDER [--texture 2048] [--quality 88]

Writes model.moc3, physics.json, texture_0.webp, … and model.json with the names of these files and all motions
and expressions. Motions are called like their files, without the endings. Needs Pillow."""
import argparse, json, os, shutil

from PIL import Image

p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
p.add_argument("model")
p.add_argument("folder")
p.add_argument("--texture", type=int, default=2048, help="longest side of a texture, never larger than it was")
p.add_argument("--quality", type=int, default=88)
a = p.parse_args()

here = os.path.dirname(os.path.abspath(a.model))
def path(name): return os.path.join(here, name)
def stem(name): return os.path.basename(name).split(".")[0]
def read(name):
    with open(path(name), encoding="utf-8-sig") as f:
        return json.load(f)

files = read(os.path.basename(a.model))["FileReferences"]
os.makedirs(a.folder, exist_ok=True)
out = {"moc": "model.moc3", "physics": None, "textures": []}
shutil.copyfile(path(files["Moc"]), f"{a.folder}/model.moc3")
if files.get("Physics"):
    out["physics"] = "physics.json"
    shutil.copyfile(path(files["Physics"]), f"{a.folder}/physics.json")
for k, name in enumerate(files["Textures"]):
    with Image.open(path(name)) as i:
        i = i.convert("RGBA")
        scale = min(1, a.texture / max(i.size))
        if scale < 1:  # with premultiplied colors, or transparent pixels darken the edges
            i = i.convert("RGBa").resize([round(v * scale) for v in i.size], Image.BOX).convert("RGBA")
        i.save(f"{a.folder}/texture_{k}.webp", quality=a.quality, method=4)
    out["textures"].append(f"texture_{k}.webp")
out["motions"] = {stem(m["File"]): read(m["File"]) for group in files.get("Motions", {}).values() for m in group}
out["expressions"] = {e["Name"]: read(e["File"]) for e in files.get("Expressions", [])}
with open(f"{a.folder}/model.json", "w") as f:
    json.dump(out, f, separators=(",", ":"))
for name in sorted(os.listdir(a.folder)):
    print(f"{os.path.getsize(f'{a.folder}/{name}') / 1000:8.1f} KB  {name}")
print("motions:", ", ".join(out["motions"]) or "none", "| expressions:", ", ".join(out["expressions"]) or "none")
