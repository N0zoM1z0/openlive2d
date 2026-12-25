# Curved interpolation of key forms, and handles of animation curves

Two specifications, in our own words, to be implemented without reading the
reference again. Marks:

- **[code]** read in the decompiled or disassembled class
- **[data]** seen in, or checked with, the sample projects
- **[derived]** follows from the code by reasoning, not by a test
- **[unclear]** open

`f32` and `f64` say the precision. `(f32)` around an expression means: rounded
to single precision at this point. Everything in one line without a mark is
computed in the precision named for the section, left to right.

The formulas were checked with `curved_check.py` and `smooth_check.py`, which hold a
complete implementation of them (`re-cache/probes/curves`, not in the repository). They
are built in `crates/project/src/curves.rs` and `crates/edit/src/animation/curves.rs`.

---

# A. Curved ("extended") interpolation of key forms

Classes: `CExtendedInterpolationExtension`, `ExtendedInterpolationType`,
`ExtendedKeyFormMorphTargetSet`, `ExtendedKeyFormMorphTarget`,
`ExtendedInterpolationSetting`, and the helpers `extendedInterpolation.f`
(ellipse), `.h` (SNS curve), `.g` (linear), `.l` (commands).

## A.0 Idea

The object keeps its own grid as it is. The extension holds a second, finer
grid: between two neighbouring keys of a curved binding `insertPointCount` keys
are inserted, each with a new form. The renderer and the exporter use the finer
grid with ordinary linear interpolation. [code]

**Only points are curved.** All other values of an inserted form are linear
between the two neighbouring original keys. [code; data for draw order, opacity
and colors]

| form class | on the curve | linear in the segment |
| --- | --- | --- |
| `CArtMeshForm` | every vertex | draw order, opacity, both colors |
| `CWarpDeformerForm` | every lattice point | opacity, both colors |
| `CRotationDeformerForm` | the origin (`originX`, `originY`) as one point | `angle`, `scale`, opacity, both colors; reflect flags: see A.4 |
| `CArtPathForm` | every control point | width, color, opacity of the points, draw order, ... |
| `CPartForm` | nothing | draw order, opacity, both colors |
| `CGlueForm` | nothing | `intensity` |

So a curve on a part or a glue changes nothing except for the rounding of the
draw order.

## A.1 The settings

On a `KeyformBindingSource` (normal parameters) or in an
`ExtendedInterpolationSetting` (blend parameters, one per parameter):

| field | default | meaning |
| --- | --- | --- |
| `extendedInterpolationType` / `type` | `LINEAR` | `LINEAR`, `ELLIPSE`, `SNS_CURVE`. These three are all. |
| `insertPointCount` | 1 | keys inserted per segment. The dialog offers 1..10, 15, 20 and proposes 5 when a curve is switched on. |
| `extendedInterpolationScale` | 1.0 | only used by `ELLIPSE`: degrees per unit of the parameter. The dialog has a lower limit of 0.1. |

Curved means: type other than `LINEAR`. With fewer than 3 keys (blend
parameters: the implied key 0 counts as a key) nothing is inserted.
[code]

## A.2 When it is created, rebuilt, removed

[code: extendedInterpolation.l, CModelSource.setup, exporter.x]

- *Created* when a curve setting is made for an object that has none (the
  dialog adds it to all selected objects, also when `LINEAR` is chosen). It is
  appended at the end of `_extensions`. One per object. An object without the
  extension is never curved, whatever its bindings say.
- *Enabled* (not stored): some binding of the object's own grid is curved, or
  some blend setting is curved whose parameter still has blend keys on this
  object. **If not enabled, a rebuild does nothing at all**: old content stays.
  [data: 8 extensions in `ren_t01`, none enabled, 2 of them with old content]
- *Rebuilt completely* after adding, removing, moving or changing keys and after
  a change of the settings, for every extension **when a project is opened**
  (drawables and deformers; not parts and glues) and **before every export**
  (all objects).
- *Forms only* (A.4 without a new grid) after an edit of form values. The result
  is the same as with a complete rebuild, but the inserted forms keep their
  guids.
- *Removing all keys* of a parameter sets its binding's setting back to
  `LINEAR`, 1, 1.0 first. Removing the last blend key of a parameter removes its
  setting. Setting the type back to `LINEAR` leaves the extension where it is.
- *Removed* only in the copy of the model that is exported: there the inserted
  forms are appended to `keyforms` (normal ones first, then those of blend
  shapes), the grid is replaced by the finer one, the inserted blend keys are
  appended to the blend keys, and the extension is dropped.
- *Copied* objects get an extension with its settings for blend parameters but
  without grid and forms (`extendedKeyformGridSource` null, lists empty).
  [code; data: 6 such ones]

Since the reference always recomputes, the stored content never matters to it.
**Our exporter should recompute too** instead of reading the stored grid.
[derived]

## A.3 Rebuild, step 1: the finer grid

Input: the object's own grid with bindings `B_0 .. B_m` in the order of
`keyformBindings`.

1. Clear `normalExtendedKeyforms`. Replace the content of
   `extendedKeyformGridSource` by a copy of the own grid (create it if null):
   same cells with the same `keyformGuid`s, own copies of the bindings with all
   settings.
2. For each binding in order, if it is curved, has at least 3 keys and is not
   marked illegal: for each pair of neighbouring original keys `a`, `b`, for
   `j = 1 .. count`:

   ```
   t = (f32) j / ((f32) count + 1)
   v = a + t * (b - a)                       all f32
   ```

   Add `v` as a key to the finer grid with the operation "adding a key" of
   `11-editing.md` 1.3, keys in ascending order, the new forms going to
   `normalExtendedKeyforms` instead of `keyforms`. That fixes the order of the
   forms and of `_keyOnParameterList`: per inserted key one form for each
   combination of the *other* bindings of the finer grid as it is at this
   moment (binding 0 slowest).
3. If adding a key fails (a key is within `snapEpsilon` of a neighbour,
   inclusive), mark this binding of the *own* grid as illegal, go on with the
   next binding, and at the end start again from 1. An illegal binding is
   treated as not curved. The mark is not stored; a rebuild by a command or the
   opening of a file clears it.

Note the values: the template of a new form is a form of the object itself
(1.4), so `name`, `notes`, `coordType` come from there. All other values are
overwritten in step 2 below.

Repeating parameters: nothing special. The keys are taken as they are in the
binding, the first and the last segment have one neighbour only, and the curve
is **not** closed over the ends of the range. [code]

## A.4 Rebuild, step 2: the forms

For each curved binding `B_p` with inserted keys, in the order of the bindings,
and for each combination of keys of the other bindings, where

- bindings **before** `B_p` run over *all* keys of the finer grid,
- bindings **after** `B_p` run over their *original* keys only,

take the row of cells along `B_p`: original forms `O_0 .. O_n` at the original
keys, inserted forms between them. "Original" is meant along `B_p`: for a
combination with an inserted key of an earlier binding, the `O_k` are inserted
forms that an earlier pass has finished. Inserted-by-inserted cells are so
computed in the pass of the *later* binding. Bindings that are `LINEAR` take
part as "other bindings" only. [code]

Within one row:

**a) All values, linear.** For the inserted form at `j` in segment `i`
(`t` from A.3, f32):

```
X = (0 + O_i.x * (1 - t)) + O_{i+1}.x * t           f32, for every value x
draw order: the same as float d, then trunc(d + 0.001 * sign(d))
reflectX/Y (rotation), isCorner (art path): true if true in O_i or O_{i+1}
```

In a "forms only" update the flags of the last row are never reset to false,
because the reference clears a form by subtracting it from itself. After a
complete rebuild this makes no difference. [code, derived]

**b) All points, on the curve.** For every point number `q` separately, with
`P_k` = point `q` of `O_k` (f32) and `a_k = (f32)(key_k * scale)`: the point `q`
of the inserted form becomes `curve(i, t)` of A.5 or A.6. This replaces the
result of a).

The order of the passes matters: with two curved bindings the result is the
curve of the second one through points that are already on the curve of the
first one.

## A.5 ELLIPSE

[code: extendedInterpolation.f; data, see A.9]

The keys, times `scale`, are angles in degrees. Three points at three angles
define an ellipse path `C + A cos(x) + B sin(x)`.

Weights of the three points for the angle `x`; differences are f32, the rest is
f64:

```
S(u) = sin((f64) u * PI/180)          PI/180 as f64
arc(a0, a1, a2, x):
    D  =  S(a0-a1) + S(a1-a2) + S(a2-a0)
    w0 = (S(a1-a2) + S(x -a1) + S(a2-x )) / D
    w2 = (S(a0-a1) + S(x -a0) + S(a1-x )) / D
    w1 = 1 - w0 - w2
    point = (f32)(w0 * P0 + w1 * P1 + w2 * P2)      x and y alike, f64 sum
```

`curve(i, t)` with `n + 1` original keys, segment `i` = `0 .. n-1`:

```
x = a_i + (a_{i+1} - a_i) * t                       f32
F = arc(a_i, a_{i+1}, a_{i+2}, x)     if i + 2 <= n   (looks forward)
G = arc(a_{i-1}, a_i, a_{i+1}, x)     if i >= 1       (looks back)

first segment: F        last segment: G
else:          t * F + (1 - t) * G                  f32
```

With 3 keys both segments lie on one and the same arc.

There is no guard against `D = 0` (for example keys 360 / scale apart): the
result is not finite. The editor only shows a hint when neighbouring keys are
more than 175 degrees apart or next but one keys more than 270. An
implementation should refuse to write non-finite numbers. [code, derived]

Example, `scale` 1, keys 0, 10, 30, 60, points (0,0), (100,20), (120,80),
(60,130), `t` = 0.5: segment 0 → (57.300556, 9.089389), segment 1 →
(128.22612, 49.547905), segment 2 → (103.112976, 111.87102). [our
implementation]

## A.6 SNS_CURVE

[code: extendedInterpolation.h, graphics.curve.CPointCurve, .g, .f; **not
checked with data**, no sample uses it]

A cubic spline through the points, open, no corners. Key values and `scale` do
not matter, only the points and `t`. All f32. For points `P_0 .. P_n`, `n >= 2`:

`x / d` for a vector and a number is computed as `(1/d) * x`.

```
d_k = |P_k - P_{k+1}|   for k < n,  d_n = 0
        square root in f64 of the f32 sum of squares, rounded to f32

start(k) = (T - v_{k+1}) * 0.5,  T = ((P_{k+1} - P_k) * 3) / d_k,          T = 0 if d_k = 0
end(k)   = (T - v_{k-1}) * 0.5,  T = ((P_k - P_{k-1}) * 3) / d_{k-1},      T = 0 if d_{k-1} = 0

1. first velocities
   for k = 1 .. n-1:  v_k = unit((P_{k+1} - P_k) - (P_{k-1} - P_k))     zero stays zero
   v_0 = start(0);  v_n = end(n)

2. three times:
   new_0 = start(0);  c = (0, 0)
   for k = 1 .. n-1:
       s = d_{k-1} + d_k
       if s > 0:  c = (start(k) * d_{k-1} + end(k) * d_k) / s      else c stays
       new_k = c
   All of these use the old v.  Then v_0 .. v_{n-2} = new_0 .. new_{n-2};
   v_n = end(n), which still sees the old v_{n-1};  at last v_{n-1} = new_{n-1}.

3. segment i:  p0 = P_i, p1 = P_{i+1}, m0 = v_i * d_i, m1 = v_{i+1} * d_i
   c3 =  2 p0 - 2 p1 +   m0 + m1
   c2 = -3 p0 + 3 p1 - 2 m0 - m1
   c1 = m0
   c0 = p0
   curve(i, t) = t*t*t * c3 + t*t * c2 + t * c1 + 1 * c0
```

Sums run from 0 in the order written (`p0, p1, m0, m1` and `c3 .. c0`), with a
product of 0 where a factor is missing. The loops of steps 1 and 2 go over the
inner points only.

Example, same points as above, `t` = 0.5: (54.85735, 0.1577692),
(117.51463, 48.445347), (97.83077, 109.028076). [our implementation]

## A.7 Blend parameters

[code: ExtendedKeyFormMorphTargetSet]

The settings are in `_extendedKeyformMorphTargetSet.extendedInterpolationSettings`.
Rebuild:

1. Remove settings of parameters that have no blend keys on this object. Clear
   `morphTargetExtendedKeyforms` and `_morphTargets` of the extended set.
2. For each setting that is not `LINEAR`: `K` = the values of the blend keys of
   the parameter plus 0 (the base form, `11-editing.md` 1.9), sorted. At least 3
   needed. Inserted keys between neighbours `a`, `b`, f32:

   ```
   t = (f32) j / (f32)(count + 1)
   v = a - (a - b) * t                 (not the same rounding as in A.3)
   ```
3. If two neighbours of all values, old and new, are within 0.001 (inclusive):
   the setting is illegal, nothing is inserted for this parameter. The same if a
   blend key has no form.
4. For each inserted key: a copy of the base form with a new guid, appended to
   `morphTargetExtendedKeyforms`, and an `ExtendedKeyFormMorphTarget` appended to
   `_morphTargets`.
5. One row per parameter: the original forms are the base form at 0 and the forms
   of the blend keys, sorted by key. Values as in A.4 a) and b), with
   `a_k = K_k * scale`.

The forms are absolute values like all forms of blend shapes. Blend keys are
independent of the grid: the row uses the base form only. The order of the
parameters is that of a Java hash map; it has no meaning.

If the parameter of a binding or blend key is exchanged for another one, the
setting moves along; an existing setting of the new parameter stays.

## A.8 What is stored

`CExtendedInterpolationExtension`, in this order [data; code for the order]:

| field | content |
| --- | --- |
| super `ACExtension`: `guid` | `CExtensionGuid`, random |
| super `ACExtension`: `_owner` | reference to the object |
| `extendedKeyformGridSource` | `KeyformGridSource` or null; null in a new extension until the first rebuild with a curve |
| `normalExtendedKeyforms` | `carray_list` of forms |
| `_extendedKeyformMorphTargetSet` | `ExtendedKeyFormMorphTargetSet`, always there |
| `morphTargetExtendedKeyforms` | `carray_list` of forms |

Finer grid: `keyformsOnGrid`, then `keyformBindings`. The bindings are objects
of their own with the settings of the original (`ELLIPSE`, count, scale). Their
`_gridSource` refers to the **object's own grid**, not to the finer one; the
`binding` of the cells' `KeyOnParameter`s refers to the binding of the finer
grid. [data, code]

Forms: `isAnimatedForm` and `isLocalAnimatedForm` false, `_source` the object,
new `CFormGuid`, `name` / `notes` from the template. [data]

`ExtendedKeyFormMorphTargetSet`: `_morphTargets` (`carray_list` of
`ExtendedKeyFormMorphTarget`: `keyformGuid`, `parameterGuid`, `keyValue`), then
`extendedInterpolationSettings` (`hash_map`: `CParameterGuid` →
`ExtendedInterpolationSetting`: `type`, `insertPointCount`,
`extendedInterpolationScale`). The order of the fields is that of the class
[code]. The empty map is `count="0" keyType="string"` [data]. No sample has a
filled one; other maps with objects as keys are written as `entry` elements
with `key` and `value` and without `keyType` [data], so this is the likely form
[derived].

## A.9 Verification

Data: the two filled extensions of `ren_t01`: art meshes "Upper Arm R" (keys
-30, 0, 10; 53 vertices) and "Hand R Shadow" (keys -30, 0, 15; 11 vertices),
`ELLIPSE`, count 5, scale 1. Both are old content of curves that were switched
off, and **the forms at the keys were edited afterwards** (one mesh has another
number of vertices now). A direct comparison with the forms stored now is
therefore not possible for the first and differs for the second (220 values, up
to 39.5).

What was compared instead:

- Values of the inserted keys and order of the forms: equal (20 keys).
- Draw order, opacity, colors: 200 values, difference 0 (they are constant, so
  this says little).
- The weights alone: every coordinate has 10 stored values and 3 unknown source
  values. Solved by least squares over 1280 values, the largest residual is
  3.9e-05 with coordinates up to 950 (half a step of f32 there is 3.1e-05).
- For each of the 128 coordinates there are three f32 source values that give all
  10 stored numbers **bit by bit**: 128 of 128. So weights, precision and order
  of operations are right.
- At key 0 the solved points are found among the vertices stored today (57 of 64
  within 0.001).

Later the reference itself computed curves for a project of ours
(`scripts/project-oracle.sh`): a warp deformer with 4 keys on an ellipse at scale
1.7 and 5 keys on an `SNS_CURVE`, 149 inserted forms. Our 169 forms differ by at
most 8e-5 pixels, which is the rounding of moc3 units; opacities are equal. So
the blend of two arcs, the scale, `SNS_CURVE` and two curved bindings are
confirmed. Still from code only: blend parameters, and rotation deformers.

---

# B. Handles of animation curves

Classes: `CMutableSequence` with its base `ACValueSequence`; points `CBezierPt`,
`CSeqPt` (the key), `CBezierCtrlPt` (a handle). Other sequence classes
(`CIntSequence`, `CFixedSequence`, `CXY_TNSSequence`, ...) are not covered.

Key values are f64, frames of keys are integers, handles have a frame in f32
(`posF`) and a value in f64 (`doubleValue`). `type_i` = `curveTypes[i]` belongs
to the way from key `i` to key `i+1`; the last key has a type too, which has no
effect until a key follows.

## B.0 Summary

- After every change the reference calls one function, `update`, which computes
  everything that follows from the keys.
- `update` sets **both handles of every segment that is not `BEZIER`**, with the
  same formula for `SMOOTH`, `LINEAR`, `STEP` and `INVERSE_STEP`. These types
  differ only in how the curve is read. Handles of `BEZIER` segments are kept
  (but clipped, B.3).
- So for files without `BEZIER`: change the keys and types, run `update`, done.

"Outer" handles, `prev` of the first and `next` of the last key, are never
computed. They hold old values. [code; data]

## B.1 update

[code: CMutableSequence.update]

```
1. If the frames of the keys are not strictly ascending: sort the keys by frame.
   (curveTypes are not sorted along.)
2. curves             B.2
3. range and clip     B.3
4. if the scene's movieInfo.isBezierRestricted: B.4
5. round every key value: floor(v * 10000 + 0.5) / 10000        f64
6. derived fields     B.5
```

The rounding comes after the handles. A value with more than four decimals thus
gives handles that belong to the unrounded value; the next `update` corrects
them. [code; data: 358 such handles in old files]

## B.2 Handles of segments that are not BEZIER

All f64 except the frames of the handles. Keys `(p_i, v_i)`, `i = 0 .. n-1`.
Nothing is done for `n < 2`.

```
flat_i = i is the first or last key
         or v_i == v_{i-1} or v_i == v_{i+1}
         or v_i is smaller than both or greater than both

for each key i that is "smoothed" (see below):
    L = i > 0   and type_{i-1} != BEZIER       (prev is computed)
    R = i < n-1 and type_i     != BEZIER       (next is computed)

    if L: prev.x = (f32) p_i - (f32)(p_i - p_{i-1}) / 3        f32
    if R: next.x = (f32) p_i + (f32)(p_{i+1} - p_i) / 3        f32

    if flat_i:
        if L: prev.v = v_i
        if R: next.v = v_i
    else:
        d0 = (p_i - p_{i-1}) / 3.0
        g0 = atan2((v_i - v_{i-1}) * (flat_{i-1} ? 2/3 : 1/3), d0)
        d1 = (p_{i+1} - p_i) / 3.0
        g1 = atan2((v_{i+1} - v_i) * (flat_{i+1} ? 2/3 : 1/3), d1)
        q0 = 1 - |g0| / (PI/2)
        q1 = 1 - |g1| / (PI/2)
        w0 = d0 / (1 - q0)
        w1 = d1 / (1 - q1)
        g  = (g0 * w0 + g1 * w1) / (w0 + w1)        not a number → 0
        if L: prev.v = v_i - d0 * tan(g)
        if R: next.v = v_i + d1 * tan(g)
```

2/3 and 1/3 are the nearest f64. Keep `1 - (1 - ...)` as written: for very small
slopes it becomes 0, the weight infinite, and the result 0.

In words: the tangent at a key between two slopes is the mean of the two chord
angles, weighted by length over steepness; extreme keys, ends and plateaus get
flat handles; all handles are a third of the segment long.

A handle that is computed is reset first: `isCorner` false, `pos` 0,
`isPosOptimized` false.

**Smoothed keys.**

- Normal mode: `type_i != BEZIER`, or `i > 0` and `type_{i-1} != BEZIER`. That is
  every key with a non-`BEZIER` segment on some side.
- Legacy mode (`CAnimation.isSmoothCurveLegacyMode` true; **a missing field
  means true**; new projects have false): only `type_i != BEZIER`. A key where a
  smooth segment ends and a `BEZIER` segment begins keeps its old `prev`. An
  edited key and its two neighbours are an exception: the editor marks a key
  that it moves, adds or whose type it changes (`forceFixSmoothHandle`, not
  stored), and `update` treats the marked keys and their neighbours as in normal
  mode, then clears the marks.

Without `BEZIER` segments the two modes are equal. [derived; data: files of both
modes fit the one formula]

Example, all `SMOOTH`, keys (0, 0) (10, 10) (25, 12) (40, -5), wide range: key 1
gets prev (6.666667, 8.68627417890723), next (15, 11.970588731639156); all others
are flat. [our implementation]

## B.3 Range and clip

[code: updateBezierControls and its local functions]

`lo = max(attr.rangeMin, -100000)`, `hi = min(attr.rangeMax, 100000)`; no
attribute: ±100000. For repeating parameters `rangeMin`/`rangeMax` are unlimited.

1. A key value outside of `lo..hi` is set to the limit, and both of its handles
   move by the same difference.
2. For each segment `(A, B)`, first `A.next`, then `B.prev`, whatever the type: if
   the handle is outside of the box `x in p_A..p_B`, `v in lo..hi`, it is pulled
   back along its direction:

```
K = the key, H = the handle, both as f32 pairs;  d = H - K          f32
if |d| < 0.001:  clamp x and v to the box, done
try in this order, each only if the condition holds:
    d.x >  1e-5: the side x = p_B
    d.x < -1e-5: the side x = p_A
    d.v >  1e-5: the side v = hi
    d.v < -1e-5: the side v = lo
  s = parameter of the crossing of the line K + s d with that side   f32
  take the first with 1e-4 <= s <= 1 + 1e-6:
      H = d * s + K  (f32, the value then widened to f64), clamp to the box, done
none fits: clamp to the box
```

For the side from `Q` to `Q + E`:
`s = (-Q.x*E.y + K.x*E.y + (Q.y - K.y)*E.x) * (1 / (d.y*E.x - d.x*E.y))`, f32.

So a smooth handle that goes over the maximum becomes shorter in `x` too, and the
tangent keeps its direction.

Example: range -10..10, keys (0, 0) (20, 8.5) (50, 10): next of key 1 is
(30, 10.0297412) before and (29.80558, 10.0) after the clip.

## B.4 isBezierRestricted

[code: resetAllBezierHandlersPosition; data]

A flag of the scene (`movieInfo.isBezierRestricted`; missing in version 1 of
`CMvMovieInfo`: false). When set, after the clip and **for all types including
`BEZIER`**:

```
next.x = (f32) p_i + (f32)(p_{i+1} - p_i) / 3        not for the last key
prev.x = (f32) p_i - (f32)(p_i - p_{i-1}) / 3        not for the first key
```

Values stay. In the example above the handle becomes (30, 10.0).

`setBezierHandleDefaultLength(frame, prev, next)` is a command of its own, not a
part of `update`: for the segment before and/or after a key it sets the `x` of
both handles to a third, computed in f64 and then rounded to f32
(`(p_B - p_A) / 3.0 + p_A` and `(p_A - p_B) / 3.0 + p_B`); values stay.

## B.5 The other stored fields

[code: update, ACValueSequence; data]

| field | value |
| --- | --- |
| `curMin`, `curMax` | smallest and largest key value, after the rounding of B.1. Not the extremes of the curve. Without keys: `rangeMin`/`rangeMax` (repeating: `repeatMin`/`repeatMax`), where there is no limit -100 / 100 |
| `posStart` | always 0 |
| `keyPts2` | `int-array` of the frames, or null (see below) |
| `keyMin`, `keyMax` | first and last frame; without keys 0 and 0 |
| `lastValue`, `lastPos` | cache of the last reading: value and whole frame; `NaN` and -1 when empty |
| `attr`, `baseValue` | not touched |

`keyPts2`, `lastValue`, `lastPos` are caches. A sequence that was changed and not
read since is stored with null, `NaN`, -1; one that is up to date has the array.
Both occur in the samples. The reference ignores all of it when it reads a file:
every sequence starts as "changed" and is updated at the first use. Writing null,
`NaN`, -1 after an edit is what the reference does itself. Never updated
sequences have the defaults `curMin` 4.9E-324, `curMax` 1.7976931348623157E308.

Stored per point: `anchor` (`isCorner` false, `pos`, `doubleValue`), `next`,
`prev` (each `posF`, `pos`, `doubleValue`, `isPosOptimized`). `pos` of a handle is
0 today. In files of format version 1 the frame was in the integer `pos`; such
old handles still occur with `posF` 0 (B.7).

## B.6 Changes of keys

### Low level (what the class itself does)

[code: setDoubleValueAuto_exe, removeDoubleValueAuto_exe, setCurveType]

**Value.** A value that is set is first rounded in decimal, half to even, to 3
digits, or 2 for `opacity`, part opacities, `artPathWidth` and the blend of
parameter control groups. Imports and baking can bring more digits.

**Type of a new key** if none is given: the type of the segment it falls into
(so both halves have the same type); outside of the keys the default: part
opacities `scene.defaultPartCurveType`, parameters
`scene.defaultParameterCurveType`; `LINEAR` for repeating attributes, form edit
attributes, `guideimageno`, `sceneFrameNo`; otherwise `SMOOTH`. The types of the
other keys do not change.

**Add, or set the value of an existing key:** insert the key and its type at the
sorted place, or overwrite value and type. Then both handles of this key are put
on the key (`x = p`, `v` = its value). If the key's own type is `BEZIER` and there
is a next key: `next.x` and the `prev.x` of the next key are set to a third of the
segment, f32. The same for the segment before if the previous key's type is
`BEZIER`. Values of the neighbours' handles stay. Then `update`.

**Remove:** drop the key and its type, `update`. The new segment has the type of
the key before it. If the last key goes, the type of the new last key stays.
(The code wants to turn `BEZIER` into `SMOOTH` there, but the function it calls
refuses the last key.)

**Change the type:** has no effect on the last key. Otherwise set `type_i` and
`update`. To `BEZIER`: the handles stay where the last computation left them, so
the shape does not change if it was `SMOOTH`. From `BEZIER` to anything else: both
handles of the segment are computed anew.

### In the timeline (keeps BEZIER handles sensible)

[code: timeline.Utils.d, memoryBezierHandleForEdit, restoreBezierHandleForEdit]

Every add, move or removal is wrapped:

1. *Remember* for every key: value, type and both handles relative to the key and
   divided by the length `len` (frames, at least 1e-5) of their segment, in both
   directions: `rx = (h.x - p) / len`, `ry = (h.v - v) / len`. (No neighbour:
   `len` 1.)
2. Do the change. A moved key is removed and inserted at its new frame with its
   remembered data. It replaces a key that is already there.
3. *Restore* for every key: `h.x = (f32)(p + rx * len')`, `h.v = v + ry * len'`
   with the new length `len'` of the segment; not for the two outer handles.
   (If `rx² + ry² > 2048²`, `(rx, ry)` is made a unit vector first.)
4. `update`, which overwrites all handles that are not `BEZIER`.

So a `BEZIER` handle keeps its share of the segment and its slope, for the moved
key and for its neighbours. Only `BEZIER` segments need this.

**A new key on a `BEZIER` segment** splits the curve (de Casteljau) at the curve
parameter `s` that belongs to the frame. With `x` scaled to 0..1 over the segment
and `v` absolute: control points `c0..c3`; `e = c0 + (c1-c0)s`,
`f = c1 + (c2-c1)s`, `g = c2 + (c3-c2)s`, `h = e + (f-e)s`, `k = f + (g-f)s`. Left
key's `next` = `e`, new key's `prev` = `h`, `next` = `k`, right key's `prev` = `g`.
`s` is found by the halving of `10-animation-projects.md` (at most 20 steps), but
with its tolerance 0.01 applied to the scaled `x`, so up to one percent of the
segment: the split is not exact. If the new key gets another value than the
curve, its two handles move with it.

**A new value for an existing key** by the parameter sliders: `BEZIER` handles of
this key move along (same offset to the key). There is an option that scales the
offsets instead by the change of the value difference to the neighbour (only if
that difference was more than 0.1). [code; which setting of the user interface
this is: unclear]

## B.7 Verification

All `CMutableSequence` objects with keys of the four animation projects: 1031
sequences, 4898 keys, 7734 inner handles, of them 7706 `SMOOTH`, 28 `LINEAR`. No
sequence has `BEZIER`, `STEP` or `INVERSE_STEP`.

**`ren_t01`** (written by the current version; normal mode; restricted): all 3030
handles reproduced. Frames 3030 bit-equal. Values 2984 bit-equal, the other 46
within 1.8e-15 (`tan`/`atan2` of another math library). 14 of these handles are
clipped, all right. `curMin`, `curMax`, `keyMin`, `keyMax`, `posStart` equal for
all 290 sequences, `keyPts2` equal or null.

**`simple_t01`**: 12 of 12 bit-equal.

**`hiyori_pro_t04`, `hiyori_free_t03`** (older files; legacy mode; not
restricted), 4692 handles:

| result | handles |
| --- | --- |
| value equal (≤ 1e-10) from the stored keys | 3917 |
| value equal (≤ 1e-9) from the key values before rounding, which the handles themselves give back | 358 |
| the other handle of the key was clipped, so only one number is left; a key value before rounding explains it | 7 |
| format 1: frame in the integer field, equal to the whole part of ours; value within 1e-3 | 404 |
| **not reproduced** | 6 |

The 6 (largest difference 0.39 in value, 2.1 in frames) are values outside of the
range, up to 10.39 of 10: probably written by a version that did not clip. The
same curves in `hiyori_pro_t04` are clipped, and those match.

Frames of these two files, without the 404 and the 6: 4182 bit-equal; 101 `prev`
differ in the last bit and are equal to `p_{i-1} + (p_i - p_{i-1}) * 2 / 3`, f32,
probably the formula of an older version; 4 clipped ones differ by up to 4.6e-05.

Largest difference of the reproduced values over all files: 9.5e-11.

Sequences without keys: 2206. Of them 1552 as in B.5; 385 never updated; 269 with
the largest and smallest integer as `keyMin`/`keyMax`, only in the three files of
older versions.

Not covered by data: everything about `BEZIER`, `STEP` and `INVERSE_STEP`, the
difference of legacy and normal mode, key values outside of the range, all of
B.6. These are [code] only.

---

# Open points

- [unclear] XML form of a filled `extendedInterpolationSettings` (A.8).
- [unclear] The option behind "scale instead of move" (end of B.6).
- `SNS_CURVE`, the blend of two arcs, several curved bindings and `BEZIER`
  splitting have no sample data. The classes `extendedInterpolation.f` and
  `graphics.curve.CPointCurve` have no dependencies on the program's state, so a
  headless oracle like the one for playback could settle the first two.
