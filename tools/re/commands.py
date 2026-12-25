"""Check that every command of the reference belongs to a roadmap item.

    python3 -I tools/re/commands.py re-cache/Live2D_Cubism.jar [ITEM]

Prints how many commands each item covers, or the commands of one item.
Fails when a command has no item, or an item is not in ROADMAP.md.
"""

import pathlib
import re
import sys
import zipfile

here = pathlib.Path(__file__).parent


def commands(jar):
    """Command names in all classes but the license code, which stays closed."""
    found = set()
    with zipfile.ZipFile(jar) as z:
        for name in z.namelist():
            if name.startswith("com/live2d/c/") or not re.match(
                r"com/live2d/.*\.class$", name
            ):
                continue
            for m in re.findall(rb"CMD_([A-Za-z0-9_]+)", z.read(name)):
                found.add(m.decode())
    return found


def rules():
    for line in (here / "commands.map").read_text().splitlines():
        if line and not line.startswith("#"):
            item, patterns = line.split("\t")
            yield item, re.compile("|".join(f"(?:{p})" for p in patterns.split()))


def main():
    table = list(rules())
    items = {item: [] for item, _ in table}
    lost = []
    for c in sorted(commands(sys.argv[1])):
        item = next((i for i, p in table if p.fullmatch(c)), None)
        (items[item] if item else lost).append(c)
    if len(sys.argv) > 2:
        print("\n".join(items[sys.argv[2]]))
        return 0
    for item, own in items.items():
        print(f"{len(own):4} {item}")
    print(f"{sum(map(len, items.values())):4} in total")
    roadmap = (here / "../../ROADMAP.md").read_text()
    unknown = [i for i in items if not i.startswith("-") and f"`{i}`" not in roadmap]
    if unknown:
        print("not in ROADMAP.md:", " ".join(unknown))
    if lost:
        print("without an item:", " ".join(lost))
    return 1 if lost or unknown else 0


sys.exit(main())
