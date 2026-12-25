#!/usr/bin/env python3
"""Draw the three pictures of this example: a fox at a shrine, a firefly, the night.

    draw.py FOLDER      writes fox.svg, firefly.svg and night.svg
"""
import math
import random
import sys

LINE = "#5b3540"      # outlines of skin and hair
CLOTH = "#6a5a7c"     # outlines of white cloth
SKIN = "#ffe9dc"


# Shapes ---------------------------------------------------------------------

def spline(points, count):
    """`count` points on a smooth line through some points."""
    p = [points[0], *points, points[-1]]
    out = []
    pieces = len(points) - 1
    for i in range(count):
        t = i / (count - 1) * pieces
        k = min(int(t), pieces - 1)
        t -= k
        a, b, c, d = p[k:k + 4]
        out.append(tuple(
            0.5 * (2 * b[j] + (c[j] - a[j]) * t + (2 * a[j] - 5 * b[j] + 4 * c[j] - d[j]) * t * t
                   + (3 * b[j] - a[j] - 3 * c[j] + d[j]) * t ** 3) for j in (0, 1)))
    return out


def through(points, move=True):
    """A smooth path through points."""
    p = [points[0], *points, points[-1]]
    out = [f"M{points[0][0]:.1f} {points[0][1]:.1f}"] if move else []
    for a, b, c, d in zip(p, p[1:], p[2:], p[3:]):
        out.append("C" + " ".join(f"{v:.1f}" for v in (
            b[0] + (c[0] - a[0]) / 6, b[1] + (c[1] - a[1]) / 6,
            c[0] - (d[0] - b[0]) / 6, c[1] - (d[1] - b[1]) / 6, c[0], c[1])))
    return " ".join(out)


def mix(values, t):
    x = t * (len(values) - 1)
    k = min(int(x), len(values) - 2)
    return values[k] + (values[k + 1] - values[k]) * (x - k)


def sides(points, widths, count=14):
    """The two borders of a band along a line; widths are halves."""
    line = spline(points, count)
    left, right = [], []
    for i, (x, y) in enumerate(line):
        a, b = line[max(i - 1, 0)], line[min(i + 1, count - 1)]
        dx, dy = b[0] - a[0], b[1] - a[1]
        n = math.hypot(dx, dy) or 1
        w = mix(widths, i / (count - 1))
        left.append((x - dy / n * w, y + dx / n * w))
        right.append((x + dy / n * w, y - dx / n * w))
    return left, right


def band(points, widths, count=14):
    left, right = sides(points, widths, count)
    right.reverse()
    return f"{through(left)} L{right[0][0]:.1f} {right[0][1]:.1f} {through(right, False)} Z"


def path(d, fill="none", stroke=None, width=5, **more):
    more = "".join(f' {k.replace("_", "-")}="{v}"' for k, v in more.items())
    line = f' stroke="{stroke}" stroke-width="{width}"' if stroke else ""
    return f'<path d="{d}" fill="{fill}"{line} stroke-linejoin="round" stroke-linecap="round"{more}/>'


def ellipse(x, y, rx, ry, fill, **more):
    more = "".join(f' {k.replace("_", "-")}="{v}"' for k, v in more.items())
    return f'<ellipse cx="{x}" cy="{y}" rx="{rx}" ry="{ry}" fill="{fill}"{more}/>'


def mirror(what):
    return f'<g transform="matrix(-1 0 0 1 1600 0)">{what}</g>'


def layer(name, *what, clip=False, blend=None):
    clip = ' data-clip="1"' if clip else ""
    blend = f' style="mix-blend-mode: {blend}"' if blend else ""
    return f'<g id="{name}"{clip}{blend}>{"".join(what)}</g>\n'


def part(name, *what):
    return f'<g id="{name}">\n{"".join(what)}</g>\n'


def gradient(name, stops, x1=0, y1=0, x2=0, y2=0):
    stops = "".join(
        f'<stop offset="{s[0]}" stop-color="{s[1]}"' + (f' stop-opacity="{s[2]}"' if len(s) > 2 else "") + "/>"
        for s in stops)
    return (f'<linearGradient id="{name}" gradientUnits="userSpaceOnUse" x1="{x1}" y1="{y1}" '
            f'x2="{x2}" y2="{y2}">{stops}</linearGradient>\n')


def glow(name, x, y, r, stops):
    stops = "".join(f'<stop offset="{o}" stop-color="{c}" stop-opacity="{a}"/>' for o, c, a in stops)
    return (f'<radialGradient id="{name}" gradientUnits="userSpaceOnUse" cx="{x}" cy="{y}" r="{r}">'
            f"{stops}</radialGradient>\n")


def picture(width, height, defs, *what):
    return (f'<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}">\n'
            f"<defs>\n{defs}</defs>\n{''.join(what)}</svg>\n")


# The fox --------------------------------------------------------------------

def lock(points, widths, fill, width=4, lines=1):
    """A strand of hair with a few lines in it."""
    out = [path(band(points, widths), fill, LINE, width)]
    for i in range(lines):
        shift = (i + 1) / (lines + 1) * 2 - 1
        left, _ = sides(points, [w * shift * 0.8 for w in widths])
        out.append(path(through(left[4:12]), "none", "#a8725c", 2.5, opacity=0.55))
    return "".join(out)


def fox():
    defs = "".join([
        gradient("hair", [(0, "#fffaf0"), (0.45, "#f8e4cb"), (0.75, "#f2bd84"), (1, "#dd7f45")], y1=340, y2=1330),
        gradient("bangs", [(0, "#fff8ec"), (0.55, "#fbe9d2"), (1, "#f3c793")], y1=340, y2=730),
        gradient("back", [(0, "#d8b9a4"), (0.5, "#cfa186"), (1, "#b9643f")], y1=420, y2=1560),
        gradient("cap", [(0, "#fff8ec"), (0.45, "#fdf0de"), (1, "#fbe9d2", 0)], y1=340, y2=545),
        gradient("ear", [(0, "#c9603a"), (0.35, "#f0b983"), (0.7, "#fff4e4")], y1=165, y2=480),
        gradient("earIn", [(0, "#a34a4a"), (1, "#f2a79a")], y1=220, y2=470),
        gradient("tail", [(0, "#fffaf0"), (0.2, "#fff1dc"), (0.42, "#f2b071"), (1, "#cf6a3a")], x1=380, y1=1000, x2=430, y2=1830),
        gradient("iris", [(0, "#12343f"), (0.45, "#1f7f84"), (0.8, "#5fd6bd"), (1, "#c9ffe0")], y1=686, y2=806),
        gradient("white", [(0, "#c3c6e2"), (0.4, "#ffffff")], y1=676, y2=806),
        gradient("lash", [(0, "#3a1f2d"), (1, "#7a3b3e")], y1=660, y2=760),
        gradient("cloth", [(0, "#ffffff"), (0.6, "#f5f1fb"), (1, "#d9d2ea")], y1=1100, y2=1780),
        gradient("sleeve", [(0, "#ffffff"), (0.55, "#f3effa"), (1, "#cfc7e4")], y1=1280, y2=1760),
        gradient("inside", [(0, "#b9aed2"), (1, "#8579a6")], y1=1290, y2=1720),
        gradient("skirt", [(0, "#d8343f"), (0.5, "#bd2433"), (1, "#7d1730")], y1=1560, y2=2010),
        gradient("skirtDark", [(0, "#8e1a2c", 0), (0.4, "#8e1a2c", 0.8), (1, "#5a1026", 0.95)], y1=1590, y2=2010),
        gradient("neckShade", [(0, "#d98f86", 0.9), (1, "#e9ab9c", 0.55)], y1=950, y2=1080),
        gradient("mouth", [(0, "#7a2331"), (1, "#c4474f")], y1=868, y2=925),
        glow("blushL", 944, 818, 62, [(0, "#ff7a70", 0.55), (1, "#ff7a70", 0)]),
        glow("blushR", 656, 818, 62, [(0, "#ff7a70", 0.55), (1, "#ff7a70", 0)]),
        glow("lit", 1040, 850, 430, [(0, "#ffd75e", 0.62), (0.45, "#ffb648", 0.28), (1, "#ff9a3a", 0)]),
        '<clipPath id="skirtClip"><path d="M598 1548 C560 1700 505 1850 470 2030 L1130 2030 C1095 1850 1040 1700 1002 1548 Z"/></clipPath>\n',
        '<clipPath id="neckClip"><path d="M752 900 L750 1080 C722 1108 690 1118 655 1130 L800 1290 L945 1130 C910 1118 878 1108 850 1080 L848 900 Z"/></clipPath>\n',
    ])
    face = ("M582 610 C574 726 600 806 656 872 C702 924 762 968 800 970 C838 968 898 924 944 872 "
            "C1000 806 1026 726 1018 610 C1018 486 920 402 800 402 C680 402 582 486 582 610 Z")

    # Tail, along a line that gets thick and thin again, with tufts at its border.
    spine = [(720, 1790), (500, 1830), (300, 1740), (205, 1530), (240, 1310), (365, 1160), (395, 1010)]
    wide = [46, 92, 132, 142, 126, 82, 4]
    left, right = sides(spine, wide, 49)

    def furry(border, middle):
        """The border of a tail: tufts that lean towards its tip."""
        out = []
        for i in range(6, 46, 5):
            def off(k, by):
                (x, y), (cx, cy) = border[k], middle[k]
                n = math.hypot(x - cx, y - cy) or 1
                return x + (x - cx) / n * by, y + (y - cy) / n * by
            size = 30 if i < 40 else 12
            a, b, c = off(i + 1, size * .6), off(i + 4, size), off(min(i + 5, 48), -3)
            out.append(f"C{a[0]:.0f} {a[1]:.0f} {b[0]:.0f} {b[1]:.0f} {off(min(i + 6, 48), size)[0]:.0f} {off(min(i + 6, 48), size)[1]:.0f} "
                       f"L{c[0]:.0f} {c[1]:.0f}")
        return out

    middle = spline(spine, 49)
    outline = through(left[:7]) + " " + " ".join(furry(left, middle)) + f" L{middle[-1][0]:.0f} {middle[-1][1]:.0f} "
    other = through(right[:7]) + " " + " ".join(furry(right, middle)) + f" L{middle[-1][0]:.0f} {middle[-1][1]:.0f} "
    fur = []
    for shift, a, b in ((-0.45, 7, 22), (0.4, 12, 28), (-0.1, 20, 34), (0.5, 26, 35)):
        l2, _ = sides(spine, [w * shift for w in wide], 40)
        fur.append(path(through(l2[a:b]), "none", "#a8523a", 4, opacity=0.45))
    tail = layer("Tail", path(outline, "url(#tail)", LINE, 5), path(other, "url(#tail)", LINE, 5),
                 path(band(spine, [max(w - 5, 0) for w in wide], 49), "url(#tail)"), *fur)

    back = [lock(p, w, "url(#back)", 5, 2) for p, w in [
        ([(700, 480), (520, 640), (500, 980), (430, 1300), (450, 1500)], [90, 110, 90, 70, 0]),
        ([(900, 480), (1080, 640), (1100, 980), (1170, 1300), (1150, 1500)], [90, 110, 90, 70, 0]),
        ([(720, 480), (590, 700), (570, 1050), (530, 1350), (560, 1560)], [90, 110, 95, 75, 0]),
        ([(880, 480), (1010, 700), (1030, 1050), (1070, 1350), (1040, 1560)], [90, 110, 95, 75, 0]),
        ([(750, 480), (690, 750), (680, 1100), (650, 1380), (690, 1580)], [90, 110, 100, 80, 0]),
        ([(850, 480), (910, 750), (920, 1100), (950, 1380), (910, 1580)], [90, 110, 100, 80, 0]),
        ([(800, 480), (800, 750), (800, 1100), (790, 1400), (810, 1600)], [90, 120, 110, 80, 0]),
    ]]

    neck = layer("Neck",
                 path("M752 900 L750 1080 C722 1108 690 1118 655 1130 L800 1290 L945 1130 C910 1118 878 1108 850 1080 L848 900 Z", SKIN, LINE, 5),
                 path("M735 900 L865 900 L862 1010 C848 1050 822 1078 800 1086 C778 1078 752 1050 738 1010 Z", "url(#neckShade)", clip_path="url(#neckClip)"),
                 path("M768 1150 C782 1160 790 1172 794 1186 M832 1150 C818 1160 810 1172 806 1186", "none", "#d99a8c", 4))
    torso = layer("Torso",
                  path("M700 1090 C640 1118 560 1132 520 1186 C500 1240 532 1330 558 1420 C578 1500 596 1540 604 1585 L996 1585 "
                       "C1004 1540 1022 1500 1042 1420 C1068 1330 1100 1240 1080 1186 C1040 1132 960 1118 900 1090 L812 1300 Z",
                       "url(#cloth)", CLOTH, 5),
                  path("M604 1360 C640 1440 660 1500 664 1560 M1000 1330 C968 1430 944 1500 936 1560 M590 1250 C606 1300 622 1336 640 1362", "none", "#bdb2d6", 6),
                  path("M1040 1420 C1016 1500 1004 1540 996 1585 L900 1585 C960 1530 1004 1470 1040 1420 Z", "#cfc6e6", opacity=0.7))
    collar_r = layer("CollarR",
                     path(band([(716, 1070), (752, 1190), (838, 1330), (950, 1590)], [17, 19, 19, 17]), "#c92a3a", "#7d1730", 4),
                     path(band([(684, 1082), (716, 1206), (800, 1350), (905, 1600)], [25, 28, 28, 25]), "#fdfbff", CLOTH, 5))
    collar_l = layer("CollarL",
                     path(band([(884, 1070), (848, 1190), (762, 1340), (640, 1590)], [17, 19, 19, 17]), "#c92a3a", "#7d1730", 4),
                     path(band([(916, 1082), (884, 1206), (800, 1360), (690, 1600)], [25, 28, 28, 25]), "#fdfbff", CLOTH, 5))
    pleats = []
    for x0, x1 in ((640, 545), (700, 660), (760, 760), (840, 850), (900, 950), (960, 1060)):
        pleats.append(path(f"M{x0} 1590 C{x0 + (x1 - x0) * .3:.0f} 1740 {x1} 1880 {x1} 2030 L{x1 + 46} 2030 C{x1 + 36} 1880 {x0 + (x1 - x0) * .3 + 18:.0f} 1740 {x0} 1590 Z", "url(#skirtDark)"))
    skirt = layer("Skirt",
                  path("M598 1548 C560 1700 505 1850 470 2030 L1130 2030 C1095 1850 1040 1700 1002 1548 Z", "url(#skirt)", "#5a1026", 5),
                  f'<g clip-path="url(#skirtClip)">{"".join(pleats)}</g>',
                  path("M592 1532 C680 1552 920 1552 1008 1532 L1012 1606 C920 1628 680 1628 588 1606 Z", "#e2454c", "#5a1026", 5),
                  path("M594 1568 C690 1588 910 1588 1008 1568", "none", "#a81f30", 4))
    bow = layer("Bow",
                path(band([(800, 1590), (770, 1700), (742, 1800), (752, 1890)], [13, 13, 15, 17]), "#fff3e6", "#8a4a3c", 4),
                path(band([(806, 1590), (836, 1690), (858, 1770), (850, 1850)], [13, 13, 15, 17]), "#fff3e6", "#8a4a3c", 4),
                path("M800 1580 C740 1510 660 1530 664 1580 C668 1630 750 1630 800 1580 Z", "#fff3e6", "#8a4a3c", 4),
                path("M800 1580 C860 1510 940 1530 936 1580 C932 1630 850 1630 800 1580 Z", "#fff3e6", "#8a4a3c", 4),
                path("M778 1580 C740 1556 700 1560 696 1580 C700 1602 740 1604 778 1580 Z M822 1580 C860 1556 900 1560 904 1580 C900 1602 860 1604 822 1580 Z", "#e6c9b4"),
                ellipse(800, 1582, 25, 28, "#fff3e6", stroke="#8a4a3c", stroke_width=4))

    stitch = 'stroke-dasharray="26 18"'
    hand_r = layer("HandR",
                   path("M428 1770 C410 1836 420 1886 448 1908 C480 1916 508 1890 512 1770 Z", SKIN, LINE, 5),
                   path("M446 1904 C442 1880 444 1862 450 1846 M472 1908 C470 1886 472 1868 476 1852", "none", "#c88275", 4))
    arm_r = layer("SleeveR",
                  path("M566 1146 C500 1160 466 1226 450 1330 C426 1480 384 1620 352 1764 C400 1812 520 1836 600 1806 C606 1650 612 1520 606 1400 "
                       "C604 1300 622 1196 566 1146 Z", "url(#cloth)", CLOTH, 5),
                  path("M548 1250 C530 1350 520 1420 500 1520 M586 1420 C570 1530 566 1620 560 1720 M470 1500 C450 1600 440 1660 424 1730", "none", "#bdb2d6", 6),
                  f'<path d="M366 1718 C420 1758 520 1780 600 1758" fill="none" stroke="#d8343f" stroke-width="10" {stitch}/>')

    # The arm that reaches: shoulder (1034, 1200), elbow (1150, 1545), wrist (1290, 1330).
    upper = layer("UpperArmL",
                  path("M1010 1150 C1078 1146 1112 1196 1136 1290 C1168 1400 1210 1480 1212 1546 C1206 1606 1124 1618 1092 1570 "
                       "C1050 1480 1000 1380 984 1290 C972 1220 972 1160 1010 1150 Z", "url(#cloth)", CLOTH, 5),
                  path("M1042 1290 C1062 1380 1090 1440 1116 1500 M1090 1300 C1106 1350 1122 1390 1140 1430", "none", "#bdb2d6", 6))
    sleeve_in = layer("SleeveLBack",
                      path("M1226 1306 C1262 1262 1312 1280 1330 1326 C1372 1440 1382 1600 1352 1724 C1310 1762 1250 1700 1230 1600 Z", "url(#inside)", CLOTH, 5),
                      path("M1330 1326 C1372 1440 1382 1600 1352 1724", "none", "#d8343f", 10))
    fore = layer("ForearmL", path(band([(1150, 1545), (1220, 1440), (1296, 1318)], [36, 34, 25]), SKIN, LINE, 5))

    def finger(points, widths):
        return path(band(points, widths, 10), SKIN, LINE, 4.5)

    hand = layer("HandL",
                 finger([(1330, 1290), (1380, 1296), (1424, 1312)], [14, 13, 3]),
                 finger([(1334, 1278), (1398, 1274), (1450, 1286)], [15, 14, 3]),
                 finger([(1336, 1262), (1404, 1248), (1462, 1254)], [15, 14, 3]),
                 finger([(1332, 1246), (1392, 1224), (1444, 1220)], [15, 14, 3]),
                 path("M1274 1326 C1276 1288 1292 1244 1322 1230 C1350 1224 1366 1236 1364 1262 C1362 1290 1346 1310 1318 1340 C1300 1350 1280 1346 1274 1326 Z", SKIN),
                 path("M1364 1262 C1362 1290 1346 1310 1318 1340 M1274 1326 C1276 1288 1292 1244 1322 1230", "none", LINE, 4.5),
                 finger([(1300, 1262), (1318, 1212), (1350, 1180)], [17, 15, 4]),
                 path("M1290 1290 C1296 1262 1306 1246 1318 1238 L1330 1262 L1304 1300 Z", SKIN),
                 path("M1336 1246 C1330 1262 1318 1274 1304 1282", "none", "#d99a8c", 4))
    sleeve = layer("SleeveL",
                   path("M1088 1486 C1130 1420 1180 1350 1226 1306 C1246 1296 1262 1306 1272 1330 C1312 1440 1330 1600 1352 1724 "
                        "C1280 1782 1160 1790 1090 1744 C1060 1660 1062 1560 1088 1486 Z", "url(#sleeve)", CLOTH, 5),
                   path("M1140 1500 C1130 1580 1132 1650 1146 1712 M1196 1420 C1196 1520 1206 1610 1228 1690 M1100 1560 C1104 1600 1104 1640 1108 1680", "none", "#bdb2d6", 6),
                   f'<path d="M1240 1322 C1278 1440 1298 1590 1318 1716" fill="none" stroke="#d8343f" stroke-width="10" {stitch}/>')

    skin = layer("Skin", path(face, SKIN, LINE, 5),
                 path("M620 800 C650 870 720 940 800 958 C880 940 950 870 980 800 C960 890 860 966 800 968 C740 966 640 890 620 800 Z", "#f6c3b0", opacity=0.75))
    shade = layer("HairShade", path(
        "M590 560 C592 630 600 670 610 694 C622 676 630 660 638 636 C652 664 676 684 704 692 C712 672 722 650 726 626 "
        "C744 664 766 694 794 712 C804 680 808 656 808 628 C818 652 830 672 840 682 C846 664 850 646 852 626 C868 656 884 676 902 686 "
        "C908 664 912 640 914 618 C934 652 956 684 978 698 C980 676 980 650 980 620 C992 650 1004 676 1014 690 C1016 640 1014 600 1010 560 C1000 400 600 400 590 560 Z",
        "#e59a8a", opacity=0.55), clip=True)
    blush = [layer(f"Blush{s}", ellipse(x, 818, 62, 40, f"url(#blush{s})"),
                   path(f"M{x - 26} 826 l10 -18 M{x - 4} 828 l10 -18 M{x + 18} 826 l10 -18", "none", "#e8756c", 4, opacity=0.7))
             for s, x in (("R", 656), ("L", 944))]
    nose = layer("Nose", path("M796 836 C800 842 806 842 810 838", "none", "#d1806f", 5), path("M806 812 C812 822 812 830 808 836", "none", "#eeb4a2", 5))

    def eye(side):
        put = (lambda x: x) if side == "L" else mirror
        light = 0 if side == "L" else -232   # both eyes have the light on the same side
        return part(f"Eye{side}",
            layer(f"EyeWhite{side}", put(path("M856 750 C862 702 888 680 920 680 C954 680 976 704 978 742 C974 786 950 808 918 808 C884 808 862 788 856 750 Z", "url(#white)"))),
            layer(f"Iris{side}", put(ellipse(914, 746, 47, 62, "#0f2c37") + ellipse(914, 748, 42, 57, "url(#iris)") + ellipse(914, 742, 18, 27, "#0d2530")
                  + path("M880 772 C888 800 940 800 948 772 C940 790 888 790 880 772 Z", "#e6fff0", opacity=0.8)), clip=True),
            layer(f"EyeLight{side}", ellipse(934 + light, 716, 14, 18, "#ffffff"), ellipse(896 + light, 776, 7, 9, "#ffffff", opacity=0.9), clip=True),
            layer(f"LashLower{side}", put(path("M880 806 C900 818 940 816 962 798", "none", "#8c4a4c", 5) + path("M956 802 L970 806", "none", "#8c4a4c", 4))),
            layer(f"LashUpper{side}", put(path("M850 736 C860 692 888 664 926 662 C964 662 990 688 994 716 L1018 708 C1010 732 1000 748 980 760 "
                  "C982 716 958 690 922 688 C890 688 866 706 850 736 Z", "url(#lash)"))),
            layer(f"Crease{side}", put(path("M872 660 C894 638 944 634 976 658", "none", "#a8655c", 4.5))))

    brows = part("Brows", *[layer(f"Brow{s}", put(path(band([(858, 628), (900, 606), (944, 604), (986, 622)], [4, 7.5, 7, 2], 12), "#b8764f")))
                            for s, put in (("R", mirror), ("L", lambda x: x))])
    mouth = part("Mouth",
                 layer("MouthInside", path("M752 870 C778 880 822 880 848 870 C844 908 824 930 800 930 C776 930 756 908 752 870 Z", "url(#mouth)")),
                 layer("Tongue", ellipse(800, 926, 30, 19, "#f0868a"), clip=True),
                 layer("Teeth", path("M756 868 C778 880 822 880 844 868 L838 886 C818 891 782 891 762 886 Z", "#ffffff"), clip=True),
                 layer("LipLower", path("M752 870 C756 908 776 930 800 930 C824 930 844 908 848 870", "none", "#a8484c", 5)),
                 layer("LipUpper", path("M746 867 C778 880 822 880 854 867", "none", "#8c3540", 6)))

    ear = (path("M900 440 C930 334 1000 232 1080 160 C1122 250 1134 400 1086 540 Z", "url(#ear)", LINE, 5)
           + path("M952 430 C974 346 1022 274 1068 226 C1092 300 1094 400 1064 486 Z", "url(#earIn)")
           + "".join(path(band(p, [16, 13, 0], 8), "#fff7ea", "#d9a98c", 3) for p in (
               [(960, 450), (984, 390), (1022, 330)], [(990, 470), (1012, 400), (1046, 330)], [(1024, 480), (1040, 420), (1062, 360)])))
    ears = [layer("FoxEarR", mirror(ear)), layer("FoxEarL", ear)]

    def side_hair(s):
        put = (lambda x: x) if s == "L" else mirror
        return layer(f"HairSide{s}", put(
            lock([(990, 470), (1052, 640), (1064, 860), (1030, 1080), (1062, 1250)], [44, 46, 42, 34, 0], "url(#hair)", 4, 1)
            + lock([(970, 470), (1018, 640), (1026, 850), (994, 1060), (1004, 1320)], [44, 46, 44, 38, 0], "url(#hair)", 4, 2)))

    fringe = [
        ([(800, 385), (958, 440), (1012, 550), (1022, 700)], [40, 50, 40, 0]),
        ([(780, 385), (642, 440), (588, 550), (578, 700)], [40, 50, 40, 0]),
        ([(798, 385), (930, 440), (980, 540), (972, 676)], [40, 58, 46, 0]),
        ([(770, 385), (668, 440), (620, 540), (632, 676)], [40, 58, 46, 0]),
        ([(792, 385), (868, 450), (912, 540), (896, 664)], [40, 58, 46, 0]),
        ([(774, 385), (722, 450), (686, 540), (700, 668)], [40, 58, 46, 0]),
        ([(786, 385), (806, 460), (846, 540), (832, 660)], [40, 56, 44, 0]),
        ([(780, 385), (766, 470), (752, 560), (790, 690)], [40, 58, 46, 0]),
    ]
    front = layer("HairFront", *[lock(p, w, "url(#bangs)", 4, 1) for p, w in fringe],
                  path("M548 640 C526 470 640 334 800 332 C960 334 1074 470 1052 640 C1020 520 980 470 900 470 L700 470 C620 470 580 520 548 640 Z", "url(#cap)"),
                  path("M546 660 C522 470 640 330 800 328 C960 330 1078 470 1054 660", "none", LINE, 5),
                  path("M612 520 C650 478 700 462 742 458 M860 458 C910 462 956 480 990 520 M640 540 C664 512 690 498 720 492 M884 494 C920 502 944 516 962 536", "none", "#ffffff", 9, opacity=0.85))
    tuft = layer("Tuft", lock([(790, 350), (770, 290), (800, 230), (872, 214)], [20, 26, 18, 0], "url(#bangs)", 4, 1),
                 lock([(800, 350), (824, 306), (872, 282), (924, 290)], [16, 18, 12, 0], "url(#bangs)", 4, 0))

    petals = "".join(f'<g transform="rotate({a} 604 500)">{path("M604 500 C574 470 580 434 604 440 C628 434 634 470 604 500 Z", "#e2454c", "#7d1730", 4)}</g>' for a in range(0, 360, 72))
    flower = layer("Flower", path("M604 500 C560 520 530 510 512 484 C546 470 584 478 604 500 Z M604 500 C616 542 604 570 578 588 C566 556 576 520 604 500 Z", "#4f8f78", "#28544c", 4),
                   petals, ellipse(604, 500, 13, 13, "#ffd873", stroke="#a8702a", stroke_width=4))
    tassel = layer("Tassel", *[
        path(f"M{x} 512 C{x - 4} 570 {x - 6} 610 {x - 4} {y}", "none", "#7d1730", 9) + path(f"M{x} 512 C{x - 4} 570 {x - 6} 610 {x - 4} {y}", "none", "#e2454c", 5)
        + ellipse(x - 4, y + 13, 14, 14, "#ffd873", stroke="#a8702a", stroke_width=4) + path(f"M{x - 14} {y + 16} L{x + 6} {y + 16}", "none", "#a8702a", 3)
        for x, y in ((592, 640), (560, 600))])

    # Light of the firefly, which only counts when it is near.
    lit = layer("LightFace", path(face, "url(#lit)"), clip=True, blend="plus-lighter")

    return picture(1600, 2000, defs,
                   tail, '<g transform="translate(0 42)">', layer("HairBack", *back), "</g>",
                   part("Body", neck, torso, collar_r, collar_l, skirt, bow),
                   part("ArmRight", hand_r, arm_r),
                   part("ArmLeft", upper, sleeve_in, fore, hand, sleeve),
                   '<g transform="translate(0 42)">', part("Head", *ears, part("Face", skin, shade, lit, *blush, nose), mouth, eye("R"), eye("L"), brows,
                        side_hair("R"), side_hair("L"), tuft, front, tassel, flower), "</g>")


# The firefly ----------------------------------------------------------------

def firefly():
    defs = (glow("halo", 200, 200, 190, [(0, "#fff6a8", 0.9), (0.16, "#e8ff7a", 0.55), (0.42, "#a8e04a", 0.2), (0.75, "#8fd040", 0.04), (1, "#7fc93a", 0)])
            + glow("core", 200, 200, 26, [(0, "#ffffff", 1), (0.45, "#fbffc4", 1), (1, "#d6f55c", 0)]))
    wing = path("M196 184 C170 140 140 128 128 140 C124 164 158 188 196 192 Z", "#dff2ff", "#7f93a8", 2.5, opacity=0.75)
    return picture(400, 400, defs,
                   layer("Halo", ellipse(200, 200, 190, 190, "url(#halo)"), blend="plus-lighter"),
                   layer("WingR", wing), layer("WingL", f'<g transform="matrix(-1 0 0 1 400 0)">{wing}</g>'),
                   layer("Bug", ellipse(200, 180, 8, 15, "#4a3a3a"), ellipse(200, 164, 7, 7, "#a83a3a")),
                   layer("Core", ellipse(200, 200, 26, 26, "url(#core)"), blend="plus-lighter"))


# The night ------------------------------------------------------------------

def night():
    dice = random.Random(7)
    wide, high = 1920, 1200
    defs = "".join([
        gradient("sky", [(0, "#0b1030"), (0.45, "#1c2a63"), (0.75, "#3b4c93"), (1, "#7a78bd")], y2=940),
        gradient("far", [(0, "#34438a"), (1, "#1b2554")], y1=690, y2=980),
        gradient("trees", [(0, "#1c2858"), (1, "#0c1230")], y1=700, y2=1000),
        gradient("near", [(0, "#121a40"), (1, "#070a1e")], y1=930, y2=1200),
        gradient("gate", [(0, "#a83348"), (1, "#3a1530")], y1=430, y2=960),
        gradient("lamp", [(0, "#ffdf8c"), (0.5, "#ff9f4a"), (1, "#d95a34")], y1=0, y2=170),
        glow("moon", 1640, 220, 360, [(0, "#fff7d8", 0.6), (0.3, "#c9d0ff", 0.22), (0.65, "#c9d0ff", 0.05), (1, "#c9d0ff", 0)]),
        glow("lampGlow", 0, 90, 190, [(0, "#ffb65a", 0.6), (0.5, "#ff9a48", 0.2), (0.8, "#ff8a3a", 0.03), (1, "#ff8a3a", 0)]),
        glow("speck", 0, 0, 26, [(0, "#fdffc0", 1), (0.3, "#d8f56a", 0.7), (1, "#a8e04a", 0)]),
        glow("mist", 0, 0, 900, [(0, "#b4bef5", 0.4), (1, "#a8b4f0", 0)]),
    ])
    stars = ["", ""]
    for i in range(130):
        r = dice.choice([1.2, 1.6, 1.6, 2, 2.8])
        stars[i % 2] += ellipse(round(dice.uniform(0, wide)), round(dice.uniform(0, 640)), r, r, "#ffffff", opacity=round(dice.uniform(0.4, 1), 2))
    hills = f"M0 800 C180 740 330 700 520 750 C700 690 940 680 1130 750 C1330 690 1640 700 {wide} 790 L{wide} {high} L0 {high} Z"
    trees = ""
    for i in range(60):
        x, w, h = i * 33 - 10 + dice.uniform(-12, 12), dice.uniform(26, 44), dice.uniform(90, 210)
        trees += (f"M{x - w:.0f} 990 C{x - w * .8:.0f} {990 - h * .5:.0f} {x - w * .2:.0f} {990 - h * .9:.0f} {x:.0f} {990 - h:.0f} "
                  f"C{x + w * .2:.0f} {990 - h * .9:.0f} {x + w * .8:.0f} {990 - h * .5:.0f} {x + w:.0f} 990 Z ")
    gate = (path("M196 470 L186 1010 L230 1010 L236 470 Z M524 470 L530 1010 L574 1010 L564 470 Z", "url(#gate)", "#241026", 4)
            + path("M140 566 L620 566 L620 600 L140 600 Z", "url(#gate)", "#241026", 4)
            + path("M104 440 C220 478 540 478 656 440 L646 500 C540 522 220 522 114 500 Z", "#b83a4e", "#241026", 4)
            + path("M92 420 C220 464 540 464 668 420 L660 452 C540 490 220 490 100 452 Z", "#2a1b3c", "#241026", 4)
            + path("M360 506 L400 506 L400 570 L360 570 Z", "#d9a05a", "#241026", 4))
    grass = path(f"M0 1120 C480 1080 1440 1080 {wide} 1120 L{wide} {high} L0 {high} Z", "url(#near)")
    for x in range(-20, wide + 20, 10):
        h, lean = dice.uniform(70, 170), dice.uniform(-46, 46)
        grass += path(band([(x, high + 10), (x + lean * .3, high + 10 - h * .55), (x + lean, high + 10 - h)], [7, 5, 0], 6),
                      dice.choice(["#0d1430", "#141f45", "#0a1026"]))

    def lamp(name, x, y, size):
        body = (path("M0 -900 L0 0", "none", "#241026", 5) + ellipse(0, 90, 190, 190, "url(#lampGlow)")
                + path("M-34 0 L34 0 L34 14 L-34 14 Z", "#3a1530")
                + path("M-34 14 C-86 40 -86 130 -34 158 L34 158 C86 130 86 40 34 14 Z", "url(#lamp)", "#8a3a24", 4)
                + "".join(path(f"M{-a} {b} C{-a * .4:.0f} {b + 9} {a * .4:.0f} {b + 9} {a} {b}", "none", "#c2572e", 3, opacity=0.7)
                          for a, b in ((60, 40), (71, 64), (73, 88), (69, 112), (58, 136)))
                + path("M-34 158 L34 158 L34 170 L-34 170 Z", "#3a1530") + path("M0 170 L0 214", "none", "#d8343f", 8))
        return layer(name, f'<g transform="translate({x} {y}) scale({size})">{body}</g>')

    def specks():
        places = ((round(dice.uniform(30, wide - 30)), round(dice.uniform(640, 1130)), dice.uniform(.4, 1)) for _ in range(6))
        return "".join(f'<g transform="translate({x} {y}) scale({k:.2f})">{ellipse(0, 0, 26, 26, "url(#speck)")}</g>' for x, y, k in places)

    return picture(wide, high, defs,
                   part("Sky", layer("Air", path(f"M0 0 L{wide} 0 L{wide} {high} L0 {high} Z", "url(#sky)")), layer("Stars1", stars[0]), layer("Stars2", stars[1]),
                        layer("Moon", ellipse(1640, 220, 360, 360, "url(#moon)"), ellipse(1640, 220, 92, 92, "#fff6da"),
                              ellipse(1610, 198, 19, 16, "#efe0b8"), ellipse(1668, 250, 25, 20, "#efe0b8"), ellipse(1658, 186, 11, 9, "#efe0b8"))),
                   part("Land", layer("Hills", path(hills, "url(#far)")), layer("Mist", f'<g transform="translate(960 900) scale(1 .26)">{ellipse(0, 0, 900, 900, "url(#mist)")}</g>'),
                        layer("Trees", path(trees, "url(#trees)")), layer("Gate", gate), layer("Grass", grass)),
                   part("Lamps", lamp("Lamp1", 90, 120, .8), lamp("Lamp2", 740, 70, .6), lamp("Lamp3", 1840, 330, .7)),
                   part("Specks", *[layer(f"Speck{i + 1}", specks(), blend="plus-lighter") for i in range(3)]))


if __name__ == "__main__":
    folder = sys.argv[1] if len(sys.argv) > 1 else "."
    for name, make in (("fox", fox), ("firefly", firefly), ("night", night)):
        with open(f"{folder}/{name}.svg", "w") as out:
            out.write(make())
