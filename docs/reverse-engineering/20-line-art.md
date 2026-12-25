# Line art (ArtPath)

How the reference stores, bends and draws lines with a brush. Own words; no code
of the reference. What this project does with them is at the end.

Source marks: **[code: Class.method]** read in the decompiled or disassembled
class; **[data]** seen in the sample projects; **[script]** checked by running
the reference's own class headless on random input against our own version, with
counts; **[derived]** follows from the code by reasoning; **[unclear]** open.
Arithmetic is `f32` unless a line says double.

Not repeated here: ids, guids, lists, copies, keys, deleting, reparenting
(`docs/reverse-engineering/11-editing.md`), the curve of chapter 13 A.6, deform
paths and `PointInTriangle` (chapter 17), extended interpolation (chapter 13),
the `artPathWidth` track (chapter 19).

Package shorts: `ap.*` = `com.live2d.cubism.doc.model.drawable.artPath.*`,
`Line.*` = `ap.Line.*`, `apTool.*` =
`com.live2d.cubism.view.palette.tool.toolMode.artPath.*`, `def.a` and `def.c` =
the obfuscated classes `a` and `c` of the default package.

## 0. In short

- An ArtPath is a drawable whose shape is a list of control points per
  keyform. Each point has position, half width, opacity, RGBA colour and a
  corner flag. The mesh is built new from the calculated form each time; it is
  never stored.
- Deformers act on the control points. The strip is built afterwards in canvas
  space, so a scaling deformer does not scale the line width.
- moc3 export **deletes all ArtPaths**. They are for video export only. Nothing
  of the geometry has to match for moc3; it matters for our renderer only.
- No sample project contains one. ren_t01 has two brushes that nothing uses.
- The geometry below is complete and gives the same bits as the reference (4.9).

---

## 1. Stored objects

### 1.1 Which samples have any

Text search in the unpacked XML of all 4 cmo3 and 4 can3 samples: 0
`CArtPathSource` in all 8 files [script]. The brush list
(`CArtPathBrushSetting`) exists in every model; it is empty except in
**ren_t01**, which has 2 brushes (1.8) [data]. So the element order below comes
from the writer methods, and is not confirmed by a file. [code]

### 1.2 `CArtPathSource`

[code: ap.CArtPathSource.serialize] After the super object `ACDrawableSource`
(id, guid, target deformer, clip list, invert flag, extensions ... as for an
ArtMesh); class version 1; in this order:

| element | type | new object | meaning |
| --- | --- | --- | --- |
| `brushGuid` | `CArtPathBrushGuid` | null guid; the tools then set the default brush | brush of the model's brush list |
| `keyforms` | `carray_list` of `CArtPathForm` | one form | one per key combination |
| `divNum` | `i` | 20 | samples between two control points |
| `lineAlgorithm` | enum `LineAlgorithm`: `LCNS`, `SNS` | `LCNS` | curve type; shown as "Ellipse Interpolation" and "SNS Interpolation" |
| `lineAlignment` | enum: `CENTER`, `LEFT_CCW`, `RIGHT_CCW` | `CENTER` | where the strip lies relative to the curve |
| `userData` | `s` | empty | free text |
| `isClosed` | `b` | false | closed line |

- `defaultOrder_forEditor` (500) exists in memory and is marked as stored, but
  the writer leaves it out.
- The "default keyform" is `keyforms[size / 2]` (integer division).
- "Ellipse Interpolation" is only a label. The algorithm behind it is a cubic
  spline (4.2) and has nothing to do with the ELLIPSE type of chapter 13.
- Copying with new guids also replaces `brushGuid`; pasting repairs it
  afterwards by finding the brush again.

### 1.3 `CArtPathForm`

[code: ap.CArtPathForm] After `ACDrawableForm` (guid, draw order 500, opacity 1,
multiply colour, screen colour, `coordType`): one element `positions`, a
`carray_list` of `CArtPathPoint`.

`coordType` is canvas when the target deformer is ROOT, else deformer-local.
Every form of one path has the same number of points, and the points with the
same index have the same `ctrlPtId`.

### 1.4 `CArtPathPoint`

[code: ap.CArtPathPoint.serialize] Class version 1, in this order:

| element | type | default | meaning |
| --- | --- | --- | --- |
| `ownerGuid` | `CDrawableGuid` | the path | owner |
| `ctrlPtId` | `CArtPathPointGuid` | new | identity of the point; same in all forms |
| `curvePointPosition` | `CSplineCurvePoint` | | position, see below |
| `width` | `f` | 10 | **half** width in canvas pixels; the UI shows twice the value |
| `opacity` | `f` | 1 | 0..1 |
| `colorRed`, `colorGreen`, `colorBlue`, `colorAlpha` | `f` | 0, 0, 0, 1 | alpha = how much the colour replaces the brush picture (4.8) |
| `isCorner` | `b` | false | straight pieces on both sides (4.3) |

`CSplineCurvePoint` (version 1): `point`, `startVelocity`, `endVelocity`, each a
`GVector2`. The geometry reads only `point`; the two velocities stay (0,0) and
are carried along. [code]

- Clamp: opacity to 0..1, width to at least 0. The form class names a largest
  width of 2000, the tools clamp to 0..100 (stored value).
- A point is "invisible" if its opacity or its width is 0.
- A point created without any default setting gets the colour (0,0,0,**0**).

### 1.5 Extension: points that follow a mesh

[code: ap.CArtPathPointToArtMeshExtension, its handler and BindingData] An
extension of the source, version tag `CArtPathPointToArtMeshExtension_version`
= 1:

- `artPathPointToPointInTriangle`: `HashMap` from `ctrlPtId` to
  `CArtPathPointToArtMeshExtension_BindingData` with `guid` (`CDrawableGuid` of
  the mesh) and `pointInTriangle` (`PointInTriangle`, fields as in chapter 17).
- Entries whose point or mesh is gone, or whose triangle no longer exists, are
  removed when the path or mesh is edited.

### 1.6 `CArtPathBrushSetting` and `CArtPathBrush`

The model source has the element `artPathBrushesSetting`; its only field is the
list `brushes`. `CArtPathBrush`, version 1, in this order [code:
ap.CArtPathBrush.serialize; ren_t01 agrees, data]:

| element | type | default | meaning |
| --- | --- | --- | --- |
| `name` | `s` | | unique among the brushes |
| `guid` | `CArtPathBrushGuid` | new | |
| `id` | `CArtPathBrushId` | `ArtPathBrush`, `ArtPathBrush2`, ... | unique among the brushes and all object ids |
| `drawingCurveType` | enum: `SIMPLE`, `UV_MANAGED`, `TIP_USE`, `SPRITE` | by picture | how the picture is laid along the line |
| `textureUvData` | object | | see below |
| `fixWidthData` | object | | see below |
| `spriteData` | object | | see below |
| `widthCoefficient` | `f` | 1 | factor on every width |
| `textureInput` | `CArtPathBrush_TextureInput` | | the picture |

`TextureUvData` (version 1), nine `f` from 0 to 1 in the brush picture:

| element | "set default" value | meaning |
| --- | --- | --- |
| `up` | 0 | v of the outer edge on the +normal side |
| `upInter` | 0.3 | v of the inner row on that side |
| `center` | 0.5 | v of the curve |
| `downInter` | 0.7 | v of the inner row on the other side |
| `down` | 1 | v of the outer edge on the other side |
| `inStart` | 0 | u where the start tip begins |
| `repeatStart` | 0.1 | u where the repeated part begins |
| `repeatEnd` | 0.6 | u where the repeated part ends |
| `outEnd` | 1 | u where the end tip ends |

The bare constructor leaves all nine at 0. "Automatic centre" sets `center` to
`(upInter + downInter) / 2`.

`FixWidthData`: `upFixedWidth`, `downFixedWidth` (`f`, 0..99 px, set-default 1
and 1): the outer bands keep this width whatever the line width is.

`SpriteData`:

| element | type | default | meaning |
| --- | --- | --- | --- |
| `density` | `f` | 4 (0..10) | how densely the sprites lie |
| `atlasSizeInfo` | int array | | side length of each sprite, ascending |
| `atlasUvInfo` | float array | | 8 numbers per sprite: 4 corners (4.6) |
| `useTextureMagnification` | `f` | 1 (0.01..100) | factor on the size when a sprite is picked |

### 1.7 Brush picture

[code: ap.CArtPathBrush_TextureInput, def.c]

`textureInput` holds `texture` (`GTexture2D`), `positions` (float array),
`editableMesh` (empty), `textureState`, `colorComposition` (`NORMAL`),
`_textureInputs` and `currentTextureInputData` (a `CTextureInput_ModelImage`).
The picture is a normal model image: importing a brush picture runs the usual
layered-image import, and the texture manager remembers the layered image's guid
in `artPathBrushUsingLayeredImageIds`. Brush pictures are never put on a texture
atlas (a constant switches that off).

uv in the brush → uv in the texture:

```
M = scale(1/w, 1/h of the cached image) * cachedTransform
    * inverse(imageLocalToCanvas) * inverse(optionalTransform)
q = M * (u * imageWidth, v * imageHeight)
```

Without a current texture input all uvs become 0.
For sprites `atlasUvInfo = M * positions`.

Creating a brush from pictures:

- one picture → `TIP_USE`;
- several pictures → `SPRITE`. Sorted ascending by `s = max(w, h)`; each picture
  is drawn **stretched to an s × s square** into one row, 2 px between them,
  row width `sum(s + 2)`, height = largest `s`. `atlasSizeInfo` gets `s`; the
  corner order in `positions` is (right, top), (left, top), (right, bottom),
  (left, bottom).

When the brush list of a model is empty and the tool is entered, the two built-in
brushes ("Watercolor", "Pencil"; files `water.cabr`, `pencil.cabr` inside the
program) are added, once per model and session. The program also asks to change
the target version to "SDK (not available)". The built-in pictures belong to the
reference; do not ship them.

Brush file `.cabr`: one serialized `BrushExportData`, version 1, with name, guid,
id, `drawingCurveType`, `textureUvData`, `fixWidthData`, `spriteData`,
`widthCoefficient`, `texture`, `texture_input_positions`.

### 1.8 The two brushes of ren_t01 [data]

First: name "Watercolor", id `ArtPathBrush`, `TIP_USE`, up 0, upInter 0, center
0.5, downInter 1, down 1, inStart 0, repeatStart 0.2, repeatEnd 0.75, outEnd 1,
fixed widths 0 / 0, density 4, magnification 1, `widthCoefficient` 1. Second: id
`ArtPathBrush2`. No object uses them.

With upInter = up and downInter = down the outer bands have no picture height:
the picture sits on the two inner bands, and with fixed widths 0 the outer bands
have no area. [derived]

### 1.9 Settings outside the project

[code: ap.CArtPathDefaultBrushSetting, setting.AppSetting] Editor preferences,
not project data; ours are plain command parameters with these defaults.

| setting | default |
| --- | --- |
| new point: stored width / opacity / colour | 10 / 1 / (0,0,0,0) |
| remembered per brush guid, plus one without a brush | at most 1000 entries |
| points per piece | `divNum` 20 |
| opacity brush: change per pen event | 0.1 (shown as 10 %) |
| width brush: change per pen event | 1 px of stored width (1..100) |
| diameter of both brushes | 100 px (0.1..10000) |
| diameter follows the pen pressure | option |
| stroke: point interval | 10 px |
| stroke: corner detection / limit | on / 120° |
| stroke: close automatically | on |
| stroke: width by pen pressure | on, 30 (full width) |
| stroke: opacity by pen pressure | on, 100 % |

---

## 2. Evaluation

### 2.1 Interpolating the forms

[code: ap.CArtPathForm.blend, view.ay] Start from an all-zero form, then add each
contributing form with its weight:

- position, width, RGBA, point opacity, form opacity, draw order, multiply and
  screen colour: plain weighted sums;
- `isCorner`: OR over **all contributing forms**, whatever their weight;
- draw order as an integer: truncated after adding 0.001 with the sign of the
  value;
- then extended interpolation per control point (chapter 13).

Blend shapes add `w * (target - default)` in the same way. At the end everything
is clamped: draw order 0..1000, form opacity 0..1, colours, each point (1.4).

### 2.2 Order of the steps

[code: view.ay]

1. Interpolate all forms (2.1).
2. All deformers; then all art meshes; then all art paths: the deformer chain
   transforms the **control points**. Widths are not touched.
3. Affecters.
4. Follow-mesh step (1.5), after everything above, so it sees the finished
   meshes: the path gets a copy of its form, in which each bound point is placed
   at its triangle position in the mesh's current shape. Points without an entry
   stay. A missing mesh or triangle only logs a warning, the point stays.
5. Form animation, if active, replaces the form.
6. Build the strip in canvas coordinates (section 4), only if the path is marked
   as changed.

Which form the builder takes, first that exists: animated, after the follow
step, after affecters, deformed, locally animated, interpolated.

### 2.3 Values for drawing

```
opacity  = clamp(form opacity) * source visible * total deformer opacity
           (* part and editor factors, as for meshes)
multiply = form multiply * deformer multiply
screen   = f + d - f * d
```

Drawn if opacity > 0, or if something uses it as a mask. Draw order sorts
together with meshes. Masks: `clipGuidList` plus the invert flag as for meshes.
No culling; always normal "over" blending. [code: view.ay, ap renderer]

---

## 3. Export

### 3.1 moc3

[code: exporter.x] After the model is copied, the first step **removes every
`CArtPathSource`** from the copy. No path, no brush, no brush picture reaches the
moc3 or the texture folder. The UI texts say the same.

Consequence: the removal does not clean the `clipGuidList` of others. A mesh (or
an offscreen part) masked by an ArtPath is exported with mask index **−1**, still
counted in its mask count. What the runtime does with −1 is not known
[unclear]. **Do not copy**: drop the entry and warn; if no mask is left, the mesh
is exported unmasked, also with a warning.

### 3.2 Video, pictures, PSD

Drawn like on the canvas. In the PSD export render the masks are left out.
[code]

### 3.3 Turning a path into a mesh

There is **no such command** in the reference. The strip builder has only two
users, the refresh of the path's own mesh and the preview of a pen stroke, and
no UI text names a conversion [code: class search over the program without the
licence packages]. The only conversion is ArtPath → deform path (5.12).

An own command would be useful, since moc3 drops paths: build the strip of
section 4 for each keyform, write vertices and uvs as an ArtMesh, put the brush
picture on the atlas. For the strip types the triangle list and the uvs depend
only on point count, `divNum`, type and closed flag, so all keyforms fit
together. Position and width survive; opacity and colour per point do not (a mesh
has no vertex colours) and would have to be baked into the picture. Between keys
the mesh interpolates vertices, not control points, so the result differs a
little there. [derived; our idea, not the reference's]

---

## 4. Geometry: control points → triangles

[code: ap.c, Line.e, Line.h, Line.i and the helpers in Line.a] 4.2 to 4.6 are
read in code **and** checked against the running class [script], see 4.9. 4.1,
4.7 and 4.8 are read only.

### 4.1 Input

- Fewer than 2 points: nothing is drawn.
- `P[i]` = canvas position of the calculated form's point `i`.
- `W[i] = width * k * widthCoefficient`; `k` = value of the `artPathWidth` track
  / 100, 1 without a track; `widthCoefficient` = 1 without a brush.
- `A[i]` = opacity; `C[i]` = RGBA, `K[i]` = corner flag.
- `closed` = `isClosed` and at least 3 points.
- Type = that of the brush; `SIMPLE` without a brush.

| type | mesh | u along the line |
| --- | --- | --- |
| `SIMPLE` | strip with 3 rows (4.5) | ping-pong |
| `UV_MANAGED` | strip with 5 rows | ping-pong |
| `TIP_USE` | strip with 5 rows | start tip, ping-pong, end tip; when closed: ping-pong |
| `SPRITE` | single squares (4.6) | none |

Colours are 8 bit per channel at every step:

```
q8(x) = (f32) int((f64)(x * 255) + 0.5) / 255        x * 255 in f32
```

It is applied to the input colours and to each interpolated colour. Our renderer
may keep floats; the difference is at most half an 8-bit step per interpolation.

Vector rules used below: `v / s` is `(1/s) * v`; `unit(v)`: `q = x*x + y*y`, zero
if `q` is not > 0, else `v * (1 / (f32) sqrt((f64) q))`; `perp(v) = (v.y, -v.x)`.
Canvas y points down.

### 4.2 Centre line

`d = divNum + 1`. So a piece between two control points has `divNum` samples
inside, plus the control points.

**Two points**: `divNum + 2` samples, `t = (1/(divNum+1)) * i`,
`P0*(1-t) + P1*t`.

**Open, 3 or more points**: `(n-1)*d + 1` samples; sample `i*d + k` is on piece
`i` at `s = k/d`; the last sample is the end of the last piece.

**Closed**: the lists `P, W, A, C, K` are first extended to
`[last, all..., first, second]`, sampled as an open line, then `d` samples are
dropped at the front and `d + 1` at the end. `n*d` samples remain; the first is
`P[0]`, the last lies one step before it.

**LCNS** — natural cubic spline over chord length:

```
t_0 = 0;  t_i = (sum of the first i chord lengths) / (largest sum)
D_i = t_{i+1} - t_i

inner points, r = D_{i-1} / (D_{i-1} + D_i):
  v_i = ( (2r-1)/(r(r-1)) * P_i  +  (r-1)/r * P_{i-1}  +  r/(1-r) * P_{i+1} )
        / (D_{i-1} + D_i)                        true division, each component

ends:
  v_0 = ((P_1 - P_0) * 2) * (1/D_0)               - v_1
  v_N = ((P_N - P_{N-1}) * 2) * (1/D_{N-1})       - v_{N-1}

a v with a non-finite component becomes (0,0)     (doubled points)

piece i:  m0 = D_i * v_i,  m1 = D_i * v_{i+1}
  c3 =  2 P_i - 2 P_{i+1} +   m0 + m1
  c2 = -3 P_i + 3 P_{i+1} - 2 m0 - m1
  c1 = m0
  c0 = P_i
  point(s) = s*s*s*c3 + s*s*c2 + s*c1 + c0,   s = k * (1/d)
```

For equal bits: each sum starts at 0 and adds the terms from last to first (`m1,
m0, P_{i+1}, P_i`; then `c0, c1, c2, c3`), and `s*s*s` is `(s*s)*s`. For a normal
renderer the order does not matter (largest difference seen with another order:
0.0011 px).

**SNS** — the spline of chapter 13 A.6 through the points, `t = k / d`. One
detail of A.6 matters only with doubled points: **if a chord length is 0, only the
term `T` becomes 0**, so

```
start(k) = (0 - v_{k+1}) * 0.5       if d_k = 0
end(k)   = (0 - v_{k-1}) * 0.5       if d_{k-1} = 0
```

not the whole value 0. [script: with this 0 of 12,942 values differ]

### 4.3 Corners

After the centre line is computed, for sample `k`: `seg = k div d`. If `K[seg]`
or `K[seg+1]` is set, the sample is replaced by the straight point
`lerp(P[seg], P[seg+1], (k mod d) / d)`. The very last sample uses the flag of the
last point. The spline itself does not know about corners: the neighbouring
curved pieces keep their tangents, so the line has a kink in the direction at the
other end of a straight piece too.

### 4.4 Width, opacity, colour, u

Along piece `i` with `t = (1/d) * k`:

```
width, opacity:  (1-t) * a + t * b
colour:          q8(a + (b - a) * t)           each channel
```

By sample number, not by arc length. The last sample has the last point's values.
Closed lines go through the extended lists of 4.2.

**u, ping-pong** (all closed lines, and every type except an open `TIP_USE`):

```
step = (repeatEnd - repeatStart) / divNum
for sample k:  m = k mod divNum;  at m = 0 the direction flips (first run: up)
  up:    u = repeatStart + step * m
  down:  u = repeatEnd   - step * m
```

The period is `divNum` samples although a piece has `divNum + 1` steps, so the
pattern drifts against the control points. On a closed line u jumps at the seam
unless the count fits.

**u, `TIP_USE`, open**, with `segs = (count-1) div (divNum+1)`:

- `segs <= 2`: straight from `inStart` to `outEnd` over all samples.
- else, in order:
  1. first piece: `inStart → repeatStart`, `divNum + 2` samples, both ends in;
  2. each middle piece except the last (`segs - 3` of them): up
     `repeatStart → repeatEnd` with `h1 = ceil(divNum/2)` samples without the
     start value and with the end value (step `/h1`); down with
     `h2 = floor(divNum/2)` samples without both end values (step `/(h2+1)`);
     then one sample `repeatStart`;
  3. last middle piece: `divNum` samples strictly between `repeatStart` and
     `repeatEnd` (step `/(divNum+1)`);
  4. last piece: `repeatEnd → outEnd`, `divNum + 2` samples, both ends in.

The counts add up to `count`.

### 4.5 Strips

Direction for sample `k` (closed lines wrap around):

```
a = unit(perp(X_k - X_{k-1})),  b = unit(perp(X_{k+1} - X_k))
n = unit(a + b)                 inside, and everywhere on a closed line
n = b   at the first sample,  n = a  at the last sample of an open line
o = n * W_k
c = X_k                CENTER
c = X_k - o            LEFT_CCW
c = X_k + o            RIGHT_CCW
```

No mitre, no extra joins, no caps: at a bend the offset stays `W`, so the strip
gets thinner there, and a sharp bend folds over itself. The end of the line is a
straight cut; round ends come only from the brush picture (`TIP_USE`).

**3 rows** (`SIMPLE`), 3 vertices per sample:

| vertex | position | v |
| --- | --- | --- |
| 0 | `c` | center |
| 1 | `c + o` | up |
| 2 | `c - o` | down |

Triangles per piece, `a` = first vertex of sample i, `b` of the next:
(a+1, b+1, a) (a, b+1, b) (b, a, a+2) (a+2, b, b+2).
Closing piece, `a` = last sample, `b` = 0:
(a+2, b+2, a) (a, b+2, b) (b, a, a+1) (a+1, b, b+1) — the same area, other order.

**5 rows** (`UV_MANAGED`, `TIP_USE`), 5 vertices per sample:

```
U = upFixedWidth, L = downFixedWidth;  if 2 * W < U + L:  U = L = W
```

| vertex | position | v |
| --- | --- | --- |
| 0 | `c + o` | up |
| 1 | `c + o - n*U` | upInter |
| 2 | `c` | center |
| 3 | `c - o + n*L` | downInter |
| 4 | `c - o` | down |

Triangles per piece, for `r = 0..3`: (a+r, a+r+1, b+r) (a+r+1, b+r, b+r+1); the
closing piece alike with `b = 0`.

All 3 or 5 vertices of a sample get the same u, RGBA and opacity. Brush uvs go
through the matrix of 1.7 afterwards.

For equal bits only: the reference normalises `n` again before each further use
of a component; `re-cache/probes/artpath/art.py` shows where.

### 4.6 Sprites

One 2-triangle square per sprite, placed along the sampled centre line. A closed
line gets its first sample appended. For each pair of neighbouring samples
(`i`, from `a` to `b`):

1. a sprite at `a`, scale 1, `t = 0`;
2. then recursively between the two samples `(p0, w0, t0)` and `(p1, w1, t1)`:

```
if (w0 + w1) / 2 < 0.1: stop
s = w0 + w1;  mean = (s + s/2) / 2;  g = |p0 - p1| * density
scale = 0 if mean = 0;  1 if mean < g;  else g / mean
if scale < 0.2: stop
sprite at the middle (all values half and half, colour with q8), this scale
left half, then right half
```

The sprite of the very last sample is never made.

One sprite: half side `h = W * scale`, opacity `A * scale`; centre `c` as in 4.5
with `o = perp(unit(p1 - p0)) * W`. Its corners `(h,-h) (-h,-h) (h,h) (-h,h)` are
rotated by an angle; triangles (0,1,2) (1,2,3), written as 6 separate vertices.

**Angle.** Direction `unit(p1 - p0)`, turned by a number of whole degrees taken
from a fixed table of 20 rows × 100 numbers (0..359); row = `i mod 20`, column =
`int(t * 100) mod 99`. Then an approximate `atan2` in degrees, with `r` = smaller
/ larger of |x|, |y|: `r * (r * (r * (829r - 2011) - 58) + 5741) / 100`, and the
usual sign and 90°/180° corrections per octant. The corrections are missing for
`x = 0` and for `y = 0, x < 0`, so those directions come out wrong. The table is
only a source of "random" but repeatable turns: **use our own** repeatable
pseudo-random turn and a real `atan2`. It is not reproduced here.

**Which picture**: `s = W * useTextureMagnification` (half width against the full
side length of the picture). Among the sprites whose size is not smaller than
`s` (tolerance 1e-4) the nearest one; if there is none, the last (largest). The
list is used only if it has **more than one** entry and the uv list fits; else the
quad is (1,0) (0,1) (0,1) (1,1), which has no area.

### 4.7 Hit test

A click hits the path when it is inside the strip mesh; if both control points of
the piece under the click have opacity 0, it does not hit. [code: ap.a]

### 4.8 Colour of a pixel

[code: ap renderer and its shader] Premultiplied:

```
tex  = brush picture at uv, premultiplied   (without a brush: opaque black, 16x16)
c    = RGBA of the point (interpolated), o = its opacity
rgb  = tex.rgb * (1 - c.a) + c.rgb * tex.a * c.a
rgba = (rgb, tex.a) * o
rgb  = rgb * multiply;  rgb = rgb + screen * a - rgb * screen
out  = rgba * object opacity
mask: out * max(maskMin, mask or 1 - mask when inverted)
```

So the colour's alpha says how far the picture is tinted, not how transparent the
line is; that is `opacity`. Without a brush the picture is black: alpha 0 gives a
black line whatever the RGB.

If the target version is not "SDK (not available)" or "latest", the reference
draws all paths in constant half-transparent red as a warning.

### 4.9 Checks

Reference classes `Line.h` and `Line.i` run headless against our own version:
`re-cache/probes/artpath/art.py`, `strips.py`, `alg.py`, oracle
`re-cache/probes/artpath/ora/ArtOracle.java`. Random input: 2..8 points,
coordinates up to ±2000, some doubled points, open and closed, corners, all three
alignments, both curve types, `divNum` 1, 2, 3, 5, 6, 20, random uv data, fixed
widths, density and sprite lists.

| check | cases | values | different | largest difference |
| --- | --- | --- | --- | --- |
| centre lines alone | 400 | 23,040 (LCNS 10,098, SNS 12,942) | 0 | 0 |
| strips, 3 seeds: centre line, positions, uv, colours, opacity, triangles | 1,050 | 1,709,182 | 0 | 0 |
| sprites | 20 | 28.7 million | 0 | 0 |

Not covered by the scripts: the step from the model to the input of the strip
builder (4.1), the brush matrix (1.7) and the shader (4.8). Those are read in
code only; no picture was compared.

### 4.10 Worked example

All values below equal the reference's output. Points (0,0), (100,20), (120,80),
(60,130); stored widths 2, 10, 6, 0; opacities 1, 1, 0.5, 0; `divNum` 3;
`CENTER`; no corners unless said.

LCNS open, centre line:
(0, 0) (32.840706, −3.881812) (60.454277, −1.8424163) (82.840706, 6.1181865)
(100, 20) (108.70027, 32.847168) (115.84653, 48.81389) (120.06953, 65.373665)
(120, 80) (113.77507, 94.99629) (101.70009, 108.32838) (83.77507, 119.99628)
(60, 129.99998)

SNS open:
(0, 0) (27.99393, −1.0689439) (54.85735, 0.1577692) (79.2921, 6.3055973)
(100, 20) (110.22492, 33.05791) (117.51463, 48.445347) (121.04703, 64.61011)
(120, 80) (111.88942, 96.03092) (97.83077, 109.028076) (79.856735, 120.011185)
(60, 130)

LCNS closed, 16 samples; the pieces that differ from the open line:
(18.610594, −3.8068457) (47.80529, −1.7757797) (78.097336, 6.143176) after point
0; (111.13011, 96.37272) (94.64688, 111.99886) (75.8402, 124.125565) after point
2; (34.96506, 113.34139) (11.326984, 71.387726) (−2.9745865, 26.240204) after
point 3.

LCNS open with point 1 as corner: pieces 0 and 1 straight ((25, 5) (50, 10)
(75, 15) (100, 20) (105, 35) (110, 50) (115, 65)), piece 2 as without a corner.

3 rows, first two samples (vertex 0, 1, 2):
(0, 0) (−0.23476812, −1.9861732) (0.23476812, 1.9861732);
(32.840706, −3.881812) (32.752846, −7.880847) (32.928566, 0.117222786).

5 rows, fixed widths 1 / 1, second sample: (32.752846, −7.880847)
(32.77481, −6.8810883) (32.840706, −3.881812) (32.9066, −0.88253593)
(32.928566, 0.117222786).

u with the set-default uv data. Ping-pong: 0.1, 0.26666668, 0.43333334, 0.6,
0.43333334, 0.26666668, 0.1, ... `TIP_USE`: 0, 0.025, 0.05, 0.075, 0.1, 0.225,
0.35, 0.475, 0.6, 0.70000005, 0.8, 0.9, 1.

---

## 5. Commands

All read in code; nothing here was run. Most editing commands work on the
**current keyform**: without a form exactly at the parameter position they refuse
with a message. The list of points is changed in all forms at once. "Canvas move"
means: canvas position → through the inverse of the target deformer → local
position of that form.

### 5.1 New path

[code: ap.a creation, R.a] Inputs: name, id, reference object, draw order.

- id: prefix `ArtPath`, made unique.
- Target deformer and part by reference object:

| reference | target deformer | part |
| --- | --- | --- |
| deformer | that deformer | its part |
| part | ROOT | that part |
| other object | its target deformer | its part |
| none | ROOT | root part |

- Place in the part: at `max(index of the reference object, 0)`.
- Name: the given one in the root part; else a text made from the part's name
  ("ArtPath <part>"), made unique.
- One form, opacity 1, draw order: the one given, else 500. The tools give the
  selected mesh's current draw order, or the first form's of a selected part,
  else **1000**.
- `coordType` as in 1.3, one-form key grid, brush = default brush.
- The program's limit on the number of objects applies.

### 5.2 Add a point

[code: ap.a add] `index` = place in the list, −1 = at the end. The new point gets
one new `ctrlPtId`, the same in all forms.

- **No point yet**: the same point in all forms, values from the default setting.
- **One point**: index 1 (or 0). In the current form at the clicked place; the
  offset from the first point is repeated in every other form. Width, opacity and
  colour from each form's first point.
- **Two or more, open, at an end**: take the offset to the end point as length
  and angle against the end direction (end − neighbour) in the current form. In
  every form: that length and angle from its own end point and end direction.
  Values of the end point.
- **Two or more, inside** (or closed): neighbours A = index−1, B = index (wrapping).
  - Current form: the clicked place, or with "snap" the nearest place on its
    curve. `r = |p-A| / (|p-A| + |p-B|)`, 0 if both are 0. Width, opacity, RGBA =
    `(1-r)*A + r*B`.
  - Other forms: the place at the share `r` of the arc length of their own
    sampled canvas curve between A and B; values with the same `r`.

Index from a click on the curve: nearest sampled section `j` →
`j div (divNum+1) + 1`. Clicks farther away than the pick range: 0 or the end,
whichever end is nearer.

The curve in the other forms changes a little by the insertion, since the spline
goes through one more point. The reference does not correct that.

### 5.3 Move, corner, delete, close

- **Move**: canvas move of the selected points by `delta * weight` in the current
  form.
- **Corner**: the button flips the flag of the point in **each form
  separately**; forms with different flags stay different. Better: set one value
  in all forms.
- **Delete**: the index is removed in all forms, follow entries are cleaned. A
  path that would have no point left is deleted as an object.
- **Close**: open path with more than 2 points, one end selected, the other end
  clicked: `isClosed = true`.

### 5.4 Width and opacity

- **Brush**: all points of the selected paths within `brushSize / 2` (canvas) of
  the pen; the size is multiplied by the pressure if that option is on. Per pen
  event the value changes by ± pressure * change per event (1.9). Width clamped to
  0..100 (stored; so the shown width changes by 2 at level 1), opacity to 0..1.
- **Thicker / thinner**: selected points, `width + delta`, clamped to 0..100.
- Inspector: values of the selected points; width shown doubled.

### 5.5 Pen strokes

[code: ap.H, ap.K, ap.L, apTool.ToolGroup_ArtPath_Create_With_Stroke]

1. Collect canvas points with pressure (1 without a pen).
2. Thin out: keep the first and last point, and each point where the length since
   the last kept one reaches the interval (10 px). At least 2 points are needed.
3. Width (stored): pressure * level / 2; without pressure control level / 2.
   Opacity: pressure * int(level) / 100.
4. Corner (if on): inner angle at the point < 120°, from acos of the two unit
   directions.
5. Colour from the default setting. Written into the new path's form.

**Redraw a path**: the points stay, their number and values too. The new stroke
is measured by chord length, each point goes to the place at its old share of the
length. With 2 or more points selected only the part between them is replaced.
Current form only.

### 5.6 Connect two paths

[code: apTool.y] End of open path A, then end of open path B. Picking the other
end of A itself just closes it. Refused: follow entries on either path, no form at
the current position, closed paths, form-animation view, different key grids.

1. If A's first point is used, reverse all of A's forms, so the joint is A's end.
2. Append B's points, reversed if B's last point is the joint, with B's values.
3. Both paths work in canvas space: for every form of A, set the parameters to its
   keys and copy B's canvas positions, widths, colours and opacities at that
   position. Then A gets its deformer back.
4. With the "merge" key pressed A's old end point is removed, so one joint point
   stays.
5. B is deleted, the joint is selected.

The check that both key grids agree compares A with itself (section 6). Ours: B
must have forms at exactly the same keys, or B is evaluated at A's keys, which
step 3 does anyway.

### 5.7 Cut

[code: apTool.G] At a point, or at the nearest place on the curve; then a point is
first inserted there (5.2). Refused as in 5.6, and at the ends of an open path.

- **Closed path**: becomes open. Points are rotated so that the cut point is the
  first, and a copy of it is added at the end. The line stays complete; its shape
  changes a little near the cut (open instead of closed spline) and an open
  `TIP_USE` brush now draws its tips. [derived]
- **Open path**: a copy of the object, name `<name>_div`, same brush, right behind
  it in the part. The original keeps points `0..k`, the copy `k..end`; both have
  point `k`. In all forms.

### 5.8 From the outline of meshes ("Auto-generate ArtPath")

[code: def.r.d, com.live2d.util.aK, com.live2d.util.d]

1. Meshes selected (or named in a setting), all visible. Inside = canvas pixels
   where the hit test of any of them finds a picture alpha > 5/255.
2. Trace the outline: start at the first inside pixel in row order; eight
   neighbours, directions 0 = (1,0), 1 = (1,1), 2 = (0,1), ... 7 = (1,−1). Keep
   the direction one came from (4 at the start); try the directions after it in
   turn and take the first inside pixel; the new "came from" is the opposite of
   the step. Stop when a pair (pixel, direction) repeats. Drop a last point equal
   to the first.
3. Fewer than 16 points: refused ("extremely small area").
4. Simplify with Douglas-Peucker, tolerance **10 px**, over the points 0..last,
   distance to the section, not to the endless line. If no inner point is kept:
   0, half, last.
5. Control points: every kept point **and the outline point half way** (by index)
   to the next one; then the last point.
6. Width, opacity, colour from the default setting; corner where the inner angle
   between the two neighbours (0..360°, straight = 180°) is < 110 or > 250, never
   at the first and last point.
7. The path stays **open**. Name `<mesh name> Path`; draw order, target deformer
   and place in the part of the frontmost mesh; default brush.

Only the first outline is traced: separate islands and holes are ignored.
Reproducible, but the result depends on the canvas hit test; the exact pixels
depend on where pixel centres are sampled. Not compared by script. [unclear]

### 5.9 Fitting points to an outline

- **Align to outline** (def.r.e): paths with ≥ 3 points; each selected point (or
  all) goes to the nearest outline point of the named meshes. Current form.
- **Add the farthest point** (def.r.b): the outline point farthest from the
  sampled curve is inserted (5.2). It says "matches" when that distance is < 0.5,
  or < 2 at a place that is already a point.
- **Add middle points**: for each piece (or each pair of neighbouring selected
  points) the middle of the samples: `divNum` odd: sample `(divNum+1)/2`; even:
  mean of `divNum/2` and `divNum/2 + 1`.

### 5.10 Taking width, opacity and colour from a picture

[code: def.r, def.a] One selected mesh is the source. The colour at a canvas point
is the picture pixel of the mesh under it, read through the undeformed picture
placement if known, else through the triangle's uv; outside: none.

Parameters:

| name | default | preset 2 | preset 3 |
| --- | --- | --- | --- |
| `colorDiffThreshold` | 0.5 | 0.1 | 0.5 |
| `maxLineWidth` | 50 | 5 | 10 |
| `lineStep` | 0.1 | 0.1 | 0.1 |
| `alphaThreshold` | 0.05 | 0 | 0.05 |
| `searchRange` | 100 | 100 | 100 |
| `ignoreInvisiblePoint` | true | true | true |

With `ignoreInvisiblePoint` the opacity and width steps skip points that are
invisible (1.4).

- **Similarity** of two colours: product over r, g, b, a of `1 - |difference|`; 0
  if one is missing. Similar = above the threshold.
- **Opacity** = picture alpha at the point, 0 if none. The form opacity becomes
  the mesh's form opacity.
- **Colour** = picture RGB, colour alpha 1.
- **Width** (≥ 3 points): direction at a point = next − previous point, at the ends
  the one piece. Walk outwards on both sides along the normal in `lineStep`; the
  first distance at which the colour on either side is not similar to the one at
  the point is the stored (half) width. Used only if < `maxLineWidth`.
- **Move onto the line** (centre): on each side find the first transparent
  place (alpha < `alphaThreshold`) within `searchRange`. Start at the nearer one
  and scan across the point to the other side, noting every step where the colour
  changes (not similar) or alpha switches between 0 and not 0; five missing
  colours end the scan; for steps < 1 changes ≤ 2 steps apart count once. The
  sections between changes with a width in (1.1, 20) are candidates: the section
  containing the point (its centre is nearer than half its width; else the
  first), against its neighbour, the thinner wins, and the point goes to its
  centre. Neighbour: at an end of the list the only one, inside always the
  **next** one. The code compares the two distances and then does nothing with
  the result, a mistake of the reference [code: bytecode]. No candidate: the
  point stays.
- Transparency on neither side: scan `searchRange` both ways. The point itself
  transparent on both sides: go outwards to the first place with alpha > threshold
  and scan from there back.

Order in the reference when all three are chosen: not looked at. [unclear] A
sensible order is centre, then width, opacity, colour.

Reproducible as rules; exact equality would need the same picture sampling, which
is not worth it.

### 5.11 Follow a mesh / stop following

[code: ap.CArtPathPointToArtMeshExtensionHandler, def.r] Selected paths and
meshes. Link: **every** point of the selected paths must lie in one of the selected
meshes on the canvas, else the command refuses, even if only some points are to be
linked. Then each point (or each selected one) gets an entry with the first mesh
in the selection that contains it, and the triangle weights at the current
position. Unlink: remove the extension, or only the selected points' entries.

### 5.12 Deform path from an ArtPath

[code: def.r and the controller extension] One path and one or more meshes. If the
meshes already have deform paths: delete them, keep them, or cancel. Edit level 2
gets every point, level 3 every second one (index 0, 2, ...); each point lies in
the first mesh that contains it; the corner flag is copied; neighbouring points
are joined to one curve. With "keep", the reference cuts the last curve at the old
count − 1 so the new points form their own curve. Ours: just start a new curve.

### 5.13 Copying values onto other forms

Pasting a form with a weight: positions, widths, colours, opacities are mixed with
the weight, the corner flag only at weight ≥ 1. If the point counts differ, the
source form is sampled at the chord-length shares of the target's points; corners
from the nearest source point.

---

## 6. Mistakes of the reference not to copy

Data loss or wrong files:

1. An object masked by an ArtPath is exported with mask index **−1** (3.1).
2. Cutting a **closed** path at its first point only opens it: the rotation step is
   skipped, no copy of the first point is added, and the closing piece disappears.
3. Connecting paths: the check for equal key grids compares path A with itself, so
   only the number of forms is really checked.
4. The current draw order for the editor (`defaultOrder_forEditor`) is not saved.
5. Subtracting two forms (`CArtPathForm.minus`) adds the positions instead. No
   user of it was found that matters.

Geometry (free to do better; nothing depends on it):

6. No mitre, joins or caps; the line gets thinner at bends (4.5).
7. The ping-pong period is `divNum`, not `divNum + 1`; the pattern drifts and jumps
   at the seam of closed lines.
8. Width, opacity and colour run by sample number, not by length; uneven point
   distances give uneven tapering.
9. The corner flag of an interpolated form is an OR of all forms: the line jumps
   between straight and curved at the end of a key interval. Better: blend the
   straight and curved sample positions with the weights of the forms.
10. 8-bit rounding of colours in every step.
11. Sprites: the approximate angle is wrong for exactly vertical and exactly
    leftward directions; the last sprite is missing; pictures are stretched to
    squares; a brush with exactly one picture gets a quad without area, so nothing
    is seen.
12. The helper that samples the widths, opacities and colours of a form for a
    closed path spreads `n + 1` values over the sample count of the **open** line.
    Drawing does not use it; the resampling of 5.13 calls it without the closed
    option and so ignores the closing piece.

Editing:

13. The corner button flips each form alone (5.3).
14. A point created without a default setting has colour alpha 0, so its RGB has no
    effect (1.4).
15. "Apply properties" and the insert at an end take over the colour object of the
    other point, not its values. Whether two points then really share it depends on
    a later copy. [unclear] Ours: plain values.
16. Deform path from an ArtPath cuts only the last curve (5.12).
17. Linking selected points of several paths to a mesh enters all of them into the
    extension of each path, also points of the other paths (5.11).
18. Moving a point onto a line ignores which neighbour section is nearer (5.10).

---

## 7. What an implementation needs

1. Read and write 1.2–1.7 without loss; unknown extensions stay as they are.
2. Export: remove paths, clean mask lists, warn (3.1).
3. Renderer: 2.1–2.3, 4.1–4.5, 4.8. That is the whole normal case. Sprites (4.6)
   only on demand, with our own turns.
4. Commands with the most use without a GUI: new path from points, add, move,
   delete, close, cut, connect, width, opacity, colour; then 5.8 and 5.10.
5. Own addition: ArtPath → ArtMesh (3.3), so that lines reach moc3.

## 8. Open points

- No project file with an ArtPath: the element order in 1.2–1.5 is from the writer
  only.
- No picture compared: matrix (1.7), shader (4.8), order of step 5 in 2.2.
- Reading of a mask index −1 by the runtime.
- Outline tracing (5.8) and picture sampling (5.10) not run against ours.
- The brush dialog was only read for defaults and limits.

## 9. What this project does differently

- `crates/mesh/src/stroke.rs` is the centre line (4.2, both kinds) and the places
  beside it. The numbers of the centre line are those of the reference (2e-3).
- Lines are not drawn by a renderer of their own. Before an export or a picture
  they become **meshes** in a copy of the project (`Editor::lines_to_meshes`,
  also an operation): a straight band with a picture that is made from the
  widths, colours and opacities at the default values. So lines reach moc3 and
  every player, together with their keys, blend shapes, deformers and masks.
- What is lost: colours and opacities *along* a line cannot change with
  parameters (its own opacity and both colours can). Widths can, they are places
  of points.
- Bends have mitres (up to twice the width), ends are round, edges are soft, and
  the length of a piece decides about its number of steps (one for each 7
  pixels), not `divNum`.
- Width, opacity and colour run by the share between two points like in the
  reference (mistake 8 of section 6 is kept, so a line has the same shape there).
- Corners are set at all keys at once (mistake 13).
- Colours: without a brush picture the line has the colour of the point times its
  alpha, as in 4.8 with a black picture. Our name for that alpha is `tint`.
- Brushes (`crates/edit/src/brushes.rs`): their pictures are painted into the
  picture of the band once, at the default values, so they bend and stretch with
  the line afterwards. Where the picture lies follows 4.4 and 4.5 with the line's
  own `divNum`, the colours follow 4.8, `widthCoefficient` counts. Each pixel is
  the mean of many places of the brush, in place of mipmaps.
- Lines with a brush have no round ends of their own; what the picture has at its
  ends is what one sees, as in the reference.
- Sprites follow 4.6 (places, sizes, which picture) with turns of our own. A
  sprite brush without a list of pictures stamps the whole picture; the reference
  draws nothing then.
- New brushes come from .png files (`create_brush`), with the reference's rules
  for one and for many pictures (1.7). `.cabr` files are not read. Objects brought
  from another project lose a brush that is not in this one, with a note.
- No picture was compared with one of the reference (it draws lines only in its
  window); the rules are those read in the code, and the tests check them.
- The line around a mesh (5.8) is simplified with 3 pixels by default instead of
  10, and hangs on the deformer of the mesh.
- Not there: connecting and cutting lines, taking widths from a picture (5.10),
  points that follow a mesh (5.11; the extension is kept as it is).
