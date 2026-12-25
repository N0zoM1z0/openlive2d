"""Write playback scripts for oracle/PlayOracle.java and crates/play/tests.

Usage: python3 -I tools/re/play_scripts.py    (output: re-cache/oracle/play/*.txt)
Three scripts per sample model: every motion on its own; a mixture of motions,
expressions, physics, pose groups, blinking and breathing at uneven frame times;
and made-up files with the features that no sample uses.
"""
import json
import pathlib
import random

CACHE = pathlib.Path(__file__).resolve().parents[2] / "re-cache"
OUT = CACHE / "oracle" / "play"
OUT.mkdir(parents=True, exist_ok=True)

MADE = OUT / "made"
MADE.mkdir(exist_ok=True)


def made_motion(rng, parameters, parts):
    """All targets and segment kinds, free control points, own fades, events."""
    length = rng.uniform(1.5, 4)

    def curve(target, name, low, high):
        time, numbers = 0.0, [0, rng.uniform(low, high)]
        while time < length:
            end = min(time + rng.uniform(0.1, 0.9), length)
            kind = rng.randint(0, 3)
            numbers.append(kind)
            if kind == 1:
                a, b = sorted(rng.uniform(time, end) for _ in range(2))
                numbers += [a, rng.uniform(low, high), b, rng.uniform(low, high)]
            numbers += [end, rng.uniform(low, high)]
            time = end if length - end > 0.02 else length
        made = {"Target": target, "Id": name, "Segments": numbers}
        for key in ("FadeInTime", "FadeOutTime"):
            if target == "Parameter" and rng.random() < 0.3:
                made[key] = rng.choice([0, 0.2, 0.7])
        return made

    curves = [curve("Model", name, 0, 1) for name in ("EyeBlink", "LipSync", "Opacity")]
    curves += [curve("Parameter", name, -20, 20) for name in parameters if rng.random() < 0.6]
    curves += [curve("PartOpacity", name, -1, 1) for name in parts]
    return {"Version": 3, "Meta": {
        "Duration": length, "Fps": 30, "Loop": True, "AreBeziersRestricted": False,
        "CurveCount": len(curves), "TotalSegmentCount": 9999, "TotalPointCount": 29999,
        "UserDataCount": 3, "TotalUserDataSize": 3, "FadeInTime": 0.3, "FadeOutTime": 0.6,
    }, "Curves": curves, "UserData": [{"Time": k * length / 3, "Value": "e"} for k in range(3)]}


def made_physics(rng, physics):
    """Another step rate, all input types, partial weights, reflection."""
    physics["Meta"]["Fps"] = rng.choice([15, 50, 120])
    for s in physics["PhysicsSettings"]:
        for i in s["Input"]:
            i.update(Type=rng.choice(["X", "Y", "Angle"]), Reflect=rng.random() < 0.5)
        for o in s["Output"]:
            o.update(Weight=rng.choice([30, 80, 100]), Reflect=rng.random() < 0.5,
                     Type=rng.choice(["Angle", "Angle", "Angle", "X", "Y"]))
    return physics


for settings in sorted((CACHE / "samples").rglob("*.model3.json")):
    model = json.loads(settings.read_text(encoding="utf-8-sig"))
    files = model["FileReferences"]
    rng = random.Random(settings.name)

    def rel(name):
        return (settings.parent / name).relative_to(CACHE).as_posix()

    groups = {g["Name"]: g["Ids"] for g in model.get("Groups", []) if g["Target"] == "Parameter"}
    effects = [f"{word}\t" + "\t".join(groups[name])
               for word, name in (("eyes", "EyeBlink"), ("lips", "LipSync")) if groups.get(name)]
    motions = [m for g in files.get("Motions", {}).values() for m in g]
    listed = {(settings.parent / m["File"]).resolve() for m in motions}
    motions += [{"File": p.relative_to(settings.parent).as_posix()}
                for p in sorted(settings.parent.rglob("*.motion3.json")) if p.resolve() not in listed]
    expressions = files.get("Expressions", [])

    def motion(m, loop=False):
        return (f"motion\t{rel(m['File'])}\t{'loop' if loop else 'once'}"
                f"\t{m.get('FadeInTime', -1)}\t{m.get('FadeOutTime', -1)}")

    name = settings.name.removesuffix(".model3.json")
    head = [f"model\t{rel(files['Moc'])}"]
    lines = list(head)
    for m in motions:
        length = json.loads((settings.parent / m["File"]).read_text(encoding="utf-8-sig"))["Meta"]["Duration"]
        lines += ["begin", *effects, motion(m), f"step\t{1 / 30:.9f}\t{int(min(length + 0.3, 5) * 30)}"]
    if motions:
        (OUT / f"{name}-each.txt").write_text("\n".join(lines) + "\n")

    lines = head + ["begin", *effects]
    lines += [f"{word}\t{rel(files[key])}" for word, key in (("physics", "Physics"), ("pose", "Pose")) if key in files]
    lines += ["breath", "blink", "step\t0.016666667\t200"]
    for _ in range(30):
        what = rng.random()
        if what < 0.5 and motions:
            lines.append(motion(rng.choice(motions), rng.random() < 0.4))
        elif expressions:
            lines.append(f"expression\t{rel(rng.choice(expressions)['File'])}")
        lines.append(f"step\t{rng.choice([1 / 60, 1 / 30, 1 / 24, 0.007, 0.05]):.9f}\t{rng.randint(5, 60)}")
    # A pause that is long for physics, then loops for a while.
    lines.append("step\t6.5\t1")
    if motions:
        shortest = min(motions, key=lambda m: (settings.parent / m["File"]).stat().st_size)
        lines += [motion(shortest, True), f"step\t{1 / 30:.9f}\t400"]
    (OUT / f"{name}-mix.txt").write_text("\n".join(lines) + "\n")

    if "DisplayInfo" not in files:
        continue
    display = json.loads((settings.parent / files["DisplayInfo"]).read_text(encoding="utf-8-sig"))
    parameters = [p["Id"] for p in display["Parameters"]]
    parts = [p["Id"] for p in display["Parts"]][:6]

    def write(what, data):
        path = MADE / f"{name}-{what}.json"
        path.write_text(json.dumps(data))
        return path.relative_to(CACHE).as_posix()

    lines = head + ["begin", "eyes\t" + "\t".join(parameters[3:6]), "lips\t" + "\t".join(parameters[4:8])]
    if "Physics" in files:
        physics = json.loads((settings.parent / files["Physics"]).read_text(encoding="utf-8-sig"))
        lines.append("physics\t" + write("physics", made_physics(rng, physics)))
    if len(parts) == 6:
        # The second group has no part that is on at the beginning of a motion.
        a, b, c, d, e, f = parts
        pose = {"FadeInTime": rng.choice([0, 0.4]), "Groups": [
            [{"Id": a, "Link": [e]}, {"Id": b, "Link": []}], [{"Id": c, "Link": [f]}, {"Id": d}]]}
        for p in pose["Groups"][1]:
            p.setdefault("Link", [])
        lines.append("pose\t" + write("pose", pose))
    lines.append("blink")
    for k in range(5):
        path = write(f"motion{k}", made_motion(rng, parameters, parts))
        lines.append(f"motion\t{path}\t{rng.choice(['loop', 'once'])}\t-1\t-1")
        path = write(f"expression{k}", {"Type": "Live2D Expression", "FadeInTime": rng.choice([0, 0.5]),
                     "FadeOutTime": 0.4, "Parameters": [
                         {"Id": i, "Value": rng.uniform(-3, 3), "Blend": rng.choice(["Add", "Multiply", "Overwrite"])}
                         for i in parameters if rng.random() < 0.3]})
        lines += [f"step\t0.02\t{rng.randint(1, 90)}", f"expression\t{path}",
                  f"step\t{rng.choice([0.011, 1 / 30, 0.09]):.9f}\t{rng.randint(20, 150)}"]
    (OUT / f"{name}-made.txt").write_text("\n".join(lines) + "\n")
print(len(list(OUT.glob("*.txt"))), "scripts")
