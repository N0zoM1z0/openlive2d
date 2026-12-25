"""Cut a finished picture of a character into layers for a Live2D model.

The rule behind everything here: what can be seen in the picture (the master) comes from
it, pixel for pixel. The other plates only supply what is hidden there. So the model at rest
is the picture. Nothing of the face is ever drawn again.

Plates are pictures of the same size and pose on one flat background color. Coordinates are
those of the plates; the layers are `scale` times as large. The limits below suit a face whose
iris is about 29 plate pixels wide: bring other plates to that size first.

R and L are the sides of the character: R is on the left of the picture.
See templates/cut.py for how the parts are used.
"""
import multiprocessing
import os
from concurrent.futures import ThreadPoolExecutor

import numpy as np
from PIL import Image, ImageDraw
from scipy import ndimage as nd

ALL = np.s_[:, :]


# Small tools ----------------------------------------------------------------------------------------
def clip01(v):
    return np.clip(v, 0.0, 1.0)


def disk(r):
    y, x = np.mgrid[-r:r + 1, -r:r + 1]
    return x * x + y * y <= r * r + 0.5


def grow(m, r):
    return nd.distance_transform_edt(~m) <= r if m.any() else m


def shrink(m, r):
    return nd.distance_transform_edt(m) > r


def soft(m, r=0.8):
    """Opacity of a mask with a smooth edge."""
    return clip01(nd.gaussian_filter(m.astype(np.float32), r) * 1.6 - 0.3)


def luma(c):
    return c @ np.array([0.299, 0.587, 0.114], np.float32)


def blur(c, r):
    return np.stack([nd.gaussian_filter(c[..., i], r) for i in range(c.shape[-1])], -1)


def window(m, r=12):
    """The part of the picture with something in it. Filters on it are many times faster."""
    y, x = np.flatnonzero(m.any(1)), np.flatnonzero(m.any(0))
    if not len(y):
        raise ValueError("the mask is empty: look at the coordinates and color limits again")
    return np.s_[max(y[0] - r, 0):y[-1] + r, max(x[0] - r, 0):x[-1] + r]


def nearest(c, good):
    """Colors of the nearest good pixel, around the good ones."""
    w = window(good, 90)
    i = nd.distance_transform_edt(~good[w], return_indices=True)[1]
    out = c.copy()
    out[w] = c[w][i[0], i[1]]
    return out


def region(m, y, x):
    """The connected piece of a mask at a layer pixel."""
    lab = nd.label(m)[0]
    if not lab[y, x]:
        raise ValueError(f"nothing of the mask is at layer pixel {x},{y}")
    return lab == lab[y, x]


def zoom(x0, y0, factor):
    """Points read off an enlargement made by plates.py, as plate coordinates."""
    return lambda points: [(x0 + x / factor, y0 + y / factor) for x, y in points]


def matte(c, green, glow=()):
    """Opacity and clean colors of a drawing with dark outlines on a flat green.

    glow: (radius, mask, limit, width) for places where the drawing is dark at its edges and
    anything paler than `limit` within `radius` of the green is the glow of the generator.
    """
    green = np.array(green, np.float32)
    g = c[..., 1] - np.maximum(c[..., 0], c[..., 2])
    full = green[1] - max(green[0], green[2])
    least = 1 - (c / green).min(-1)  # no color is below 0
    a = np.where(grow(g > 14, 6), clip01((np.maximum(1 - g / full, least) - 0.25) / 0.6), 1.0)
    for radius, where, limit, width in glow:
        a = a * np.where(grow(g > 14, radius) & where, clip01((limit - luma(c)) / width), 1)
    a[a < 0.03] = 0
    # Edges take the color of the outline next to them, the least green one around
    far = np.linalg.norm(c - green, axis=-1)
    e = np.argwhere((a > 0) & (a < 0.97))
    best, col = np.full(len(e), -1.0, np.float32), np.zeros((len(e), 3), np.float32)
    h, w = a.shape
    for dy in range(-4, 5):
        for dx in range(-4, 5):
            if dx * dx + dy * dy > 18:
                continue
            y, x = np.clip(e[:, 0] + dy, 0, h - 1), np.clip(e[:, 1] + dx, 0, w - 1)
            v = far[y, x]
            m = v > best
            best[m], col[m] = v[m], c[y[m], x[m]]
    out = c.copy()
    out[e[:, 0], e[:, 1]] = col
    # and nothing near an edge is green
    near = grow(a < 0.5, 7)
    out[..., 1] = np.where(near, np.minimum(out[..., 1], np.maximum(out[..., 0], out[..., 2])), out[..., 1])
    ink = near * clip01((100 - luma(out)) / 30) * (out[..., 1] > (out[..., 0] + out[..., 2]) / 2 - 2)
    out += (luma(out)[..., None] * np.array([1.02, 0.95, 1.05], np.float32) - out) * ink[..., None]
    return out, a.astype(np.float32)


class Cutter:
    """The layers of one picture: `layers[name] = [colors, opacity]`, both as large as the canvas."""

    def __init__(self, art, master, scale=2, green=(125, 220, 138), face=None):
        self.art, self.S, self.green = art, scale, green
        with Image.open(f"{art}/{master}.png") as i:
            self.W, self.H = i.width * scale, i.height * scale
        self.X, self.Y = np.meshgrid((np.arange(self.W, dtype=np.float32) + 0.5) / scale,
                                     (np.arange(self.H, dtype=np.float32) + 0.5) / scale)
        self.layers = {}
        self.master = self.load(master)
        x0, y0, x1, y1 = face  # everything about the face happens in this box
        self.face = np.s_[y0 * scale:y1 * scale, x0 * scale:x1 * scale]
        self.used = np.zeros(self.master[self.face].shape[:2], np.float32)  # what is not plain skin
        self.lashes = {}

    # Pictures and masks
    def load(self, name):
        i = Image.open(f"{self.art}/{name}.png").convert("RGB")
        return np.asarray(i.resize((self.W, self.H), Image.BICUBIC), np.float32)

    def mattes(self, jobs):
        """matte() for several plates at the same time: [(plate name, glow), ...]"""
        jobs = [(self.load(name), self.green, glow) for name, glow in jobs]
        with multiprocessing.get_context("fork").Pool(min(4, len(jobs))) as pool:
            return pool.starmap(matte, jobs)

    def box(self, x0, y0, x1, y1):
        return (self.X >= x0) & (self.X < x1) & (self.Y >= y0) & (self.Y < y1)

    def at(self, m, x, y):
        """The connected piece of a mask at a plate pixel."""
        return region(m, int(y * self.S), int(x * self.S))

    def polygon(self, points):
        k, s = 4, self.S
        x0, y0 = [max(int(min(p[i] for p in points)) - 3, 0) for i in (0, 1)]
        x1, y1 = [int(max(p[i] for p in points)) + 4 for i in (0, 1)]
        big = Image.new("L", ((x1 - x0) * s * k, (y1 - y0) * s * k))
        ImageDraw.Draw(big).polygon([((x - x0) * s * k, (y - y0) * s * k) for x, y in points], fill=255)
        small = np.asarray(big.resize(((x1 - x0) * s, (y1 - y0) * s), Image.BOX), np.float32) / 255
        out = np.zeros((self.H, self.W), np.float32)
        part = out[y0 * s:y1 * s, x0 * s:x1 * s]
        part[:] = small[:part.shape[0], :part.shape[1]]
        return out

    def put(self, name, rgb, a, to=ALL):
        """Keep a layer. Specks go; colors go on beyond the edge, so that no filter shows a rim."""
        a, rgb = np.array(a, np.float32), np.asarray(rgb, np.float32)
        lab, n = nd.label(a > 0.02)
        if n > 1 and name[:3] != "Dot":
            size = nd.sum(a > 0.02, lab, range(1, n + 1))
            a[np.isin(lab, 1 + np.flatnonzero(size < min(60, 0.2 * size.max())))] = 0
        try:
            w = window(a > 0.02)
        except ValueError as e:
            raise ValueError(f"layer {name}: {e}") from None
        rgb, a = nearest(rgb[w], a[w] > 0.02), a[w]
        full = np.zeros((self.H, self.W, 3), np.float32)
        full_a = np.zeros((self.H, self.W), np.float32)
        full[to][w], full_a[to][w] = rgb, a
        self.layers[name] = [full, full_a]

    def flat(self, color, like):
        return np.broadcast_to(np.array(color, np.float32), like.shape + (3,))

    # Head and body ---------------------------------------------------------------------------------
    def head(self, plate, rgb, a, seed, area, chin, skull, ears, tone, dark=118):
        """Skin (the face without anything in it) and both ears, from the plate without hair.

        plate, rgb, a: the plate as it was loaded and its matte. seed: a point of the face, area: a box
        around it. skull: plate heights and by how many layer pixels the bald head is trimmed there; it is
        never seen, and must not shine out between the layers of hair. tone: factors from the skin
        of the plate to that of the master.
        """
        self.dark = luma(plate) < dark
        self.lit = (plate[..., 0] - plate[..., 2] > 24) & (plate[..., 0] > 165) & ~self.dark
        face = self.at(self.lit & self.box(*area), *seed)
        skin = nd.binary_fill_holes(face | (grow(face, 6) & self.dark & (self.Y < chin)))
        inside = nd.distance_transform_edt(skin)
        trim = 1 - clip01((np.interp(self.Y, *skull) - inside) / 2)
        trim = np.where(self.Y < skull[0][-1], trim, 1) * clip01((self.Y - skull[0][1] + 25) / 4)
        self.skin, self.skin_rgb = skin, np.where((luma(rgb) > dark)[..., None], rgb * np.array(tone, np.float32), rgb)
        self.put("Skin", self.skin_rgb, np.minimum(soft(grow(skin, 0.5)), a) * trim)
        for side, b in ears.items():
            self.put("Ear" + side, self.skin_rgb, np.minimum(soft(self.box(*b) & (a > 0) & (inside <= 14)), a))

    def neck(self, a, seed, area, line, columns, collar, up=95, down=26):
        """Neck, going on upwards behind the chin and downwards behind the collar.

        line: box with the outlines of the neck. columns: its left and right end. collar: height
        of the upper edge of the collar at the neck.
        """
        S, Y = self.S, self.Y
        chest = self.at(self.lit & self.box(*area) & ~self.skin, *seed)
        self.neck_line = self.box(*line) & self.dark & ~self.skin & grow(chest, 7)
        self.neck_mask = grow(chest, 1.2) | self.neck_line
        rgb, a = self.skin_rgb.copy(), np.minimum(soft(self.neck_mask), a)
        ends = {}
        for x in range((columns[0] - 4) * S, (columns[1] + 5) * S):
            rows = np.flatnonzero(a[:, x] > 0.95)
            if len(rows) and rows[0] < (collar - 8) * S:
                y = rows[0] + 12
                ends[x] = y, rgb[y:y + 5, x].mean(0)
        xs = sorted(ends)
        c = np.array([ends[x][1] for x in xs])
        c[14:-14] = nd.gaussian_filter1d(c[14:-14], 9, axis=0, mode="nearest")  # no stripes; outlines stay
        for x, color in zip(xs, c):
            y = ends[x][0]
            rgb[y - up:y, x], a[y - up:y, x] = color, a[y + 3, x]
            mix = np.linspace(0, 1, 14)[:, None]
            rgb[y:y + 14, x] = color * (1 - mix) + rgb[y:y + 14, x] * mix
        beside = np.maximum(self.X - columns[1] + 2, columns[0] + 1 - self.X)
        y = int(line[3] * S) - 4  # the outlines go on behind the collar, too
        for x in np.flatnonzero((self.neck_line[y] | self.neck_line[y - 4]) & (beside[y] > -7)):
            rgb[y:y + 14, x], a[y:y + 14, x] = rgb[y, x], np.maximum(a[y:y + 14, x], a[y, x])
        top = np.where(beside > -7, np.maximum(1.3 * beside, 2.5), 0)  # no corner of it looks out
        low = grow(chest, down) & (Y > collar + 1 + top)
        low &= self.box(area[0], collar, area[2] + 1, area[3] + 15)
        deep = shrink(chest, 5)
        w = window(grow(chest, 40))
        rgb[w] = np.where((low & ~deep)[w][..., None], blur(nearest(rgb, deep)[w], 5), rgb[w])
        self.put("Neck", rgb, np.maximum(a, soft(low)))

    def follow(self, plate, curve, reach=8, dark=80):
        """A drawn line near a rough curve: the lower edge of its ink, for every fourth layer pixel."""
        lum, S, xs, ys = luma(plate), self.S, [], []
        for x in range(int(curve[0][0] * S), int(curve[0][-1] * S), 4):
            top = int((np.interp(x / S, *curve) - reach) * S)
            ink = np.flatnonzero(lum[top:top + 2 * reach * S, x] < dark)
            if len(ink):
                run = ink[:np.flatnonzero(np.diff(ink, append=9999) > 1)[0] + 1]
                xs.append(x / S)
                ys.append((top + run[-1] + 1) / S)
        return xs, nd.median_filter(ys, 9, mode="nearest").tolist()  # folds that meet the line are left out

    def torso(self, rgb, a, seed, neck_seed_box, top, hem, tuck=70):
        """Upper and lower part of the clothes, divided at the hem of the upper one.

        hem: its curve, as two lists, x and y. The lower part goes on `tuck` layer pixels under it.
        """
        S, X, Y = self.S, self.X, self.Y
        curve = np.interp(X[0], *hem)
        above = clip01((curve[None] - Y) * S + 0.5)
        m = (a > 0) & (Y > top) & ~(self.skin & (Y < top - 6)) & ~shrink(self.neck_mask, 1.5)
        m &= ~(self.neck_line & (Y < top + 4.5)) & ~(self.lit & grow(self.neck_mask, 4))
        m = self.at(m | (self.box(*neck_seed_box) & (a > 0)), *seed)
        # Ends of outlines below the hem are not cloth of the skirt
        below = (a > 0.5) & (above < 0.5)
        w = window(below)
        thin = below.copy()
        thin[w] &= ~grow(nd.binary_opening(below[w], disk(4)), 3)
        above = np.where(nd.binary_dilation(thin, disk(2)) & (Y < max(hem[1]) + 4), 1, above)
        self.put("Torso", rgb, np.minimum(soft(m), a) * above)
        hides = self.layers["Torso"][1] > 0.5
        low, low_a = rgb.copy(), np.where(Y > min(hem[1]) - 12, a, 0) * (1 - above)
        for x in range(self.W):
            y = int((curve[x] + 3) * S)
            if a[y:y + 8, x].min() > 0.99:
                low[y - tuck:y, x], low_a[y - tuck:y, x] = low[y:y + 4, x].mean(0), np.maximum(low_a[y - tuck:y, x], hides[y - tuck:y, x])
        self.put("Skirt", low, low_a)

    def ribbon(self, plate, is_cloth, seed, area, dark=62):
        """What lies on the torso and is on this plate but not on the one of the torso.

        dark: outlines are darker than that. Take a higher limit on light cloth (100): what is left of an
        outline there would stay behind when the ribbon sways.
        """
        m = self.at(nd.binary_closing(is_cloth(plate) & self.box(*area), disk(6)), *seed)
        m = nd.binary_fill_holes(m)
        outline, cloth = luma(plate) < dark, is_cloth(plate)
        other = np.abs(plate - self.layers["Torso"][0]).max(-1) > 45
        m |= grow(m, 18) & other & (cloth | outline)  # with its thin ends
        m = nd.binary_closing(m | (grow(m, 5.5) & outline), disk(4))  # no slit at the outline
        m = nd.binary_fill_holes(self.at(m, *seed))
        self.put("Ribbon", plate, soft(m, 0.9))

    # Hair ------------------------------------------------------------------------------------------
    def hair(self, front, back, crown, parting, end, trim, over=9):
        """HairFront, HairSideR, HairSideL and HairBack.

        parting: for each side the line along which side and front hair are cut, a drawn strand, as
        two lists, y and x. The sides begin at height `crown`, where swaying has not begun yet, so
        the cut never opens; `over` pixels go on under the front hair. end: height at which the
        front hair ends. trim: heights and by how much the back of the head stays behind the front.
        """
        S, X, Y = self.S, self.X, self.Y
        (front, front_a), (back, back_a) = front, back
        middle = (np.interp(end, *parting["R"]) + np.interp(end, *parting["L"])) / 2
        lines = {side: np.interp(Y, *parting[side]) for side in "RL"}
        depths = {"R": X - lines["R"], "L": lines["L"] - X}  # how far into the front hair
        for side, depth in depths.items():
            under = clip01((over - depth) * S)
            lock = front_a * np.where(Y < end, under, (X < middle) if side == "R" else (X > middle))
            fill = nearest(front, (depth < -1) & (front_a > 0.99))
            rgb = np.where(((depth > -0.5) & (Y < end))[..., None], fill, front)
            self.put("HairSide" + side, rgb, lock * clip01((Y - crown - 4) / 3))
        is_lock = np.maximum(clip01(-depths["R"] * S), clip01(-depths["L"] * S))
        keep = np.maximum(1 - is_lock, clip01((crown + 20 - Y) / 6))
        self.put("HairFront", front, front_a * np.where(Y < end + 2, keep, 0))
        inner = clip01((nd.distance_transform_edt(back_a > 0.5) - np.interp(Y, *trim) * S) / 1.5)
        self.put("HairBack", back, np.where(Y < trim[0][-1], back_a * inner, back_a))
        self.hair_a = np.maximum.reduce([self.layers[n][1] for n in ("HairFront", "HairSideR", "HairSideL")])

    # Face ------------------------------------------------------------------------------------------
    def in_face(self):
        f = self.face
        master = self.master[f]
        return master, self.X[f], self.Y[f], self.hair_a[f], luma(master)

    def eye(self, side, iris, radius, lid, lash, white, low, beside, flicks, tail, dot, crease):
        """All layers of an eye. Polygons and boxes are in plate pixels, a bit larger than the thing.

        iris: its center. radius: half width and half height of the whole ellipse, also of what the
        lid hides. lid: height above which the lid hides it. low: box of the lower lashes. beside:
        box where the edge of the hair looks like a lash. flicks: single lashes that stick out, and
        tail: the lower end at the outer corner. Both are layers that fade, for the lid would bend them.
        """
        S, f = self.S, self.face
        master, X, Y, hair, lum = self.in_face()
        ox, oy = f[1].start, f[0].start
        warm = master[..., 0] - master[..., 2]  # skin about 50, white and gray 0, a cold iris below -20
        (cx, cy), (rx, ry) = iris, radius
        zone = self.polygon(lash)[f]
        a = zone * clip01((170 - lum) / 115) * clip01(1 + (warm + 14) / 14)
        # its upper edge where hair hangs over it
        bare = (a > 0.5) & (nd.maximum_filter(hair, 9) < 0.01) & (np.abs(X - cx) < 20)
        cols = np.flatnonzero(bare.any(0))
        arc = np.polyfit(X[0, cols] - cx, [Y[np.flatnonzero(bare[:, c])[0], c] for c in cols], 3)
        under = clip01((Y - np.polyval(arc, X - cx)) * S + 1)
        middle = np.abs(X - cx) < 18
        a = np.where(middle & (nd.maximum_filter(hair, 9) > 0.01), a * under, a)
        covered = (under > 0.5) & nd.binary_closing(a > 0.5, disk(9)) & (hair > 0.05) & (zone > 0.5) & middle
        a = np.where(covered, 1, a * (1 - clip01(hair * 1.5)))
        free = (hair < 0.01)[..., None]
        ink = np.median(master[(a > 0.97) & (hair < 0.01)], axis=0)
        ink = np.where((a > 0.95)[..., None] & free, np.minimum(master, 70), ink)

        ball = clip01((1 - np.sqrt(((X - cx) / rx) ** 2 + ((Y - cy) / ry) ** 2)) * rx * S + 0.5)
        seen = (a < 0.02) & (hair < 0.02) & (Y > lid) & (ball > 0)
        rgb = master.copy()
        for x in range(int((cx - rx - 1.4) * S) - ox, int((cx + rx + 1.4) * S) - ox):
            rows, colored = np.flatnonzero(seen[:, x]), seen[:, x] & (lum[:, x] < 95) & (warm[:, x] < -12)
            if len(rows) and colored.any():
                y, d = rows[0] + 1, np.flatnonzero(colored)[0] + 2
                rgb[max(y - 60, 0):y, x] = rgb[d:d + 3, x].mean(0) * np.array([0.92, 0.92, 0.95])
        self.put("Iris" + side, rgb, ball, f)

        shape = self.polygon(white)[f]
        pale = clip01((40 - warm) / 22)
        inside = np.maximum(pale, np.maximum(ball > 0.01, a > 0.02))
        white_a = shape * np.maximum(inside, Y < lid + 6.1)
        good = (shape > 0.9) & (pale > 0.98) & (a < 0.02) & ~grow(ball > 0.01, 3) & (lum > 120) & (hair < 0.02)
        rgb = np.zeros_like(master)
        for y in range(int((cy - 24) * S) - oy, int((cy + 20) * S) - oy):
            x = np.flatnonzero(good[y])
            if len(x) > 3:  # the white goes on behind the iris
                for c in range(3):
                    rgb[y, :, c] = np.interp(np.arange(master.shape[1]), x, master[y, x, c])
        has = rgb.sum(-1) > 0
        rgb = np.where(has[..., None], rgb, nearest(rgb, has))
        rgb = np.where(good[..., None], master, nd.gaussian_filter(rgb, (1.5, 1.5, 0)))
        self.put("EyeWhite" + side, rgb, white_a, f)
        low_a = self.box(*low)[f] * clip01((200 - lum) / 130)
        self.put("LashLower" + side, self.flat((42, 32, 38), low_a), low_a, f)

        a = np.where(self.box(*beside)[f] & (nd.maximum_filter(hair, 5) > 0.01), 0, a)
        main = a
        for name, points in (("LashFlick", flicks), ("LashTail", tail)):
            cut = self.polygon(points)[f]
            self.put(name + side, ink, a * nd.grey_dilation(cut, footprint=disk(4)), f)
            main = main * (1 - cut)
        self.put("LashUpper" + side, ink, main, f)
        self.used = np.maximum.reduce([self.used, a, white_a, low_a, ball])
        self.lashes[side] = dict(lash=a, crease=crease, dot=dot)

    def patch(self, b, start=7, over=16):
        """Whatever differs from plain skin in a box, with soft edges."""
        f = self.face
        master, _, _, hair, _ = self.in_face()
        differs = np.abs(master - self.layers["Skin"][0][f]).max(-1)
        return clip01((differs - start) / over) * self.box(*b)[f] * (1 - clip01(nd.maximum_filter(hair, 3) * 3))

    def folds(self):
        """The fold of each upper lid."""
        f = self.face
        master, _, _, _, lum = self.in_face()
        darker = clip01((luma(self.layers["Skin"][0][f]) - lum - 10) / 14)
        for side, e in self.lashes.items():
            a = self.patch(e["crease"], 14, 22) * (1 - clip01(nd.maximum_filter(e["lash"], 3) * 4)) * darker
            lab, n = nd.label(a > 0.1)
            if n:
                a = a * np.isin(lab, 1 + np.flatnonzero(nd.sum(a > 0.1, lab, range(1, n + 1)) > 60))
            self.put("Crease" + side, master, a, f)
            self.used = np.maximum(self.used, a)

    def things(self, nose, lip):
        """Nose and the shade below the lip."""
        for name, b in (("Nose", nose), ("LipShade", lip)):
            a = self.patch(b)
            self.put(name, self.master[self.face], a, self.face)
            self.used = np.maximum(self.used, a)

    def mouth_line(self, b):
        """The closed mouth as ink of one color: nothing of the skin around it covers the open one."""
        f = self.face
        master, _, _, _, lum = self.in_face()
        plain = luma(self.layers["Skin"][0][f])
        a = self.patch(b)
        line = a > 0.02
        ink = np.median(master[line & (lum < np.percentile(lum[line], 4))], axis=0)
        wide = nd.maximum_filter(line, 5) * self.box(b[0] - 1, b[1] - 1, b[2] + 1, b[3] + 1)[f]
        self.put("MouthLine", self.flat(ink, lum), clip01((plain - lum - 5) / (plain - luma(ink) - 5)) * wide, f)
        self.used = np.maximum(self.used, a)

    def brow(self, side, x0, x1, y0, y1, color=(38, 31, 33)):
        """A brow that lies over the hair: its line is followed where skin is behind it."""
        S, f = self.S, self.face
        master, X, Y, hair, lum = self.in_face()
        rows, pts = slice(int(y0 * S) - f[0].start, int(y1 * S) - f[0].start), []
        for x in np.arange(x0, x1, 0.5):
            c = int(x * S) - f[1].start
            if hair[rows, c].max() < 0.02:
                d = clip01((190 - lum[rows, c]) / 140)
                if d.sum() > 0.6:
                    pts.append((x - x0, (d * Y[rows, c]).sum() / d.sum(), d.sum() / S))
        t, y, thick = np.array(pts).T
        off = np.abs(Y - np.polyval(np.polyfit(t, y, 2), X - x0))
        half = np.clip(np.polyval(np.polyfit(t, thick, 2), X - x0), 0.5, 3) / 2
        half = half * np.minimum(1, np.minimum(X - x0, x1 - X) / 5 + 0.15)
        a = clip01((half - off) * S + 0.5) * ((X > x0) & (X < x1))
        seen = clip01(2.6 - off) * ((X > x0 - 1) & (X < x1 + 1)) * clip01((195 - lum) / 150)
        a = np.where(nd.maximum_filter(hair, 5) < 0.01, seen, a)
        self.put("Brow" + side, self.flat(color, a), a, f)
        self.used = np.maximum(self.used, nd.maximum_filter(a, 5))

    def shade(self, bottom, brows):
        """Shadow that the hair throws on the face, a layer to multiply and to clip to Skin.

        bottom: height below which there is none. brows: height above which it goes on behind things.
        """
        f = self.face
        master, _, Y, hair, _ = self.in_face()
        plain = np.maximum(self.layers["Skin"][0][f], 1)
        free = (self.used < 0.02) & (nd.maximum_filter(hair, 3) < 0.003) & shrink(self.skin[f], 7) & (Y < bottom)
        a = np.where(free, clip01((1 - master[..., 1] / plain[..., 1] - 0.05) / 0.12), 0)
        ratio = np.median((master / plain)[free & (a > 0.98)], axis=0)
        a = np.maximum(a * grow(hair > 0.5, 26), np.where((hair > 0.02) & (Y < bottom - 14), 1, 0))
        hole = (self.used >= 0.02) & (Y < brows)
        a = np.where(hole, nd.gaussian_filter(nd.grey_closing(a, (27, 13)), 1), a)
        a = nd.grey_opening(nd.grey_closing(a, footprint=disk(3)), footprint=disk(3))  # no traces along lashes
        a[a < 0.08] = 0
        a = nd.gaussian_filter(a, 0.7) * (Y < bottom)
        self.put("HairShade", self.flat(np.clip(ratio, 0, 1) * 255, a), a, f)

    def cheeks(self, boxes, light=(255, 243, 230)):
        """The red of the cheeks, twice as strong as in the picture (show it at half opacity), and dots."""
        f = self.face
        master, X, Y, hair, _ = self.in_face()
        plain = self.layers["Skin"][0][f]
        for side, b in boxes.items():
            b = self.box(*b)[f]
            x, y = self.lashes[side]["dot"]
            dot = (X - x) ** 2 + (Y - y) ** 2
            ok = b & (self.used < 0.02) & (nd.maximum_filter(hair, 3) < 0.003) & shrink(self.skin[f], 9) & (dot > 26)
            n = nd.gaussian_filter(ok.astype(np.float32), 6)
            d = blur((plain - master) * ok[..., None], 6) / np.maximum(n, 1e-3)[..., None]
            red = np.where(n > 0.02, d[..., 1], 0)
            peak = np.percentile(red[ok], 99.5)
            a = clip01((red - 1.5) / (peak - 1.5)) * nd.gaussian_filter(b.astype(np.float32), 5)
            color = np.median(plain[ok], axis=0) - 2 * np.median(d[(red > 0.9 * peak) & ok], axis=0)
            self.put("Blush" + side, self.flat(np.clip(color, 0, 255), a), a, f)
            blue = master[..., 2]
            self.put("Dot" + side, self.flat(light, a),
                     clip01((blue - nd.median_filter(blue, 25) - 4) / 26) * (dot < 24), f)

    def match(self, rgb, a, name, add=False, dark=110):
        """Where nothing but this layer is seen, it ends where it ends in the master.

        rgb, a: the matte of the master. add: dark strands of the master that the plate lacks are added.
        """
        own, own_a = self.layers[name]
        others = np.maximum.reduce([v[1] for n, v in self.layers.items() if n != name])
        free = nd.maximum_filter(others, 5) < 0.02
        lacks = free & (a > own_a + 0.3) & (luma(rgb) < dark)
        lacks &= grow(nd.binary_opening(lacks, disk(3)), 4)
        own_a[free] = np.minimum(own_a, a)[free]
        if add and lacks.any():
            there = free & grow(lacks, 8)
            own[there], own_a[there] = rgb[there], a[there]
            under = grow(lacks & (a > 0.9), 9) & ~free & (own_a < 0.9)  # and on below what covers it
            i = nd.distance_transform_edt(~(lacks & (a > 0.9)), return_indices=True)[1]
            own[under], own_a[under] = own[i[0], i[1]][under], 1
        lab, n = nd.label(own_a > 0.02)
        size = nd.sum(own_a > 0.02, lab, range(1, n + 1))
        own_a[np.isin(lab, 1 + np.flatnonzero(size < 60))] = 0

    # Back to the picture ---------------------------------------------------------------------------
    def restore(self, order, keep=None):
        """Give everything that is seen at rest the pixels of the master.

        order: layers from back to front, without hair in front and the parts of the face. keep: mask
        of places where the master shows something through the hair that belongs to no layer.
        """
        layers, over = self.layers, np.zeros((self.H, self.W), np.float32)
        solid = np.maximum.reduce([layers[n][1] for n in order[1:]])
        on_hair = (nd.maximum_filter(solid, 5) < 0.01) & (layers["HairBack"][1] > 0.99)
        clean = self.master.copy()
        for c in [clean] + [layers[n][0] for n in layers if n.startswith("Hair") and n != "HairShade"]:
            c[..., 1] = np.minimum(c[..., 1], (c[..., 0] + c[..., 2]) / 2 + 1)  # hair is never green
        drawn = np.zeros((self.H, self.W), bool) if keep is None else keep.copy()
        drawn[self.face] |= grow(self.used > 0.02, 3)  # lashes and brows lie on the hair
        tops = ["HairFront", "HairSideR", "HairSideL"] + order[::-1]
        for k, name in enumerate(tops):
            rgb, a = layers[name]
            if name != "Skin":  # it was made without the things in the face
                w = window(a > 0)
                a_, o, hair = a[w], over[w], name.startswith("Hair")
                c, m = rgb[w], (clean if hair else self.master)[w]
                top = nd.maximum_filter(o, 9) < 0.01
                sure = top & (nd.minimum_filter(a_, 3) > 0.99)
                if hair:
                    sure &= ~drawn[w] & (np.abs(m - c).max(-1) < 60)
                    if name != "HairBack":
                        sure |= (nd.maximum_filter(o, 3) < 0.01) & (a_ > 0) & on_hair[w] & ~drawn[w]
                    # the rest gets the same shift of color as its surroundings
                    r = 14 if name == "HairBack" else 10
                    n = np.maximum(nd.gaussian_filter(sure.astype(np.float32), r), 0.01)
                    c = c + blur((m - c) * sure[..., None], r) / n[..., None] * (a_ > 0.5)[..., None]
                    c = np.clip(c, 0, 255)
                else:
                    behind = np.maximum.reduce([layers[o_][1][w] for o_ in tops[k + 1:]] or [np.zeros(a_.shape)])
                    sure |= top & (a_ > 0) & (behind > 0.99)
                c = np.where(sure[..., None], m, c)
                if name == "Torso" and "Ribbon" in layers:  # the shadow of the ribbon goes on under it
                    r = layers["Ribbon"][1][w]
                    sure |= (nd.maximum_filter(o - r, 9) < 0.01) & (o == 0) & (a_ > 0.99)
                    near = grow(r > 0, 3)  # there it has the outline of the ribbon, too
                    lines = near & sure & (luma(m) < 100) & (np.abs(m - rgb[w]).max(-1) < 40)
                    sure &= ~near
                    c = np.where((sure | lines)[..., None], m, c)
                    ring = near & (nd.maximum_filter(o - r, 5) < 0.01) & grow(sure, 24) & ~lines
                    drawn_line = luma(rgb[w]) < 0.6 * nd.maximum_filter(luma(rgb[w]), 9)
                    ring &= (r >= 0.5) | ~drawn_line  # those of the plate stay
                    cloth = sure & (luma(m) > 0.6 * nd.maximum_filter(luma(rgb[w]), 9))  # no outline goes on
                    i = nd.distance_transform_edt(~cloth, return_indices=True)[1]
                    c = np.where(ring[..., None], c[i[0], i[1]], c)
                rgb[w] = c
            over = np.maximum(over, a)

    def save(self, folder):
        os.makedirs(folder, exist_ok=True)

        def store(name):
            rgb, a = self.layers[name]
            img = np.dstack([np.clip(rgb, 0, 255), a * 255]).round().astype(np.uint8)
            Image.fromarray(img, "RGBA").save(f"{folder}/{name}.png", compress_level=1)

        with ThreadPoolExecutor(6) as pool:
            list(pool.map(store, self.layers))

    def svg(self, file, body, open_mouth, defs="", folder="layers"):
        """The drawing for `l2d import`: groups become parts, `data-clip` clips to the layer below."""
        def image(name, more=""):
            return (f'<g id="{name}"{more}><image href="{folder}/{name}.png" x="0" y="0" '
                    f'width="{self.W}" height="{self.H}"/></g>\n')

        clip = ' data-clip="1"'
        out = [f'<svg xmlns="http://www.w3.org/2000/svg" width="{self.W}" height="{self.H}" '
               f'viewBox="0 0 {self.W} {self.H}">\n<defs>{defs}</defs>\n', image("HairBack"),
               '<g id="Body">\n', *map(image, body), '</g>\n<g id="Head">\n', image("EarR"), image("EarL"),
               '<g id="Face">\n', image("Skin"), image("HairShade", clip + ' style="mix-blend-mode: multiply"'),
               *map(image, ("BlushR", "BlushL", "DotR", "DotL", "Nose")), "</g>\n",
               f'<g id="Mouth">\n{open_mouth.strip()}\n</g>\n', image("MouthLine"), image("LipShade")]
        for s in "RL":
            out += [f'<g id="Eye{s}">\n', image("EyeWhite" + s), image("Iris" + s, clip),
                    *(image(n + s) for n in ("LashLower", "Crease", "LashTail", "LashFlick", "LashUpper")), "</g>\n"]
        out += [*map(image, ("HairSideR", "HairSideL", "HairFront", "BrowR", "BrowL")), "</g>\n</svg>\n"]
        with open(file, "w") as f:
            f.writelines(out)
