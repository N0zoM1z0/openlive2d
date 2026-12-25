# How the reference edits a modeling project

Working notes for the edit layer. Own words; no code of the reference.

How to read the source marks:

- **[code: Class.method]** was read in the decompiled or disassembled class.
- **[data]** was seen in the four sample projects (`simple_t01`,
  `hiyori_free_t08`, `hiyori_pro_t11`, `ren_t01`).
- **[derived]** follows from the code by reasoning, not by a test.

Class names are the ones in the project XML. Obfuscated helper classes are
given by their package path. "Object" means anything keyed: `CArtMeshSource`,
`CArtPathSource`, `CWarpDeformerSource`, `CRotationDeformerSource`,
`CPartSource`, `CGlueSource`, `CAliasSource`. All arithmetic is single
precision (`f32`) unless a line says double.

Contents: 0 shared rules, 1 keys, 2 parameters and groups, 3 objects,
4 new deformers, 5 form values, 6 open points.

---

## 0. Shared rules

### 0.1 Lists

`carray_list.add(index, x)`: index -1, or an index greater than the size,
appends; otherwise inserts. [code: CArrayList.addOrInsertAt]

"All objects" always means this order: drawables, deformers, affecters
(glues), parts, aliases, each in the order of its `_sources` list.
[code: CModelSource.getAllObjects]

### 0.2 New identifiers

[code: com.live2d.core.id.a, com.live2d.core.id.b, com.live2d.core.id.c,
com.live2d.util.b.b, com.live2d.util.b.c, ModelHandler.c, CModelSource.setupIdMap]

One namespace for the whole model: ids of parameters, parameter groups, all
objects and line art brushes together. A new id is made from a wanted id:

1. If the wanted id is valid and unused, take it as it is.
2. Otherwise split the trailing decimal digits off. No digits: start with `2`.
   Digits: start with these same digits.
3. While `prefix + digits` is in use, add one to the digits as a decimal
   string: leading zeros and width stay (`09` -> `10`, `99` -> `100`).
4. If the result is not valid, try `id`, `id0`, `id1`, ...

Valid: matches `^[0-9a-zA-Z_@]+$`, does not start with a digit, shorter than 64
characters. (`@` is refused in some callers.) A user-typed id must also be
different from all others in the namespace.

Wanted ids by kind: `Param`, `ParamGroup`, `Part`, `ArtMesh`, `ArtPath`,
`Warp`, `Rotation`. So the first one has no number, the second one is `...2`.
[code: com.live2d.cubism.h constants; data: `Warp`, `Warp2`, `Part`, `Part2`]

### 0.3 New guids and copies

[code: ICopyable, com.live2d.core.a]

There are two ways to copy an object:

- *keep mode*: guids and ids stay. Used for undo and for overwriting a form
  with a changed one.
- *new mode*: every guid and id is replaced; references between the copied
  objects are redirected to the copies in a second pass; references to things
  that were not copied stay as they are. Used by copy/paste and duplicate.

The guids of the roots (`CPartGuid` root, `CDeformerGuid` ROOT
`71fae776-e218-4aee-873e-78e8ac0cb48a`, `CParameterGroupGuid` root) are never
replaced.

New guids are random UUIDs. The `note` attribute is a debug string. For forms
the reference writes `Key [ <notes> ]` or, for rotations,
`deg:.. ,scale:.. ,[x,y]`; `(no debug info)` also occurs. It has no meaning.
[data]

### 0.4 Older project files

Class versions in the samples differ (for example `CParameterGroup` has
`visibilityColorRed...` before version 4 and `labelColor` from version 4).
[data; code: CParameterGroup.deserialize]. The reference always writes the
newest layout. An edit layer that keeps the rest byte for byte has to create
new objects in the layout of the file: clone the field set of a sibling.

---

## 1. Keys

### 1.1 Data

Every object has in its base class (`ACParameterControllableSource`):

- `keyformGridSource`: `KeyformGridSource` with `keyformsOnGrid` (array_list of
  `KeyformOnGrid`) and `keyformBindings` (array_list of `KeyformBindingSource`).
- `keyformMorphTargetSet`: blend shapes (1.9).
- `_extensions`: may hold `CExtendedInterpolationExtension` (1.10).

The forms are in `keyforms` of the concrete class. Forms of blend shapes are in
the same list.

`KeyformBindingSource` fields and defaults [code; data]:

| field | default |
| --- | --- |
| `_gridSource` | reference to the grid |
| `parameterGuid` | |
| `keys` | array_list of `f`, ascending |
| `interpolationType` | `LINEAR` |
| `extendedInterpolationType` | `LINEAR` |
| `insertPointCount` | `1` |
| `extendedInterpolationScale` | `1.0` |
| `description` | empty string (old files: the parameter id) |

`KeyformOnGrid`: `accessKey` (`KeyformGridAccessKey` with
`_keyOnParameterList`, a list of `KeyOnParameter { binding, keyIndex }`) and
`keyformGuid`.

Rank of a cell [code: KeyformGridAccessKey.b]: sum of `keyIndex * stride`; the
stride of a binding is the product of the key counts of the bindings before it
in `keyformBindings`. First binding fastest. `keyformsOnGrid` is always sorted
by rank and has exactly one cell per rank. [data: true for all 900 grids]

Without bindings there is one cell with an empty `_keyOnParameterList`.

Two orders that are *not* what one expects:

- The order inside `_keyOnParameterList` need not be the order of
  `keyformBindings` (see 1.3 step 6). [data: 7 grids of `ren_t01`]
- `keyforms` is in the order of creation, not of the cells. [data: 172 grids]

### 1.2 Adding a key: checks and variants

`KeyformGridSource.addKey(value, parameter)`:

1. Nothing happens if the parameter is of type `MORPH_TARGET` (those go to 1.9)
   or does not exist.
2. If the object has no binding for the parameter and the parameter is
   `isRepeat`: add the keys minimum, maximum and `value`, in this order. A
   value that is already a key is skipped.
3. Otherwise add the one key.

The value is not checked against the range here. The dialogs only warn.

Commands and the values they add [code: view.palette.parameter.a.b.a,
view.palette.parameter.bn]:

| command | values, in this order |
| --- | --- |
| one key | the current value of the parameter |
| two keys | min, max |
| three keys | min, (min + max) / 2, max |

The middle is the middle of the range, **not** the default value.

Each command runs over all selected objects; per object the values are added
one after the other. With several parameters selected: parameter by parameter,
and inside it object by object. For a combined pair the first parameter first.

Manual editing (dialog `view.palette.parameter.ui.N`): the new values are added
to all selected objects first, then the removed values are removed. If the
table is empty at the end, "remove all keys" (1.5) is called.

Before the first key of a *deformer* is added, the stored original shape of the
deformer is refreshed (5.3). [code: KeyformUtils.a]

Limits [code: view.palette.parameter.b]: no hard limit. From the fourth
parameter on an object there is a hint, from the sixth on a question. No limit
on the number of keys. Limits of the free edition exist and are ignored here.

### 1.3 Adding a key: the operation

[code: KeyformGridSource.addKey_internal, addKeyformBinding and its local
function; KeyformGridAccessKey]

**The parameter has no binding yet.** No form is created.

1. Create a `KeyformBindingSource` with the defaults of 1.1 and `keys = [v]`,
   append it to `keyformBindings`.
2. Every existing cell gets one more `KeyOnParameter` (new binding, index 0) at
   the end of its list. `keyformGuid` stays.
3. Order of the cells does not change.

Beyond its first and last key an object is not drawn (note 05). `add_keys` answers with
`only_seen_between` when the keys do not reach both ends of the parameter. [our addition: a drawn mouth
with keys up to 0.35 was gone at every loud sound]

**The parameter has a binding.**

1. `v` is already in `keys` (equal as float): nothing happens.
2. The nearest key is at a distance `<= snapEpsilon` of the parameter: error,
   nothing changed. `snapEpsilon = (float) 0.1^decimalPlaces`, so 0.001 for 3
   places. For repeating parameters the distance also counts the periodic
   copies of the keys.
3. List all combinations of keys of the *other* bindings: other bindings in
   the order of `keyformBindings`, the **first one slowest**, the last one
   fastest. (The opposite of the cell order.) No other binding: one empty
   combination.
4. For each combination make a new form (1.4), still on the old grid.
5. Position of the new key: before the first key greater than `v`, else at the
   end. All cells with an index `>=` this position on this binding move up by
   one. Insert `v` into `keys`.
6. In the order of step 3: append the form to `keyforms`, and make a cell whose
   `_keyOnParameterList` is the other bindings in their order, then **this
   binding last**.
7. Sort all cells by rank (stable).

### 1.4 The form of a new cell

[code: KeyformGridSource.addKey_internal; interpolator.b; interpolator.a.e;
interpolator.A; interpolator.B; `interpolate`/`blend`/`postBlend` of each form
class]

The new form starts as a copy of a template: from the forms that belong to no
blend shape, the one at index `count / 2` (integer division) of `keyforms`.
It gets a new guid. Then its values are replaced by an interpolation of the old
grid at (combination, v). What survives from the template is only what the
interpolation does not touch:

- `name`, `notes`
- `coordType` (meshes, deformers)
- `isAnimatedForm` and `isLocalAnimatedForm` are not copied: `false`

Interpolation per binding, with keys `k`, epsilon `s = snapEpsilon`,
`e = s * 1.5`:

```
a = greatest key with k < v + s
if there is none:            the nearest key, weight 1
else if a + e <= v and there is a next key b:
     t = (v - a) / (b - a);  a with 1 - t, b with t
else:                        a, weight 1
```

So outside the keys the end key is copied (no extrapolation), and a value very
close above a key copies this key. Repeating parameters continue periodically.

The weight of a corner is the product over the bindings, starting from 1.0, in
the order: other bindings, then the edited binding. Corners are visited with
the first of these slowest; lower key before upper key.

Values are summed from zero in this order: `x = x + form.x * weight`.

| form | interpolated | rounding or special |
| --- | --- | --- |
| `CArtMeshForm` | `positions`, `drawOrder`, `opacity`, both colors | draw order, see below |
| `CWarpDeformerForm` | `positions`, `opacity`, both colors | |
| `CRotationDeformerForm` | `originX`, `originY`, `scale`, `angle`, `opacity`, both colors | `isReflectX/Y` = true if true in **any** corner used |
| `CPartForm` | `drawOrder`, `opacity`, both colors | draw order |
| `CGlueForm` | `intensity` | |

Draw order is summed as a float and then becomes
`(int) (d + 0.001 * sign(d))`, cut toward zero. So 500 and 501 at one half give
500.

Colors interpolate `red`, `green`, `blue` and `alpha`, without clamping or
rounding.

With weight 1 from a single corner the result equals the source form, because
`0 + x * 1 = x`. So keys two and three of a new binding are plain copies.
(Exception: `-0.0` becomes `0.0`.)

### 1.5 Removing keys

**One key** [code: KeyformGridSource.removeKey]. The value must be exactly one
of the keys.

- It is the last key of the binding: remove the binding from
  `keyformBindings` and its entry from every access key. **All forms stay.**
- Otherwise: remove the value from `keys`, drop all cells with this index,
  lower the higher indices by one, and delete from `keyforms` the forms of the
  dropped cells, unless a remaining cell uses the same guid. The other forms
  keep their place.

The editor refuses to remove the minimum and maximum key of a repeating
parameter. [code: view.palette.parameter.b, KeyformGridSource.isAvailableRemoveKey]

The command removes the grid key and also the blend shape key at this value
(1.9).

**All keys of a parameter** [code: KeyformGridSource.removeAllKey]. The forms at
the *current value* of the parameter survive:

1. A key within `snapEpsilon` of the current value: it is the survivor.
2. Otherwise add a key at the current value, clamped to the range (for repeating
   parameters: wrapped into it). Its forms are interpolated (1.4); it is the
   survivor.
3. Remove all other keys in their order, the survivor last. Removing the last
   one removes the binding and keeps the forms.

A file has no current value. A headless tool has to take it as an argument; the
default value is the natural choice.

Before this the command resets the three curve fields of the binding (`LINEAR`,
1, 1.0). [code: extendedInterpolation.l.a, view.palette.parameter.a.b.a]

### 1.6 Changing key values ("Adjust")

[code: KeyformGridSource.rearrangeKeyformsOnParameter; dialog in
view.palette.parameter.b, k, j]

Input: a list old value -> new value. The dialog lists every key used by any
selected object and refuses two equal new values. It does not check the range
or the distance.

1. Replace each key that is in the list; others stay.
2. Sort the keys by the new value (stable), forms move with their key.

**Bug in the reference:** when the order changes by a cycle of three or more
keys, the forms are moved in the wrong direction (the inverse permutation is
applied: the cell at old index `p[i]` gets the form of old index `i`, instead
of the cell `i` getting the form of `p[i]`). For unchanged order and for simple
swaps the result is right. We should implement the right one.
[code, checked in the bytecode; not run]

`keyforms` keeps its order; only `keyformGuid` of the cells changes.

### 1.7 Reversing keys

[code: KeyformGridSource.reverseKeyformsOnParameter]

With the first key `lo` and the last key `hi`: new keys are
`lo + (hi - k)`, for the keys in reverse order; the forms are mirrored along
this binding. The mirror is the middle of the **keys**, not of the range.
Only `keyformGuid` of the cells changes. Blend shape keys of the parameter are
negated (`keyValue = -keyValue`). [code: MorphTargetParameterUtils]

"Batch reflect" does the same for several parameters and all objects.

### 1.8 Moving keys to another parameter

[code: KeyformGridSource.changeKeyformsOnParameter, view.palette.parameter.b.c]

Only `parameterGuid` of the binding changes. Keys are not scaled or clamped.
Refused if the object already has the target parameter or the target is a blend
parameter. The dialog only offers parameters of the same type that none of the
selected objects uses, neither in grids nor in blend shapes.

For blend shapes: `parameterGuid` of each `KeyFormMorphTarget` changes, curve
settings and limits move along (limits where possible; limits that would
collide are dropped).

### 1.9 Keys on blend parameters

[code: MorphTargetUtils, KeyFormMorphTargetSet, KeyFormMorphTarget,
morphTarget.C]

Parameters with `paramType = MORPH_TARGET` never appear in the grid. A key is a
`KeyFormMorphTarget` in `keyformMorphTargetSet._morphTargets`:
`parameterGuid`, `keyValue`, `keyformGuid`, `owner`, `editBaseParameterMap`
(new: `baseParameterMap` null).

Allowed for all object classes; parts, rotation deformers and glues need target
version 5.0 or later (`targetVersionNo` >= 5000000; the values are 3000, 3030,
400000, 4020000, 5000000, 5030000 and 9000000). [code: CETargetVersion]

Adding a key at `v`:

- Refused if 0 or an existing key is within `snapEpsilon` (inclusive): the key 0
  is implied and is the base form.
- Refused if the limits of the blend shape are not at full weight at the
  current parameter values.
- Base form: the grid form nearest to the default values of all bindings
  (nearest key per binding; on a tie the lower one).
- New form: copy of the base with a new guid; `name` and `notes` become
  `MorphTarget: <parameter name>`; its values are the interpolation of the
  existing blend keys plus the base at 0, linear between neighbours, constant
  outside. For the first key this is the base itself.
- Append the form to `keyforms`, the target to `_morphTargets`.

**Forms are stored as absolute values, not as differences.** The export makes
the differences.

Two and three keys on a blend parameter use the same values as in 1.2; the ones
at 0 are skipped.

Removing a key deletes the target and its form. With the last key of a
parameter the limits of this blend shape
(`blendWeightConstraintSet._constraints` with this
`morphTargetParameterGuid`) and its curve settings go too.

### 1.10 Curved interpolation must be rebuilt

[code: CExtendedInterpolationExtension, extendedInterpolation.l]

After every change of keys or forms the reference rebuilds the
`CExtendedInterpolationExtension` of the object, if it has one:

- Enabled means: a binding with `extendedInterpolationType` other than
  `LINEAR`, or a curve setting for blend shapes. If not enabled, nothing is
  touched; old content of the extension stays in the file.
- Rebuild: clear `normalExtendedKeyforms`; copy the grid into
  `extendedKeyformGridSource`; for each curved binding, add `insertPointCount`
  keys between neighbouring keys with the operation of 1.3, new forms going to
  `normalExtendedKeyforms`; then compute the curve forms.

The palette warns when a curved parameter would have fewer than 3 keys. With
two keys no points are inserted.

An edit layer has to do this too, or drop the extension's content and let the
export bake the curve. The exporter in `crates/project` reads
`extendedKeyformGridSource`, so stale content gives a wrong moc3.

---

## 2. Parameters and groups

### 2.1 Data

`parameterSourceSet._sources` (list of `CParameterSource`),
`parameterGroupSet._groups` (list of `CParameterGroup`, the root is one of
them), `rootParameterGroup` (reference to the root group).

The tree is stored twice and must agree: `_childGuids` of the group and
`parentGroupGuid` of the child. Order shown and exported: `_childGuids`, depth
first. The order of `_sources` and `_groups` is only the order of creation.

The current values of the parameters are not stored in the project.

`CParameterSource` defaults [code; data for the field order]:
`decimalPlaces` 3, `snapEpsilon` 0.001, `isRepeat` false, `paramType` `NORMAL`,
`combined` false, `description` empty.

`CParameterGroup` defaults: `description` empty, `folderIsOpened` false,
`labelColor` of type `UNDEFINED`. The root has id `ParamGroupRoot` and name
`Root Parameter Group`.

### 2.2 Other places that know parameters

| place | key | when it is brought up to date |
| --- | --- | --- |
| `keyformBindings`, `_morphTargets`, `_constraints` of objects | guid | delete |
| `physicsSettingsSourceSet._sourceCubismPhysics[].inputs[].source`, `.outputs[].destination` | guid | delete |
| `modelInfo._effectParameterGroups._parameterGroups` (`EYE_BLINK`, `LIPSYNC`) | guid | delete |
| `randomPoseSetting._settings[]` maps `parameters.keys/.values`, `groups.keys/.values` | **id** | on every model setup |
| `modelViewerSetting.trackCursorSettings[]` | guid | only by the viewer window |

Random pose maps [code: randomPose.c]: on every setup, entries whose id no
longer exists are removed, and missing ones are appended in the order of
`_sources` / `_groups`. New parameter entry `CRandomPoseParamData { isEnable }`:
`true`, but `false` if all present entries are disabled. New group entry
`CRandomPoseGroupData { isExpand = true }`. So a changed id loses its setting
and moves to the end.

### 2.3 Create a parameter

[code: view.palette.parameter.s.d, bc, a.b.a, a.n.a, ModelHandler.a,
Undo_AddOrRemove_Parameter_]

Defaults offered: id from `Param`; name `Parameter <n>`, n = number of
parameters now; range -30 to 30, default 0 (the last used values are remembered
by the program); description empty; new guid.

Place: append to `parameterSourceSet._sources`; insert into `_childGuids` of

- the group of the selected parameter, right after it,
- the selected group, at the end,
- the root group, at the end, when nothing is selected.

Set `parentGroupGuid`. Nothing else is written, apart from the random pose maps.

Checks: min < max, min <= default <= max, name not blank, id valid and free,
values within -999999.9 to 999999.9.

### 2.4 Change a parameter

[code: view.palette.parameter.a.b.a, dialog.af.a, bc]

Fields set directly: `name`, `id`, `minValue`, `maxValue`, `defaultValue`,
`isRepeat`, `paramType`, `description`.

- **Keys are neither scaled nor clamped** when the range or the default change.
  Keys outside the new range stay. The dialog asks whether that is wanted.
- **Id:** only `id` changes. Everything inside the project refers to the guid
  (exception: random pose, 2.2). Motions and other files are not touched.
- **Repeat on:** every object with a binding on the parameter gets keys at the
  new minimum and maximum where they are missing (operation 1.3). See the note
  below.
- **Repeat off:** nothing else changes.
- **Type** (normal or blend): only allowed while no object has a key on it in the
  old type.
- A parameter in the eye blink or lip sync group cannot repeat, and a repeating
  one cannot be put into these groups. For target versions other than "latest,
  no SDK" (`targetVersionNo` 9000000) the editor warns about repeat.
- `decimalPlaces` also sets `snapEpsilon = (float) 0.1^places`; allowed 1 to 5.
- Default of a blend parameter with keys: allowed with a warning. The base form
  of blend shapes depends on the defaults of the *grid* parameters (1.9), so a
  new default there changes which form is the base.

Note on "repeat on" [code: view.palette.parameter.a.b.a(min, max, name,
parameter)]: the loop over the objects ends after the **first** object that has
a binding on the parameter, so the reference only completes this one. Other
objects stay without end keys; the export repairs them. We should complete all.

### 2.5 Delete a parameter

[code: ModelHandler.a(guid, values, true)]

In this order:

1. For every object with a binding: remove all keys (1.5). The forms at the
   current value stay.
2. For every object: remove its blend shapes on the parameter with their forms;
   remove limits that have the parameter on either side.
3. Physics: remove inputs and outputs that use it, in all settings. The settings
   themselves stay, even when empty.
4. Remove the guid from `_childGuids` of its group, the source from `_sources`.
5. Remove the guid from the eye blink and lip sync groups. (Any guid that has no
   parameter is dropped here.)
6. Random pose maps lose the id.

`combined` of the neighbours is not touched by the deletion itself. After it the
first of a pair can point at a new neighbour: a parameter with
`combined = true` pairs with whatever parameter follows it. The palette then
shows them as a pair. When deleting we should clear `combined` of the parameter
before the deleted one if they were a pair.

"Delete empty parameters" deletes parameters used by no grid, blend shape, limit
or physics setting. "Delete empty groups" deletes groups without children, one
pass, not the root.

### 2.6 Duplicate parameters

[code: view.palette.parameter.b.c, a.b.a]

Copied: name, min, max, default, description, type, `combined`. **Not** copied:
`isRepeat` (false), `decimalPlaces` (3). New guid. Id made unique from the old
one. Name: made unique (rule below) if a program option is on (default off),
else the same. Keys are not duplicated.

Unique name [code: com.live2d.util.ao.b]: strip trailing digits; none: try 2, 3,
...; else number + 1 and up, keeping the width with leading zeros.

Place: right after the original; if the original is part of a pair, after the
pair. `_sources`: appended.

A group: new group with a unique id made from `ParamGroup` (not from the old id), name
as above, same label color, `folderIsOpened` true, no description, in the root
group right after the original; its parameters are duplicated into it in order.

### 2.7 Groups

[code: view.palette.parameter.a.b, param.group.h, CParameterGroup]

- **Create:** name `Folder <n>` (n = highest number of such names in the root,
  plus 1), id from `ParamGroup`, inserted into the root's `_childGuids` at the
  place of the selection, else at the end; appended to `_groups`. The command
  only creates groups in the root. If parameters were selected they are moved
  in, and `folderIsOpened` is true.
- **Delete:** deletes all parameters in it first (2.5), then the group from the
  `_childGuids` of its parent and from `_groups`.
- **Change:** `name` and `id` only.

### 2.8 Move and pair

Two different ways in the reference:

- *Drag and drop* [code: view.palette.parameter.s]: `_childGuids` and
  `parentGroupGuid` of all groups are rewritten from what the palette shows;
  `combined` is set to true for the first and false for the second of each
  pair, and false for all single ones. `_sources` keeps its order.
- *Move into a new group* [code: ModelHandler.b]: remove and add again. The
  parameter ends up **at the end of `_sources`**.

For us the first is the better model: `_sources` has no meaning for the order.

Pairs [code: CParameterGroup.getPairs]: walk the children of a group; a
parameter with `combined = true` whose next sibling is a parameter forms a pair
with it, and both are used up. The flag of the second one is not looked at.
A pair cannot cross groups. Combining is only this flag.

---

## 3. Objects

### 3.1 Where an object is stored

An object is in three places that must agree:

1. the `_sources` list of its set: `drawableSourceSet`, `deformerSourceSet`,
   `affecterSourceSet`, `partSourceSet`, `aliasSourceSet`;
2. `_childGuids` of its parent part (front to back order of the palette);
3. its own `parentGuid`.

The deformer tree is stored once: `targetDeformerGuid` of the child. Root is the
guid `71fae776-...` (note `ROOT`). Parts always have a "not initialized" guid
there. [code: CPartSource, verify]

**Adding to a part** [code: CPartSource.addChild, PartHandler.addPartChild,
Editor_Part]: if the object has a parent, remove it there first; insert the
guid into `_childGuids` at the index; set `parentGuid`; **append** the object
to `_sources`. When it moves inside the same part and stood before the target
index, the index is lowered by one first.

**Removing from a part** [code: CPartSource.removeChild]: remove the guid from
`_childGuids`, set `parentGuid` to null, remove from `_sources`.

Side effect: **every move to another part or place puts the object at the end
of `_sources`.** The export keeps the mesh order of `_sources`, so a move in the
palette changes the order of meshes in the moc3 (not the draw order). For our
edit layer it is safe to keep the place in `_sources`; to match the editor,
move it to the end.

**Deform paths:** when a drawable is added or removed, the guid is also added to or
removed from `subArtMeshGuids` of the `CControllerExtension`s that watch it
(found through `CTopologyObserverExtension.observers`). [code: Editor_Part]

### 3.2 Create a part

[code: view.palette.parts.b.b and its OK handler A, CPartSource companion]

- `localName`: `Parts<n>`, n = number of parts below the root; `id` from `Part`;
  new `CPartGuid`; `defaultOrder_forEditor` 500 (user may change);
- `isVisible` true, `isLocked` false, `isSketch` false,
  `enableDrawOrderGroup` false, `useOffscreen` false, `clipGuidList` empty,
  `invertClippingMask` false, `colorComposition` `NORMAL`,
  `alphaComposition` `OVER`, `labelColor` type `UNDEFINED`,
  `targetDeformerGuid` not initialized;
- one `CPartForm`: new guid, `drawOrder` = `defaultOrder_forEditor`, `opacity` 1,
  multiply color 1 1 1 1, screen color 0 0 0 1;
- a grid with one cell without keys.

Place: in the parent part of the first selected object, at its index (so in
front of it); nothing selected: root part, index 0.

Option "add selected objects": the selected objects move into the new part in
selection order, each appended. Objects whose parent part is also selected stay
in that part.

### 3.3 Delete objects

[code: ModelHandler.a(objects, model, bake), deformer.k,
CModelingEditMode_Main.delete]

Input is a list of objects. The set that is deleted:

- a part: with everything inside it, on all levels;
- every deleted art mesh takes **all glues** with it that have it as mesh A or B;
- a deformer: only itself. Its children stay.

Order of work:

1. **Deformers.** First every object that is not a deleted deformer but hangs on
   one gets a new parent deformer: the nearest ancestor that stays (or root),
   with the conversion of 3.5. Order: all objects (0.1). Then the deformers are
   removed from their parts.
2. **Everything else that is no part** is removed from its part.
3. **Parts**, from the inside out: repeatedly those without children.
4. Line art extensions that refer to missing meshes are cleaned.

The root part cannot be deleted.

**Not cleaned up** [code: nothing in this path touches them]:
`clipGuidList` of meshes and parts that used a deleted mesh as a mask,
`referenceObjectGuid` of aliases, and textures (model images and atlases stay).
The samples contain no dangling mask. [data] We should remove deleted masks from
`clipGuidList`. Physics does not refer to objects.

Variants:

- *Delete* (key) and *cut*: `bake = false`. Children keep place and shape at each
  of their own keys, but lose opacity and colors of the deformer and its
  movement by parameters they have no keys on.
- *Delete deformer with children*: the whole subtree is added to the list first.
- *Delete deformer and apply it to the children*
  [code: command_deleteDeformerAndSetParam]: for each deformer, its direct
  children first get **all keys of the deformer** (all bindings and key values,
  operation 1.3) and all its blend shape keys; then it is deleted with
  `bake = true`. So the movement survives at the keys. Limits of the deformer's
  blend shapes are switched off during this and handed to the children
  afterwards; when several apply to one pair of parameters a dialog asks.
- *Delete empty parts / deformers*: depth first, so a part that becomes empty goes
  too. A deformer is empty when no object hangs on it.

### 3.4 Copy and paste (also the only "duplicate" for objects)

[code: selection.clipboard.PartExportData, ModelingUtil_CopyAndPaste]

Rules for a paste into the same model:

- Selecting a glue also selects both meshes. For a part the editor asks whether to take
  its content.
- Ids: new ids made from the old ones (0.2), unique against the model and the
  other copied objects. `ArtMesh7` becomes the next free number from 7 on.
- Guids: new for objects; new for all forms and extensions.
- Names stay the same. A program option (off by default) makes them unique: strip
  trailing digits, then number + 1 and up, or 2 without digits.
- Copied: all fields of the object, all forms (same order), grid, blend shapes with
  limits, and those extensions that allow it.
- `clipGuidList`: a mask that was copied too -> its copy; otherwise the old mask if
  it still exists; otherwise dropped. Glue: meshes A and B by the same rule.
- Parent deformer: the copy of the parent if copied, else the same deformer. Forms
  are not changed.
- Parameters are matched by id and are not copied inside one model.
- Place: into the copied parent part, at index 0; otherwise into the part of the
  first selected object, at its index. Copied objects are inserted in reverse
  order, so the final order is the old one.
- Texture: the copy uses the same model image. The atlas entry
  (`CTextureInput_TextureAtlasRegion`) is dropped from the copied mesh, then set
  up again from the atlas that has this model image.

Paste into another model also brings parameters, model images, atlases and
missing parent deformers under temporary names, and may add a rotation deformer
"Deformer of position adjusting". Not worked out here.

### 3.5 Change the parent deformer

[code: deformer.k.a (the long one), ACForm.transform,
CRotationDeformerForm.transform_exe, CWarpDeformer, CRotationDeformer]

Refused when the new parent is the object itself or below it.

**Per form.** For each cell of the grid (and then for each blend shape):

1. Take the current parameter values of the view. Set the parameters of *this
   object's* cell to its key values. All other parameters keep the current
   value. For a blend shape: its parameter to `keyValue`.
2. Evaluate the model at these values, so that the old and the new parent are
   known at this pose.
3. Convert: old local -> canvas -> new local. Root means no change.
4. Overwrite the form; the guid stays.
5. Set `coordType`: `Canvas` for root, else `DeformerLocal`. (In data this field is
   often wrong; do not rely on it.) [data]

A file has no current values. Use the defaults, or let the caller give a pose.

Consequence: at poses of parameters the object has no keys on, the object can
move after the change. The reference accepts this.

**Points (meshes and warps).** Each point:

- Rotation deformer, local -> canvas: with `a` = (`angle` + `baseAngle`) in radians,
  `s` = total scale, `fx`, `fy` = -1 or 1 for the reflections:
  `x' = cos*s*fx * x - sin*s*fy * y + ox`,
  `y' = sin*s*fx * x + cos*s*fy * y + oy`, single precision; `a`, `ox`, `oy` are
  the deformed values in canvas space.
- Rotation deformer, canvas -> local: inverse of the same matrix, computed in
  **double** precision, result rounded to single.
- Warp, local -> canvas: as in the evaluator, including the area outside 0..1.
- Warp, canvas -> local, first the lattice cells, row by row from the top, left to right; the
  first cell that contains the point wins. Then the outer cells, then the
  affine map.

**Inverse of a warp cell** [code: CSimpleGrid, warp.grid.d]:

- The point must be inside the bounding box of the lattice (left and top
  inclusive, right and bottom exclusive), else go to the outer cells.
- `isQuadTransform` true: solve the bilinear equation in double precision, accept
  `u`, `v` within -1e-6 .. 1 + 1e-6. Cells are skipped by their bounding box
  (tolerance 1e-6). When the quadratic has two solutions, the one with the plus
  sign of the root is tried first.
- `isQuadTransform` false: two triangles (top left, top right, bottom left) and
  (bottom right, bottom left, top right), tolerance 1e-6, `u`, `v` limited to
  0..1. (This branch runs through an older class in double precision, which was
  not read; the same rule is in the single precision class.)
- Result: `x = (column + u) / col`, `y = (row + v) / row`.

**Outer cells** [code: warp.grid.a]: the lattice continues to -2 and 3. Order of the
search: corners top left, top right, bottom left, bottom right; then for each
column the cell above and the one below; then for each row the cell to the left and
the one to the right. Triangle rule as above. If none contains the point: inverse
of the affine map.

**Rotation deformer forms.** `originX/Y` is converted like a point. The angle:

- local -> canvas: a probe (0, -10) under a rotation deformer, (0, -0.1) under a
  warp, is sent through the parent at the origin, as in the evaluator; the angle grows by
  the turn of the probe.
- canvas -> local: the probe is sent through the *new parent forward* at the
  converted origin; the angle shrinks by its turn.
- `scale`, reflections: unchanged in this step.

**Scale of rotation deformers**, after all forms:
`ratio = total scale of the old parent / total scale of the new parent` at the
current pose (root counts 1, a warp passes the scale of its parents on). If
`|ratio - 1| > 1e-6`:

- the moved object is a rotation deformer: `scale *= ratio` in all its forms;
- it is a warp: the same for the nearest rotation deformers below it, through
  other warps, but not below another rotation deformer;
- a mesh: nothing.

**With `bake = true`** also opacity and colors of the form are changed. If the new
parent is an ancestor of the old one (always so when deleting), for every deformer
in between, from the top down, with its values at this pose:

- `opacity *= o`
- multiply color: `c *= m` per channel
- screen color: `c = c + s - c * s`

No rounding. If the new parent is not an ancestor, first the totals of the old parent
are applied like this, then those of the new parent are taken out: opacity divided
(skipped below 1/65536), rounded to `floor(v * 65536 + 0.5) / 65536` in double
precision and limited to 0..1; multiply color divided, screen color
`(c - s) / (1 - s)`, limited and rounded the same way. `alpha` is not combined.

`bake = false` is used by every normal change of parent. Opacity and colors are
then left as they are, so the look can change.

Afterwards curves are rebuilt (1.10) for objects that have them.

The same mechanism resizes the canvas: everything on the root goes below a temporary rotation
deformer, which is scaled and moved, and back. [code: ModelHandler]

### 3.6 Change id, name, flags, order

[code: view.palette.inspector.editPalette.*]

| what | field | rule |
| --- | --- | --- |
| name | `localName` | not empty; may repeat |
| id | `id` | valid and free (0.2); nothing else refers to ids |
| visible | `isVisible` | only the object itself; the effect on children is computed |
| locked | `isLocked` | same |
| label color | `labelColor` | |
| sketch | `isSketch` of parts | |
| draw order group | `enableDrawOrderGroup` | cannot be off while `useOffscreen` is on |
| offscreen | `useOffscreen` | changing it, on **or off**, sets `enableDrawOrderGroup` true |
| order in the palette | `_childGuids` of the part | see 3.1 for `_sources` |
| masks | `clipGuidList`, `invertClippingMask` | |

Draw order of a part is stored twice: `defaultOrder_forEditor` of the part and
`drawOrder` of its forms. After creation the editor only changes the forms;
13 of the 52 parts of `ren_t01` differ. [code, data] The export uses
`defaultOrder_forEditor` for parts that are no groups. Set both when the caller
sets one order for a part.

### 3.7 Default names of deformers

[code: deformer.j.a(part, object, class), view.dialog.a.a]

`Warp Deformer of <name of the part>` or `Rotation Deformer of <...>`; in the
root part `Curved Surface` or `Rotation`. The part is the selected one, else the
part of the first selected mesh, line art or deformer. An option (off by
default) builds the name from the selected object. The words come from the language of the
program.

---

## 4. New deformers

### 4.1 Common

[code: view.dialog.a, w, q (partly from bytecode); deformer.j.b]

"Set as parent of selected object" (the default) needs selected meshes, line
art or deformers that all have the **same parent deformer**; otherwise the
command is refused. The new deformer takes this parent. Place: in the chosen
part (default: the part of the first selected object), at the index of the
first selected object, else 0. Without a parent choice: "child of the selected
deformer" (index behind it) or a named deformer.

The new object: new guid, `localName` as given, `isVisible` true, `isLocked` false,
exactly **one form, no keys**. No keys are taken over from the children.
`coordType` is written as `DeformerLocal` even on the root.

Then each selected object changes its parent to the new deformer with the
conversion of 3.5 (`bake = false`), in selection order. Because the new deformer
does not move, all forms of the children keep their exact place, apart from rounding.

A `CDeformerOriginalShapeExtension` is added (5.3) with `creationMethod`
`DEFORMER_CREATED`.

### 4.2 Warp

Defaults: conversion divisions `col` 5, `row` 5 (2 to 100); Bezier divisions 2 x 2;
`isQuadTransform` true for target version 3.3 and later, false for 3.0; id from
`Warp`.

Extensions, in this order: `CWarpDeformerBezierExtension` with `editLevel` 2 and the
Bezier divisions; another with `editLevel` 3 and 1 x 1; then the original shape.

**Rectangle.** Every point of every selected object at the *current pose*, in
canvas space, is mapped into the space of the parent deformer; the bounding box
of all of them is taken there. (Warps count with their lattice points, rotation
deformers with their origin.) Then:

1. Width and height both below 0.002 (for example a single rotation deformer): the
   box is moved down and grown on each side:
   parent warp: down 0.1, 0.3 on each side; parent rotation or root: down 30, 100 on each side.
2. Otherwise a side below 0.002 is set to 0.002, and the box grows by **5% of its width
   left and right and 5% of its height above and below**.

Without selected objects: root: canvas minus 5% on each side; parent warp: 0.05 to
0.95; parent rotation: x from -w/4, y from h/4, size w/2 x h/2 (w, h: canvas), made
smaller by 0.05 on each side.

Option "consider child keyforms" (off): the box also covers all forms of the
objects and, for deformers, of all meshes below them. Option "snap to center" (off, needs
the first): the box is widened so that its center is that of the box at the current pose.

**Form.** Lattice point (column i, row j), stored row by row, x then y:
`x + i * (width / col)`, `y + j * (height / row)`, in this order of operations,
single precision. `opacity` 1, multiply color 1 1 1 1, screen color 0 0 0 1.

### 4.3 Rotation

Values: `angle` 0, `scale` 1, `baseAngle` 0, reflections false,
`useBoneUi_testImpl` true, id from `Rotation`.

- Origin: the center of the bounding box (as above, at the current pose, no
  margin). Without objects: center of the canvas on the root, (0.5, 0.5)
  under a warp; under a rotation deformer a point above or below its origin,
  depending on the canvas size.
- When the parent is itself a rotation deformer the box of the objects is only
  used in the "parent of selected objects" mode.
- `handleLengthOnCanvas` = canvas width / 10. `circleRadiusOnCanvas` = the one of
  the first selected rotation deformer, else canvas width / 10 / 3. Both only
  matter for the display.

The children of a rotation deformer are stored in pixels around its origin,
those of a warp in 0..1.

### 4.4 Set the base angle

[code: RotationDeformer_wrapperForInspector.setBase] `baseAngle += a`, and
`angle -= a` in all forms, with `a` = angle of the form being edited. The result
looks the same.

---

## 5. Form values

### 5.1 Which form is edited

The editor changes the form whose keys equal the current parameter values. If a
parameter is between two keys there is nothing to edit. If a blend shape key
matches (blend parameter at its key, limits at full weight), its form is edited
instead. With the project flag `isDefaultKeyformLocked` the editor refuses some
changes of forms; it is a safety catch of the program, not a rule of the data. The exact
condition was not read.

### 5.2 Values

| value | field | range and rounding |
| --- | --- | --- |
| draw order | `drawOrder` (mesh, part) | integer, 0 to 1000 |
| opacity | `opacity` | whole percent in the editor, stored as 0..1 |
| multiply, screen color | `multiplyColor`, `screenColor` | each channel to `floor(v * 65536 + 0.5) / 65536` in double precision, then 0..1 |
| glue strength | `intensity` | 0..1 |
| angle | `angle` | -3600 to 3600 |
| scale | `scale` | 0.0001 to 100 (shown as percent) |
| points | `positions` | in the space of the parent deformer; no limits |
| origin | `originX`, `originY` | same |

When a file is opened, opacity (only outside 0..1.01), draw order and colors of
grid forms are put back into their ranges. [code: verify of the sources]

"Same draw order for all keys" sets `drawOrder` in every form of the grid.
Parts can only be given opacity and colors while `useOffscreen` is on.

A point moved on the canvas is mapped by the inverse of the parent at the
current pose (3.5). With a weight `w`: `p = p * (1 - w) + new * w`.

Warps and meshes: the number of points is `(col + 1) * (row + 1)`, or that of the
mesh. All forms of an object, also those of blend shapes and of the curve
extension, must have the same number.

### 5.3 What is stored more than once

| data | copies | when to update |
| --- | --- | --- |
| curve forms | `CExtendedInterpolationExtension` | after every change of keys or forms (1.10) |
| shape of a deformer before its first key | `CDeformerOriginalShapeExtension.originalShape` | see below |
| rest shape of a mesh | `positions` of `CArtMeshSource` and `point` of `editableMesh` in `CEditableMeshExtension`, both on the canvas | only when the mesh itself is edited, **not** when forms change |
| texture coordinates | `uvs` of the mesh | only when mesh or texture change |
| deform path bindings | `CControllerExtension` (`targetPoints`) | the editor binds again when needed |
| small pictures | `icon16`, `icon32` of drawables, `_icon16/32/64` of the model | cosmetic; stale ones do no harm |
| draw order of parts | 3.6 | |
| part tree, parameter tree | 3.1, 2.1 | always |
| `snapEpsilon` | from `decimalPlaces` | with it |
| `description` of a binding | parameter id in old files | never updated |

**Original shape** [code: extension.deformerOriginalShape.b]: `positions` holds the
shape in **canvas** space (warp: lattice; rotation: origin), with `col`, `row`, or
`baseAngle`, `globalAngle` (angle + base angle on the canvas), `globalScale` (total
scale), `circleRadiusTimesScale`, `handleLength`, reflections; plus
`lastUpdatedTimeString`, `autoRefreshIsAvailable` (true) and `creationMethod`. It is
written when a deformer is created and again just before keys are added
while the deformer has none (`AFTER_KEY_ADDED`), unless
`autoRefreshIsAvailable` is false. It is only used by the command that restores
the original shape. The fields appear twice in the XML, in `super` and in the
object itself. [data] Leaving it unchanged is harmless.

---

## 6. Open points

Not read, or read but not certain:

1. This was written from code and sample files. Since then the reference's own
   classes made the same edits of keys and parameters with the same result, and they
   open what `l2d-edit` writes without a complaint (document 15). What needs a pose or
   the window (paste, new deformers around objects) is still only read.
2. The older inverse for warps with `isQuadTransform` false
   (`jp.noids.grid.transform.GridTransform`) was not read.
3. The permutation bug in 1.6 and the early end in 2.4 (repeat on) are read from code
   only.
4. Paste into another model, and how the atlas entry of a pasted mesh is made again. The
   setting up of the atlas entry after a paste into the same model is only known to happen
   (`doc.model.texture.r`), not how.
5. The rule by which limits of a removed deformer are merged into its children
   (`doc.modeling.util.s`, `ConstraintPasteDialog`).
6. The command that deletes a part but keeps its content exists in the menu
   data; its code was not found.
7. The rotation deformer below another rotation deformer without selected
   objects: the start point is from bytecode and looks odd; do not copy it blindly.
8. Aliases (`CAliasSource`) were left out except where named. An alias draws a mesh or a
   part a second time, at another place of the draw order; opacity, colors, masks and
   blend modes of its own count only with `useOffscreen` [code: CAliasRenderer,
   CAlias.setupShader, exporter.x]. **No project file can have one**: `CModelSource`
   writes and reads its lists by name, `aliasSourceSet` is not among them, and that name
   is in no other class either [code: bytecode of CModelSource, strings of all classes].
   They live in the memory of the window until it is closed. `duplicate`, then
   `change_object` with an order, masks and blend modes, gives the same picture, and
   players show it. Line art: document 20.
9. The defaults of the naming options were read from the settings classes; users can
   change them.
