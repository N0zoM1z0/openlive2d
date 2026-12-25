# Form animation

Reference: Cubism 5.3 (5.3.05), package `doc/animation/formAnimation` and
`CMvEffect_FormEdit`. Marks: **[code]** = read in the code; **[ran]** = the
reference's classes wrote it; **[own]** = a choice made here.

**State: built.** Scenes are drawn with their forms, and `set_form`, `move_forms`
and `delete_forms` change them. Part 4 says how, and what is missing.

An animator changes the shape of a mesh or deformer at a frame, without a
parameter. The track keeps the difference to what the parameters give, and adds it.

## 1. What is stored

**[code]**, and the XML of a mesh, a warp and a rotation deformer as the reference
writes it **[ran]**.

The model track has two fields: `formEditEffect` (null at first) and
`formAnimationSet`.

`FormAnimationSet{formMapOnGlobal, formMapOnLocal, trackSource}`: two hash maps from
the guid of an object to its forms.

| Class | For | Own fields |
|---|---|---|
| `KeyFormsForObject` | rotation deformers | – |
| `KeyFormsForArtMesh` | meshes | `indices` (int array): the triangles when the first form was made |
| `KeyFormsForWarpDeformer` | warps | `col`, `row` |

The latter two hold the first one as `super`. Its fields:

| Field | |
|---|---|
| `guid`, `nameForDebug` | the object |
| `framePosKeyformList` | array list of `FramePosAndForm`, sorted by frame |
| `cached_framePosKeyformMap` | hash map from the frame to the same (shared) objects |
| `attrTimeRemapping` | shared `CMvAttrF`, the curve of part 2 |
| `parentDeformerGuid` | that of the object, so for one on the canvas the guid of the root; null in very early files, which counts as "the same" |
| `parentDeformerTypeName` | `FA_ROOT_DEFORMER` without a parent, else the simple name of its class |

`FramePosAndForm` (class version 1) has the attribute `framePos` and two complete
forms, `targetForm` and `originalForm`, of the same classes as key forms of a model
(`CArtMeshForm`, `CWarpDeformerForm`, `CRotationDeformerForm`; versions of
`CFloatColor` and `CRotationDeformerForm`: 1). In the forms made for the test the guid
is the zero guid, `_source` is null and the coordinates are `Canvas`; what the editor
puts there in normal use was not seen. Parts can have forms, too: `CPartForm` (version 2)
in a plain `KeyFormsForObject`.

`CMvEffect_FormEdit`: effect id `live2DFormEdit_`, `isApplyEditResult` (true),
`isLocalFormAnimation` (true; which kind is being edited), `isFlattenView`, `partList` of
`CMvPart_FormEdit{id, guid, isShyMode, isExpanded}`: all parts around objects with forms.
Its attributes are the `attrTimeRemapping` curves: id `live2DFormEdit_<id>` for local and
`live2DFormEditGlobal_<id>` for global forms, name and guid of the object, absolute,
range 0 to the largest number. They have a key frame → frame at every frame with a form;
new keys are linear, whatever the scene has as its usual kind. The effect is the first one in
the `effectList` of the track, and cannot be deleted there. With the last form the
editor's command takes the effect away and makes a new, empty `FormAnimationSet`.

## 2. The value at a frame

**[code]** `getInterpolatedForm_exe`, `getFormDiff`, `ACForm.blend`.

1. The frame goes through the frame step of the track and then through the curve
   `attrTimeRemapping`. That curve is how easing between two forms is stored.
2. Difference of a stored form = target − original.
3. Before the first and after the last form the difference of that form stays; between
   two forms it is mixed linearly.
4. It is **added**, without limits: points, draw order (then `(int)(v + 0.001·sign)`),
   opacity, multiply and screen color, and for rotation deformers origin, angle and scale. Flags for
   reflection are or-ed.

Local forms are added to what the keys and blend shapes give, before the parent deformer
moves the object, in the coordinates of the parent. Global ones are added to the finished
object, in canvas coordinates. The order of a whole update: parts, deformers (all local
forms, then the way to the canvas), meshes, lines, glues, and at last the global forms
of meshes, parts and lines.

A deformer gets its global form at the end of its own step, before anything inside of it
moves. What is inside follows its **place**: points of a warp, origin, angle and reflection
of a rotation deformer. It does not follow scale, opacity and colors, because the products of
these over all deformers were made before. Those of a local form do count.

The opacity of a mesh is limited to 0…1 after its forms and before the opacity of the
deformers and parts; colors are limited at the end. Controllers see the forms: they ask for
the finished points of a mesh.

Nothing is added when `isApplyEditResult` is false. The forms of an object are dropped when its
parent deformer is another one (guid or class), and not used while its triangles or
the division of its warp are different. Glues have no forms.

Pictures and videos show forms. Motion files cannot hold them.

The free edition allows them for meshes only. That is part of its licensing and of no
interest here.

## 3. Where to look

`src-anim/com/live2d/cubism/doc/animation/formAnimation/FormAnimationSet.kt` (all of parts 1 and 2),
`doc/model/ACParameterControllable.kt` (`preDeformForm`, `calculatedForm`,
`preAnimateForm`: the order of the steps) and
`com/live2d/cubism/view/ay` (the update of a model, where both kinds are applied; it is not in
the decompiled folders at first: `re-cache/tools/dec.sh com/live2d/cubism/view/ay`, and
`javap` for the methods that are missing there).
`re-cache/probes/controllers-and-forms/Forms.java` lets the reference write all three
kinds; its result is `forms-by-the-reference.xml` beside it.

## 4. How it is built here

- `l2d_eval::Changes` in a `Pose`: additions by the number of a mesh, deformer or part,
  local and global. The evaluator knows nothing about frames.
- `l2d_project::forms`: `Forms` of a track as differences in canvas pixels, `ObjectForms::at`
  for part 2, and `Fitted`, which finds the objects in a compiled model, leaves out what
  does not fit any more (with a note), and changes the units. A difference on the root or a
  global one is multiplied by 1 / `pixels_per_unit`; one below a deformer stays as it
  is. The scale of the topmost rotation deformers has the unit in it, so its difference, too.
- `l2d motion PROJECT.can3` draws them, also between two frames (the reference cuts the frame to
  a whole number first **[code]**, we do not **[own]**). `l2d list` names objects and frames.
  The export of motions says that they are lost.
- `set_form` computes the pose at the frame, with controllers and with the forms of the
  deformers above, changes the object on the canvas with the same words as
  `change_forms`, `distort` and `brush` have for models, and stores both forms. The
  difference counts, so a later change of the curves moves the whole along, like in
  the editor.
- The curves of the frames are kept away from the operations for keys, because each key
  needs a form at the same frame. Kinds of curves are set with `set_form`.
- Moving a track moves its forms; copies of scenes have their own ones; `replace_model` drops
  those of objects that are gone.

Not done: forms of lines (they are kept, and drawn without, with a note), forms on `.moc3`
tracks (only the project tells guids), copies of forms before and behind a looping scene, and
bringing forms to a mesh with other triangles, which the reference does on request.

Checks: at the default pose, forms of a mesh and two deformers above it, set one after
another, show the same as a model with the same changes in its keys, to 0.05 pixels
of a canvas of several thousand, with equal opacities, colors and order. The
reference opens and verifies a written project with forms of a mesh (local and global), a
warp, a rotation deformer and a part without a complaint about them
(`scripts/project-oracle.sh`) **[ran]**. Written again, only `cached_framePosKeyformMap`
differs: it gets one more key, -1, in every object. It is filled right after reading
**[code]**, by all signs before the frames of its forms are known; -1 is their default.
