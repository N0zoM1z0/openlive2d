#!/usr/bin/env python3
"""Cut the plates of one character into layers: python3 cut.py winter

Everything that belongs to this character and not to the method is a number in this file. They are
plate pixels. Read yours off with scripts/plates.py; the ones here are those of a finished model
(front view, long hair, sailor uniform, plates of 864 x 1152) and show what each one means.
"""
import sys

from cutout import Cutter, zoom

outfit = sys.argv[1] if len(sys.argv) > 1 else "winter"
c = Cutter("art", f"{outfit}_master", scale=2, green=(125, 220, 138), face=(330, 150, 534, 372))

# Plates. Hair must be dark at its edges: between the strands on the forehead (first box) and beside
# the neck anything paler is the glow of the generator.
glow = [(c.box(346, 174, 520, 276), 120, 35), (c.Y > 276, 165, 30)]
armless = c.load(f"{outfit}_armless_torso")
(body, body_a), front, back, (arms, arms_a) = c.mattes([
    (f"{outfit}_armless_torso", ()),
    ("plate_front_hair", [(5, *g) for g in glow]),
    ("plate_back_hair", [(3, *g) for g in glow]),
    (f"{outfit}_arms_complete", ())])
picture, picture_a = c.mattes([(f"{outfit}_master", ())])[0]

# Head and body --------------------------------------------------------------------------------------
c.head(armless, body, body_a, seed=(430, 250), area=(300, 80, 565, 392), chin=393,
       skull=([0, 160, 200, 250], [40, 26, 12, 0]),
       ears=dict(R=(300, 225, 356, 325), L=(508, 225, 565, 325)),
       tone={"winter": (0.984, 0.978, 0.978), "summer": (0.992, 0.991, 0.990)}[outfit])
c.neck(body_a, seed=(430, 405), area=(380, 366, 485, 465), line=(390, 366, 475, 406.5), columns=(392, 473),
       collar=408)
hem = {
    "winter": ([280, 290, 300, 320, 342, 380, 420, 450, 480, 516, 545, 565, 580],
               [813.6, 817.6, 823.6, 831.6, 839.1, 844.6, 848.6, 850.6, 847.6, 840.6, 830.6, 818.6, 813.6]),
    "summer": c.follow(armless, ([293, 340, 430, 520, 570], [816, 835, 849, 835, 816])),  # light cloth: it finds it
}[outfit]
c.torso(body, body_a, seed=(430, 600), neck_seed_box=(396, 402, 400, 408), top=400, hem=hem)
c.put("ArmR", arms, arms_a * (c.X < 432))
c.put("ArmL", arms, arms_a * (c.X > 432))
c.ribbon(c.load(f"{outfit}_bare_body"), seed=(432, 580), area=(300, 480, 565, 760),
         dark={"winter": 62, "summer": 100}[outfit],
         is_cloth={  # p: red, green, blue; its shaded parts, too, but nothing of the shirt
             "winter": lambda p: (p[..., 1] < 0.5 * p[..., 0]) & (p[..., 0] > 50),
             "summer": lambda p: (p[..., 0] - p[..., 1] > 48) & (p[..., 2] - p[..., 1] > -4)}[outfit])

# Hair -----------------------------------------------------------------------------------------------
c.hair(front, back, crown=120, end=262,
       parting=dict(R=([120, 140, 155, 170, 185, 200, 262], [374, 368, 362, 356, 352, 350, 350]),
                    L=([120, 140, 160, 180, 230, 262], [497, 500, 505, 509.5, 513, 512.5])),
       trim=([0, 150, 200, 245], [13, 13, 5, 0]))

# Face -----------------------------------------------------------------------------------------------
eyes = zoom(335, 215, 10)  # both eyes, ten times as large
right, left = zoom(335, 235, 7.06), zoom(445, 235, 7.06)  # one eye each
c.eye("R", iris=(383.5, 272.1), radius=(14.6, 19.5), lid=259,
      lash=eyes([(135, 420), (240, 345), (400, 340), (560, 365), (660, 425), (725, 560), (690, 562), (640, 522),
                 (603, 484), (545, 446), (440, 428), (372, 440), (312, 488), (264, 548), (277, 648), (255, 645),
                 (190, 540), (135, 540)]),
      white=eyes([(246, 560), (262, 642), (300, 692), (345, 732), (395, 758), (600, 760), (645, 702), (676, 640),
                  (696, 560), (660, 495), (600, 440), (540, 405), (440, 390), (370, 400), (300, 450)]),
      flicks=right([(60, 0), (60, 217), (158, 187), (158, 148), (222, 119), (222, 0)]),
      tail=right([(60, 240), (100, 240), (200, 212), (215, 212), (215, 400), (60, 400)]),
      beside=(352, 200, 358.25, 259.5), low=(372, 290, 396, 293), dot=(367.3, 301.5), crease=(376, 245.5, 407, 259))
c.eye("L", iris=(480.5, 272.1), radius=(14.6, 19.5), lid=259,
      lash=eyes([(1213, 562), (1240, 450), (1330, 380), (1430, 350), (1620, 345), (1725, 360), (1788, 440),
                 (1790, 532), (1745, 545), (1692, 645), (1666, 648), (1684, 562), (1658, 512), (1592, 455),
                 (1545, 432), (1440, 432), (1352, 464), (1292, 510), (1248, 562)]),
      white=eyes([(1246, 560), (1268, 640), (1300, 702), (1345, 760), (1560, 760), (1610, 730), (1655, 690),
                  (1682, 640), (1692, 560), (1650, 490), (1590, 435), (1540, 400), (1440, 392), (1350, 430),
                  (1290, 480)]),
      flicks=left([(374, 0), (374, 131), (428, 158), (428, 197), (520, 197), (520, 0)]),
      tail=left([(372, 214), (388, 214), (475, 240), (520, 240), (520, 400), (372, 400)]),
      beside=(505.75, 200, 512, 259.5), low=(469, 290, 493, 293), dot=(497, 301), crease=(456, 245.5, 489, 258.5))
c.folds()
c.things(nose=(420, 301, 434, 328), lip=(425, 354.5, 439, 364))
c.mouth_line((411, 341, 453, 351))
c.brow("R", 359.5, 405.8, 230, 240.5)
c.brow("L", 453.8, 499.0, 230, 240.5)
c.shade(bottom=276, brows=250)
c.cheeks(dict(R=(345, 291, 414, 352), L=(449, 291, 520, 352)))

# Back to the picture, and out -----------------------------------------------------------------------
body_order = ["Skirt", "ArmR", "ArmL", "Neck", "Torso", "Ribbon"]
c.match(picture, picture_a, "HairBack", add=True)
c.match(picture, picture_a, "ArmR")
c.match(picture, picture_a, "ArmL")
c.restore(["HairBack", *body_order, "EarR", "EarL", "Skin"], keep=c.box(538, 255, 558, 308))
c.save(f"{outfit}/layers")

# The open mouth is the only thing that no plate shows. It is drawn smiling and open, in layer pixels,
# exactly under the line of the closed one, and takes over from it when the lips part.
MOUTH = '''
<g id="MouthInside"><path d="M830 690 C848 696 880 696 898 690 C893 711 880 720 864 720 C848 720 835 711 830 690 Z" fill="url(#deep)"/></g>
<g id="Tongue" data-clip="1"><ellipse cx="864" cy="720" rx="21" ry="11" fill="#e58f88"/></g>
<g id="Teeth" data-clip="1"><path d="M834 689 C850 695.5 878 695.5 894 689 L889 699 C875 703 853 703 839 699 Z" fill="#fffaf6"/></g>
<g id="LipLower"><path d="M831 692 C836 711 848 720 864 720 C880 720 892 711 897 692" fill="none" stroke="#7a4a44" stroke-width="2" stroke-linecap="round"/></g>
<g id="LipUpper"><path d="M825 688 C834 692.6 848 694.9 864 694.9 C880 694.9 894 692.6 903 688 C895 695 881 697.4 864 697.4 C847 697.4 833 695 825 688 Z" fill="#46332f"/></g>
'''
DEEP = ('<linearGradient id="deep" gradientUnits="userSpaceOnUse" x1="0" y1="690" x2="0" y2="722">'
        '<stop offset="0" stop-color="#6e3337"/><stop offset="1" stop-color="#a5545a"/></linearGradient>')
c.svg(f"{outfit}/model.svg", body_order, MOUTH, DEEP)
