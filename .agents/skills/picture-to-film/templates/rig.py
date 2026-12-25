#!/usr/bin/env python3
"""Write the operations that rig the layers of cut.py: python3 rig.py winter

They go to winter/1.json (deformers), 2.json (the face turns), 3.json (everything that moves) and
4.json (pendulums), for `l2d edit`. What belongs to the character are the numbers in the first block,
in layer pixels. `l2d operations model` explains every operation.
"""
import json
import sys

SIDES = (("L", 1), ("R", -1))  # L of the character is on the right of the picture

# Numbers of the character ---------------------------------------------------------------------------
CX = 864  # its middle
GAZE = (13.5, 10.5)  # how far an iris goes to the side and up or down
# Lines are given for one side and mirrored; `to` lines have as many points as the line itself
BROW = [[911, 474.8], [938, 467], [967, 465.4], [994, 468.4]]
BROW_STERN = [[911, 483], [938, 472], [967, 464], [994, 461]]
BROW_GENTLE = [[911, 477], [938, 463], [967, 460.5], [994, 470]]
MOUTH = [[825, 689.7], [844, 694.2], [863, 696.6], [882, 693.4], [902, 688.4]]  # the closed mouth
# The closed smiling eye: its outer end has to point down. Line and target, as found in a picture of it
SMILE = {
    "R": ([[699.7, 565.2], [719.6, 574.8], [738, 557.8], [763.5, 548.8], [797.5, 557.8], [808.8, 566.3]],
          [[700.6, 581], [716.7, 569.7], [736.6, 556.7], [763.5, 548.8], [797.5, 557.8], [808.8, 566.3]]),
    "L": ([[917.8, 569.2], [958, 549.9], [986.3, 552.2], [1003.3, 569.2], [1010.4, 576.2], [1021.7, 569.2]],
          [[917.8, 569.2], [958, 549.9], [985.8, 552.7], [1001.9, 564.1], [1011.8, 572.5], [1021.4, 582.2]]),
}
HEAD = [CX, 540, 320, 370, 240]  # ball: middle, half width, half height, depth
HEAD_CENTRE = [CX, 665]  # stays in place when the head turns
BACK = [CX, 620, 410, 620, -100]  # the hair behind turns the other way
BODY, BODY_CENTRE = [CX, 1340, 400, 820, 240], [CX, 2040]
WAIST = [CX, 1698]
SPINE = [WAIST, [CX, 1340], [CX, 980]]
ARM = [[1164, 972], [1230, 1520], [1330, 2030]]  # shoulder, elbow, hand


def mirrored(line):
    return [[2 * CX - x, y] for x, y in line]


def generate(folder):
    script = []

    def do(what, **arguments):
        script.append({"do": what, **arguments})

    def save(name):
        with open(f"{folder}/{name}.json", "w") as out:
            out.write("[\n" + ",\n".join("  " + json.dumps(o) for o in script) + "\n]\n")
        script.clear()

    def parameter(id, name, low, high, default=0):
        do("create_parameter", id=id, name=name, min=low, max=high, default=default)

    def keys(thing, id, at):
        do("add_keys", object=thing, parameter=id, at=at)

    def form(thing, id, value, **change):
        do("change_forms", object=thing, at={id: value}, **change)

    def both(thing, id, change, size=1):
        keys(thing, id, [-size, 0, size])
        for side in (-1, 1):
            form(thing, id, side * size, **change(side))

    # 1. Build standard Cubism deformer hierarchy ----------------------------------------
    roles = {
        "head": "HairFront HairSideL HairSideR HairBack",
        "face": "Skin HairShade BlushL BlushR DotL DotR",
        "ear L": "EarL",
        "ear R": "EarR",
        "nose": "Nose",
        "mouth": "Mouth MouthLine LipShade",
        "brow L": "BrowL",
        "brow R": "BrowR",
        "neck": "Neck",
        "eye L": "EyeWhiteL LashUpperL LashTailL LashFlickL LashLowerL CreaseL",
        "eyeball L": "IrisL",
        "eye R": "EyeWhiteR LashUpperR LashTailR LashFlickR LashLowerR CreaseR",
        "eyeball R": "IrisR",
        "upper body": "Torso Ribbon ArmL ArmR",
        "lower body": "Skirt",
    }
    do("build_deformers", guess=False,
       roles={mesh: role for role, meshes in roles.items() for mesh in meshes.split()})
    save("1")

    # 2. Cubism 5.3 AI face-turning networks (ParamAngleX / ParamAngleY + 4 corners) -----
    do("turn_face")
    save("2")

    # 3. Eyes, Mouth, Brows, Hair 3D Turn + Sway, Body, Arms, Ribbon, Skirt, MotionSync --
    do("generate_mesh",
       objects=["LipUpper", "LipLower", "MouthInside", "MouthLine"],
       preset="fine")

    do("generate_mesh", objects=[f"Lash{part}{s}" for part in ("Upper", "Tail", "Flick") for s in "LR"],
       outer=10, inner=10, margin=2, inner_margin=5)

    for s, _ in SIDES:
        do("close_eye",
           white=f"EyeWhite{s}",
           upper=[f"LashUpper{s}", f"LashTail{s}", f"LashFlick{s}"],
           lower=[f"LashLower{s}"],
           crease=[f"Crease{s}"],
           inside=[f"Iris{s}"])

        keys(f"LashFlick{s}", f"ParamEye{s}Open", [0, 0.35, 0.7, 1])
        for value in (0, 0.35, 0.7):
            form(f"LashFlick{s}", f"ParamEye{s}Open", value, opacity=0)
        keys(f"LashTail{s}", f"ParamEye{s}Open", [0, 0.35, 1])
        form(f"LashTail{s}", f"ParamEye{s}Open", 0, opacity=0)

        line, to = SMILE[s]
        do("bend", object=f"LashUpper{s}", at={f"ParamEye{s}Open": 0, f"ParamEye{s}Smile": 1}, line=line, to=to,
           width=50)

    do("shape_mouth",
       inside="MouthInside",
       upper=["LipUpper"],
       lower=["LipLower"],
       teeth=["Teeth"],
       tongue=["Tongue"])

    # The closed mouth of the picture gives way to the open one as soon as the lips part
    keys("MouthLine", "ParamMouthOpenY", [0, 0.05, 0.12, 1])
    for value in (0.12, 1):
        form("MouthLine", "ParamMouthOpenY", value, opacity=0)
    for id in ("MouthInside", "Tongue", "Teeth", "LipUpper", "LipLower"):
        keys(id, "ParamMouthOpenY", [0, 0.05])
        form(id, "ParamMouthOpenY", 0, opacity=0)
    keys("Teeth", "ParamMouthOpenY", [0.05, 0.22])
    form("Teeth", "ParamMouthOpenY", 0.05, opacity=0)
    keys("MouthLine", "ParamMouthForm", [-1, 0, 1])
    for value, by in ((-1, [6, 0, -3, 0, 6]), (1, [-4, 0, 2.5, 0, -4])):
        do("bend", object="MouthLine", at={"ParamMouthForm": value}, line=MOUTH, width=40,
           to=[[x, y + d] for (x, y), d in zip(MOUTH, by)])
    keys("LipShade", "ParamMouthOpenY", [0, 1])
    form("LipShade", "ParamMouthOpenY", 1, move=[0, 13])

    # Eyeball gaze tracking, brow expressions, and rosy cheek blush
    for s, out in SIDES:
        both(f"Eyeball{s}Warp", "ParamEyeBallX", lambda k: {"move": [GAZE[0] * k, 0]})
        both(f"Eyeball{s}Warp", "ParamEyeBallY", lambda k: {"move": [0, -GAZE[1] * k]})
        both(f"Eyebrow{s}Position", f"ParamBrow{s}Y", lambda k: {"move": [0, -17 if k > 0 else 14]})
        both(f"Eyebrow{s}Position", f"ParamBrow{s}X", lambda k: {"move": [9 * k * out, 0]})
        both(f"Eyebrow{s}Angle", f"ParamBrow{s}Angle", lambda k: {"rotate": -12 * k * out})
        keys(f"Brow{s}", f"ParamBrow{s}Form", [-1, 0, 1])
        side = mirrored if s == "R" else list
        for value, to in ((-1, BROW_STERN), (1, BROW_GENTLE)):
            do("bend", object=f"Brow{s}", at={f"ParamBrow{s}Form": value}, line=side(BROW), to=side(to),
               width=44)
        keys(f"Blush{s}", "ParamCheek", [0, 1])
        form(f"Blush{s}", "ParamCheek", 0, opacity=0.5)

    for pid in ("Ribbon", "Skirt"):
        parameter(f"Param{pid}", pid, -1, 1)

    # Head hair 3D spherical turning + independent sway lattices for physics (v3 waist-up proportions!)
    def turning(id, offset, meshes=None, ball=HEAD, rng=None):
        do("create_warp", objects=meshes or [id], id=f"{id}Turn", name=f"{id} Turn", columns=6, rows=6)
        do("turn", objects=[f"{id}Turn"], ball=ball, offset=offset, centre=HEAD_CENTRE, range=rng or [10, 8])

    def swaying(id, param, side, lift, decay=3, root="top", columns=4, rows=6):
        do("create_warp", objects=[id], id=f"{id}Sway", name=f"{id} Sway", columns=columns, rows=rows)
        do("sway", warp=f"{id}Sway", parameter=param, side=side, lift=lift, decay=decay, root=root)

    # Front and side hair turn in one piece: the cut between them must not show
    turning("HairFront", 21, meshes=["HairFront", "HairSideL", "HairSideR"], rng=[10, 7])
    swaying("HairFront", "ParamHairFront", side=3.4, lift=1.5, decay=3, columns=10, rows=8)
    swaying("HairShade", "ParamHairFront", side=3.4, lift=1.5, decay=3)

    for s in "LR":
        swaying(f"HairSide{s}", "ParamHairSide", side=9.5, lift=2, decay=3, columns=5, rows=12)

    # Waist-length back hair + smooth unbroken outer crown dome
    turning("HairBack", 0, ball=BACK, rng=[8, 6])
    swaying("HairBack", "ParamHairBack", side=10.5, lift=2, decay=2, columns=6, rows=8)

    # Head tilt Z
    both("FaceRotation", "ParamAngleZ", lambda k: {"rotate": 11 * k}, 30)
    both("NeckPosition", "ParamAngleZ", lambda k: {"rotate": 3 * k}, 30)

    # Body turning, breathing, ribbon & skirt sway (v3 waist = [864, 1698])
    do("turn", objects=["UpperBodyWarpY"], x="ParamBodyAngleX", y="ParamBodyAngleY", only="x",
       ball=BODY, centre=BODY_CENTRE, range=[8, 5])
    both("UpperBodyWarpY", "ParamBodyAngleY",
         lambda k: {"scale_by": [1 - 0.003 * k, 1 + 0.013 * k], "about": WAIST}, 10)
    keys("UpperBodyWarpZ", "ParamBodyAngleZ", [-10, 0, 10])
    for side in (-1, 1):
        do("bend", object="UpperBodyWarpZ", at={"ParamBodyAngleZ": 10 * side}, width=800, hardness=1,
           line=SPINE, by=6 * side)
    keys("Breath", "ParamBreath", [0, 1])
    form("Breath", "ParamBreath", 1, scale_by=[1.008, 1.009], about=WAIST)

    # Arms: shoulder rotation + organic forearm bend (v3 exact shoulder & spine coordinates!)
    for s, out in SIDES:
        line = mirrored(ARM) if s == "R" else ARM
        parameter(f"ParamArm{s}", f"Arm {s}", -15, 25)
        do("create_rotation", objects=[f"Arm{s}"], id=f"Shoulder{s}", name=f"Shoulder {s}", origin=line[0])
        keys(f"Shoulder{s}", f"ParamArm{s}", [-15, 0, 25])
        form(f"Shoulder{s}", f"ParamArm{s}", -15, rotate=6 * out)
        form(f"Shoulder{s}", f"ParamArm{s}", 25, rotate=-22 * out)

        parameter(f"ParamArm{s}Bend", f"Arm {s} Bend", -1, 1)
        do("create_warp", objects=[f"Arm{s}"], id=f"Arm{s}Bend", name=f"Arm {s} Bend", columns=4, rows=8)
        keys(f"Arm{s}Bend", f"ParamArm{s}Bend", [-1, 0, 1])
        for side in (-1, 1):
            do("bend", object=f"Arm{s}Bend", at={f"ParamArm{s}Bend": side},
               line=line, **{"from": 0.45}, by=14 * side * out, width=240, hardness=0.85)

    # Ribbon & pleated skirt secondary sway
    swaying("Ribbon", "ParamRibbon", side=11, lift=3, decay=2, columns=5, rows=6)
    swaying("Skirt", "ParamSkirt", side=7, lift=1, decay=2, columns=6, rows=6)

    # Effects & neural vowel MotionSync
    # ParamShow fades the whole figure as one picture, for dissolves in shots.py
    do("create_part", name="Whole", id="PartWhole", objects=["Head", "Body", "HairBack"])
    do("change_object", object="PartWhole", offscreen=True)
    parameter("ParamShow", "Show", 0, 1, 1)
    keys("PartWhole", "ParamShow", [0, 1])
    form("PartWhole", "ParamShow", 0, opacity=0)

    do("set_effect", effect="blink", parameters=["ParamEyeLOpen", "ParamEyeROpen"])
    do("set_effect", effect="lip_sync", parameters=["ParamMouthOpenY"])
    do("set_motion_sync", name="Voice", preset="basic",
       parameters=[
           {"parameter": "ParamMouthOpenY", "values": [0.0, 0.95, 0.48, 0.38, 0.74, 0.86]},
           {"parameter": "ParamMouthForm", "values": [0.18, 0.25, 0.58, -0.48, 0.32, -0.38]},
       ])
    save("3")

    # 4. Cubism 5.3 Physics Pendulums + automatic fit_physics ----------------------------
    def pendulum(name, *moves, **how):
        do("create_pendulum", name=name, **how,
           outputs=[{"parameter": f"Param{id}", "vertex": 1, "scale": 1} for id in moves])

    pendulum("Hair Front", "HairFront", input_preset="head", preset="short hair")
    pendulum("Hair Side", "HairSide", input_preset="head", preset="long hair")
    pendulum("Hair Back", "HairBack", input_preset="head", preset="long hair")
    pendulum("Ribbon", "Ribbon", input_preset="body", preset="light clothes")
    pendulum("Skirt", "Skirt", input_preset="body", preset="heavy clothes")
    do("fit_physics")
    save("4")


if __name__ == "__main__":
    generate(sys.argv[1] if len(sys.argv) > 1 else "winter")
