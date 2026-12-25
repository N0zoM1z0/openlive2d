#!/usr/bin/env python3
"""Make the three pictures move: scripts for `l2d edit`, one list of operations each.

    rig.py FOLDER      writes fox-1.json to fox-4.json, firefly.json and night.json

All places are pixels of the canvas, as in the pictures.
"""
import json
import os
import sys

SIDES = (("L", 1), ("R", -1))  # of the character; L is on the right of the picture
script = []


def do(what, **arguments):
    script.append({"do": what, **arguments})


def save(name):
    folder = sys.argv[1] if len(sys.argv) > 1 else "."
    with open(os.path.join(folder, name), "w") as out:
        out.write("[\n" + ",\n".join("  " + json.dumps(op) for op in script) + "\n]\n")
    script.clear()


def parameter(id, name, low, high, default=0):
    do("create_parameter", id=id, name=name, min=low, max=high, default=default)


def keys(thing, id, at):
    do("add_keys", object=thing, parameter=id, at=at)


def form(thing, id, value, **change):
    do("change_forms", object=thing, at={id: value}, **change)


def both(thing, id, change, size=1):
    """Three keys, with a change for each side."""
    keys(thing, id, [-size, 0, size])
    for side in (-1, 1):
        form(thing, id, side * size, **change(side))


# Which deformers the figure gets ----------------------------------------------------

roles = {
    "head": "FoxEarL FoxEarR HairSideL HairSideR HairFront HairBack Tuft Flower Tassel",
    "face": "Skin HairShade LightFace BlushL BlushR",
    "nose": "Nose", "mouth": "Mouth", "brow L": "BrowL", "brow R": "BrowR", "neck": "Neck",
    "eye L": "EyeWhiteL LashUpperL LashLowerL CreaseL", "eyeball L": "IrisL EyeLightL",
    "eye R": "EyeWhiteR LashUpperR LashLowerR CreaseR", "eyeball R": "IrisR EyeLightR",
    # The arms get joints of their own below.
    "upper body": "Torso CollarL CollarR UpperArmL SleeveLBack ForearmL HandL SleeveL SleeveR HandR",
    "lower body": "Skirt Bow Tail",
}
do("build_deformers", guess=False,
   roles={mesh: role for role, meshes in roles.items() for mesh in meshes.split()})
save("fox-1.json")

# With the networks of an installed reference; see build.sh for the way without.
do("turn_face")
save("fox-2.json")

# Face -------------------------------------------------------------------------------

do("generate_mesh", objects=["LashUpperL", "LashUpperR", "LipUpper", "LipLower", "MouthInside"],
   preset="fine")
for s, _ in SIDES:
    do("close_eye", white=f"EyeWhite{s}", upper=[f"LashUpper{s}"], lower=[f"LashLower{s}"],
       crease=[f"Crease{s}"], inside=[f"Iris{s}", f"EyeLight{s}"])
do("shape_mouth", inside="MouthInside", upper=["LipUpper"], lower=["LipLower"], teeth=["Teeth"],
   tongue=["Tongue"])
for s, out in SIDES:
    both(f"Eyeball{s}Warp", "ParamEyeBallX", lambda k: {"move": [18 * k, 0]})
    both(f"Eyeball{s}Warp", "ParamEyeBallY", lambda k: {"move": [0, -16 * k]})
    both(f"Eyebrow{s}Position", f"ParamBrow{s}Y", lambda k: {"move": [0, -22 if k > 0 else 16]})
    both(f"Eyebrow{s}Position", f"ParamBrow{s}X", lambda k: {"move": [12 * k * out, 0]})
    both(f"Eyebrow{s}Angle", f"ParamBrow{s}Angle", lambda k: {"rotate": -12 * k * out})
    keys(f"Brow{s}", f"ParamBrow{s}Form", [-1, 0, 1])
    line = [[858, 670], [900, 648], [944, 646], [986, 664]]
    sad = [[858, 676], [900, 668], [944, 660], [986, 650]]
    glad = [[858, 680], [900, 642], [944, 638], [986, 674]]
    if s == "R":
        line, sad, glad = ([[1600 - x, y] for x, y in way] for way in (line, sad, glad))
    for value, to in ((-1, sad), (1, glad)):
        do("bend", object=f"Brow{s}", at={f"ParamBrow{s}Form": value}, line=line, to=to, width=50)
    keys(f"Blush{s}", "ParamCheek", [0, 1])
    form(f"Blush{s}", "ParamCheek", 0, opacity=0.4)

# Head -------------------------------------------------------------------------------

for id in ("Tuft", "FoxEarL", "FoxEarR", "Tassel", "Bow", "Skirt", "SleeveL", "SleeveR"):
    parameter(f"Param{id}", id, -1, 1)
ball, centre = [800, 692, 470, 560, 300], [800, 802]


def turning(id, offset, meshes=None, ball=ball):
    """A lattice that turns with the head, as if on a ball."""
    do("create_warp", objects=meshes or [id], id=f"{id}Turn", name=f"{id} Turn", columns=6, rows=6)
    do("turn", objects=[f"{id}Turn"], ball=ball, offset=offset, centre=centre, range=[10, 9])


def swaying(id, parameter, side, lift, decay=3, root="top", columns=4):
    """A lattice inside of it that physics swings."""
    do("create_warp", objects=[id], id=f"{id}Sway", name=f"{id} Sway", columns=columns, rows=6)
    do("sway", warp=f"{id}Sway", parameter=parameter, side=side, lift=lift, decay=decay, root=root)


turning("HairFront", 45)
swaying("HairFront", "ParamHairFront", 4, 2)
swaying("HairShade", "ParamHairFront", 4, 2)
for s in "LR":
    turning(f"HairSide{s}", 25)
    swaying(f"HairSide{s}", "ParamHairSide", 9, 2, decay=2)
turning("Flower", 60, ["Flower", "Tassel"])
swaying("Tassel", "ParamTassel", 22, 3, decay=1)
turning("Tuft", 20)
swaying("Tuft", "ParamTuft", 20, 5, root="bottom")
turning("HairBack", 0, ball=[800, 692, 440, 560, -170])
swaying("HairBack", "ParamHairBack", 5, 2)
for s, out in SIDES:
    turning(f"FoxEar{s}", -20)
    do("create_rotation", objects=[f"FoxEar{s}"], id=f"FoxEarJoint{s}", name=f"Fox Ear Joint {s}",
       origin=[800 + 200 * out, 520])
    both(f"FoxEarJoint{s}", f"ParamFoxEar{s}", lambda k: {"rotate": (16 if k > 0 else -12) * out})
both("FaceRotation", "ParamAngleZ", lambda k: {"rotate": 11 * k}, 30)
both("NeckPosition", "ParamAngleZ", lambda k: {"rotate": 3 * k}, 30)

# Body -------------------------------------------------------------------------------

waist = [800, 1620]
do("turn", objects=["UpperBodyWarpY"], x="ParamBodyAngleX", y="ParamBodyAngleY", only="x",
   ball=[800, 1400, 480, 900, 260], centre=[800, 1950], range=[9, 5])
both("UpperBodyWarpY", "ParamBodyAngleY",
     lambda k: {"scale_by": [1 - 0.0035 * k, 1 + 0.0145 * k], "about": waist}, 10)
keys("UpperBodyWarpZ", "ParamBodyAngleZ", [-10, 0, 10])
for side in (-1, 1):
    do("bend", object="UpperBodyWarpZ", at={"ParamBodyAngleZ": 10 * side}, width=900, hardness=1,
       line=[[800, 1600], [800, 1350], [800, 1100]], by=6 * side)
keys("Breath", "ParamBreath", [0, 1])
form("Breath", "ParamBreath", 1, scale_by=[1.010, 1.009], about=waist)

# The arm that reaches: shoulder, elbow, wrist and fingers.
arm = ["UpperArmL", "SleeveLBack", "ForearmL", "HandL", "SleeveL"]
do("generate_mesh", objects=["HandL"], preset="fine")
for id, meshes, origin, moved_by, name, size in (
        ("ShoulderL", arm, [1040, 1200], "ParamArmLA", "Arm L Shoulder", 30),
        ("ElbowL", arm[1:], [1150, 1540], "ParamArmLB", "Arm L Elbow", 45),
        ("WristL", ["HandL"], [1290, 1335], "ParamHandL", "Hand L", 30)):
    parameter(moved_by, name, -size, size)
    do("create_rotation", objects=meshes, id=id, name=id, origin=origin)
    both(id, moved_by, lambda k: {"rotate": size * k}, size)
parameter("ParamHandLOpen", "Hand L Open", 0, 1, 1)
keys("HandL", "ParamHandLOpen", [0, 1])
do("bend", object="HandL", at={"ParamHandLOpen": 0}, width=110, hardness=0.9,
   line=[[1345, 1262], [1400, 1258], [1462, 1262]], to=[[1345, 1262], [1396, 1236], [1424, 1180]])

# Its sleeve hangs down whatever the arm does.
do("create_warp", objects=["SleeveL", "SleeveLBack"], id="SleeveLElbow", name="Sleeve L Elbow",
   columns=5, rows=6)
do("create_warp", objects=["SleeveLElbow"], id="SleeveLShoulder", name="Sleeve L Shoulder",
   columns=5, rows=6)
do("create_warp", objects=["SleeveL", "SleeveLBack"], id="SleeveLSway", name="Sleeve L Sway",
   columns=5, rows=6)
for warp, id, size, degrees in (("SleeveLElbow", "ParamArmLB", 45, 45),
                                ("SleeveLShoulder", "ParamArmLA", 30, 30)):
    keys(warp, id, [-size, 0, size])
    for side in (-1, 1):
        do("bend", object=warp, at={id: size * side}, by=-degrees * side, width=420, hardness=1,
           line=[[1200, 1400], [1208, 1490], [1215, 1580], [1220, 1670], [1225, 1760]])
do("sway", warp="SleeveLSway", parameter="ParamSleeveL", side=9, lift=2, decay=2)

parameter("ParamArmR", "Arm R", -10, 30)
parameter("ParamHandR", "Hand R", -1, 1)
do("create_rotation", objects=["SleeveR", "HandR"], id="ShoulderR", name="ShoulderR",
   origin=[552, 1200])
keys("ShoulderR", "ParamArmR", [-10, 0, 30])
form("ShoulderR", "ParamArmR", -10, rotate=-5)
form("ShoulderR", "ParamArmR", 30, rotate=22)
do("create_rotation", objects=["HandR"], id="WristR", name="WristR", origin=[470, 1775])
both("WristR", "ParamHandR", lambda k: {"rotate": 16 * k})
swaying("SleeveR", "ParamSleeveR", 6, 2, decay=2, columns=5)
swaying("Skirt", "ParamSkirt", 5, 0, decay=2, columns=5)
swaying("Bow", "ParamBow", 9, 2, decay=2)

# A tail this wide would tear on a chain of joints. Three lattices bend it, each one more
# towards the tip.
spine = [[700, 1795], [585, 1822], [470, 1822], [370, 1782], [290, 1720], [235, 1630], [208, 1530],
         [212, 1420], [245, 1310], [310, 1210], [370, 1110], [395, 1010]]
for i, (degrees, start) in enumerate(((16, 0), (26, 0.3), (34, 0.6)), 1):
    parameter(f"ParamTail{i}", f"Tail {i}", -1, 1)
    do("create_warp", objects=["Tail"], id=f"TailBend{i}", name=f"Tail Bend {i}", columns=8, rows=10)
    keys(f"TailBend{i}", f"ParamTail{i}", [-1, 0, 1])
    for side in (-1, 1):
        do("bend", object=f"TailBend{i}", at={f"ParamTail{i}": side}, line=spine, **{"from": start},
           by=degrees * side, width=400, hardness=1)

# Light ------------------------------------------------------------------------------

parameter("ParamLight", "Firefly Light", 0, 1)
keys("LightFace", "ParamLight", [0, 1])
form("LightFace", "ParamLight", 0, opacity=0)
for mesh, light in (("HandL", 0.22), ("ForearmL", 0.18), ("HairSideL", 0.15), ("SleeveL", 0.13),
                    ("SleeveLBack", 0.12), ("CollarL", 0.08), ("UpperArmL", 0.08), ("FoxEarL", 0.06),
                    ("HairFront", 0.05), ("Torso", 0.05)):
    keys(mesh, "ParamLight", [0, 1])
    form(mesh, "ParamLight", 1, screen=[light, light * 0.88, light * 0.08])
parameter("ParamNight", "Night", 0, 1)
for warp in ("LowerBodyWarp", "UpperBodyWarpZ"):  # everything hangs on one of these
    keys(warp, "ParamNight", [0, 1])
    form(warp, "ParamNight", 1, multiply=[0.88, 0.86, 0.97])

do("set_effect", effect="blink", parameters=["ParamEyeLOpen", "ParamEyeROpen"])
do("set_effect", effect="lip_sync", parameters=["ParamMouthOpenY"])
# She smiles while she speaks, and when she does not.
do("set_motion_sync", name="Voice",
   parameters=[{"parameter": "ParamMouthForm", "values": [0.6, 0.5, 0.8, -0.6, 0.4, -0.4]}])
save("fox-3.json")

# Physics ----------------------------------------------------------------------------


def pendulum(name, *moves, **how):
    do("create_pendulum", name=name, **how,
       outputs=[{"parameter": f"Param{id}", "vertex": 1, "scale": 1} for id in moves])


def quick(mobility, delay, acceleration, length):
    return [{"mobility": mobility, "delay": delay, "acceleration": acceleration, "length": length}]


def pushed_by(**weights):
    return [{"parameter": f"Param{id}", "type": "x", "weight": w} for id, w in weights.items()]


pendulum("Hair Front", "HairFront", input_preset="head", preset="short hair")
pendulum("Hair Side", "HairSide", input_preset="head", preset="long hair")
pendulum("Hair Back", "HairBack", input_preset="head", preset="long hair")
pendulum("Tuft", "Tuft", input_preset="head", vertices=quick(0.95, 0.6, 2.2, 6))
pendulum("Fox Ears", "FoxEarL", "FoxEarR", input_preset="head", vertices=quick(0.9, 0.5, 2.5, 4))
pendulum("Tassel", "Tassel", input_preset="head", vertices=quick(0.97, 0.7, 1.6, 8))
pendulum("Bow", "Bow", input_preset="body", preset="light clothes")
pendulum("Skirt", "Skirt", input_preset="body", preset="heavy clothes")
pendulum("Sleeve R", "SleeveR", preset="heavy clothes",
         inputs=pushed_by(BodyAngleX=50, BodyAngleZ=50, ArmR=50))
pendulum("Sleeve L", "SleeveL", preset="heavy clothes",
         inputs=pushed_by(ArmLB=60, ArmLA=40, BodyAngleX=40))
do("fit_physics")
save("fox-4.json")

# The firefly ------------------------------------------------------------------------

parameter("ParamGlow", "Glow", 0, 1, 1)
do("create_warp", objects=["Halo"], id="HaloSize", name="Halo Size", columns=2, rows=2)
keys("HaloSize", "ParamGlow", [0, 1])
form("HaloSize", "ParamGlow", 0, scale_by=[0.5, 0.5], opacity=0.35)
parameter("ParamWing", "Wing", -1, 1)
for s, out in SIDES:
    do("create_rotation", objects=[f"Wing{s}"], id=f"WingJoint{s}", name=f"Wing Joint {s}",
       origin=[200 + 4 * out, 186])
    both(f"WingJoint{s}", "ParamWing", lambda k: {"rotate": -36 * k * out})
save("firefly.json")

# The night --------------------------------------------------------------------------

for i in (1, 2):
    parameter(f"ParamStars{i}", f"Stars {i}", 0, 1, 1)
    keys(f"Stars{i}", f"ParamStars{i}", [0, 1])
    form(f"Stars{i}", f"ParamStars{i}", 0, opacity=0.35)
for i, x in ((1, 90), (2, 740), (3, 1840)):
    parameter(f"ParamLamp{i}", f"Lamp {i}", -1, 1)
    do("create_rotation", objects=[f"Lamp{i}"], id=f"LampJoint{i}", name=f"Lamp Joint {i}",
       origin=[x, -10])
    both(f"LampJoint{i}", f"ParamLamp{i}", lambda k: {"rotate": -5 * k})
for i in (1, 2, 3):
    parameter(f"ParamSpeck{i}", f"Specks {i}", 0, 1, 1)
    keys(f"Speck{i}", f"ParamSpeck{i}", [0, 1])
    form(f"Speck{i}", f"ParamSpeck{i}", 0, opacity=0.05)
    parameter(f"ParamDrift{i}", f"Drift {i}", -1, 1)
    swaying(f"Speck{i}", f"ParamDrift{i}", 3, 6, decay=1)
parameter("ParamGrass", "Grass", -1, 1)
swaying("Grass", "ParamGrass", 5, 1, root="bottom", columns=12)
save("night.json")
