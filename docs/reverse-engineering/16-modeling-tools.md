# Modeling tools: corners, mirroring, canvas, reports, pasted meshes

Working notes for `l2d-edit`. Own words; no code of the reference. Same marks as in
`11-editing.md`: **[code: Class.method]** read in the decompiled or disassembled
class, **[data]** seen in the sample projects, **[derived]** follows by reasoning,
**[unclear]** not settled. Numbers like "3.5" with "11-" in front point to sections
of `11-editing.md`. Arithmetic is `f32` unless a line says double. Obfuscated classes
are given by package path; `util` stands for `com.live2d.cubism.doc.modeling.util`.

"Current pose" is the set of parameter values shown by the editor. A headless tool
has to take it as an argument; the parameter defaults are the natural choice.

What `l2d-edit` does differently, on purpose:

- Turning over upside down follows the right rule of 2.2, so that children do not end up turned by half a turn. Culling is only
  switched off when one direction is mirrored; two leave the triangles as they were.
- A mirrored movement also takes scale and colors along.
- Corner forms are kept inside the ranges of their values.
- `resize` moves guides and original shapes with the model and scales the handles of rotation deformers. The anchor also holds for
  the scale.
- Converted ids do not collide with other objects, and parts become `PARTS_...`.
- Copies stand in front of their originals, each in its own part. The mesh generator keeps its settings, and a copied path
  keeps its observer.

Checked on `hiyori_free_t08`: turned over and resized models are the exact mirror image and the exact scaled image in random
poses (below 0.05 pixels). Checked on it and `ren_t01`: copies of all parts lie on their originals in every pose, and the project is
the old one, byte for byte, after the copies are deleted.

Contents: 1 corners, 2 mirroring, 3 canvas and project settings, 4 reports,
5 pasted art meshes, 6 open points.

---

## 1. Corner forms (AUTO_BLEND_4_CORNER, "Synthesize corners")

[code: util.ModelingUtil_AutoShapeBlend; core.IBlendable default methods; blend and
postBlend of the form classes]

### 1.1 What it needs

- At least one selected object, and at least two different parameters bound in the
  *grids* of the selected objects together. Blend parameters do not count.
- Two parameters p1, p2 chosen from these, listed in the order of the parameters.
  First run: the first two; later the program remembers the last pair.

Choices of the dialog:

| choice | values | default |
| --- | --- | --- |
| parameter 1, parameter 2 | from the list above | first two |
| reference value | default value of the parameters, or center `(max + min) * 0.5` | default value |
| keys to overwrite | four corners, each on or off | all on |
| target | all objects, all art meshes, all deformers, selected objects | selected objects |
| skip locked | yes / no | yes |
| skip hidden | yes / no | yes |

Targets: an object counts only if its grid has a binding on **both** parameters.
"All objects" means art meshes and deformers, nothing else. "Selected" can also be a
part or a glue. Locked and hidden are the object's own flags (`isLocked`, `isVisible`),
not those of its parents.

After OK an object is dropped silently when one of its two bindings has fewer than
**3 keys**.

### 1.2 The computation

Corners in this order: (min1, min2), (min1, max2), (max1, min2), (max1, max2). The
values are the **range of the parameter**, not the first and last key. With base values
b1, b2 and a corner c1, c2:

```
A = interpolated form at (c1, b2)
B = interpolated form at (b1, c2)
C = interpolated form at (b1, b2)
corner = A + B - C
```

All other parameters stay at the current pose, for sources and for the target.

- The sources are the results of normal evaluation of the object, in the space of
  its parent deformer (no canvas conversion), before the parent acts. They need not
  be keys; between keys they are interpolated. Movement by blend shapes at the
  current pose is contained. [code: ACParameterControllable.interpolatedForm,
  morphTarget.C]
- The target is the form whose keys are *exactly* (float equality) the pose
  (c1, c2, others). No such cell: nothing happens for this object and corner. So
  a corner without a key is not created, and with a third binding only the cells at
  its current value change. If a blend shape key matches the pose, its form is
  the target instead of the grid form (11-5.1). [code: KeyformGridSource.findKeyform]
- **No keys and no forms are created.** Guid, name, notes and `coordType` of the
  target stay.

It is done in three steps, which matters for rounding. `mix(T, S, w)` sets
`T = (0 + T * (1 - w)) + S * w` and then rounds the draw order (11-1.4):

```
mix(T, A, 1);  mix(T, B, 0.5);  mix(T, C, -1)
```

So the exact value is `((A*0.5) + (B*0.5)) * 2 - C`, up to the zero terms.

| form | values that take part |
| --- | --- |
| art mesh | `positions`, `drawOrder`, `opacity`, both colors with alpha |
| line art | per point: position, `width`, `color`, `opacity`; `isCorner` is true if true in T, A, B or C; also draw order, opacity, both colors |
| warp | `positions`, `opacity`, both colors |
| rotation | `originX/Y`, `scale`, `angle`, `opacity`, both colors; `isReflectX/Y` true if true in T, A, B or C |
| part | `drawOrder`, `opacity`, both colors |
| glue | `intensity` |

The draw order is cut to an integer after **every** step, so an odd `A + B` loses one:
A = 500, B = 501, C = 500 gives 500.5 -> 500 in the second step and 500 at the end,
not 501.

Nothing is limited: opacity, colors and draw order can leave their range (1 + 1 - 0.5).
The next opening of the file repairs that (11-5.2). We should limit them at once.

Corners do not disturb each other, because A, B and C lie on the axes. If a base value
is at an end of the range (a 0..1 parameter with default 0), the corners on that
side get back their own value; correct, only rounding. [derived]

### 1.3 What else changes

Nothing in the document apart from the forms (and the curve forms, 11-1.10). The view
resets all parameters to their defaults.

---

## 2. Mirroring

Two different commands. Neither touches names, ids, guids of objects, parent
deformers or parts, and neither exchanges a left with a right object. There is no such
function in these commands. [code: all classes named below]

### 2.1 Mirrored movement (INVERSION_OF_MOVEMENT, "Motion Mirroring")

[code: util.aC and inner classes, util.a.b and inner classes a (mesh), b (deformer)]

Purpose: the form at one key of a parameter is known (head turned left); make the form
at the opposite key (head turned right) of the **same objects**.

**Preconditions** (each one stops with a message):

- objects are selected; exactly one parameter is selected, which is not part of a
  shown pair and not `isRepeat`;
- with current value `v` and default `d` of this parameter: `dst = -(v - d) + d`
  differs from `v`;
- every selected object is bound to the parameter, in its grid or by a blend shape;
- every selected object has a form *exactly* at the current pose: a grid cell, or a
  blend shape key at `v`.

Only a warning: a deformer above a selected object is bound to the parameter but not
selected.

**Choices:**

| choice | values | default |
| --- | --- | --- |
| direction | horizontal, vertical (one of them) | horizontal |
| mirror axis | center of the canvas; a guide; origin of a rotation deformer | center |

Horizontal: axis at x = width / 2, vertical guides, or x of the origin on the canvas at
the current pose. Vertical: the same with y. Guides are `guides.guidesModeling[i].position`.
**The axis is used by meshes only**; with only deformers selected the dialog disables it.

**Order of work.** Walk the deformer tree from the root down, parents before children
(objects on the root in the order of 11-0.1). For each selected object:

1. Change its parent to root with 11-3.5 (`bake = false`, current pose), so that all its
   forms are on the canvas.
2. Make the new form (below).
3. Change the parent back in the same way.

Because parents are done first, a child converts through the new forms of its parents.
Glues, parts and line art are walked over and left alone.

**The three forms:**

- `src`: the form at the current pose (for a blend parameter: the blend shape form).
- `def`: the grid cell at the current pose with the parameter at `d`. It has to exist as
  a key, else a message "no default keyforms" and this object is skipped. For
  a blend parameter this is the grid form at the current pose.
- `dst`: the form at the current pose with the parameter at `dst`. If there is no such
  key, one is added with 11-1.3 (blend parameters: 11-1.9; there it is refused when `dst`
  is within `snapEpsilon` of 0). So the new key also gives interpolated forms to all other
  cells of the grid. **Only the one cell at the current pose is mirrored**; an existing
  form there is overwritten without a question.

A key closer than `snapEpsilon` to `dst` but not equal makes the reference fail. We
should take that key.

**Mesh.** `S` = canvas positions of the mesh at the current pose, `D` = its canvas
positions with **all** parameters at their defaults (not only this one). `m(p)` mirrors at
the axis `c`: horizontal `x' = c + (c - x)`, vertical `y' = c + (c - y)`.

```
for each point i:
    q = m(D[i])                              # where the mirror partner rests
    (t, w1, w2, w3) = locate(q, D, indices)  # triangle and weights in the rest pose
    r = w1*S[t1] + w2*S[t2] + w3*S[t3]       # where the partner went
    dst.positions[i] = m(r)
dst.drawOrder, opacity, coordType = those of src
```

Colors are *not* copied. `locate` [code: artMesh.PointInTriangleD]: first triangle in
the order of `indices` that contains the point (triangles with all indices -1 are
skipped); a degenerate one gives the weights 1, 0, 0. If none contains it: the triangle
with the smallest `|w1| + |w2| + |w3|`, first one on a tie, with its weights used beyond the
edges. Weights are double, the sum is rounded to single at the end. The mesh need not be
symmetrical; an asymmetrical one only gets the movement of the nearest place.

**Warp.** With both forms on the canvas, `delta[i] = def[i] - src[i]`. The lattice is
mirrored by index: horizontal reverses each row (`col - column`), vertical
reverses the order of the rows (`row - line`). With `k` the mirrored index of `i`:

```
horizontal:  dst[i] = (def[i].x + delta[k].x,  def[i].y - delta[k].y)
vertical:    dst[i] = (def[i].x - delta[k].x,  def[i].y + delta[k].y)
dst.opacity, coordType = those of src
```

**Rotation deformer.** The origin follows the same formula with `k = i`. The angle on the
canvas: `dst.angle = def.angle + (def.angle - src.angle)`. `opacity` and `coordType`
from `src`. **`scale`, `isReflectX/Y` and colors are not touched**: with a new key they are the
interpolated ones, so a scale at `src` is lost. We should copy scale and colors too, or
say so in the documentation.

Afterwards the parameter is set to `dst` in the view; curves are rebuilt.

### 2.2 Reflection (MODELING_REFLECTION, _H, _V)

[code: util.ModelingUtil_Reflection; appCtrlImpl.ar; type.CAffine; for the reversed keys
view.palette.parameter.b]

Purpose: turn finished objects over, in **all** their forms.

The three commands open the **same dialog**; the direction given by `_H` and `_V` is not
looked at in the normal edit mode. (In the mesh editor the commands do something else, on
the points of the mesh; not covered here.)

| choice | default |
| --- | --- |
| horizontal | on |
| vertical | off |
| parameters whose keys are reversed (list of the parameters the selected objects use) | none |
| flip rotation deformer position | on |
| do not change culling | off |

Both directions may be on: horizontal first, then vertical on the result.

**Which objects.** Each selected object without a selected deformer above it is a *top*
object. Everything below a top deformer follows. Selected glues and parts have no effect.

**Axis.** In the space of the parent deformer of the top object, *not* on the canvas:

| parent | axis point |
| --- | --- |
| root | canvas center `(width * 0.5, height * 0.5)` |
| warp | (0.5, 0.5) |
| rotation deformer | (0, 0) |

Mirror at the axis point `a`: horizontal `x' = 2*a.x - x`, vertical `y' = 2*a.y - y`,
computed as one affine map (translate, scale, translate back).

**Forms.** All entries of `keyforms`, so those of blend shapes too (they are absolute
values). Guids stay. For every direction that is on:

| object | what happens |
| --- | --- |
| top mesh, line art, warp | all points mirrored in the direction |
| top rotation deformer | origin mirrored in the direction if "flip position" is on; `angle` and `baseAngle` as below |
| below a **rotation** deformer: mesh, line art, warp | always `x' = -x`, for both directions |
| below a rotation deformer: rotation deformer | `originX = -originX`, `angle = -angle`, `baseAngle = -baseAngle`, for both directions |
| below a **warp**: mesh, line art, warp | nothing, they follow the lattice |
| below a warp: rotation deformer | `angle = -angle`, `baseAngle = -baseAngle`; origin stays |

Top rotation deformer: horizontal negates `angle` and `baseAngle`. Vertical, for each of
the two: `v > 0 ? 180 - v : -180 - v`.

**Error in the reference for vertical** [code, bytecode checked; the consequence is
derived]: the 180 degrees are put into `angle` *and* into `baseAngle`. Their sum, which
is what counts, becomes `-(sum)` instead of `180 - sum`, so the children
end up turned by half a turn. And because the sign of each form decides between +180
and -180, neighbouring keys such as 0 and 10 become -180 and 170, and the movement
between them runs the wrong way round. The right rule: `angle' = -angle` in all forms and
`baseAngle' = 180 - baseAngle`, with the children treated as in the table (`x' = -x`).
Check: `V * R(t) = R(180 - t) * X`, with V and X the mirrors in y and x.

`scale` and `isReflectX/Y` are never changed. Opacity, colors and draw order stay.

**Culling.** Unless switched off, `culling` of every reflected mesh, also those below a
top deformer, is set to false, because the triangles are now turned over.

**Parameters.** For each chosen parameter the keys of all top objects *and everything below
them* (selected objects and their descendants) are reversed with 11-1.7, blend shape keys
negated.

**Not changed:** `positions`, `uvs` and `editableMesh` of meshes (the rest shape), the original
shape extension, deform paths, glue weights, masks, physics. Curve forms are rebuilt when
the edit ends.

---

## 3. Canvas and project settings

[code: appCtrlImpl.ar (bf, aM and the two anchor helpers), appCtrlImpl.ui.f.a (dialog),
ModelHandler (the function that moves and scales), deformer.k.a, deformer.j.a]

### 3.1 The common step: move and scale the model

Input: scale `s`, shift `(dx, dy)`. A rotation deformer is made below the root (angle 0,
scale 1, origin 0, 0); every object on the root except the new one gets it as parent (11-3.5
without baking); its `scale *= s`, its origin is set to `(dx, dy)`; then the objects go back
to the root and the deformer is deleted. The result, without the detour: [derived]

    objects with targetDeformerGuid = root:
      art mesh, line art, warp: every point of every form   p' = s * p + (dx, dy)
      rotation deformer: every form   origin' = s * origin + (dx, dy),   scale' = s * scale
                                      angle stays
    below a warp on the root (through other warps, not below another rotation deformer):
      nearest rotation deformers: every form   scale' = s * scale,   origin stays
    everything else: untouched

- "Every form" is the whole list `keyforms`, so forms of blend shapes too.
- `scale` changes only if `|s - 1| > 1e-6`.
- Forms are in canvas pixels on the root; below a warp they are 0..1; below a rotation
  deformer they are pixels before its scale. That is why the few changes above are enough.
- Single precision, with one inverse in double precision in between. The direct formula can
  differ in the last bit. Not checked against the reference.
- `coordType` of the forms on the root is set to `Canvas` on the way (11-3.5).
- Curves of extended interpolation are rebuilt (11-1.10).

**Not changed by this step** (none of it is touched in the code):

| data | consequence |
| --- | --- |
| rest `positions`, `uvs`, `editableMesh` of meshes | they stay in the space of the pictures. This is right: `uvs` are computed from the rest mesh and the picture transforms, so the texture stays on the mesh |
| `inputImageLocalToCanvasTransform`, `optionalTransformOnCanvas`, `atlasLocalToCanvasTransform`, model images, layers, atlases | same. A later import of a changed PSD still fits the rest meshes, but **new** meshes from it appear at the old place and in the old size |
| `CDeformerOriginalShapeExtension` | the original shape of warps and rotation deformers on the root stays where it was |
| `guides.guidesModeling[].position` | guides stay at their canvas coordinates |
| `handleLengthOnCanvas`, `circleRadiusOnCanvas` | handles keep their size |
| `width` of line art points, brushes | **a scaled line art keeps its line width**; only its points move |
| distances stored in deform paths (`distance` of target points), `lineWidth` of paths | not scaled; the path is bound to the triangles, so its points follow |
| glues, parts, parameters, physics, opacity, colors, draw order | |

### 3.2 Canvas size (MODEL_SETTING, "Canvas Settings")

Input: new width and height (whole pixels, at least 16; more than 30000 becomes 30000) and one of nine anchors
(a 3 x 3 field "Placement", default the middle).

1. `canvas.pixelWidth`, `canvas.pixelHeight` = new size. (The size also becomes the default
   for new models: a setting of the program, not of the project.)
2. Shift, with `dw = new - old` width and `dh` likewise for the height, as whole numbers:

   | anchor column | dx | | anchor row | dy |
   | --- | --- | --- | --- | --- |
   | left | 0 | | top | 0 |
   | middle | dw / 2 | | middle | dh / 2 |
   | right | dw | | bottom | dh |

   The half is not rounded (an odd difference gives .5).
3. If `dx` or `dy` is not 0: 3.1 with `s = 1`. Only this step can fail with a message; the
   new canvas size stays then.

`modelInfo.originInPixels` (0, 0 in all samples) and `modelInfo.pixelsPerUnit` (1.0) are not touched.
The export choices in `modelOptions` (`MODEL_EXPORT_SETTING_KEY`: `normalOriginX/Y`, a share
of the canvas, and `pixelsPerUnit`, in pixels) are not touched either. So after a first export the exported
size of the model in units stays the same when only the canvas grows, and the
origin moves with the canvas. Without stored choices the export takes the new canvas for both
(see `08-moc3-export.md`), and the model gets smaller in units. [derived]

We should offer both commands as one: `size`, `anchor`, `scale`, and move the guides and the
original shapes too, as an option that is off by default.

### 3.3 Resize the model (RESIZE_MODEL_DOCUMENT, "Resize Model")

Input: one number in percent ("Resize Factor", default 100), any decimal number.
`s = 0.01 * value` in double precision, then single. Runs 3.1 with `s` and shift (0, 0).

- **The canvas size does not change.** The model shrinks or grows around the top left corner
  of the canvas. To scale the whole project, change the canvas size as well (anchor top left).
- 0 and negative numbers are not refused. We should refuse everything that is not above 0.

### 3.4 Convert ids (CONVERT_ID_MODEL)

[code: doc.model.io.IdConverter.CubismIdConverter and d; core.id.a, core.id.f]

Switches between the old id style (`PARAM_ANGLE_X`, version 2.1) and the one since 3.0
(`ParamAngleX`). Only ids of **parameters and parts** (not the root part). Not touched: art meshes, deformers,
glues, parameter groups, names, `CompatibilityOption_Cubism21to30`, and files outside the
project (motions, expressions, poses that name ids).

Choices (default): target `2.1` or `3.0 or later` (2.1); convert parameter ids (on); convert part ids
(on); "change Part <-> PARTS at the start of part ids" (on, but used for parameters too).

An id counts as new style if it has at least one lower case letter, else as old style. Ids that
already have the target style are not converted.

**To 3.0** (`PARTS_01_ARM_L` -> `Part01ArmL`):

1. Leading `@` signs are set aside and put back in front at the end.
2. Split at `_`. Each piece: first character upper case, the rest lower case; empty pieces
   vanish. Join without separator.
3. With the option: if the result starts with `Parts`, replace this by `Part`. (With a
   leading `@` it does not.)

**To 2.1** (`ParamEyeLOpen` -> `PARAM_EYE_L_OPEN`), character by character:

    out = "";  first_upper = true;  in_digits = false
    for c in id:
        if c is an upper case letter:
            if first_upper: first_upper = false   else: out += "_"
        if c is a digit:
            if not in_digits: out += "_"
            in_digits = true
        else: in_digits = false
        out += upper(c)

- `PartHair01` -> `PART_HAIR_01`. An existing `_` stays and gets company: `Part_01` ->
  `PART__01`.
- The option does nothing here: it replaces a leading `PART` by `PART`. The text of the dialog
  promises `PARTS`. We should write `PARTS` for parts, never for parameters.

**Order and duplicates.** One new, empty set of used ids for the run. Parts first (if chosen),
then parameters (if chosen). Within each kind: first the ids to be converted, then the others,
each in list order. Every id, converted or not, is claimed in the set with the
rule of 11-0.2 (trailing number counted up). So:

- An id that already has the target style loses against a converted one and is renumbered.
- **Ids of other objects are not looked at.** A converted id can collide with the one of an art mesh,
  a deformer or a parameter group. We should check against the whole namespace.

Nothing else has to follow inside the project: bindings, physics, effect groups and the
viewer settings refer to parameters and parts by guid. `KeyformBindingSource.description` may hold an
old parameter id as plain text; it is not updated. [code; data]

---

## 4. Reports and CSV files

### 4.1 Statistics (MODELING_STATISTICS)

[code: doc.modeling.ui.a.a; doc.model.R (mask troubles)]

A text window; file name and date in the first line, then these numbers, in this order.
Unless said otherwise, hidden, locked and sketch objects count like all others.

| line | how it is counted |
| --- | --- |
| Number of Parts | all parts minus 1 (the root part) |
| Warp Deformers, Rotation Deformers | number of each |
| Interpolations in Deformers | sum of the lengths of `keyforms` of all deformers (forms of blend shapes included) |
| Deformers with only one draw element | deformers with exactly 1 drawable (mesh or line art) and 0 deformers directly below |
| Deformers with only one deformer | exactly 0 drawables and 1 deformer directly below |
| Deformers with no content | 0 and 0 (glues and parts are not looked at) |
| Number of ArtMesh | art meshes |
| Interpolation ArtMesh | sum of the lengths of `keyforms` of the art meshes |
| Vertices | sum of `positions.length / 2` of the art meshes |
| Polygons | sum of `indices.length / 3` of the art meshes |
| Advanced blend mode uses | art meshes whose `colorComposition` is one of the new modes or whose `alphaComposition` is not `OVER` |
| Number of ArtPath | line arts |
| ArtPath control points | sum over line arts of the point count of the default form |
| Offscreen: parts to draw | parts with `useOffscreen` |
| Offscreen: advanced blend mode uses | those of them with a new `colorComposition` or an `alphaComposition` other than `OVER` |
| Offscreen: maximum depth | below |
| Clippings used | objects with a non-empty `clipGuidList`: drawables always, parts and aliases only with `useOffscreen` |
| Mask ID permutation types | number of different `clipGuidList` among these, compared as **ordered** lists |
| Objects with moc3 output issues | 4.2 |

- "New mode" means every `colorComposition` with a `cubism21_no` of at least 3; that is all except `NORMAL`, `ADD` and `MULTIPLY`.
- Maximum depth, starting at the root part with `d = 0`: a part with `useOffscreen` passes `d + 1` to its
  children, any other part passes `d`; an alias passes `d + 1` or `d` on to the object it refers
  to; any other object gives `d`. Result: the maximum. An offscreen part without children
  does not count itself. (No guard against alias cycles is visible here.)
- The window also computes, but does not show, numbers about aliases and about visible masked
  drawables; the polygon count of line art is shown in development builds only.

### 4.2 Mask troubles ("moc3 output issues")

[code: doc.model.R.b, d, e, f; ACParameterControllableSource.canOutside;
KeyformBindingSource.canOutside]

The same check runs as a warning elsewhere ("A problem was found with the settings of an
ArtMesh used as a mask"). The number above is the count of different objects in these three
lists together:

1. **Mask is gone**: art meshes, and parts with `useOffscreen`, whose `clipGuidList` names an object
   that is not a drawable of the model. The object with the list is reported.
2. **Mask is not exported**: for every mask in use (below): if it is not visible in the
   hierarchy, the mask itself if its own `isVisible` is off, and each of its parent parts that
   is not visible. In any case each of its parent parts that is a sketch part.
3. **Mask can disappear outside its keys**: for every mask in use, walk from it to its parent deformer and
   to its parent part, and on from these in the same way; report each object on the way that
   has a binding whose keys do not cover the range: `max(keys) < parameter maximum` or
   `min(keys) > parameter minimum`, exact comparison; bindings of repeating parameters and
   bindings without keys are fine.

"Masks in use": art meshes named in the `clipGuidList` of art meshes that are visible in the hierarchy, and
of parts and aliases that are visible in the hierarchy and have `useOffscreen`.

### 4.3 Validate Deformer (VALIDATE_DEFORMER_DIALOG)

[code: view.dialog.K; doc.model.morphTarget.aF and a; deformer.warp.m]

It finds one thing: **points outside the parent warp deformer.** There are no levels of severity.

**Checked objects**: deformers, art meshes and line art whose parent deformer is a warp.

**Check A, normal forms.** For each cell of the grid, each point of its form: all lattice
points of a warp, all vertices of a mesh, all points of a line art, the origin of a rotation
deformer. The object fails if any `x < 0`, `x > 1`, `y < 0` or `y > 1`. Exact comparison, no tolerance:
a point on the border is fine, 1.0000001 is not.

**Check B, blend shapes**, only for objects that passed A and have blend shapes. For each of the four
sides (sign `g` = -1 for left and top, +1 for right and bottom, `c` = the x or y
coordinate) and each point `i`:

    base  = the neutral form of the blend shapes (as in the evaluator)
    extra = sum over the blend parameters p of
              max(0, max over the blend forms t of p of (g * t.c[i] - g * base.c[i]))
    fails if for any cell form f:   f.c[i] + g * extra   is outside (< 0, or > 1)

So the worst case: every blend parameter pushes this point as far as it can, at the
same time. Limits of blend weights are not considered (the dialog says so). Without a
neutral form the check passes.

**Report.** One row per deformer, depth first through the deformer tree, siblings in the
order of the deformer list. Rotation deformers have rows too. Columns:

| column | content |
| --- | --- |
| No | running number of the shown rows, from 1 |
| Name | name, or the id if there is none |
| ID | |
| Status | `Stick out from parent` if the deformer itself failed; `Child drawable object is out of bounds` if a mesh or line art directly below it failed; both joined with `, `; else empty |
| Conversion (horizontal), (vertical) | `col`, `row` of a warp, 0 for a rotation deformer. Marked in color from 6 on, a hint only |
| Bezier (XY) 2, (XY) 3 | `bezierCol × bezierRow` of the `CWarpDeformerBezierExtension` with `editLevel` 2 or 3; `0 × 0` if there is none |

A filter shows only rows with a status (off by default).

For our report we should list the failing objects themselves with parameter values and the
distance, and offer a tolerance; the default 0 gives the same result as the reference.

### 4.4 Validate Assigned Parameters (VALIDATE_PARAMETER_MAPPING_DIALOG)

[code: view.dialog.S]

A list, not a check: which objects have many parameters. One row per object, depth first through
the parts from the root part, which is left out itself; each part before its children. All kinds of objects.

| column | content |
| --- | --- |
| Type | `Part`, `ArtMesh`, `ArtPath`, `WarpDeformer`, `RotationDeformer`, `Glue` |
| Name | name, or the id if there is none |
| ID | |
| Normal | number of `keyformBindings`; tooltip: names of the parameters, in the order of the bindings |
| Blend Shape | number of different parameters among the blend shapes that still exist; tooltip: their names in the order of the parameter list |

`Normal` = 3 is marked in one color, more than 3 in a stronger one; the color only looks at normal bindings. The
filter "3 or more parameters" also looks at normal bindings only. No row is ever an error.

An alias in the list makes the drawing of the first column fail in the reference (its type name
has no icon). [code; not run]

### 4.5 CSV files: common rules

[code: doc.modeling.util.U (ids, parameters); doc.gameData.a.b (model info)]

- Written and read with the library opencsv 5.9 in its default settings; the file
  encoding is chosen by the user: `UTF-8` (default, no BOM is written) or `Shift_JIS`.
- Writing: comma, line end `\n`; a field gets quotes only when it needs them (it holds a comma,
  a quote or a line break); a quote inside is doubled.
- Reading: comma, quotes; `\` is an escape character for the reader but not for the
  writer, so a name with a backslash does not survive the round trip. (Known
  behavior of the library; its code was not read here.) We should treat `\` as a normal
  character.
- The first row is a header in the language of the program. The import skips it without looking at it.
- **Shape check** of an import: at least 2 rows; every row, the header too, has all
  columns or all but the last. Otherwise the rows are listed and nothing is changed. An empty
  line counts as a row with one field, so it is an error. [derived]
- Then all rows are checked, four lists of errors: id not valid (rule of 11-0.2, `@` allowed);
  type not known; GUID empty, or no such object of this type; name empty. Then the ids after
  the import are checked for duplicates against the whole namespace. **Any error:
  nothing at all is changed.** A GUID or number that cannot be read stops with a general error.
- Two objects may swap their ids: only the state after all rows counts.
- Rows are optional: an object without a row stays as it is.
- Afterwards the model is verified and updated. The id and parameter imports are one undo step; the
  model info import has none.

### 4.6 Objects: CSV_EXPORT_MODEL_IDS, CSV_IMPORT_MODEL_IDS

File name `<project>_export.csv`. Columns:

| # | header | content |
| --- | --- | --- |
| 1 | GUID | uuid of the object, lower case with dashes |
| 2 | Types | `PART`, `WARP_DEFORMER`, `ROTATION_DEFORMER`, `ARTMESH`, `ARTPATH`, `GLUE`, `ALIAS` |
| 3 | ID | |
| 4 | Name | `localName`, or the id if there is none |
| 5 | Label color | `labelType:color`, for example `UNDEFINED:#FFFFFF` |

- Order: depth first through the parts, a part before its children, without the root part. A choice of the
  seven types (all on); a part that is not chosen is left out, its children are not.
- Color: `#RRGGBB`, or `#AARRGGBB` if not opaque. It is the color the row has in the
  palette: with `UNDEFINED` the inherited one of the nearest colored parent part (with
  reduced alpha), else a default color. Label types: `CUSTOM`, `UNDEFINED`, `RED`, `ORANGE`, `YELLOW`,
  `GREEN`, `BLUE`, `PURPLE`, `GRAY`.
- Import, per row: `id`, `localName`, `labelColor` (type and `customizedColor`). The object is found by
  GUID and type. Column 5 missing, or without exactly one `:`, leaves the label color as it is; an unknown type
  counts as `UNDEFINED`, a color that cannot be read as white.
- Objects without a name get their id as the name by a round trip.

### 4.7 Parameters: CSV_EXPORT_MODEL_IDS_PARAMETER, CSV_IMPORT_MODEL_IDS_PARAMETER

File name `<project>_export_parameter_objects.csv`. Columns:

| # | header | `PARAMETER` | `PARAMETER_GROUP` |
| --- | --- | --- | --- |
| 1 | GUID | uuid, or empty with the option "Clear GUID" (off) | same |
| 2 | Types | `PARAMETER` | `PARAMETER_GROUP` |
| 3 | ID | id | id |
| 4 | Name | name | name |
| 5 | Group | **id** of the parent group (the root group too) | empty |
| 6 | Minimum Value | `minValue` | empty |
| 7 | Default Value | `defaultValue` | empty |
| 8 | Maximum Value | `maxValue` | empty |
| 9 | Repeat | `true` or `false` | empty |
| 10 | Description | description or empty | empty |
| 11 | Label color | empty | `labelType:color` as in 4.6 |

Order: all groups but the root group, then all parameters, each in the order of the palette. Numbers are
written like Java floats (`30.0`, `-1.0`, `1.0E-4`). **The parent of a group and the kind of a
parameter (normal or blend shape) are not in the file.**

Import, choice "Delete all existing parameter before performing" (off):

**Off.** Row by row:

- GUID given: the object must exist. Group: id, name, label color. Parameter: id, name, minimum,
  default, maximum, repeat, description; and it moves to the end of the group whose id is in column 5
  if that is not its group already. A group id that does not exist means the root group. The ids of
  groups are compared at this moment, so a group renamed by an earlier row is only found by its new id.
- GUID empty: a new group or parameter is made with a new GUID. A group goes to the end of the root group. A
  parameter: likewise, then it moves to its group; minimum and maximum are limited to
  -999999.9 .. 999999.9. New parameters are normal ones.
- Keys are not adapted when the range changes, `min <= default <= max` is not checked.

**On.** All parameters and then all groups (without the root) are deleted as with the delete command, **so
all key forms on them are lost.** GUIDs in the file are ignored. First all group rows are made, then
all parameter rows, as for an empty GUID. The duplicate check only looks at the rows, not at the ids of
other objects. We should check those too.

### 4.8 Model info: CSV_EXPORT_MODEL_INFO, CSV_IMPORT_MODEL_INFO

Names of everything in a project, as it seems for translation. File name `<project>_export_model_info.csv`. **Runs only when a model and an animation are both open** (the
first of each in the project). Five columns: `GUID`, mode, type, `ID`, name.

| type | mode | what | ID column | name column |
| --- | --- | --- | --- | --- |
| `PART`, `ARTMESH`, `ARTPATH`, `WARP_DEFORMER`, `ROTATION_DEFORMER`, `GLUE`, `ALIAS` | Object | objects, order of 4.6 | id | name |
| `PARAMETER_GROUP` | Parameters | groups without the root | id | name |
| `PARAMETER` | Parameters | parameters | id | name |
| `PARAMETER_DESCRIPTION` | Parameters | parameters with a description that is not blank | id | description |
| `GROUP_NAME` | Physics | physics settings | empty | name |
| `PLAYLIST` | Physics | playlists of the viewer | empty | name |
| `SOURCE_PSD`, each followed by its `SOURCE_LAYER` | Source Image | imported pictures, their layers and layer groups | empty | name |
| `MODEL_IMAGE_GROUP`, each followed by its `MODEL_IMAGE` | Model Image | groups that are not empty; GUID of a group = GUID of its **first model image** | empty | `groupName`; name |
| `ARTPATH_BRUSH` | ArtPath Brush | brushes | id | name |
| `SCENE_NAME` | Animation | scenes | file name of the animation | scene name |
| `SCENE_TAG` | Animation | scenes with a tag that is not blank | scene name | tag |
| `PARAM_CTRL_MARKER` | Parameter Controller | markers of the parameter controllers | empty | name |

- Rows come in the order of the table. Every line of the dialog can be switched off (all on).
- **The mode column is text in the language of the program, and the import compares it with this
  text.** A file made with another language is refused. We should ignore the mode when reading
  and only use the type.
- Import: checks as in 4.5; ids are only checked for objects, parameters and groups. After the first bad row the
  others are only checked for names and modes, so the lists of errors can be incomplete.
- Written per row: `id` and `localName` of objects; id and name of parameters and groups; the description;
  names of the rest; id and name of brushes, without any check of the id. `SOURCE_LAYER` also
  changes the `layerName` inside the layer identifier. The ID column of all other rows is ignored.
- A later import of the PSD compares layers by this identifier, so translated layer names can
  break the match. [derived; not run]

---

### 4.9 Gaps (ours)

The reference has nothing like it. `l2d report` also looks for places where the drawing opens when the model
moves (`crates/render/src/gaps.rs`), mostly because a layer was cut off where the one in front begins:

1. A picture of the default pose, 600 pixels on its longer side, says which mesh is on top in each pixel. Meshes
   with masks or blend modes do not count.
2. Where two meshes meet, and the one behind does not go on for 3 pixels under the other, there is a seam. Its
   points are remembered as places in triangles of both.
3. Each parameter goes to both of its ends alone. Where the two sides of a seam get apart, the way between them is
   looked at: what shows there and lies behind both, or is nothing, is the gap.
4. A gap needs a width of 2 pixels and 6 points. Pairs that get farther apart than they touched along only happened
   to be neighbors, like a hand and a skirt; they are left out at all poses. So is what lies in the same deformer as
   both, like the inside of a mouth between the lips.

It takes one or two seconds. *Measured: an arm cut off at the body is found with its true width and length, one that
the body goes on under is not (`crates/edit/tests/gaps.rs`).* Not all that is listed is a mistake: an arm that touches
the body and leaves it, or a brow at the edge of the hair, look the same. In the four samples 0, 0, 5 and 5 pairs are
listed, all of this kind (looked at). The picture (`--picture`) is there to tell them apart. Poses of several parameters at once
are not tried.

## 5. Pasted art meshes: texture and extensions

Everything else about copy and paste is in 11-3.4. This section is about a paste into the
same project (the clipboard remembers `fileContentInstanceGuid` of the document; equal
means same project).

[code: selection.clipboard.PartExportData companion; doc.model.texture.r;
extension.textureInput.*; drawable.artMesh.ArtMeshHandler (texture switch);
CTextureManager; ACParameterControllableSource.reinit_extension]

### 5.1 Fields of the copy

Copied one to one: `positions`, `indices`, `uvs`, `textureState`, `colorComposition`,
`alphaComposition`, `culling`, `userData`, `icon16`, `icon32`, and what 11-3.4 lists.

### 5.2 Texture

A mesh has one `CTextureInputExtension` with `_textureInputs`: one
`CTextureInput_ModelImage` (`_modelImageGuid`), and if the picture is on an atlas one
`CTextureInput_TextureAtlasRegion` behind it. `currentTextureInputData` is a reference to
the one that is shown. [data]

Copying:

1. The extension is copied with a new guid. The model image input keeps `_modelImageGuid`:
   **the model image itself is shared**, no picture is duplicated. `optionalTransformOnCanvas` of
   the inputs is copied.
2. All `CTextureInput_TextureAtlasRegion` are removed from the copy;
   `currentTextureInputData` = the model image input.

Pasting, for every copied mesh:

3. If it has no atlas input: go through `textureManager._textureAtlases` in order, and in each
   through its picture entries in order, to the first entry whose `modelImageGuid` is the one
   of the mesh. Not found: nothing (the mesh stays without an atlas place).
4. Found: append a new input to `_textureInputs`:

   | field | value |
   | --- | --- |
   | `textureAtlasGuid` | guid of the atlas |
   | `inputImageLocalToCanvasTransform` | copy of the entry's `atlasLocalToCanvasTransform` |
   | `optionalTransformOnCanvas` | identity |
   | `_owner` | the extension |

   **The atlas is not changed.** Its entry is per picture, not per mesh; original and copy
   show the same place on it. So nothing has to be laid out or drawn again.
5. After the paste the whole model is switched to the texture mode it is in
   (`isTextureInputModelImageMode`; false = atlas, true or missing = model image). For every
   mesh, the old ones too:
   - atlas mode: the first atlas input becomes `currentTextureInputData`, `uvs` are computed
     anew, `textureState = TEXTURE_ATLAS`. Without an atlas input: `NO_TEXTURE_ATLAS` if the
     mesh is visible with all its parents and in no sketch part, else the state stays;
     `uvs` and `currentTextureInputData` stay.
   - image mode: the same with the model image input and `MODEL_IMAGE`.

   `uvs` = `scale(1/w, 1/h) * inverse(inputImageLocalToCanvasTransform) *
   inverse(optionalTransformOnCanvas)` applied to the rest `positions` (details in
   `14-meshes-and-atlases.md`). For a mesh that is not edited this gives the values it had.

For our edit layer: clone the mesh with both inputs, give the extension a new guid, keep
`currentTextureInputData`, `textureState` and `uvs`. The result is the same, provided the
atlas input of the original is the one step 3 would find. [derived]

### 5.3 Extensions

An extension is copied when its class allows it (`isCopyPasteAvailable`). Each copy gets a new
guid and the new owner; order of `_extensions` as before.

| extension | on | copied | what the copy holds |
| --- | --- | --- | --- |
| `CTextureInputExtension` | mesh | yes | 5.2 |
| `CEditableMeshExtension` | mesh | yes | the whole `editableMesh` |
| `CMeshGeneratorExtension` | mesh | yes, **empty** | only the shell; all settings are back at their defaults (known, see `14-meshes-and-atlases.md`) |
| `CControllerExtension` (deform path) | mesh | yes | points, curves, target points with effects, `editLevel`, `maxBindCount`, `bindMethod`; entries of `subArtMeshGuids` point to the copies where those were copied, else to the old meshes; it is bound again at the next use |
| `CTopologyObserverExtension` | mesh | **no** | made anew when the mesh has a deform path: a new extension just before the first copied path, `observers` = the copied paths of this mesh |
| `CSubdivisionExtension` | mesh | **no** | |
| `CExtendedInterpolationExtension` | all | yes, partly | the curve settings of blend shapes; the grid settings live in the bindings; the baked forms and the grid are not copied and have to be built again (11-1.10) |
| `CArtPathPointToArtMeshExtension` | line art | yes | the map from line art points to triangles |
| `CAutoYureConfigExtension` | warp | yes | the settings per parameter |
| `CRotate3DExtension` | any | yes | all settings and the depth data |
| `CWarpDeformerBezierExtension` | warp | yes | `editLevel`, `bezierCol`, `bezierRow` |
| `CDeformerOriginalShapeExtension` | deformer | yes | the shape |
| `CCurveForRotationDeformerExtension` (glue along paths) | rotation deformer | **no** | |

In the samples every mesh has texture input, editable mesh and mesh generator; 71 of 442 have
a topology observer, 65 of these also deform paths. A mesh without a path can still have an
observer with an empty list; dropping it is harmless. [data]

For the generator settings we should do better and copy them.

---

## 6. Open points

- None of these tools was run in the reference; all of it was read in code, and the data of four
  sample projects was looked at. What our versions do was checked as described at the top.
- 3.1: the last bit of the moved coordinates (way through the temporary deformer).
- 3.1: how the visual result looks for line art and deform paths after scaling (widths and distances
  keep their size).
- 4.5: the exact behavior of the CSV library for backslashes and for spaces in front of a quote.
- 4.8: which rows of the check are skipped after the first error was read only roughly.
- 5: the second pass of the copies (masks, references between copies) follows 11-3.4; it was not read again
  for deform paths that watch meshes outside the copied set.
- 2: the reflection command of the mesh editor is a different one and is not covered.
