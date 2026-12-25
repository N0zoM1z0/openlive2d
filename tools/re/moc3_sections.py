"""Derive the moc3 section table from the reference's exporter (output: re-cache/).

Usage: python3 -I tools/re/moc3_sections.py > re-cache/moc3-sections.tsv
Needs re-cache/ from scripts/re-dump.sh and `javap`. Columns: section number, first
format version, serializer kind, access path and holder class with getter, element type.
"""
import pathlib
import re
import subprocess

CACHE = pathlib.Path(__file__).resolve().parents[2] / "re-cache"
PKG = "com.live2d.cubism.doc.model.exporter"
SRC = CACHE / "src-model" / PKG.replace(".", "/")

text = (SRC / "C.kt").read_text(encoding="utf-8")
order, version = [("eb", None, 1), ("dZ", None, 1)], 1
for line in text.splitlines():
    if m := re.search(r"CMocExportFormat\.V(\d)_(\d\d)_00\.a\(\)\)", line):
        version = {"303": 2, "402": 4, "500": 5, "503": 6}.get(m[1] + m[2], version)
    if m := re.search(r"var2\.add\((e[ade])\((?:\d+, )*(?:[\w.]+\.)?(\w+)\.a\b", line):
        order.append((m[1], m[2], version))

names = [f"{PKG}.{c}" for _, c, _ in order if c]
out = subprocess.run(["javap", "-p", "-c", "-cp", str(CACHE / "Live2D_Cubism.jar"), *names],
                     capture_output=True, text=True, check=True).stdout
chains, types = {}, {}
for part in re.split(r"^(?=[\w ]*class com\.live2d)", out, flags=re.M)[1:]:
    cls = re.search(r"class [\w.]*\.(\w+) ", part)[1]
    calls = re.findall(r"invokevirtual #\d+\s+// Method (?:[\w/]+/)?(\w+)\.(\w+):\(\)L?", part)
    chains[cls] = [c for c in calls if c[0] != cls]
    types[cls] = re.search(r"Function1<[\w.]+, (?:java\.util\.List<)?(?:[a-z]\w*\.)*([\w$]+)", part)[1]

for i, (kind, cls, since) in enumerate(order):
    path = chains.get(cls)
    where = f"{'.'.join(m for _, m in path[:-1])}:{'.'.join(path[-1])}" if path else "-"
    print(i, since, kind, where, types.get(cls, "-"), sep="\t")
