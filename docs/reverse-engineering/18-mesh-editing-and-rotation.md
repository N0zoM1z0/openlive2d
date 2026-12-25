# Mesh editing, form shapes, 3D rotation, templates, networks

Reference: Cubism 5.3 editor. Marks: **[read]** = read in the code (class or
method is named), **[data]** = seen in sample projects, **[checked]** = compared
by a script, **[derived]** = follows from code that was read but was not run,
**[unclear]** = not settled. Class names are short; obfuscated ones are given
with their package. "Form" is one entry of the `keyforms` list of a keyform
grid; forms of blend shapes are in the same list. Things already described in
documents 11, 14, 16 and 17 are only referred to.

## What this project does differently

- Pulling knots of the coarse grid over a warp (2.6) adds the difference between the smooth
  curves before and after the move to the handles, instead of putting smooth handles in place
  of the old ones. So a pull by nothing changes nothing, and what is bent stays bent.
  Several knots move at once; a common shift is a plain shift.
- Turning in space (3) can take the depth from the front of an ellipsoid. The reference has
  no such solid. All parts of a head can then share one shape.
- Restoring a rotation deformer (2.2) leaves its base angle alone.
- Extending a lattice (2.5) puts new points where the deformer itself moves things outside
  of its lattice, so nothing changes its place.

- Templates (4) are put on the canvas of the target by scaling the template itself, so the
  helper deformer at its root is not needed. Meshes of the target keep their guid. The forms
  are made from *differences*: in the default pose a mesh stays exactly where it was drawn, and
  at a key each of its points moves like the place of the template mesh below it. The
  reference puts it where the template mesh maps it, which also moves it at rest. Points far
  outside of the template mesh follow its nearest side instead of being thrown away.
- Pairs (4.3): the main colour is the most frequent one of the picture, and no factor can
  become 0. The face rules are left out. *Measured on a sample whose names were taken away:
  79 of 80 layers of its own picture found the right mesh by place, shape and colour.*
- Parts, parameters and pendulums of the template come along; one that has the same name in
  the target stays as it is there. Motion sync settings do not come along.

- The networks (5) run on our own code (`crates/net`), which knows the seven operators they
  use. *Checked: the results of all three equal those of onnxruntime to 5e-6. On the drawing of
  `hiyori_free` the classifier finds the part of 78 of 80 layers; the two others are
  sleeves at the shoulders, with a low score.*
- A softmax over the scores tells how sure the classifier is. Roles can be given by hand, for
  some or all meshes, so `build_deformers` also works without a network.
- Deformers of 5.1 that would carry nothing are not made in the first place. Without a face the
  neck hangs on what else there is of the head. Pairs become equal only when both sides exist,
  and lattices always run from left to right.
- Face motion (5.3) takes the ends and the resting value of the two parameters as keys, not
  always -30, 0, 30. A lattice that runs from right to left is turned once, at the start and
  at the end, for noses too. When a part hangs on another part of the face, the
  movement of the upper one is taken into account; other deformers above simply add theirs.

## 1. Editing the points of a finished mesh

### 1.1 What happens when an edit is committed

[read: `appCtrlImpl/ar` (leaving the mesh editor), `action_meshEditor/r.a`,
`extension/meshGenerator/a/a`, `artMesh/PointInTriangleD`]

The editor works on a copy of `CEditableMeshExtension.editableMesh`. Nothing
else changes until the editor is left. Then:

1. Checks, for all edited meshes, before anything is changed:
   - fewer than 3 points: refused;
   - a mesh whose outline cannot be found (14-A12): refused;
   - points with exactly equal x and y: all but the first of such a group are
     deleted (points deleted as in 1.4).
2. Observers get "topology will change" (only deform paths matter, 1.3).
3. For every edited mesh:
   1. `old` = the editable mesh that is still in the project. Its triangles are
      made again from its edges (14-A13); the stored `indices` are not used.
   2. New triangles are made from the edges of the new mesh (14-A13).
   3. Transfer map T (1.2) from `old` points and triangles.
   4. For every new point p: `uvs[p] = T(p, old uvs)`.
   5. For every form, blend shape forms included:
      `positions[p] = T(p, old form positions)`.
   6. Store `uvs`, `positions` (= rest points of the new mesh), `indices`, and
      the new editable mesh (with its `nextPointUid` and a new mesh guid).
4. Glues of the edited meshes drop a cache; glues without pairs are deleted.
5. Curves (smooth interpolation) are rebuilt (11-1.10).
6. Observers get "topology changed".

Not touched: the keyform grid, the keys, opacity, colours and draw order of the
forms, blend shape weights and limits, masks, the "original shape", the mesh
generator settings, the texture input.

Consequences:

- **T is evaluated at the new rest position.** A point that keeps its uid but
  is moved does not keep its form offsets; it slides over the old deformation
  and takes the interpolated value there. Uids play no part.
- A point that was not moved gets exactly its old values back, except for
  rounding (weights 1, 0, 0).
- Because the uvs of a mesh are an affine function of the rest positions
  [checked, 1.6], T gives correct uvs also outside the old mesh.

If T cannot be made, the reference stores the rest positions (canvas space) as
form positions and computes the uvs from the texture input. The form part is
wrong when the mesh has a parent deformer. Do not copy; refuse the edit.

### 1.2 The transfer map T

[read, bytecode compared]

Input: old rest points, old triangles, a value array with one 2D value per old
point, a new rest point p.

- Old mesh with fewer than 3 points: T is the identity on the values.
- Otherwise take the first triangle (index order) that contains p. Test in f32:
  `cross(b-a, p-b)`, `cross(c-b, p-c)`, `cross(a-c, p-a)` are all >= 0 or all
  <= 0. The border counts as inside.
- Weights in f64:

      D  = (c-a).x * (b-a).y - (c-a).y * (b-a).x
      if D == 0: wa, wb, wc = 1, 0, 0
      wc = ((p-a).x * (b-a).y - (p-a).y * (b-a).x) / D
      wb = ((p-a).x - wc*(c-a).x) / (b-a).x     when (b-a).x != 0
           ((p-a).y - wc*(c-a).y) / (b-a).y     otherwise
      wa = 1 - wb - wc

- No triangle contains p: compute the weights for every triangle that is not
  degenerate and take the one with the smallest `|wa| + |wb| + |wc|` (the first
  on a tie). The weights then extrapolate.
- Result `wa*va + wb*vb + wc*vc`, summed in f64, stored as f32.

### 1.3 Deform paths, glues, other things that hang on a mesh

Deform paths [read: `CTopologyObserverExtension`, `CControllerPoint`]:
before the change every control point stores its place on the mesh as a point:
its triangle weights applied to the **rest** `positions` (if it has no triangle,
the stored `pointOnCanvasForRecovery`, which is also updated), and forgets the
triangle. After the change the triangle and weights are looked up again on the
new rest positions and indices (f32 version of 1.2, extrapolating outside). The
target points of the path are reset to all points of the owner and `needBind`
is set. So a path keeps its place on the rest mesh. This is more exact than
17-3.6, which names canvas positions.

Glues: pairs are stored by point uid (17-1.1). The reference does not remove
pairs of deleted uids when the mesh editor is left (17-1.7). We should remove
them, and remove the glue when no pair is left. Added points get no pair.

"Original shape" exists for deformers only (2.2), so there is nothing to follow.

### 1.4 Editing operations

[read: `GEditableMeshHandler`, `GEditableMesh2`, `action_meshEditor/f`]

- **Delete points**: the others keep order, uid and type. Edges with both ends
  left are reindexed and keep order and type. `nextPointUid` stays.
- **Delete edges**: only the edges go.
- **Add a point**: appended, uid = `nextPointUid`, which is then raised by 1.
- **Add an edge (i, j, type)**: `i == j` is refused. Stored as (min, max). An
  edge that exists gets the higher of the two priorities; there is never a
  second one.
- **Add an edge with crossing check**: refused when
  - it crosses an edge whose type is not AUTO; edges of the type
    USER_TRIANGULATION that it crosses are deleted instead. Parallel edges do
    not cross. Edges with a shared end count only when they are within 4 degrees
    of parallel and an end of the old edge lies between the ends of the new one
    (seen under more than 176 degrees);
  - a non-AUTO edge shares an end with it and nearly covers it: with k = the
    other end, `max(angle at i between j and k, angle at j between i and k)` is
    less than 4 degrees.

  The shared-end test of the reference misses one of the four index cases
  (first index of the old edge equal to j). Test all four.
- **Insert a point on an edge**: remove the edge, add the point, connect it to
  both ends and to all points that were selected; it becomes the selection.
- **Connect two points**: when other points lie on the line between them
  (cosine of the angle at that point below -0.9999), a chain through them in
  order of distance is made; otherwise one NORMAL edge with crossing check.
- **Swap the diagonal of an edge**: AUTO or USER_TRIANGULATION edges only.
  Find the two triangles of the edge, remove the edge, add the other diagonal as
  USER_TRIANGULATION. The reference does nothing in one of the index cases
  (edge from the third to the first corner of a triangle), a slip.
- **Subdivide one triangle** (tool): the triangle list is every 3-cycle of
  edges. A click in the first triangle that contains the point adds its centroid
  as a NORMAL point and then runs the automatic connection of 14-C with
  "rebuild" and "protect" set; that triangle leaves the list.
- **Subdivide all, factor 4**: 14-C4. New points get new uids; everything else
  follows by 1.1.
- **Merge points**: end of 14-C6: the first of the points (point order) moves to
  the mean of all; it gets NORMAL edges to the neighbours that the others had
  over non-AUTO edges, without crossing check; the others are deleted.
- **Mesh along a stroke**: 14-C6 is complete; nothing to add.

### 1.5 "Merging meshes"

There is no command that merges two art meshes into one. What exists is copy and
paste of points between meshes inside the mesh editor [read: `util/S`]:

- Copied: the selected points (all when none is selected), their rest positions,
  their positions in the current pose (rest to pose by 1.2), and the edges with
  both ends selected. The edge type is not kept.
- Paste into another mesh: the posed positions are taken back to the rest space
  of the target by 1.2 with pose and rest exchanged, so that the points land
  where they were seen. The variant "with copied shape" uses the posed positions
  as rest positions. Points are appended as NORMAL with new uids; edges are
  added without crossing check.
- Forms of the new points come from the target mesh only, by 1.1. The
  deformation of the source mesh is lost.

A real merge has to be designed by us: append the points and edges, take uvs and
forms of the appended points from the source at each key combination.

### 1.6 Checks

442 art meshes of four samples (17 + 84 + 140 + 201) [checked]:

- `positions` equals the points of the editable mesh: 26,790 values, largest
  difference 0.
- `uvs` are one affine function of the rest positions per mesh: largest
  difference 5.8e-8.
- 2,627 forms: every one has as many points as its mesh.

- Transfer map 1.2: written again in Python from the text above and compared
  with the reference class run alone in a Java VM: 432 points (72 meshes of
  three samples, points inside and up to 10 % outside the bounds), 864 values,
  largest difference 9.3e-5 in canvas pixels.

### 1.7 Hit areas

[read: `appCtrlImpl/ar.bg`, `CEPsdImport_Import.a`, companion of `CModelImage`]
[data: 4 meshes in 3 samples, all agree with the constants below]

The command makes an invisible-looking rectangle mesh:

- **Image**: a model image with the fixed guid
  `cbd7484e-a8f6-4780-a09f-9b612c2e9a9d` (note "Empty Model Image"). It is used
  again when it exists. Otherwise: a transparent 16x16 ARGB image resource, name
  "Image for collision detection.", in the model image group "System" (made when
  missing). Its filter set has two `EmptyFilter` instances with constants:
  image = the resource, transform = identity.
- **Mesh**: id unique from `HitArea`; name = name of the image; parent = root
  deformer; visible; opacity 1; draw order 1000; NORMAL blending;
  `textureState` MODEL_IMAGE.
- **Rest shape**: the rectangle (7.84, 7.84, size 0.32) grown by the import
  margin (default 1, so 6.84..9.16). Points in the order (max,min), (min,min),
  (max,max), (min,max); edges 0-1, 0-2, 1-3, 2-3.
- **Uvs** from the texture transform of the image or atlas, like any mesh.
- **One form** without keys, in canvas space: a rectangle at (w/4, h/4) with
  size (w/2, h/2) of the canvas, same corner order.
- **Extensions**, in order: `CEditableMeshExtension`, `CTextureInputExtension`
  (with an atlas input when an atlas holds the image), `CMeshGeneratorExtension`.
- **Place**: the selected part, else the part of the first selected object, else
  the root part; at the index of the selected object, else 0. The part is made
  visible.

Nothing else marks a mesh as a hit area. The viewer lists objects whose id begins
with `HitArea` and writes them to the field `HitAreas` of the settings file.

## 2. Shapes of forms

### 2.1 Copy, paste, blend

[read: `ModelingUtil_CopyAndPaste`, `CClipboardData_BlendShape`, `bR`,
`ACForm.applyBlending`]

There is **no "swap"** of forms in the reference. The commands are copy, paste
and "blend" (paste with a weight). They work on the **shown** form, not on the
stored one.

**Copy**, for every selected object (mesh, warp, rotation, part, alias):

- `local`: a copy of the interpolated form (space of the parent deformer);
- `canvas`: a copy of the evaluated form (canvas space);
- `weights`: one number per point: the weights of the selected points, or 1 for
  all points when no point is selected;
- `pointsSelected`: whether points were selected.

**Pairing** of copies with the selected targets: same guid first; if the copied
objects have different types, a copy fits any target of the same type. When
several copies have the same type, a dialog pairs copy k with target k of the
type; the order is chosen by the user. For a command line: pair by guid, then
the rest of a type in the given order.

**Paste** writes into the form that lies exactly on the current keys
(`currentKeyform`); an object without such a form is skipped. New value:

    normal form:       new = target + (copy - target) * w
    blend shape form:  new = target + (copy - target) * w - (shown - target)

`target` is the stored form, `shown` the interpolated form before the paste,
`w` is 1 for paste. So for a blend shape form with w = 1 the shown shape becomes
the copy. For w below 1 the second formula does not start at `target` for w = 0
[derived]; `new = target + (copy - shown) * w` is what one wants.

Which properties:

| property | who | weight | note |
|---|---|---|---|
| point positions | mesh, warp | `w * weights[i]` | needs the same number of points |
| angle, origin x and y, scale | rotation | `w` | |
| reflect x, y | rotation | | logical "or" of both forms |
| opacity | all | `w` clamped to 0..1 | |
| draw order | mesh, part, alias | `w`, rounded with +0.5 and cut | |
| multiply and screen colour | all | `w` clamped to 0..1, result clamped to 0..1 except in blend shape forms | |

- With `pointsSelected` only the shape is pasted, not opacity, draw order and
  colours.
- Different number of points: the positions are left out, the rest is pasted.
- Normally `local` is pasted, so the shape keeps its numbers in the parent
  space, also when the parents differ. Only when a mirror option is on is the
  `canvas` form used, mirrored, and then moved into the parent space of the
  target.
- Deformers are pasted before drawables, parents before children, and the model
  is evaluated after each deformer.

**Mirror options** (off by default; stored for the session, not in the project):
mirror line `c`, vertical or horizontal: `x' = 2c - x` or `y' = 2c - y` for the
points and for the origin of a rotation deformer; "reverse the sign" of the
angle: `angle' = -angle`. For a warp the option "reflect the point order" (on by
default) also reverses the order of the points in every row (horizontal mirror)
or the order of the rows (vertical mirror), so that the lattice does not turn
inside out; the point weights are reordered in the same way. In the reference
the weights are cut from the list with the wrong step when the list is reversed
only partly; reorder them exactly like the points.

### 2.2 Original shape of deformers

[read: `extension/deformerOriginalShape/b`, `modeling/util/aN.b`]

`CDeformerOriginalShapeExtension` on a deformer holds one record. It is taken
from the **evaluated** form, so everything is in canvas space at the pose of that
moment:

- both: `positions` (warp: all lattice points; rotation: the origin),
  `creationMethod` (MANUAL, DEFORMER_CREATED, AFTER_KEY_ADDED),
  `lastUpdatedTime`, `autoRefreshIsAvailable`;
- warp: `col`, `row`;
- rotation: `baseAngle`, `globalAngle` (angle on the canvas, base angle
  included), `globalScale` (product of the scales of the chain),
  `circleRadiusTimesScale` = `circleRadiusOnCanvas * globalScale`,
  `handleLength`, `isReflectX`, `isReflectY`.

It is refreshed by itself only while the deformer has no keys and no blend
shapes and `autoRefreshIsAvailable` is true. The command "update" (selected
deformers) writes it with MANUAL and sets `autoRefreshIsAvailable` to false. The
command "delete" removes the extension from **all** deformers of the model, not
only from the selected ones.

**Restore**: for the selected meshes and deformers that have a form exactly on
the current keys. Only that form changes. Deformers first, ancestors before
children, with an evaluation after each; then the meshes.

- Warp: `form.positions` = record positions moved from canvas to parent space.
  If `col`/`row` differ, the record is first resampled to the present division
  (2.4).
- Mesh: `form.positions` = the rest `positions` of the mesh moved from canvas to
  parent space at the current pose (no record is needed).
- Rotation: refused when a parent has a total scale <= 0.01. Then

      d = rec.baseAngle - source.baseAngle
      source.baseAngle  = rec.baseAngle
      form.angle       += rec.globalAngle - globalAngle(now) - d
      form.scale       *= rec.globalScale / totalScale(now)
      form.origin       = canvas to parent of rec.origin
      source.circleRadiusOnCanvas = rec.circleRadiusTimesScale / form.scale
      handle length and reflections are copied

  `baseAngle` belongs to the source, so changing it turns every other key by
  `d`. Better: keep `source.baseAngle` and only set
  `form.angle += rec.globalAngle - globalAngle(now)`.

### 2.3 Resize forms

[read: `modeling/util/aN.a`]

"Resize with scale" multiplies the forms of the selected meshes and deformers by
a factor s. Default: **all** forms (blend shape forms included); option: only the
form on the current keys. Children are not compensated. Mesh form: about the
centre of its own bounds, in its own space. Rotation form: `scale *= s`. Warp
form: about (0.5, 0.5) in every case, which is wrong for a warp whose parent is
not a warp; use the centre of its bounds there.

### 2.4 Changing the division of a warp

[read: `deformer/j`, `extension/warpBezier/a`, `extension/a/f`, `h`, `l`,
inspector `WarpDeformer_wrapperForInspector`] [checked]

Every form (also of blend shapes) is resampled by itself, in its own space, from
the old lattice; then `col` and `row` are set. Forms made by "extended
interpolation" are resampled too. Children, keys, the original shape and the
bezier division do not change. Allowed: 2..100 per direction (9 in the free
version); above `col * row` = 81 there is only a warning. While the user drags
the number, all steps start from the buffered old lattice, so one command = one
resampling.

Resampling = tensor product of a cubic spline with uniform parameters:

1. For every old column take the `row + 1` points as a spline S and evaluate it
   at `j / newRow`, j = 0..newRow.
2. For every new row take the `col + 1` points of step 1 as a spline and evaluate
   it at `i / newCol`.

Evaluate at t: `k = clamp(trunc(t * m), 0, m - 1)`, local parameter `t * m - k`,
cubic Bezier `P[k], a[k], b[k], P[k+1]`; m = number of segments.

The controls a, b solve the linear system (one per coordinate):

    2 a[0] - b[0]              = P[0] - D0/6
    b[i] + a[i+1]              = 2 P[i+1]          i = 0 .. m-2
    a[i] + 4 a[i+1] - b[i+1]   = 4 P[i+1]          i = 0 .. m-2
    -a[m-1] + 2 b[m-1]         = P[m] - D1/6

(second derivative continuous). D0 is the second derivative at the end:

- m = 1: 0 (a straight line).
- m = 2: of the parabola through the three points: with
  `A = 4/3 P1 - 1/3 P2`, `B = 4/3 P1 - 1/3 P0`: `D0 = 6 (P0 - 2A + B) / 4`.
- m >= 3: of the cubic through the first four points: with
  `T(p,q,r,s) = -5/6 p + 3 q - 3/2 r + 1/3 s`, `A = T(P0,P1,P2,P3)`,
  `B = T(P3,P2,P1,P0)`: `D0 = 6 (P0 - 2A + B) / 9`.

D1 is the same with the points taken from the other end. The reference solves the
system by iteration; a direct solver gives the same to f32 precision.

[checked] Python version against the reference class run alone in a Java VM, all
warps of simple_t01, hiyori_free_t08 and ren_t01, up to two forms each, random
new divisions 1..12: 38,230 values, largest difference 0.0012 px, relative to the
size of the coordinates 4.4e-7.

"Halve" and "double" exist only for the temporary warp handle, not for deformers.

### 2.5 Enlarging the lattice of a warp to cover its children

[read: `deformer/o`]

For the selected warps, children before ancestors.

1. Box of all points of all forms of the direct children (rotation deformer: the
   origin), in the space of the warp. For blend shapes the smallest and largest
   offset per point is added.
2. `L = max(0, -floor(minX * col))`, `R = max(0, ceil((maxX - 1) * col))`, U and D
   the same with rows. All zero: nothing to do.
3. New division: `col + L + R`, `row + U + D`. In every form the old lattice keeps
   its points at offset (L, U). New points:
   - on the four lines that continue a border line of the old lattice outwards:
     `value = 3 p1 - 3 p2 + p3` with p1 the nearest point on the line, p2, p3 the
     next ones (new points are used for the following ones); `2 p1 - p2` when
     there is only one cell in that direction;
   - corner blocks: `P(x,y) = P(cx,y) + P(x,cy) - P(cx,cy)`, (cx, cy) = the corner
     of the old lattice;
   - side blocks: for each new line parallel to the border, map the old border
     line with the similarity (turn, uniform scale, shift) that takes its two ends
     to the already known ends of the new line. If the border line has length 0,
     use even steps between the ends (the reference has the wrong sign there).
4. All forms of the direct children: `x' = (x * col + L) / newCol`,
   `y' = (y * row + U) / newRow` (rotation deformer: only the origin; scale and
   angle stay).

### 2.6 Bezier division

[read: `CWarpDeformerBezierExtension`, `extension/warpBezier/a`, `extension/a/*`,
`deformer/warp/k`, `deformer/warp/a$b`]

`CWarpDeformerBezierExtension`: `editLevel` (2 or 3), `bezierCol`, `bezierRow`
(1..20). A warp has one extension for each of the two levels. **The project
stores only these numbers.** The bezier grid is always computed from the present
lattice, and the result of moving a handle is written into the lattice points of
the form on the current keys. So for the file format the numbers have no effect
on the shape.

**Grid from the lattice** (on the evaluated, canvas space form). The grid has
`(bezierCol+1) x (bezierRow+1)` nodes; each node has an anchor and handles
towards n, s, w, e (none outwards on the border). F(s,t) = point of the lattice
at s, t in 0..1:

    base(x, n): k = clamp(trunc(x*n), 0, n-2); f = x*n - k;
                if k != 0 { k -= 1; f += 1 }
    columns k .. min(k+3, col); in each column take rows k' .. k'+3
        (k' .. k'+2 when row < 3) and evaluate the cubic through 4 points at
        f/3, or the parabola through 3 points at f/2
    the same through the 4 (or 3) values across the columns

"Cubic through 4 points" = Bezier p0, T(p0,p1,p2,p3), T(p3,p2,p1,p0), p3 with T
of 2.4; parabola = p0, 4/3 p1 - 1/3 p2, 4/3 p1 - 1/3 p0, p2.
[checked: 676 values, largest relative difference 5.1e-7]

    anchor(i,j)  = F(i/bezierCol, j/bezierRow)
    handle in direction d (one step d = to the neighbour node):
        if col / bezierCol == 2 (integer division; row / bezierRow for n, s):
            4/3 F(node + d/2) - 1/3 F(node + d)
        else
            T(anchor, F(node + d/3), F(node + 2d/3), F(node + d))

F needs at least 2 cells per direction; for one cell the reference reads outside
the list. Use a straight line there.

**Surface** of one bezier cell, corners nw, ne, sw, se, local s, t:

    left  = Bez(nw, nw.s, sw.n, sw; t)     right = Bez(ne, ne.s, se.n, se; t)
    B = Bez(left, left  + (nw.e-nw)(1-t) + (sw.e-sw) t,
            right + (ne.w-ne)(1-t) + (se.w-se) t, right; s)
    top   = Bez(nw, nw.e, ne.w, ne; s)     bottom = Bez(sw, sw.e, se.w, se; s)
    C = Bez(top, top + (nw.s-nw)(1-s) + (ne.s-ne) s,
            bottom + (sw.n-sw)(1-s) + (se.n-se) s, bottom; t)
    t is 0 or 1: C;   s is 0 or 1: B;
    else (B wb + C wc) / (wb + wc),  wb = (t(1-t))^2,  wc = (s(1-s))^2

[checked: 600 values, largest relative difference 1.5e-6]

**Moving a handle or an anchor**: change the grid (below), then for every lattice
point (i, j) with its canvas position p:

1. cell = `clamp(trunc(i/col*bezierCol + 1e-4), 0, bezierCol-1)`, rows alike;
   start (s,t) = the rest in this cell.
2. On the **old** grid: if `|S_old(s,t) - p|^2 < 1e-4` keep (s,t) and `diff = 0`.
   Otherwise find the (s,t) with the smallest distance to p, starting there
   (Nelder-Mead with step 0.001 in the reference; s,t are not limited to 0..1;
   any local minimizer will do) and `diff = p - S_old(s,t)`.
3. New canvas position = `S_new(s,t) + diff`, then canvas to parent space.

So details finer than the bezier grid are kept as an offset that does not turn
with the surface.

**What moves with an anchor** (position a to a'), depending on the edit type of the
tool. `rel(q; a, v)` = (x, y) with `q = a + x v + y n(v)`, `n(v) = (-v.y, v.x)`.
For each neighbour node b, `v = b - a`, `v' = b - a'`:

- KEEP_RELATION: own handle towards b: (x,y) = rel, x at most 1; neighbour's handle
  towards a: x at least 0. New handle = `a' + x v' + y (n(v) + n(v'))/2`. If v is
  zero the own handle moves by `a' - a`.
- TYPE_CUBISM_2_1: the own handle is only treated this way when the node has no
  opposite handle (border); otherwise it moves by `a' - a`. The neighbour's handle
  is changed only when the neighbour has no handle on its other side.
- SMOOTH_1, _2, _3, _ALL (level L = 1, 2, 3, 1000): first as TYPE_CUBISM_2_1, then
  the handles along the row and the column of the anchor are replaced by the ones
  of a smooth curve through the anchors of that line (only when the line has more
  than one cell). With k = index of the moved anchor on the line and segment i
  (from node i to i+1): the first handle is replaced when
  `|k - (i + 0.1)| < L/2`, the second one when `|k - (i + 0.9)| < L/2`.

The smooth curve [checked: 1,224 values, largest difference 4.8e-5] is the spline
SNS_CURVE of document 13, A.6, with two differences: the first velocities are
`v_k = unit(unit(P[k+1]-P[k]) - unit(P[k-1]-P[k]))`, and distances of 0 count as
1e-4. The handles are `P[i] + v[i] d[i] / 3` and `P[i+1] - v[i+1] d[i] / 3`. All in
f64.

**Moving a handle**: the opposite handle of the same node is turned to stay in line
and keeps its length: `other = a + (a - handle) / |a - handle| * |other - a|`. With
the "alone" key only the handle moves.

**Command "reshape"**: for the selected warps with a form on the current keys (edit
level 2 or 3 only): lattice points := `S(s,t)` of the computed grid, without
`diff`. This removes everything finer than the bezier division.

## 3. 3D rotation (`CRotate3DExtension`)

[read: `extension/rotate3d/A`, `W`, `V`, `CRotate3DExtension`,
`CRotate3DExtensionWrapper`, `rotate3d/a/*`] [math checked, 3.5] No sample project
has this extension, so the file format is read from the code only.

**There is no built-in solid.** The object is a flat sheet at a constant depth, or
a depth per point that is *measured* from one form that the user has drawn.

### 3.1 Stored fields

On the owner (mesh, warp or rotation deformer; at most one per object):

| field | meaning | start value |
|---|---|---|
| `cameraX`, `cameraY` | foot of the camera, canvas pixels | centre of the canvas |
| `centerX`, `centerY` | centre of rotation (depth 0), canvas pixels | centre of the canvas |
| `rotationRangeX`, `rotationRangeY` | see 3.3, degrees | 30, 30 |
| `perspective` | 0..1 (the dialog shows 0..100) | 1 |
| `zOffset` | depth added to all points, pixels, + = towards the viewer | 0 |
| `rotationMethod` | XY_ORDER, YX_ORDER, ARBITRARY_AXIS | ARBITRARY_AXIS |
| `mappedParameterGuid0`, `1` | parameter for the horizontal and the vertical turn | the first two bindings of the object; if it has none, ParamAngleX and ParamAngleY |
| `isDepthEstimationEnabled` | false = flat sheet | false |
| `isSymmetryX`, `isSymmetryY` | make the depth symmetric, warps only | false |
| `keyformFilterKind` | ALL_KEYFORMS, X_DIRECTION, Y_DIRECTION, CORNERS | ALL_KEYFORMS |
| `depthEstimationData` | result of the last run, see below | null |

`DepthEstimationData`: `depthBuffer` (one f32 per point, all offsets included),
`row`, `column` (of the warp, else 0), a copy of camera, centre, ranges, zOffset,
perspective and method that were used, and `referenceFormGuid` (the form on the
current keys, or the null guid).

### 3.2 Geometry

W = width of the canvas in pixels (also used for the depth of the camera).

    near = 0.5 W, far = 100 W
    camera height  c = far / (perspective * (far - near)/near + 1)
    perspective 1 -> c = near;  perspective 0 -> parallel projection

    unproject(p, z) = (cam + (1 - z/c) (p - cam), z)          parallel: (p, z)
    project(q)      = cam + (q.xy - cam) * c / (c - q.z)      parallel: q.xy

Canvas axes: x right, y down, z towards the viewer. Rotation of q about
`C = (centerX, centerY, 0)`: `C + R (q - C)`. R by Rodrigues' formula with the
right-hand cross matrix; `Ry(a)` about (0,1,0), `Rx(a)` about (1,0,0), degrees:

    Ry: x' = x cos a + z sin a,  z' = -x sin a + z cos a
    Rx: y' = y cos a - z sin a,  z' =  y sin a + z cos a

    XY_ORDER:        R = Rx(ay) Ry(ax)      (Ry first)
    YX_ORDER:        R = Ry(ax) Rx(ay)      (Rx first)
    ARBITRARY_AXIS:  one rotation about (ay, ax, 0) by its length in degrees

### 3.3 Update of the forms

Steps for each object, ancestors before children:

1. At least one mapped parameter must exist; a blend shape parameter is an error.
   If the object has no keys on a mapped parameter, keys at min, default and max
   are added (the usual insertion of keys, 11). The user is asked first.
2. Depth estimation off: `depthEstimationData = null`.
3. Take the forms of the grid whose keys on all *other* parameters are equal to the
   present parameter values and that have a key on at least one mapped parameter.
   None: error. Blend shape forms are never changed.
4. **Base form** = the first one whose mapped keys are at the default values. None:
   error.
5. `base` = canvas positions of the base form, evaluated with the mapped parameters
   at its keys (mesh: points; warp: lattice; rotation deformer: the origin only, its
   angle and scale stay).
6. Depth per point:
   - off: `z = 0 + zOffset`;
   - on: `z = estimate (3.4) + d`, `d = zOffset - data.zOffset`, or 0 when there is
     no data yet.
7. `q = unproject(base, z)` with the present settings.
8. For each form of step 3 except the base form that passes the filter:

       ax = rangeX * 2 * (key0 - baseKey0) / (max0 - min0)
       ay = rangeY * 2 * (key1 - baseKey1) / (max1 - min1)

   with min and max of the parameter; 0 when the form has no such key. New canvas
   position = `project(C + R (q - C))`; then canvas to parent space with the mapped
   parameters at the keys of this form (so a parent that was turned before is
   taken into account).
9. Store the new `depthEstimationData`.

So with range 30 and a parameter from -30 to 30 the angle in degrees equals the key.
Range = the angle at the end of a parameter that is symmetric about its default.

Filter: X_DIRECTION = the second mapped key is at the default (or missing);
Y_DIRECTION = the first one is; CORNERS = neither of the two; a form without a key
on the first (second) mapped parameter fails X_DIRECTION (Y_DIRECTION).

### 3.4 Depth estimation

The reference form is the one on the current keys. It must be one of the forms of
step 3 and not the base form, otherwise error. `ref` = its canvas positions, (ax, ay)
its angles by step 8.

- If `depthEstimationData` exists, the *stored* camera, centre, ranges, perspective
  and method are used here, since they made the present form. Otherwise the present
  settings.
- Per point: the z that makes
  `|project(C + R (unproject(base, z) - C)) - ref|` smallest, started at the stored
  depth of the point (0 when there is none, or when the number of points, or
  `col`/`row` of the warp, differs). The reference runs Nelder-Mead (first step 0.5,
  end when the simplex is smaller than 1e-4). Any one-dimensional minimizer will do;
  with both angles 0 the depth has no effect: keep the start value.
- Symmetry (warps only), X = left and right in each row, Y = top and bottom in each
  column, X first. `diff` = |new - stored| per point (0 without stored data). If all
  diff < 0.1: both points of a pair get the mean. Otherwise the value of the point
  with the larger diff is copied to the other one (on a tie the second to the first).

The estimated depth is **not** smoothed or limited. A drawn shift that a rotation
cannot make leaves an error, so the reference form itself is changed by step 8 too.

### 3.5 Checks

Python version of 3.2 and 3.4 against the reference classes run alone in a Java VM,
random cameras, centres, depths, angles and the three methods: rotation 8,000 values,
largest difference 7.9e-4 px; estimation 600 depths up to 500 px, largest difference
0.0099, median 4e-4 (limit of the search in f32).


## 4. Templates

Package `modeling/ui/template` (T below). [read] unless marked. "Target" = the model of
the user, "template" = the finished model.

### 4.1 Overview

The template is never applied to the target directly. Three models take part:

1. **Work copy** W of the target (`T/merge/y$a.a(model, guids)`): all guids stay the
   same; only the chosen meshes stay, each with **one** form.
2. **Template** Q, loaded from its file.
3. The structure of Q is copied into W and the forms are transferred (4.4–4.6).
4. W is merged back into the target (4.7).

The mapping (4.3) can be changed and step 3 repeated: the former result is undone first.

Making W:

- Meshes that are not chosen are deleted.
- Every remaining mesh keeps one form: the one on the current keys (when it has none,
  the first of the list). Blend shapes, keys and smooth interpolation
  (`CExtendedInterpolationExtension`) are removed. Then its parent deformer becomes the
  root (canvas shape kept, 11-3.5) and it moves to the root part.
- Art paths, affecters, all deformers, all parts, all parameters and parameter groups
  (but the roots) are deleted.

Preparing Q (`T/o`, `T/i.F`, `T/i.M`):

- Extensions `CAutoYureConfigExtension` and `CRotate3DExtension` are removed.
- Parameters are set to their defaults.
- Deformer ids that exist in W get a new id.
- A rotation deformer with one form (origin 0,0, angle 0, scale 1), id
  `@_template_root_deformer_`, name `@RootRotation`, is made at the top, and every
  deformer and drawable at the root becomes its child (canvas shape kept). It carries
  the placement (4.4 step 4) and disappears again (4.6).

Meshes in sketch parts (`CPartSource.isSketch`) take no part on either side.

### 4.2 Settings

| Setting | Values | Default |
|---|---|---|
| draw order | as in the template / set automatically / do not change | set automatically |
| make meshes | all / only untouched meshes (4 points) / none | only 4 points |
| mapping | equal names first / position and shape only | equal names first |
| copy clipping, culling, colour blend, alpha blend | four switches | all on |
| placement A | move, turn, scale: template canvas -> target canvas | canvas of Q fitted into the canvas of W: one scale `min(wW/wQ, hW/hQ)`, centred [checked, 4 cases run in the reference class] |

### 4.3 Matching of meshes

One template mesh can serve several target meshes; a target mesh gets at most one.
Order of precedence for each target mesh (`T/pair/h`, `T/pair/d`):

1. **Fixed pairs**: set by the user. "Not connected" is also a fixed pair (no partner,
   stop). The face rules at the end of this section write into the same table.
2. **Equal names** (only with "equal names first"): first template mesh with exactly the
   same `localName`.
3. **Position and shape**, below.

A fixed or named partner that is not usable (below) is ignored and rule 3 is used.

Usable template mesh: passes the validity check, has points and triangles, and all
forms have as many points as the mesh.

Measures, from the canvas positions of both meshes at the current parameter values,
template points mapped with A:

- box width w and height h, m = mean of the points, `Dg` = diagonal of the target canvas.
- `kc` (colour): distance d of the main colours in RGB 0..255 (Euclid): d < 20 -> 0.1,
  d < 40 -> 0.5, else 1.0. Main colour: sample the source image at each mesh point
  (`uv * (size-1)`, cut to int), and, when fewer than 20 samples with alpha > 10 exist
  and the mesh has E edges, also at k = max(1, (20-n)/E) inner points of every edge.
  Samples form groups: a sample joins **every** group whose rounded mean differs by less
  than 40 in each channel (the mean moves), else it opens a new group. Main colour = the
  **first** group made, not the largest. No group on one side: d = 441.66.
- `ko` (order): |drawOrderTarget/nTarget - drawOrderTemplate/nTemplate| < 0.2 -> 0.5,
  else 1.0. For the target it is the place in the draw order, for the template too.
- `kd` (deformer): when the parent of the template mesh is a warp: f = share of target
  points which, mapped by A, fall into the lattice of that warp; f >= 0.8 counts as 1;
  kd = 1 / max(f, 0.1). Otherwise 1.
- `dist` = |mTarget - mTemplate|.

      e1 = kd * kc * ko * (dist^2 * |wT - wQ| * |hT - hQ|)^(1/4) / Dg

- `e2` = mean over all points of both meshes of the distance to the nearest point of the
  other mesh, divided by Dg.
- `e3` = the same, but only over the points of the target.

Choice for one target mesh:

    L = the 10 template meshes with the smallest e1, ascending
    if L is empty: no pair
    if L[0].e1 > 0.01: partner = argmin over ALL usable template meshes of e3
    else:
        best = L[0], cost = e1*e2
        for i in 1..: stop when L[i].e1 >= 20 * L[i-1].e1
                      take L[i] when its e1*e2 is smaller

So every target mesh gets a partner as long as the template has one usable mesh.

Errors not to copy:
- `kd` maps **target** points with A, which goes from template to target; it should be
  the inverse. With equal canvases there is no difference.
- e1 is 0 when width, height or place agree in one measure only, whatever the rest says
  (product). Use a small floor, e.g. `max(x, 1e-3 * Dg)` for each factor.
- The colour uses the first group instead of the largest.

**Face rules** (`T/a/*`, run once when the template is chosen, on both models): a small
search names meshes "Face", "EyeWhiteL" and so on by colour, place and size; parts that
got a name in both models become **fixed pairs**, so they win over equal names. It is a
greedy tree search: parts are looked for in a fixed order, each candidate gets a factor
0..1 per rule, products below 0.01 are dropped.

| Part (in this order) | Main rules (w = width of the face) |
|---|---|
| Face | mean colour is skin: hue 25±16, sat ±0.2, light ±0.2 around (0.2, 0.8), (0.35, 0), (0.5, 0.4), or hue 340±16 around (0.05, 0.87) |
| EyeWhiteL, EyeWhiteR | inside and in front of Face; size about 0.3w x 0.3w; light like Face ±0.03; R left of L by about 0.3w |
| EyeBallL, EyeBallR | inside and in front of the white; size 0.3w x 0.3w; darker than Face by 0.3; fills its box like an ellipse |
| EyeLashesL, R | inside or above the white, in front of the ball, size 0.3w x 0.2w, darker by 0.3 |
| EyeBrowL, R | above the lashes, in front of Face, 0.3w x 0.1w, darker by 0.3 |
| EyeLidL, R (may be missing) | between lashes and brow, less colour than Face |
| Nose | below and between the eyes, 0.2w x 0.3w |
| mouth inside, upper and lower cover (may be missing) | below the nose, near its x |
| HairFront | in front of Face, overlaps it, box larger than the white of the eye |

Colours: `L = max+min-1` (-1..1), `S = (max-min)/(1-|L|) * (1-|L|)`, hue in degrees,
from a 64x64 picture of the mesh, alpha > 10. Box = canvas box of the mesh; all lengths
relative to the width of the box of Face. The table is only an outline, on purpose: when
**one** part of the list finds no candidate, the whole search ends without pairs, and names
or position do the work. The mark "may be missing" is stored but never read (error of the
reference). Recommendation: leave these rules out at first. [derived]

### 4.4 Order of the work (`T/A.a(e)`)

1. Undo the former application.
2. Make the pairs (4.3).
3. Copy the structure (4.5): parameter groups, parameters (with physics and motion sync),
   sort them, parts, deformers. This fills the maps parameterMap, groupMap, partMap,
   deformerMap from Q to W.
4. Root deformer (copy of `@_template_root_deformer_`), its single form: origin =
   A(origin), scale = |A(1,0) - A(0,0)|, angle = rotation of A in degrees.
5. Parameter values of W := values of Q by id.
6. For each pair: when the template mesh has a parent deformer, the target mesh gets
   deformerMap[parent] as its parent by the ordinary change of parent (11-3.5): its one
   form is rewritten so that the canvas shape stays the same **at the present pose**.
7. For each pair: the target mesh is moved into partMap[part of the template mesh], at
   the end, in the order of the pairs.
8. Forms (4.6).
9. Clipping, culling, blend modes, label colour (4.6).
10. Bake and clean (4.6).

### 4.5 Copy of the structure (`T/e/e`, companion functions of `T/merge/y`)

Only what the paired template meshes need is copied:

- needed deformers: all ancestors of the paired template meshes. Without any: only the
  root deformer.
- needed parts: all ancestors of these meshes and of the needed deformers.
- needed parameters: those that one of these meshes, deformers or parts uses (keys or
  blend shapes; the parameters of limits count too).
- needed groups: those that hold a needed parameter. Groups are always added at the root
  group, an id that exists gets a new one.

Rules:

- Every copy is a deep copy with new guids; references to parameters, parts, deformers and
  the model go through the maps.
- Parameters keep their id. In W no parameter exists, so there is no clash.
- Order of parameters and groups: W's own entries (none here) first, then in the order of Q.
- Parts: walk from the root part. A part of W with the same id is used, else a copy is
  added at the end and gets the name of the template part. Only needed parts.
- Deformers: for every part of Q, in order: if W has a part **with the same id**, the
  needed deformers in it are copied into that part; an id that exists gets a new one.
  Their keyform grids are copied whole, so no form of a deformer is computed.
- Physics settings: copied when at least one output parameter exists in W; inputs and
  outputs without a partner are dropped. Motion sync settings: copied, parameter ids
  replaced.

### 4.6 The forms of the meshes (`T/A.b`, `a(CArtMesh, CArtMesh, ...)`)

For each pair, with Qm = template mesh, Wm = target mesh:

1. *Optional new mesh* (setting "make meshes"): Wm is meshed from its picture with one of
   two presets blended by the density of Qm: `s = 1.5 * sqrt(w*h/n)` of the template form,
   `t = clamp((s-25)/(78-25))`; distances = int(s), margins blended from (3, 0, 1) to
   (15, 8, 5), min bounds 5 to 14, alpha threshold 0. When it gives no point, the old
   mesh is kept. Deform paths follow as in 1.3.
2. *Grid*: Wm needs exactly one form, no blend shapes. It gets as many copies of that form
   as Qm has grid cells, the bindings of Qm with parameterMap applied and the same keys,
   and the same order of cells. A binding whose parameter is missing is dropped with a
   message; the number of cells then no longer agrees. We should stop before.
3. *Blend shapes*: for each blend shape form of Qm, in order: add a blend shape key (same
   value) for the mapped parameter to Wm, form = copy of the base form; then the limits
   (`MorphTargetBlendWeightConstraint`) with both parameters mapped, same value and weight.
   One that cannot be made is skipped with a message.
4. *Shape* of every cell i, blend shapes included. Let `C` = canvas positions of Qm at the
   present pose, `K_i` = stored (local) positions of cell i of Qm, `tri` its triangles,
   T = the transfer map of 1.2 from rest points C with values K_i:

       for each point p of Wm:
           q = A^-1 (canvas position of p)       # present pose
           new local position of p in cell i = T(q)

   So the template mesh is used as a map from the canvas to the local space of its parent
   deformer. Wm hangs on the copy of the same deformer, so the result needs no conversion.
   Outside the template mesh the map extrapolates with the triangle that has the smallest
   sum of weights (1.2). The present pose should be the default pose; the reference uses
   the values left in the preview.
5. *Values* of the form: opacity, multiply and screen colour copied from cell i of Qm.
   Draw order: "as in the template" copies it. "Set automatically" gives one value per
   mesh to all cells: with n meshes in W, step d = 10 for n < 80, 5 for n < 160, 2 for
   n < 400, 1 for n < 800, else 0; the first mesh of the drawing list gets
   `500 + (n/2)*d` (integer division), each next one d less, also for meshes that have no
   pair (they keep their own value but use up a step). No other value of the form changes.
6. *Smooth interpolation*: when Qm has `CExtendedInterpolationExtension`, Wm gets a copy,
   and the per-binding settings (`ExtendedInterpolationSetting`) of the mapped bindings.
   Its curves are rebuilt from the new forms (11-1.10).

Then (step 9 of 4.4):

- Clipping: masks of Qm are replaced by **all** target meshes paired with them, without
  duplicates and without Wm itself. Masks without a partner are dropped. `invertClippingMask`
  is copied. The other three settings are copied when their switch is on. The label
  colour is always copied.

Then (step 10), "bake and clean" (`T/e/a`, `T/c`):

- Every parameter whose id starts with `@` is deleted from W at the present pose; a blend
  shape parameter first adds its present form to every form of the objects that use it.
- Every deformer whose id starts with `@` is deleted and **applied to its children**
  (11-3.3). That removes the root deformer and puts the placement into the children.
- Deformers that no object uses as parent should be removed.

Error not to copy: that last removal counts the users of each deformer, but builds its
list from the deformers that have users, so it never finds one with 0 users and nothing
is removed.

### 4.7 Merge into the target (`T/merge/y.a(undo, excluded, settings)`)

`excluded` = target meshes that are "not connected" (fixed pair without partner). Order:
groups, parameters, sort, physics, motion sync, parts, deformers, meshes, original shape of
deformers, delete groups that stayed empty.

Settings (`TemplateMergeSetting`, kept between uses):

| Setting | Values | Default |
|---|---|---|
| parameter with an existing id | use the existing one / add with a new id | use the existing one |
| physics setting, motion sync setting with an existing name | do not add / add with a new name | do not add |
| label colour of groups, parts, deformers | of the target / of the template / fixed | fixed, grey |
| label colour of meshes | the same | fixed, blue |

Rules:

- *Parameters*: id free: copy. Id exists and "use the existing one": the existing parameter
  is used **unchanged**, when its type (normal or blend shape) is the same, else a copy with
  a new id. Its range is not compared: keys outside are kept.
- *Physics*: id made unique when needed. Selected setting: the first one, when none is.
- *Parts*: always copies (a new id on a clash), only parts with children, inserted before
  the first mesh of W that is in the same part of the target, else at the end.
- *Deformers*: as in 4.5, id clash gives a new id.
- *Meshes*: the target mesh is **replaced** by a copy of the mesh of W, with a new guid, in
  the mapped part. The old one is deleted. References in the target follow: alias
  objects (their object and masks), masks of parts, deform paths and glues
  (`CControllerExtension.subArtMeshGuids`), which are then bound again.
- *Original shape* (2.2): stored for every new deformer, at the default pose.

Errors not to copy:
- 4.5 and this step look for the target part by the **id** of the template part, not by
  partMap. When a part got a new id, its deformers go into the old part that happens to
  have the first id, or (when none has it) are left out without a message. Use partMap.
- Masks of *other target meshes* that name the replaced mesh are not updated in this step,
  and the deletion does not touch them (11-3.3), so they keep a dead guid. Map them.

For our version it is simpler to keep the guid of the target mesh and to write grid, forms,
parent and part into it; the result is the same and nothing has to be redirected. [derived]

### 4.8 Checks and export

No sample shows an applied template, so 4.3–4.7 are from code only. The transfer map of 4.6
is the same class as in 1.2 and was checked there (864 values, 9.3e-5).

A template is a normal model file; any finished model can be used. The export writes a
folder with the model, a picture, attached files and a JSON file with the keys
`FormatVersion`, `ModelVersion`, `Name`, `BaseModel` (`<name>.cmo3`), `Thumbnail`,
`Description`, `Author`, `AttachmentFiles` (list of file names). Warnings only: the template has a newer target version than
the target, or one side uses blend modes other than normal/over.

## 5. Networks

[read: package `model/deformer/autoDeformerCreate` (A below) and `model/deformer/autoface`
(F below)] There are three network files, all in `data/AI/` of the program:

| File | Used by | Input (float32) | Output (float32) |
|---|---|---|---|
| `classifier_for_auto_deformer.onnx` | "Auto Generation of Deformer" (`A/K`) | [1, 3, 224, 224] | [1, 13] class scores |
| `face_deformer_xy.onnx` | "Auto Generation of Face Motion", Angle X or Angle Y (`F/b`, `F/R`, `F/S`) | [1, 17] | [1, 1334]: 720 for X, then 614 for Y |
| `face_deformer_4corner.onnx` | the same, corners (`F/Q`) | [1, 1728] | [1, 1728] |

"Generate Face Deformer" (AUTO_CREATE_FACE_DEFORMER) uses **no** network (5.2).

The reference uses the first input and the first output of a file, whatever their names are
(`F/ac`); so should we. Session options are the defaults. The shapes are those the code
builds and reads; the files themselves were not opened. The end of the Y block is "to the
end of the output" in the code; 614 is the number of values that are used. [derived]
A missing file means: no result, no error.

### 5.1 Auto generation of deformers

**Before the network** (`A/f`, `A/F`, `A/K`): all art meshes that are visible (with their
parents). Hidden ones are "unused".

1. Scale `s = 1280 / max(canvas w, canvas h)`; picture size round(w*s) x round(h*s).
2. `full` = the whole model at the present pose on opaque black. `solo(m)` = mesh m alone
   on a transparent ground, same size.
3. `img = full * (1 - 0.9411765) + black * 0.9411765`, then `solo(m)` drawn over it
   (normal alpha). So the rest of the model stays visible very darkly.
4. Crop: box of the canvas positions of m, times (picture h / canvas h), widened on every
   side by 0.03 * picture height; left/top cut to int and at 0, right/bottom cut to int and
   at the picture size. Smaller than 1 px or no points: this mesh has no result (it goes to
   "unused").
5. Resize the crop to 224 x 224, bilinear, **without** keeping the proportions.
6. Tensor `[0][c][y][x]`, c = R, G, B, values 0..1, then `(v - mean) / std` with mean
   (0.485, 0.456, 0.406), std (0.229, 0.224, 0.225). Alpha is not used.

**After it:** class = index of the largest score (first on a tie; no softmax). "Left" (L,
the left side of the character) = mean x of the canvas positions >= half the canvas width.

| Index | Class | Deformer that gets the mesh |
|---|---|---|
| 0 | none | stays at the root |
| 1 | arm | Arm L / Arm R Rotation |
| 2 | upper body | Breath (warp) |
| 3 | lower body | Lower Body Warp |
| 4 | head outside the face | Face Rotation |
| 5 | face | Face Warp |
| 6 | brow | Eyebrow L / R Angle |
| 7 | eye | Eye L / R Warp |
| 8 | eyeball | Eyeball L / R Warp |
| 9 | nose | Nose Warp |
| 10 | mouth | Mouth Warp |
| 11 | ear | Ear L / R Warp |
| 12 | neck | Neck Warp |

(The class names are derived from the target deformer; the file has no names in the code.)

**Deformers** (`A/B`, `A/H`, `A/D`), all in the root part (first part of the model):

    root
      Lower Body Warp
      Upper Body Warp Z > Upper Body Warp Y > Breath      (all warps)
        Arm R Rotation, Arm L Rotation
        Neck Position (rotation)
          Neck Warp
          Face Rotation (rotation)
            Face Warp, Nose Warp, Mouth Warp, Ear R Warp, Ear L Warp
            Eyebrow R Warp > Eyebrow R Position > Eyebrow R Angle      (all warps; L alike)
            Eye R Warp > Eyeball R Warp                                (L alike)

- All warps have 5 x 5 cells and one form without keys: an even lattice over a rectangle.
  All boxes below are taken in the space of the parent deformer.
- *Lower body, neck*: box of their own meshes, widened by 0.04 of its width / height on
  each side.
- *Upper body Z, Y, Breath*: box of **all** meshes except those of "none" and "lower body"; only
  the lower 75 % of its height; then widened by 0.12, 0.08, 0.04.
- *Face parts*: `e` = distance in x of the centres of the two eye boxes (with their
  eyeballs) on the canvas; canvas height / 10 when an eye is missing. New size =
  `a * size + b * e` for width and height, with the size measured on the canvas; the
  relative enlargement is then applied to the box in the parent space, same centre:

| | face | eye | eyeball | brow warp | brow position | brow angle | ear | mouth | nose |
|---|---|---|---|---|---|---|---|---|---|
| a | 1.1 | 1.13 | 0.98 | 0.87 | 0.83 | 0.89 | 0.85 | 0.95 | 1.1 |
| b | 0.25 | 0.4 | 0.14 | 0.98 | 0.63 | 0.23 | 0.3 | 0.43 | 0.14 |
| bezier cells (level 2) | 2x2 | 3x3 | 2x2 | 2x2 | 2x2 | 2x2 | 2x2 | 3x2 | 2x2 |

  Other warps: bezier 2 x 3. Level 3 is always 1 x 1. (No effect on shapes, 2.6.)
- *Rotation deformers*: angle 0, scale 1, circle = canvas width / 30, handle = canvas width
  / 10. Origins, from the box (x, y, w, h) of the meshes: face: (x + w/2, y + h); neck
  position: (x + w/2, y + 1.1h), both from the **face** meshes; arm L: (x + 0.3w, y + 0.1h),
  arm R: (x + 0.7w, y + 0.1h).

A preview lets the user move meshes to other deformers; every change computes all shapes
again. On OK the deformers under which there is no mesh are deleted, the meshes get their
new parent (canvas shape kept), one undo step.

*Symmetry switch* ("horizontal symmetry"), M = canvas width / 2, all on the canvas:
- body, neck, face, nose, mouth: rectangle centred on M with half width =
  max(|M - left|, |M - right|);
- pairs (ear, brow, eye, eyeball): rectangle of R := union of R and the mirror image of L;
  L := its mirror image, with its lattice columns running from right to left. Then the
  L warps are mirrored once more with the tool of document 16, part 2 (shape only);
- arms: distance to M = mean of both, y = mean of both; neck position: x = M.

Errors not to copy: a side without meshes gives an endless or NaN rectangle and only a
message; such deformers are later deleted because they are empty, but in between they can
spoil their children. Skip them from the start. The deformer of a pair partner is found
again by its **localised name**; use the guid.

### 5.2 Generate face deformer (no network)

[read: `F/g`, `F/d`] The user names one **part folder** for each of 11 roles (face, eye L/R,
eyeball L/R, brow L/R, ear L/R, mouth, nose); the start value is the folder whose name is
exactly the (localised) name of the role. For every role with a folder: all meshes in it and
in its sub folders; warp by the table of 5.1, but

- placed in the named folder; parent = root, for an eyeball the eye warp of its side;
- `e` falls back to canvas width / 10 (5.1 uses the height; one of the two is a slip);
- cells 5 x 5 (2..100) and bezier cells (1..100) can be set; for the face the bezier start
  value is 2 x 3;
- the brow gets the three warps, its meshes hang on "Angle"; all other meshes hang on their
  warp (canvas shape kept).

### 5.3 Face motion for Angle X and Angle Y

[read: `F/B`, `F/G`, `F/N`, `F/T`, `F/K`, `F/a` and its sub classes]

**Needs:** a warp deformer for face, eye L/R, brow L/R, mouth (required), ear L/R, nose
(optional), and the parameters X (`ParamAngleX`) and Y (`ParamAngleY`). These warps may have keys on
X and Y only, else error. Every one gets the keys -30, 0, 30 on both (9 forms; other key
sets are replaced after a question). Key index 0, 1, 2 below; (1, 1) is the neutral form.

**Measures**, on the canvas, from the neutral form (the reference takes the form in the
middle of the list; use the one with keys (0, 0)):
- size of a part = (|x of the last - x of the first point of the first row|,
  |y of the last - y of the first point of the first column|);
- centre = mean of the 1, 2 or 4 lattice points in the middle;
- `U` = distance of the centres of the two eyes, the unit of everything;
- ears missing (one or both): size 0.3 * size of the face, centre
  (2 * eye.x - face.x, (eye.y + mouth.y) / 2) for each side;
- nose missing: size 0.05 * size of the face, centre (mean x of the eyes,
  (eye L.y + mouth.y) / 2).

**Input**, 17 values, all divided by U. S = size, C = centre, brow, eye and ear of side **L**:

| Index | Value | Index | Value |
|---|---|---|---|
| 0, 1 | S face (w, h) | 12 | (C brow - C face).y |
| 2, 3 | S eye | 13 | (C mouth - C face).y |
| 4, 5 | S brow | 14 | (C nose - C face).y |
| 6, 7 | S ear | 15 | (C eye - C brow).y |
| 8, 9 | (C eye - C face).x, .y | 16 | (C mouth - C eye).y |
| 10, 11 | (C ear - C face).x, .y | | |

**Output.** A part block of 72 numbers = 6 x 6 lattice points, row by row from the top, x
and y alternating, movement against the neutral form in units of U.

- X: values 0..359 for key -30, 360..719 for key +30. In each: face 0, eye 72, brow 144,
  ear 216, mouth 288.
- Y: values 720..1026 for key -30, 1027..1333 for key +30. In each: face 0 (**19** values),
  eye 19, brow 91, ear 163, mouth 235.
- The numbers are for side L. Side R uses the block of L; for X the block of the **other**
  key; its result is mirrored (below).
- The nose has no numbers; it comes from formulas.

Two strengths per part, whole numbers 0..25: movement `v` (start 10) and deformation `d`
(start 10, for the nose 0). `k(n) = (n/10 + 3) / 4`, so k(10) = 1. Eyes, brows and ears
have one pair for both sides; the movement of the brows is tied to that of the eyes. For
exact network output use 10.

    general part (all but face with Y, and nose):
        m  = mean of the block over the 4 points in the middle (rows 2,3, columns 2,3)
        D[p] = (block[p] - m) * k(d) + m * k(v)

    face with Y, values q[0..18]:
        b = q[0] * 0.04                      # without the strength factor
        for row 0..5, col 0..2:
            s = b * (2.5 - row) * (2.5 - col)
            y = q[1 + 3*row + col] * k(d) + q[0] * k(v)
            D[row][col]   = (-s, y)
            D[row][5-col] = (+s, y)

    nose with X, sign s = -1 for key -30, +1 for key +30:
        P = neutral lattice on the canvas as 6 x 6 points, W = width of the nose, U the unit
        sh = s * 0.0075 * d * U
        c  = (P[3][2].x + P[3][3].x) / 2 + s * 0.35 * k(v) * U - sh
        u  = [0, u1..u4, 1], u_i = u_(i-1) + 0.2 - 0.000875 * d * (i - 3)
             reversed for key -30; reversed again when P[0][0].x > P[0][1].x
        x0 = c - s * W * (u[2] + u[3]) / 2
        r  = [0, 0.07, 0.36, 1, 0.3, -0.5]
        D[row][col] = (x0 + sh * r[row] + s * W * u[col] - P[row][col].x, 0) / U

    nose with Y, H = height of the nose, s as above:
        t = -s * H * d;  w = (col - 2.5) / 2.5
        D[row][col] = (0.0016 * t * w * (2.5 - row), -s * 0.2 * k(v) * U - 0.01 * t * |w|) / U

(A nose lattice that runs from right to left is turned by the last rule of `u` and again
by step 4 below: error of the reference. Use only one of them.)

**After it**, for each part and key:

1. Y only, parts in the middle (face, mouth, nose): make symmetric. For each row and pair of
   columns (c, 5-c): x = (xl - xr)/2 and its negative, y = mean.
2. Side R: reverse the columns, x := -x.
3. Resample from 6 x 6 to (col+1) x (row+1) points, bilinear, both lattices spread evenly
   over 0..1.
4. If the neutral lattice runs from right to left (first x > second x of the **stored local**
   positions): reverse the columns.
5. canvas position = neutral canvas position + D * U.
6. Remove zigzags. In each row, for i = 0 .. cols-3 (points i..i+3): when points i+1 and i+2
   lie on different sides of the line from i to i+3, set the y of both to the line at their x.
   Then the same in each column with x and y exchanged. The changes are made in place, so later windows see
   them.
7. Canvas -> space of the parent deformer; store as `positions` of the form with keys
   (key, 0) for X or (0, key) for Y. Opacity, colours and all other forms stay.

*Ears follow the face*: when a strength is changed later, the centre of the ear stays at the
place in the face lattice where it was after the first run (cell and two ratios on opposite
sides of the cell); its own movement only adds `m * (k(v) - 1)`. With strengths of 10 this
changes nothing. For a command without a slider: apply once with 10, and offer
strengths as plain factors of the formulas above.

The network needs the parts at their places on the canvas in the neutral pose; other parameters
stay at their present values.

### 5.4 Corners

[read: `F/A`, `F/M`, `F/O`, `F/Q`, `F/T.b`] After X and Y exist (made by 5.3 or by hand). Parts:
face, eye L, eye R, brow L, brow R, mouth, in this order.

Input, 4 x 6 x 72 = 1728 values: for the keys (X, Y) = (-30, 0), (30, 0), (0, -30), (0, 30),
for each part: canvas position at this key minus neutral, lattice with columns from left to right
(reversed when the first x > the second), resampled to 6 x 6, divided by U.
Row by row, x and y alternating.

Output, 1728 values: for the corners (-30, -30), (-30, 30), (30, -30), (30, 30), for each part:
a **correction** in the same format:

    D(corner X, Y) = D(X, 0) + D(0, Y) + resample(out) * U

Then steps 4-7 of 5.3 with this D; no mirroring, no symmetry, no strengths. Ears and nose get
their corners by the ordinary corner tool (document 16, part 1), on X and Y.

### 5.5 Checks and hints

[checked] against the reference classes run alone, random data: resampling 3,482 values,
largest difference 2.7e-4 (values up to 300); reversing columns 4,102 values, 1.5e-5; zigzag
removal 4,698 values, 5.9e-5; symmetry and mirroring for all 9 parts and 4 keys 2,592 values, 5.8e-8.
The networks were run later, see the top. Not checked: the formulas of face Y and nose ([read],
bytecode compared); a face made with them turns the right way in pictures.

Hints for our version: everything around the networks is small and needs no window. The files
belong to the program, so take the folder as a setting and never ship them. A dry run that
prints class and score for each mesh replaces the preview; the map mesh -> deformer
should be accepted as input too, which gives the deformer builder of 5.1 without the network.
