# Glue, skinning, deform paths, physics data

Working notes for M6 of the edit layer. Own words; no code of the reference.

Source marks: **[code: Class.method]** read in the decompiled or disassembled
class; **[data]** seen in the sample projects; **[script]** checked by a script
over the samples, with counts; **[derived]** follows from the code by reasoning;
**[unclear]** open. Arithmetic is `f32` unless a line says double.

Not repeated here: the rules of `docs/reverse-engineering/11-editing.md` (ids,
guids, lists, copies, keys, deleting, reparenting).

Package shorts: `glue.*` = `com.live2d.cubism.doc.model.affecter.glue.*`,
`controller.*` = `com.live2d.cubism.doc.model.extension.controller.*`,
`physics.*` = `com.live2d.cubism.doc.gameData.physics.*`,
`physicsUI.*` = `com.live2d.cubism.doc.modeling.ui.viewer.physics.*`,
`physicsPreset.*` = `com.live2d.cubism.appCtrlImpl.ui.physicsPreset.*`.

---

## 4. Physics editor data

### 4.1 Stored fields

[code: physics.CPhysicsSettingsSourceSet, CPhysicsSettingsSource, CPhysicsInput,
CPhysicsOutput, CPhysicsVertex; order: data]

**`CPhysicsSettingsSourceSet`** (field `physicsSettingsSourceSet` of the model),
written by hand, in this order:

| element | type | new project | meaning |
| --- | --- | --- | --- |
| `_sourceCubismPhysics` | `carray_list` | empty | the settings ("groups"); list order is evaluation order |
| `selectedCubismPhysics` | `CPhysicsSettingsGuid` or null | null | selected group in the dialog; no effect on the result |
| `settingFPS` | `i` or null | editor preference, 60 | frames per second of the simulation; the element is missing in old files |

Gravity `(0, 1)` and wind `(0, 0)` exist in memory only. They are **not
written** to the project, so gravity and wind of an imported file are lost when
the project is saved.

On loading, every output whose type is not `SRC_TO_G_ANGLE` is changed to it,
and its `angleScale` becomes the old `translationScale.x`. (The outputs of X and
Y types are a leftover: the editor can make only angle outputs.)

**`CPhysicsSettingsSource`** (one pendulum), stored order:

| field | type | default | meaning |
| --- | --- | --- | --- |
| `name` | `s` | as typed | unique among the groups, not blank |
| `guid` | `CPhysicsSettingsGuid` | random | |
| `id` | `CPhysicsSettingId idstr=` | see 4.2 | |
| `inputs` | `carray_list` | empty | |
| `outputs` | `carray_list` | empty | |
| `vertices` | `carray_list` | one vertex, 4.2 | vertex 0 is the fixed point |
| `normalizedPositionValueMax` | `f` | 10 | |
| `normalizedPositionValueMin` | `f` | -10 | |
| `normalizedPositionDefaultValue` | `f` | 0 = middle of min and max | |
| `normalizedAngleValueMax` | `f` | 10 | |
| `normalizedAngleValueMin` | `f` | -10 | |
| `normalizedAngleDefaultValue` | `f` | 0 | |

The check mark "enabled" of a group lives only while the dialog is open; it is
not stored and not exported.

**`CPhysicsInput`**, stored order: `guid` (`CPhysicsDataGuid`, random), `source`
(`CParameterGuid` or null), `angleScale` (`f`, 0, unused), `translationScale`
(`GVector2`, 0/0, unused), `weight` (`f`, percent), `type`
(`CPhysicsSourceType v=SRC_TO_X | SRC_TO_Y | SRC_TO_G_ANGLE`), `isReverse` (`b`).

**`CPhysicsOutput`**, stored order: `guid`, `destination` (`CParameterGuid`),
`vertexIndex` (`i`, 1 = first moving vertex), `translationScale` (`GVector2`),
`angleScale` (`f`, the scale of an angle output), `weight` (`f`, percent),
`type`, `isReverse`. The scale that counts is `translationScale.x`, `.y` or
`angleScale`, by type.

**`CPhysicsVertex`**, stored order: `guid`, `position` (`GVector2`), `mobility`,
`delay`, `acceleration`, `radius` (all `f`). Nothing else of the running
simulation is stored.

**What must hold** after every change of the vertices
[code: CPhysicsSettingsSource.updatePhysicsSettings; script: 108 vertices of the
three samples with physics, largest difference 0]:

```
position[0] = (0, 0)
position[i] = position[i-1] + (0, radius[i])      radius[0] is ignored
```

### 4.2 New ones

**New group** [code: physicsUI.fw, physicsUI.dG]:

1. `id = "PhysicsSetting" + (number of groups + 1)`, made unique like other ids,
   but **only against the ids of parameters, groups, objects and brushes**, not
   against other physics settings [code: CModelSource.setupIdMap]. After
   deleting a group the reference can therefore give the same id twice. Better:
   also look at the other settings. (Export writes its own ids.)
2. Name from the text field (starts empty). The button is off while the name is
   blank or used by another group.
3. One vertex: mobility 1, delay 1, acceleration 1, radius 0, position (0, 0).
4. If an input preset is chosen (default: none): apply it. The same for a model
   preset.
5. Append, select it, refresh the positions.

**New input** [code: physicsUI.ce.a(ActionEvent, JTable)]: one for each
parameter picked in a list. `type` is `SRC_TO_G_ANGLE` if **both** the name and
the id of the parameter end in a capital `Z`, else `SRC_TO_X`. `weight` 0,
`isReverse` false, scales 0. Appended.

**New output** [code: physicsUI.cU.a(ActionEvent, JTable)]: refused while the
group has fewer than 2 vertices. For each picked parameter: `type`
`SRC_TO_G_ANGLE`, `weight` 100, `angleScale` 1, `translationScale` 0/0,
`isReverse` false, and

```
n = number of vertices;  m = greatest vertexIndex of the outputs so far, or 0
vertexIndex = n - 1 if m >= n - 1, else m + 1
```

**New vertex** [code: physicsUI.ed.a(ActionEvent, JTable)]: `radius` 10,
`mobility` 0.95, `delay` 1, `acceleration` 1. Appended; positions refreshed.
Duplicating copies the four numbers of the chosen rows and appends them.

**Deleting a vertex** only removes it and refreshes the positions. Outputs keep
their `vertexIndex`; the editor warns when one is out of range. The table shows
only vertices from index 1 on, but in the samples old groups have a vertex 0
that once was a moving one (radius 10 or 15) [data: 4 groups of
`hiyori_pro_t11`]. So radius of vertex 0 must be ignored, not asserted.

**Duplicate a group** [code: physicsUI.dJ, ViewerPhysics_GroupList.b]: copy with
new guids for the group and all its entries; parameter guids stay. The id starts
from the id of the original and is made unique against the physics settings.
Name: if free the same, else the trailing `(n)` is removed and ` (n+1)`, without
a space, is put there: `Hair` -> `Hair(2)` -> `Hair(3)` [code: physicsUI.eY.a].
Placed directly after the original, and selected.

**Separate groups** [code: physicsUI.dC.a, .b]: for chosen output parameters
either one new group for all of them, or one group for each (default name: the
name of the parameter). A new group is a duplicate, placed after the last one,
that keeps only the chosen outputs; the original loses them.

### 4.3 Limits of the editor

Limits of the input fields; files are not checked when they are opened
[code: physicsUI.ce, cU, ed, bG.l, bG.n]:

| value | min | max | decimals |
| --- | --- | --- | --- |
| position min, middle, max | -100 | 100 | 1 |
| angle min, middle, max | -180 | 180 | 1 |
| weight of inputs and outputs | 0 | 100 | whole |
| output scale | 0 | 999.999 | 3 |
| `radius` ("Pendulum length") | 0.1 | 100 | 1 |
| `mobility` ("Shaking influence") | 0.01 | 1 | 2 |
| `delay` ("Reaction time") | 0.01 | 10 | 2 |
| `acceleration` ("Convergence speed") | 0.01 | 10 | 2 |
| fps | 10 | 120 | whole |

- The three numbers of a range hold each other: min <= middle <= max.
- Values typed into a table are cut to three decimals, half down (double).
- The tooltip recommends 0.7 to 0.99 for `mobility`.
- The sum of the input weights of one type is not forced to 100.
- A parameter may be an output of several groups; the list only colors it.
- A group with no input or fewer than 2 vertices is not simulated.

**Adjust the output scale** ("Increase Output", "Decrease Output"), from the
extremes `lo`, `hi` seen while the simulation runs (before limiting, with scale,
without weight) [code: physicsUI.cU.a(Boolean, Boolean)]:

```
r = max(|lo|, |hi|) / max(|parameter min|, |parameter max|)
skip when r is 0; "increase" takes only outputs with r < 1, "decrease" r >= 1
scale = scale / r, rounded UP (away from 0) to 3 decimals
```

Ours (`fit_physics`): the same rule, without a window. The extremes come from
motions, or from a test movement in which every input swings around its middle
(0.35, 0.7 and 1.4 times per second, then three turns in 0.3 seconds) by 40 % of
the way to its ends. With the full way the scales that were set by hand in
`hiyori_free` would let their parameters go two to four times too far, with 40 %
it is 0.5 to 1.6, in the motions of the sample 0.5 to 1.3 [measured]. Only
outputs that are angles are fitted, since the runtime uses no other scales. A
pendulum that swings another one changes that one's input, so there are up to
three rounds.

**What export leaves out**
[code: CPhysicsSettingsSourceSet.createVerifiedSettingSet], in this order and
with a message each: outputs with `vertexIndex` outside `1 .. vertices-1`; inputs
and outputs whose parameter is null or gone; then groups with no input or fewer
than 2 vertices; then groups without outputs. Nothing left: no file.

### 4.4 Built-in presets

[code: physicsPreset.b, .c, .d, .CPhysicsPreset, .e; file
`res/values/physics/default_physics_preset40.xml`]

File: `<physics>` with `<preset name value="input|physics_model">`, `<group>`
and `<item name value>`. `type` 0 = X, 1 = Y, 2 = angle. For `normalize` groups
`value` 0 = position, 1 = angle. A name with `##` in front is a key of the
translated texts. A user file with the same layout **replaces** the built-in
list as soon as it exists.

**Input presets.** All have position -10 / 0 / 10 and angle -10 / 0 / 10, no
reflection.

| name | inputs (parameter, type, weight) |
| --- | --- |
| Head Input | `ParamAngleX` X 60, `ParamAngleZ` angle 60, `ParamBodyAngleX` X 40, `ParamBodyAngleZ` angle 40 |
| Body Input | `ParamBodyAngleX` X 100, `ParamBodyAngleZ` angle 100 |
| Bust Input | `PARAM_BODY_ANGLE_X` X 70, `PARAM_BODY_ANGLE_Z` X 30 |

The type X for the second input of "Bust Input" is what the file says; it looks
like a slip of the vendor.

**Pendulum presets** (vertices from index 1; `position` y is the running sum of
`radius`):

| name | mobility | delay | acceleration | radius |
| --- | --- | --- | --- | --- |
| Hair (Short) | 0.95 | 0.9 | 1.5 | 3 |
| Hair (Long) | 0.95 | 0.8 | 1.5 | 15 |
| Hair (Double Pendulum) 1 | 0.9 | 0.8 | 1.5 | 10 |
| Hair (Double Pendulum) 2 | 0.8 | 0.8 | 1.5 | 8 |
| Hair (Triple Pendulum) 1 | 0.85 | 0.9 | 1 | 10 |
| Hair (Triple Pendulum) 2 | 0.9 | 0.9 | 1 | 10 |
| Hair (Triple Pendulum) 3 | 0.9 | 0.9 | 0.8 | 8 |
| Clothes (Light) | 0.9 | 0.6 | 1.5 | 10 |
| Clothes (Heavy) | 0.95 | 0.8 | 1.5 | 10 |
| Bust (Small) | 0.8 | 0.9 | 1.5 | 3 |
| Bust (Big) | 0.9 | 0.8 | 1.5 | 5 |
| 10 divided, 1 to 10 | 0.85 | 0.85 | 1.2 | 10 |
| 20 divided, 1 to 10 | 0.85 | 0.85 | 1.2 | 10 |
| 20 divided, 11 to 20 | 0.95 | 0.85 | 1.2 | 10 |

**Applying an input preset** replaces *all* inputs and the six range values. A
parameter is looked up by the id of the file and, if there is none, by the other
spelling (`PARAM_BODY_ANGLE_X` <-> `ParamBodyAngleX`: words joined by `_`, first
letter large, rest small; `PARTS` <-> `Part`). The spelling that fits the file's
id style is tried first. Parameters that do not exist are left out and reported.

**Applying a pendulum preset** keeps vertex 0, removes all others and appends the
vertices of the preset, sorted by their `index`. Outputs are not touched.

### 4.5 Import of a physics3.json

[code: importer.CPhysicsJsonLoader, appCtrlImpl.al]

1. The version must be 3; for others the user is asked.
2. All settings of the project are replaced (after a question). There is no
   merging.
3. `settingFPS = (int) Meta.Fps`, or null without it; then the editor default 60
   is taken, but only if the import had no warnings.
4. For each entry of `PhysicsSettings`, in order:
   - id: `PhysicsSetting<k>` with k = number of settings imported so far + 1,
     made unique as in 4.2. The id of the file is **not** kept.
   - name: from `Meta.PhysicsDictionary` by the id of the file. No name: a
     warning, and the name stays empty. No id either: the entry is skipped.
   - the six range values from `Normalization` (missing: the import fails).
   - inputs: parameter by exact id; `Weight`, `Type` (`X`, `Y`, `Angle`),
     `Reflect`. Unknown parameter or type: this input is left out with a
     warning.
   - outputs: the same with `VertexIndex`, `Weight`, `Scale`. The scale goes to
     `translationScale.x`, `.y` or `angleScale` by type; other scales are 0.
   - vertices: `Mobility`, `Delay`, `Acceleration`, `Radius`. `Position` is read
     and then overwritten by the rule in 4.1.
   - an entry without vertices makes the whole import fail.
5. The first setting is selected. The project gets copies that keep their guids
   (default copy mode, "backup"); the guids themselves are fresh from the import.
6. `Target` of sources and destinations is not looked at. Gravity and wind are
   taken with y negated, but see 4.1: they are not saved.

Outputs of type X or Y survive until the project is saved and opened again; then
they become angle outputs (4.1). An importer that writes projects should warn
about them.

---

## 1. Glue

### 1.1 Stored fields

[code: glue.CGlueSource, CGlueForm, ACAffecterSource; order: data]

`CGlueSource`, stored order after the base class `ACAffecterSource` (which holds
`ACParameterControllableSource`, `guid` = `CAffecterGuid`, `id` = `CAffecterId`,
`targetDeformerGuid` = always the ROOT deformer guid, `editVersion` = a counter
of changes, any number):

| field | type | meaning |
| --- | --- | --- |
| `weights` | `float-array` | two per pair: A, B |
| `keyforms` | `carray_list` of `CGlueForm` | one form without parameters |
| `targetArtMeshA_guid` | `CDrawableGuid` | |
| `targetArtMeshB_guid` | `CDrawableGuid` | |
| `bindVertexUids` | `long-array` | two per pair: uid of a point of mesh A, of mesh B |
| `tabPosOnCanvas` | `GVector2` | place of the label on the canvas; no effect |

The uids are the numbers in `pointUid` of the `GEditableMesh2` in the
`CEditableMeshExtension` of the mesh, **not** indices of the vertex arrays. Index
of a vertex = position of its uid in `pointUid`.

`CGlueForm` has only `intensity` (0..1, default 1) after `ACAffecterForm` >
`ACForm` (guid, notes, no coordType values of interest).

**Meaning of the weights.** A weight says how far a vertex goes *to the other*
one: at strength s, `a += (b - a) * wa * s`, `b += (a - b) * wb * s`. The editor
shows the opposite to the user: "weight A" is strong where the stored `wa` is
**small** (the color map paints vertex A in its own color at 0 and in the color
of B at 1). `wa + wb = 1` puts both on the same point; less leaves a gap. In the
samples the sum is 1 for all pairs [script: 471 pairs, |sum - 1| < 1e-5]; new
pairs have 0.5 / 0.5.

### 1.2 Bind (GLUE_BIND)

[code: glue.z, glue.H, glue.I; appCtrlImpl.ar]

There are two situations. Vertices are **never added** to a mesh.

**A. In mesh editing** (the usual one). Exactly two meshes must have selected
points, at least one each. "First" and "second" mesh are in the order of the
selection.

Choose the pairs, on the canvas positions of the points:

```
if one mesh has exactly 1 selected point:         # any distance
    pairs = [(first selected point of mesh 1, first selected point of mesh 2)]
else:
    limit = 40 / zoom                             # 40 screen pixels; squared below
    candidates = all (p, q) with |p - q|^2 < limit^2
    sort candidates by |p - q|^2                  # stable: p slowest, q fastest
    walk through them; take (p, q) if neither p nor q was taken before
```

So every vertex is in one pair at most, nearest first. In the first case only
one pair is made, even when the other mesh has many points selected; it is the
first in the selection, not the nearest.
[script: running this rule over the bound vertices of each glue gives the stored
partner for 471 of 471 pairs in 41 glues, limit 40 px]

For each pair, in this order:

1. Find the glue between the two meshes, in either order of A and B (first one in
   the list of objects). If it already has this pair: skip. None: create it (1.3).
2. Append the pair with weights 0.5 / 0.5. If the found glue has the meshes the
   other way round, uids and weights are swapped to fit it.
3. **Both points move to their middle.** m = (p + q) / 2 on the canvas, then
   translated back into the coordinates of each mesh and set in both
   `GEditableMesh2`. In a model whose meshes are not deformed at the moment, that
   is simply the middle in canvas pixels.

When mesh editing ends, the changed points go through the normal mesh update (all
forms, uvs, extensions; see mesh editing). A headless version has to do the same
after step 3.

**B. Outside mesh editing.** Exactly one selected vertex on each of exactly two
meshes. Same steps 1 and 2 with this pair, but **no vertex moves**; the gap is
closed only when the glue is evaluated.

For a headless `glue.bind(mesh1, mesh2, [vertices1], [vertices2], limit = 40)`:
measure on the evaluated canvas positions at the current parameter values (or on
the points of the editable meshes when all is at rest), zoom 1.

### 1.3 A new glue

[code: glue.z.a(CModelSource, CArtMeshSource, CArtMeshSource, GVector2, CPartSource, Int, GroupUndo)]

- mesh A = first, B = second.
- name: `Glue__<name of A>__<name of B>` (the id where a name is missing).
- id: `Glue__<id of A>__<id of B>`, each id cut to its first 20 characters, then
  made unique. [data: ids of `ren_t01`]
- parent: the part of mesh A. Place in its children: the index of mesh A, so the
  glue stands directly before A. [data: glue 0 before A 1]
- `targetDeformerGuid` ROOT, visible, not locked, new `CAffecterGuid`.
- one `CGlueForm`, intensity 1, in a grid with one cell and no bindings.
- `tabPosOnCanvas`: x = -100 if the middle of the first pair is in the left half
  of the canvas (`x <= width / 2`), else the canvas width; y = y of that middle.
  [data: -100, 2976, 5200 in the samples]

### 1.4 Unbind (GLUE_UNBIND)

[code: glue.z with the "remove" flag, glue.I.a]

Same selection, same choice of pairs as in 1.2 (nearest first, 40 pixels). Of the
chosen pairs, those that exist in the glue are removed: two entries from
`bindVertexUids` and two from `weights`. Points do not move back, other pairs keep
their order. No glue between the meshes: nothing happens.

A glue without pairs is deleted **when mesh editing ends** (all glues of the edited
meshes are looked at). Outside mesh editing an empty glue stays. Headless: delete it
at once. [code: appCtrlImpl.ar]

A consequence of the rule: when more points are selected than are bound, a chosen
pair can be one that is not in the glue, and the real pair stays. A headless
"unbind" should rather take pairs or vertices directly.

### 1.5 Enable (GLUE_CHANGE_ENABLE)

Only the *view*: the strength with which the canvas shows all glues goes to 0 or
back to 1 within 0.3 s. Nothing is stored. Per glue there is only `isVisible`,
the strength in the forms, and deleting. [code: appCtrlImpl.ar]

### 1.6 Weight brushes

[code: view.context.action.y, y.b; view.context.action.l.a; setting GlueSetting]

Settings: level 0.01..1 (default 1), size = diameter 0.1..10000 px (100), hardness
0..1 (0.3), rotation -180..180 (0), shape circle (default), square or line, "size by pen
pressure".

The brush works at every mouse event (press, each move, release), so it adds up
while it rests on a place only if the mouse moves. For all selected glues and all
their pairs, on the evaluated canvas positions of the two vertices:

```
c   = position of the brush;  v = vertex
d'  = rotate(v - c, -rotation), x mirrored if the view is mirrored
dist: circle |d'|;  square max(|d'.x|, |d'.y|);  line |d'.y|
k   = 0.2 * pressure                              # pressure 1 with a mouse
r   = size / 2   (times k when "size by pressure")
f   = 1 if hardness == 1 else clamp((1 - dist/r) / (1 - hardness), 0, 1)
amount(v) = k * level * f                         # at most 0.2 per event
```

| tool | plain | with Shift |
| --- | --- | --- |
| A | `wa -= amount(a)` | `wa += amount(a)` |
| B | `wb -= amount(b)` | `wb += amount(b)` |
| AB ("Glue Weight A : B") | `wa -=`, `wb +=` | `wa +=`, `wb -=` |
| BA (not in the panel any more) | `wa +=`, `wb -=` | `wa -=`, `wb +=` |

Each result is limited to 0..1. (`wa` smaller = "A is stronger", see 1.1.) Tool A
does not look at b and tool B not at a. For AB and BA: when `a` is outside the
brush, `b` is not changed either; when only `b` is outside, `a` is changed alone.

**Closer** ("Re-merge Glue Vertices"): only when *both* vertices are inside the
brush, with `s = max(amount(a), amount(b))`:

```
plain:  t = wa + wb;  ta = wa / t, tb = wb / t    (0.5 and 0.5 if t < 1e-6)
        wa moves towards ta by at most s;  wb towards tb by at most s
Shift:  wa = max(0, wa - s);  wb = max(0, wb - s)
```

So "closer" restores the sum 1 and keeps the ratio; with Shift it loosens.

A headless tool should offer: set weights per pair; set the ratio (`wb = 1 - wa`);
normalize the sum; a ramp along the seam. Brush steps are only needed to mimic the
hand.

### 1.7 What has to fit together

- `bindVertexUids.length == weights.length`, even. When a project is opened the longer one
  is cut. [code: CGlueSource.verify; script: 41 of 41 glues]
- Both meshes exist, are art meshes and have a `CEditableMeshExtension`.
- A pair whose uid no longer exists is skipped at evaluation. **Nothing cleans up
  pairs when points are deleted**: only bind, unbind and skinning write these
  lists. An edit layer should remove such pairs with the points.
  [code: scan of all callers; script: 0 missing uids in 471 pairs]
- Operations that renumber points (automatic mesh, some merges) break glues; the
  editor refuses them for glued meshes.
- One glue per pair of meshes; bind looks for either order. Not enforced on
  loading.
- In the samples no vertex occurs twice in one glue. [script: 41 glues]

---

## 3. Deform paths

A deform path is a curve with control points on one art mesh. It has **no effect on
evaluation or export**: it is a tool. Moving a control point changes the vertices in the
form that is being edited, like moving the vertices by hand. The stored bindings are a cache.

### 3.1 Stored fields

[code: controller.*, PointInTriangle, MeshPointRef; order and values: data, 72 paths]

`CControllerExtension`, one in `_extensions` of the art mesh per path level; order:

| field | type | default | meaning |
| --- | --- | --- | --- |
| base `ACExtension` | `guid` `CExtensionGuid`, `_owner` | | |
| `editLevel` | i | 0 | mesh editing level that shows the path. Paths can only be made in levels 2 and 3. 0 = shown in every level |
| `maxBindCount` | i | 3 | number of effectors per vertex (3.4) |
| `bindMethod` | enum `BindMethod` | `LINE_AND_DIRECTION` | also `DISTANCE_SIMPLE`, `DISTANCE_AND_DIRECTION`, `LINE_SIMPLE`; no UI changes it |
| `controlPoints` | `carray_list` of `CControllerPoint` | | all points, with and without curve |
| `controlCurves` | `carray_list` of `CControllerCurve` | | |
| `targetPoints` | `carray_list` of `TargetPoint` | | the bindings: a cache |
| `subArtMeshGuids` | `array_list` of `CDrawableGuid` | empty | further meshes moved by the path |

(`mainArtMeshGuid` is marked as stored but is computed: the guid of the owner; see one
sample for its place.) At most one path per level is used: the first extension with the level.

`CControllerPoint`:

| field | default | meaning |
| --- | --- | --- |
| `assignedCurve` | null | its curve; at most one |
| `isCorner` | false | the curve has a corner here |
| `coordType` | canvas type | |
| `pointInTriangle` | | the real position: `PointInTriangle` |
| `pointOnCanvasForRecovery` | | canvas position when it was set; used only when the triangle is lost |
| `totalEffectToPointInTriangle` | -1 | how much the point moves its own triangle (3.4) |
| `_owner` | | the extension |
| `ctrlPtId` | new | `CControllerPointGuid` |
| `posOnLocalOfDefaultKeyform` | | despite its name: position **on the canvas at the last binding** |

`PointInTriangle`: `ptIndex1, weight1, ptIndex2, weight2, ptIndex3, weight3`; vertex
*indices* (not uids) and barycentric weights. Position = `sum(weight_k * vertex_k)`, on the
evaluated canvas positions of the owner mesh. So a path follows its mesh in every pose.

`CControllerCurve`: `lineWidth` f 200 (1..10000), `lineHardnessPercent` f 50 (0..100),
`isOpen` true, `_curvePoints` (references to the points, in curve order), `curveId`
`CControllerCurveGuid`.

`TargetPoint`: `_point` = `MeshPointRef`, `effects` = `carray_list` of `Effect`.
`Effect`: `effectorPt` (`PointOnCurve` or a reference to a `CControllerPoint`), `weight`.
`PointOnCurve`: `curveId`, `totalT`, `distance`, `_posOnLocal` (canvas).
`MeshPointRef`: `pointUid` (l), `coordType`, `keyForm` (the **default form** of the mesh),
`positions` (the same array object as in that form), `step` 0, `_artMeshSource`, `_index`,
`artMeshGuid`.

With every path goes a **`CTopologyObserverExtension`** (`observers` = list of paths) on the
owner mesh and on every sub mesh; made when missing, placed before the path.

### 3.2 The curve

[code: graphics.curve.CPointCurve, .g, .f; script]

Parameter `t` from 0 to `m`; `m = n - 1` (open) or `n` (closed), `n` = number of points.
`floor(t)` is the segment, the rest the local parameter. All f32.

- **Open, no corners:** exactly the spline "SNS_CURVE" of 13-curves.md A.6.
- **Open, corners:** the point list is cut at each inner corner point (only when `n > 2`);
  every piece is a separate spline of that kind. Two points give a straight line.
- **Closed, with corners:** start at the first corner, go around once back to it, cut at each
  corner: separate open splines.
- **Closed, no corners:** a ring. Same formulas for `d`, `start(k)`, `end(k)` with indices
  modulo n, and

```
v_k = unit((P[k+1] - P[k]) - (P[k-1] - P[k]))      for all k
three times:
    for k = 0 .. n-1:
        c = (end(k) * d[k] + start(k) * d[k-1]) / (d[k-1] + d[k])
        k == 0: keep c as `first`;  k >= 2: v[k-1] = the previous c
    v[0] = first;  v[n-1] = the last c             # so v is partly new already
segments as in A.6
```

Direction at t: `unit(C(t + 0.05) - C(t))` if `t + 0.05 < n - 1`, else
`unit(C(t) - C(t - 0.05))` (also for closed curves).

Nearest point to q: test `t = k / 8` for `k = 0 .. 8m`; take the first smallest distance;
then from `max(0, t - 1/8)` in steps of `1/24` while `< min(m, t + 1/8)`; keep the best. No
further refinement: `t` is a multiple of 1/24.

[script: `ren_t01`, 2637 stored points on 61 curves: `C(totalT)` equals `_posOnLocal`
**exactly**, largest difference 0 (1749 on open, 888 on ring curves). `hiyori_pro_t11` was written by an
older version with a slightly different curve: up to 0.06 px, up to 2 px on its one closed
curve with corners. So corners are read in code only.]

### 3.3 Making and changing a path

[code: controller.r, .I, .K; tool settings ToolGroup_Controller]

Tools: add point, select, corner, delete point, cut line. "Auto line" is on by default.

**Add a point** at q on the selected mesh (all other selected meshes are added to
`subArtMeshGuids`):

1. No path on this level: new `CControllerExtension` with `editLevel` = current level,
   `maxBindCount` = 3, added to the mesh.
2. A control point nearer to q than twice the pick range: that one is used,
   nothing is added.
3. Else, a curve nearer to q than the pick range: new point **at the nearest point of the
   curve**, inserted in the curve at index `ceil(t)`.
4. Else a new free point at q.
5. If exactly one point of this path was selected before, "auto line" is on, and both it and
   the new point are free or ends of their curves: join them (below). The new point is a corner
   if a key modifier is held or the earlier point is one.
6. Bind again (3.4). The new point is the selected one, so clicks make a chain.

Place of a new point: the first triangle (in index order) that contains q; else the triangle
with the smallest `|w1| + |w2| + |w3|` (weights outside 0..1: points may be outside the mesh).

**Join** p (on a curve) and q: q free: q goes to the end of the curve where p is. Same curve,
other end, more than 2 points: the curve becomes closed. Other curve, at its end: that curve's
points go over in the right order, and it is deleted. Neither has a curve: new curve [p, q] with
the defaults.

**Delete a point:** remove it from its curve; a curve left with one point is deleted
(the point stays, free); a closed curve left with 2 points becomes open. No points left: the
extension is removed. **Cut** segment i: first or last segment: the end point leaves the curve;
inner: two curves (with new default width and hardness); closed: becomes open, starting
after the cut. Curves with less than 2 points are deleted. After each change bind again.

**Move a point without changing the mesh** (select tool of the path): new canvas position ->
new triangle and weights, bind again.

### 3.4 Binding

[code: controller.C; stored values checked by script]

Done when a path is changed, after the mesh topology changes, after undo, and before the
first use when marked as dirty. It uses the **evaluated canvas positions at that moment**. So
the result depends on the pose. For a headless version: bind right before every use at the
current pose; do not trust stored bindings.

`targetPoints` = all vertices of the owner, then of each sub mesh. For each vertex v:

```
LINE_*:      cand = free control points (without curve), dist = |v - point|
                  + for every curve its nearest point to v (3.2)
             sort by dist, keep the first 2 * maxBindCount
DISTANCE_*:  cand = all control points, keep the first maxBindCount
if dist[0] < 1e-6: only this one, weight 1
else:
    weight_i = (1/dist_i) / sum(1/dist)
    *_AND_DIRECTION and weight_0 < 1 - 1e-6:
        for i >= 1:  f_i = product over j < i of clamp(angle(e_i - v, e_j - v) / 90 deg, 0, 1)
        weight_i *= f_i  (f_0 = 1), then divide by the new sum
    LINE_*: effects with weight < 0.001 are dropped (no new normalization)
```

Meaning of the direction factor: an effector that lies behind a nearer one, seen from the
vertex, is shaded. With one curve and no free points, as in all samples, every vertex has exactly
**one** effect with weight 1.

DISTANCE uses `keyform` positions of the vertex reference against the canvas positions of
the points; only sound when both are equal. Not used by the editor's own paths.

`totalEffectToPointInTriangle` of a control point = sum over the three vertices of its
triangle of the weight with which this point acts on them. For a `PointOnCurve` at
`t`, the share of point `floor(t)` is `1 - frac`, of the next one `frac`. On the last
stretch of a closed curve the last point gets all of it: the reference does not go on to
the first one [script: 283 control points of `ren_t01`].

[script: the nearest-point rule against stored `totalT` and `distance`, for the vertices
that are in the same pose as at binding: 949 vertices, `t` equal for all but 3, which are one step of 1/24
off (ties); `distance` within 0.01 in `ren_t01`]

### 3.5 Moving a control point

[code: CEAct_Controller_ModifyTarget.b (bytecode), CControllerExtension.Effect, controller.y]

At the press, remember for all targets their canvas positions `v0` and for all curves the
points `P0`. With the drag vector D (canvas, since the press), the new points are `P1 = P0`,
for the dragged point `+ D`. For every target vertex and each of its effects:

```
effect on the dragged free point:   dst = v0 + D        (other free points: nothing)
effect on a curve, parameter t:
    a = C0(t), u = dir0(t), n = (-u.y, u.x)
    b = C1(t), u' = dir1(t), n' = (-u'.y, u'.x)
    v0 = a + x*u + y*n                                   # solve for x and y
    turned = b + x*u' + y*n'
    shifted = v0 + (b - a)
    k = clamp((|v0 - a| - W*h) / (W - W*h), 0, 1)        # W = lineWidth, h = hardness / 100
    dst = turned * (1 - k) + shifted * k
current = current * (1 - weight) + dst * weight           # in local coordinates of the form
```

So near the path (within `W * h`) the mesh turns with the curve; beyond `W` it is only
shifted. The width does **not** end the influence: every vertex always follows. (If W*h = W
the division has a zero denominator: treat k as 0 up to W and 1 beyond.)

- The result is written into the form that is editable at the current parameter values, after
  the transformation into the coordinates of the parent deformer (inverse of the warp or rotation).
  Meshes without a form at the exact key values, and locked or hidden ones, are skipped.
  Curved interpolation is rebuilt afterwards.
- With one effect of weight 1: `current = dst`. With several effects the editor applies the last
  line one after the other, and again at each mouse event without going back to `v0`; the result
  depends on the order and the number of events. For a headless version use
  `v0 + sum(weight_i * (dst_i - v0))`.
- Several selected points moved together (bounding box) use the same formulas with several
  changed `P1`.
- After the drag control points are where their triangle is; that is close to, not exactly at, the
  dragged place. Exception: points with
  `totalEffectToPointInTriangle < 0.5` (outside the mesh or badly supported) keep their own canvas
  position: they are put exactly at the target and get a new triangle at the end.
- The bindings are not computed again after a drag.

A useful headless operation: `path.move(path, {point: D, ...})` at the current pose; plus
create, delete, set corner, set width and hardness.

**In this project** (`Editor::bend`, operation `bend`): the new line is given by its points
(`to`), or by the angle that its end turns (`by`). Then the pieces of the line keep their
lengths; the last one turns by the whole angle, the first one not at all, those between by
their share of the length, counted from `from` on. Warp deformers bend the same way as
meshes. Several of them around one mesh, each with its own parameter and a later `from`,
move a tail without cutting it; a chain of rotation deformers (2) tears what is wide.

### 3.6 What has to stay consistent

- When vertices change: before the change keep the canvas positions of the control points, after it
  find triangles again and bind. [code: CControllerPoint.lockPositions / unlockPositions]
- The editor checks on load: points without a usable triangle are removed; every curve has at
  least one point, all its points are in `controlPoints`; `assignedCurve` agrees with the
  list. Otherwise it fails. [code: CControllerExtension.verify_exe]
- Copy with new guids: the extension is copied with points, curves (point and curve guids stay),
  and is marked for binding.
- A deleted mesh is taken out of `subArtMeshGuids`.

---

## 2. Skinning

### 2.1 The commands

| command | needs | does |
| --- | --- | --- |
| `GLUE_SKINNING` | at least 1 art mesh and at least 2 rotation deformers selected | 2.3 for every selected mesh with this chain |
| `DEFORM_PATH_SKINNING` | exactly 1 art mesh whose path (current edit level) has exactly 1 curve | 2.2, then 2.3 with the new chain |
| `MULTI_GLUE_SKINNING` | | a name only; no code runs for it |
| (add parameters) | rotation deformers | the parameter step of 2.2 alone; asks for the angle, default 30 |

[code: glue.a.b, glue.deformPathSkinning.c, param.ParameterUtils2, CEAppCtrl]

There is **no dialog with choices**: all numbers below are constants. (A second way to weight,
glue.a.j, exists behind an option that is never set.) Afterwards a hint about the
new parameters is shown.

Everything works on evaluated canvas positions at the current parameter values; run it at the default
pose.

### 2.2 From a deform path to rotation deformers

[code: deformPathSkinning.b, .c, .e, ParameterUtils2; names, chain and parameters: data
`hiyori_pro_t11`, 4 meshes with 7 deformers each]

1. Curve: the canvas positions of the path's points (from their triangles) in **reversed** order,
   corners kept, curve of 3.2. So the *last* point of the path is the root of the chain, the
   first one the tip.
2. n points give `N = 2n - 1` deformers: one at each point (`t = 0, 1, .., n-1`) and one half way
   (`t = 0.5, 1.5, ..`), in the order of t. `O_i = C(i / 2)`.
3. A new part `<mesh name>(<word for "Rotation">)`, id `Part` (made unique), draw order 500, directly
   after the mesh in its part.
4. The deformers, i = 0 .. N-1:
   - name `<word for "Rotation"><i>_<mesh name>`, id `Rotation_<i+1>_<mesh id>` (unique);
   - in the new part. Each is inserted at index 0, which gives reversed order; the
     sample has them ascending. The order has no effect.
   - scale 1, one form at first, origin `O_i`;
   - canvas angle `a_i` = signed angle from up `(0, -1)` to `O_{i+1} - O_i`, in degrees, clockwise
     positive (y down): `deg(atan2(d.y, d.x) - atan2(-1, 0))`, wrapped to -180..180. For the last one:
     direction `C(n-1) - C(n-1-0.01)`;
   - `handleLengthOnCanvas = |O_{i+1} - O_i|`, the last one copies the one before;
     `circleRadiusOnCanvas` = half of it.
5. Chain: parent of i is i-1, parent of 0 is the parent deformer of the mesh. Parents are set from the end to the
   front with the normal "change the parent, keep the look" (11-editing), which turns origins and
   angles into the coordinates of the parent.
6. For each: `baseAngle` = the angle of its form after step 5, then the angle of the form = 0.
   So all angles are 0 at rest. For i >= 1 `baseAngle` = `a_i - a_{i-1}` (modulo 360).
7. The first deformer gets a `CCurveForRotationDeformerExtension` with `curveElements`:
   one `CurveElement` per deformer: `deformerGuid`, `t_onCurve` (= i / 2), `isCtrlPt` (true for
   whole t).
8. Parameters: a new parameter group with the name of the mesh, id `ParamGroup` (unique), at the end of
   the root group. For each deformer (sorted by depth, k = 0..): parameter id `Param_Angle_<deformer
   id>`, name `[k]<mesh name>`, -45 .. 45, default 0, description "Automatically generated
   parameters". The deformer gets keys -45, 0, 45 for it, and the forms have
   **`angle = angle now - value`**: value 45 turns by -45 degrees. [script: 84 of 84 forms]

[script, against `hiyori_pro_t11`: handle lengths differ by at most 0.02 on three
chains and 1.3 on one; `baseAngle` by at most 0.054 degrees (24 values). The rest is the older curve
version of that file, see 3.2]

### 2.3 Splitting a mesh along a chain

Input: mesh M, deformers D_0 .. D_{N-1}: the selected rotation deformers sorted by the number of
their ancestors (stable). [code: glue.a.b]

**a. Weights.** [code: glue.a.k]

```
curve S through the canvas origins of D_0 .. D_{N-1} and the end of the handle of D_{N-1}
    (origin + unit direction * handleLengthOnCanvas): N + 1 points, open, no corners (3.2)
for each vertex v:  t = nearest parameter of S to v (rule of 3.2);  i = floor(t);  f = t - i
    i == N:                w[N-1] = 1
    f < 0.5 and i == 0:    w[0] = 1
    f < 0.5:               w[i-1] = 0.5 - f;   w[i] = 0.5 + f
    f >= 0.5 and i == N-1: w[N-1] = 1
    f >= 0.5:              w[i] = 1.5 - f;     w[i+1] = f - 0.5
```

All other weights are 0. So a vertex level with the joint D_i has half of i-1 and half of i; in
the middle between two joints it belongs to one deformer.

**b. Parts of the mesh.** A new part `<mesh name>(Skinning)`, id `<mesh id>_Skinning` (unique), draw order =
that of M's default form, directly after M (so before the rotation part). In it, for i = 0 .. N-1, a
full copy of M: new guids, next free id, name `<mesh name>[i]`, without `CControllerExtension`,
`CEditableMeshExtension.isLocked = true`. All keys and forms of M are copied. Its parent deformer becomes D_i,
with the look kept in every form. **The point uids stay the same in all copies.**

**c. Triangles.** Each triangle goes to **one** copy: the deformer with the largest
`w[p1] + w[p2] + w[p3]`; ties: smallest index.

**d. Glues.** For i = 0 .. N-2 one glue, A = copy i, B = copy i+1: name `Glue_<i>_<i+1>`, id
`Glue_<i>_<i+1>_` (unique), intensity 1, no parameters, tab position as in 1.3 with the middle of both origins.
Pairs, in the order of the vertices of M (same vertex in both copies, uid = uid):

```
a = w[v][i], b = w[v][i+1]
if a + b > 0.5 and a > 0.001 and b > 0.001:
    weight of A = b / (a + b);   weight of B = a / (a + b)
```

The place of the glues: inserted from index (index of M in its part) + 2, counted in the *new* part; an
index beyond the end appends. This looks like an oversight; append them after the copies.

**e. Points.** In copy i the points that have `w[v][i] < 1e-6` **and** belong to no triangle of copy i are
deleted from the editable mesh, and the normal mesh update runs (uvs, forms). Then
`indices` = only the triangles from c. So a copy keeps vertices without triangles where it only takes part in a
glue: they carry the pull to the neighbor. Pairs of deleted points do not arise, because a pair needs
`w > 0.001` on both sides.

**f.** M becomes invisible (`isVisible` false) and stays, with its path. Masks, atlas and physics are not touched.

**g. Check.** Every edge that two copies share must have both ends bound in the glue between them. If not (a long triangle
spans three deformers), the user is told that a part could not be bound, with the advice to
divide the mesh further or to increase the distance between control points. The result is kept.

[script, `hiyori_pro_t11`, 4 meshes split into 28, 24 glues, from the stored path only:

- glue weights: 442 values, largest difference 5e-7; the set of pairs is the same;
- triangles: 320 of 320 in the right copy, none missing or double;
- points: 467 of 467, no extra ones]

This is a complete test case for an implementation: input = the hidden mesh and its path, output = the parts
next to it.

### 2.4 Why it bends smoothly

At a joint the two copies turn with different deformers. Vertex v is at `x_i` in copy i and at `x_{i+1}` in copy
i+1; the glue puts both at `(a x_i + b x_{i+1}) / (a + b)`: the usual linear blend skinning with two
bones per vertex. For a headless "skin" command this formula can also serve as a check.
