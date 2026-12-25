#!/usr/bin/env python3
"""Look at the plates before anything is cut.

  plates.py check MASTER.png PLATE.png...   same size? same green? same place as in the master?
                                            drawn, or only cut out of the master?
plates.py check --edits BARE.png PICTURE.png...
                                          the same picture with other eyes, another mouth, a turned head: it may
                                          be equal everywhere else
  plates.py between A.png B.png MIDDLE.png OUT.png
                                          a drawing in the middle of a turn: is it nearer to both than they are to
                                          each other, and does the body stay? OUT shows the three side by side
  plates.py zoom PICTURE.png X0,Y0,X1,Y1 FACTOR OUT.png
                                            an enlargement with a grid labelled in plate pixels
"""
import os
import sys

import numpy as np
from PIL import Image, ImageDraw
from scipy import ndimage as nd


def load(path):
    return np.asarray(Image.open(path).convert("RGB"), np.float32)


def background(p):
    edge = np.concatenate([p[:4].reshape(-1, 3), p[:, :4].reshape(-1, 3), p[:, -4:].reshape(-1, 3)])
    green = edge[edge[:, 1] - np.maximum(edge[:, 0], edge[:, 2]) > 40]  # a close-up fills most of the edge
    return np.median(green if len(green) > 0.02 * len(edge) else edge, axis=0)


def touches(p):
    return np.abs(p[:4] - background(p)).max() > 40


def drawn(p):
    """Pixels that are not background, and not close to it."""
    return np.abs(p - background(p)).max(-1) > 60


def equal(a, b, points, dx, dy):
    """The share of points where both plates show the same, with `b` moved by dx, dy."""
    y, x = points
    other = b[y - dy, x - dx]
    both = np.abs(other - background(b)).max(-1) > 60
    return (np.abs(a[y, x] - other).max(-1) < 12)[both].mean() if both.any() else 0


def cut_out(a, b):
    """What gives away a plate that code has cut out of the master `a`: the share of its pixels that are
    the same bit for bit, and the share of its outline that meets the bare background without any
    transition. Eight drawn plates had 1 to 10 % and 0 %, four that were cut 31 to 98 % and 19 to 55 %."""
    da, db = np.abs(a - background(a)).max(-1), np.abs(b - background(b)).max(-1)
    solid = db > 60
    both, ring = solid & (da > 60), nd.binary_dilation(solid) & ~solid
    return ((a == b).all(-1)[both].mean() if both.any() else 0), ((db[ring] < 3).mean() if ring.any() else 0)


def check(master, plates, edits=False):
    a, good = load(master), True
    print(f"{master}: {a.shape[1]} x {a.shape[0]}, background {background(a).round().astype(int).tolist()}")
    y, x = np.nonzero(drawn(a))
    inside = (np.minimum(y, x) > 9) & (y < a.shape[0] - 9) & (x < a.shape[1] - 9)
    points = np.stack([y, x])[:, inside][:, ::max(inside.sum() // 20000, 1)]
    for path in plates:
        if os.path.samefile(path, master):  # art/X_*.png names it, too
            continue
        b, notes = load(path), []
        if b.shape != a.shape:
            print(f"{path}: {b.shape[1]} x {b.shape[0]}, NOT THE SIZE of the master")
            good = False
            continue
        if np.abs(background(b) - background(a)).max() > 6:
            notes.append(f"OTHER BACKGROUND {background(b).round().astype(int).tolist()}")
        if touches(b) and not touches(a):
            notes.append("something touches the upper edge")
        same, hard = cut_out(a, b)
        if not edits and (same > 0.2 or hard > 0.1):
            notes.append(f"CUT OUT OF THE MASTER, not drawn ({same:.0%} the same bit for bit, {hard:.0%} of the "
                         "outline without a soft edge): what the master hides is missing")
        # The share of what is equal tells more than the mean: other clothes are always different
        moves = [(equal(a, b, points, dx, dy), dx, dy) for dy in range(-9, 10) for dx in range(-9, 10)]
        best, here = max(moves), equal(a, b, points, 0, 0)
        if best[0] > here + 0.01:
            notes.append(f"MOVED: fits best {best[1]},{best[2]} pixels off ({best[0]:.0%} equal)")
        good &= not notes
        print(f"{path}: {here:.0%} of what both show is equal", *notes, sep="; ")
    return good


def between(first, second, middle, out):
    """A drawing that is not between the two makes the turn worse than none. In a drawn film the two ways were 66 and 71 %
    of the whole one: every drawing has lines of its own, so they are more than half."""
    files = (first, second, middle)
    a, b, m = pictures = [load(p) for p in files]
    if len({p.shape for p in pictures}) > 1:
        print(*(f"{f}: {p.shape[1]} x {p.shape[0]}" for f, p in zip(files, pictures)), "NOT THE SAME SIZE", sep="\n")
        return False
    good, seen = True, drawn(a) | drawn(b) | drawn(m)
    if np.abs(background(m) - background(a)).max() > 6:
        print(f"OTHER BACKGROUND {background(m).round().astype(int).tolist()}, not {background(a).round().astype(int).tolist()}")
        good = False
    calm = [nd.gaussian_filter(p, (2, 2, 0)) for p in pictures]  # a line one pixel beside another is no movement

    def step(i, j):
        shape = 100 * (drawn(pictures[i]) != drawn(pictures[j])).sum() / seen.sum()
        return np.abs(calm[i] - calm[j]).max(-1)[seen].mean(), shape

    whole = step(0, 1)
    print(f"from the first to the second: {whole[0]:.1f} of 255, {whole[1]:.1f}% of the outline's area")
    for i, name in ((0, "from the first to the middle"), (1, "from the middle to the second")):
        way = step(i, 2)
        far = bool(way[0] > 0.9 * whole[0])
        good &= not far
        print(f"{name}: {way[0]:.1f}, {way[1]:.1f}%, {way[0] / whole[0]:.0%} of the whole way", *["NOT BETWEEN THEM, draw it again"] * far, sep="; ")
    # What is the same in both is the body: it has to be the same in the middle, too
    still = nd.binary_erosion((np.abs(calm[0] - calm[1]).max(-1) < 4) & drawn(a) & drawn(b), iterations=6)
    still[:, :10] = still[:, -10:] = still[:10] = still[-10:] = False
    points = np.argwhere(still)
    points = points[:: max(len(points) // 20000, 1)].T
    moves = [(np.abs(calm[0][points[0], points[1]] - calm[2][points[0] - dy, points[1] - dx]).max(-1) < 14, dx, dy)
             for dy in range(-9, 10) for dx in range(-9, 10)]
    best, here = max((v.mean(), dx, dy) for v, dx, dy in moves), next(v.mean() for v, dx, dy in moves if dx == dy == 0)
    moved = bool(here < 0.8 or best[0] > here + 0.02)
    good &= not moved
    print(f"what does not move: {here:.0%} equal",
          *[f"THE BODY MOVED, it fits best {best[1]},{best[2]} pixels off ({best[0]:.0%})"] * moved, sep="; ")
    Image.fromarray(np.hstack([a, m, b]).astype(np.uint8)).save(out)
    return good


def zoom(path, area, factor, out):
    x0, y0, x1, y1 = (int(v) for v in area.split(","))
    f = float(factor)
    part = Image.open(path).convert("RGB").crop((x0, y0, x1, y1))
    part = part.resize((round((x1 - x0) * f), round((y1 - y0) * f)), Image.LANCZOS)
    draw = ImageDraw.Draw(part, "RGBA")
    step = next(s for s in (1, 2, 5, 10, 20, 50, 100, 200) if s * f >= 40)
    for x in range(-(-x0 // step) * step, x1, step):
        draw.line([((x - x0) * f, 0), ((x - x0) * f, part.height)], fill=(255, 0, 255, 90))
        draw.text(((x - x0) * f + 2, 1), str(x), fill=(200, 0, 0, 255))
    for y in range(-(-y0 // step) * step, y1, step):
        draw.line([(0, (y - y0) * f), (part.width, (y - y0) * f)], fill=(255, 0, 255, 90))
        draw.text((1, (y - y0) * f + 1), str(y), fill=(0, 0, 200, 255))
    part.save(out)
    print(f"{out}: {part.width} x {part.height}, a line every {step} pixels. In cut.py: zoom({x0}, {y0}, {f:g})")


if __name__ == "__main__":
    if len(sys.argv) > 2 and sys.argv[1] == "check":
        edits = sys.argv[2] == "--edits"
        files = sys.argv[2 + edits:]
        sys.exit(not check(files[0], files[1:], edits))
    if len(sys.argv) == 6 and sys.argv[1] == "between":
        sys.exit(not between(*sys.argv[2:]))
    if len(sys.argv) == 6 and sys.argv[1] == "zoom":
        sys.exit(zoom(*sys.argv[2:]))
    sys.exit(__doc__)
