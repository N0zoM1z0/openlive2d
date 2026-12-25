# Animation targets ("parameter controllers")

Reference: Cubism 5.3 (5.3.05), package `doc/animation/paramCtrl` (here `pc`).
Marks: **[code]** = read in the code; **[ran]** = classes of the reference were
run headless and the result was compared; **[ours]** = our own decision.

A point or a line on a model follows another one, also of another model in the
scene. The parameters that may move are found by a solver, for every frame.

## 1. What is stored

**[code]**, and **[ran]**: the reference wrote such a scene, and reads and writes
ours without a difference.

Scene, field `paramCtrlCalculationOrderSet`, only when there are groups:
`ParamCtrlCalculationOrderSet{calcGroupInfoList}`, a list of
`CalcGroupInfo{trackGuid, headMarkerGuid, paramCtrlCompositeGuid, enable}`. The
order of the list is the order of the computation. `headMarkerGuid` is old; new
files have the zero guid there. A
`ParamCtrlCompositeGuid{isRecovered = true, markerGuidList}` names a group by all
of its markers.

Model track, both fields only when not empty:

- `paramCtrlGroupEffect`: `CMvEffect_ParamCtrlGroups`, effect id
  `Effects:ParamCtrlGroups`, also the first item of the effect manager's list. One
  `CMvAttrF` per marker, with id `ParamCtrlGroup_Blend_<uuid of the marker>`, the
  marker's guid, base 1, range 0 to 1, relative, and the option
  `ParamCtrlGroupAttrType` = `ParamCtrlGroupBlend`. `paramCtrlGroupList` repeats the
  groups as `CMv_ParamCtrlGroup{headParamCtrlGuid = zero, paramCtrlCompositeGuid}`.
- `paramCtrlGroupSet`: `ParamCtrlGroupSet{paramCtrlGroup, paramCtrlPointList,
  paramCtrlMarkerList, paramCtrlVersion = 1}`.

`ArtMeshParamCtrlPoint` (super: guid, name, id of the mesh):

| Field | |
|---|---|
| `triangle` | three vertices with their weights (sum 1; negative outside) |
| `meshIndicesHash` | over all indices: start 1, then `31 h + index` as i32; null = not valid |
| `recoveryPoint` | place on the canvas with all parameters at their defaults |
| `recoveryArtMeshGuid` | guid of the mesh |

A new point takes the first triangle that contains it, else the one with the
smallest sum of `|weight|`. When the hash does not fit the mesh any more, the
point is made anew from `recoveryPoint`.

Markers (super `AParamCtrlMarkerSource`: track, name, guid, color, assessor,
`isStandAlone`, `isSelectLock`, `controlParamIds`) are
`SinglePointParamCtrlMarkerSource{pointGuid}` or
`LineParamCtrlMarkerSource{startPointGuid, endPointGuid}`. The assessor names
owner and target with their tracks; its class says what is wanted.

## 2. What is wanted

**[code]** `pc/paramCtrlTargetAssessor`. The target is taken once per group and
frame, brought to the scene and from there to the canvas of the own model.

| Class | Own | Target | Point that is moved | Where it belongs |
|---|---|---|---|---|
| `SinglePointPosition…` | point | point | the point | the target |
| `AreaPosition…` | point | line | the point | the closest place of the line |
| `Aim…` | line | point | start + direction × distance from start to target | the target |
| `Direction…` | line | line | end − start | direction of the target × own length |

`enablePreStartContact` and `enablePostEndContact` (both true at first): for a point
on a line, places before the start and behind the end count too. For aiming only
the second one matters: without it the moved point is not farther away than the
end of the line.

## 3. Groups and their order

**[code]** `ParamCtrlGroupSet.paramCtrlGroupRegroup`, `ParamCtrlGroup`.

- A marker depends on the parameters that key its meshes, their deformers up to
  the root, and glues of these meshes. It moves those of its `controlParamIds` on
  which it depends.
- Two groups of a track join when neither is stand-alone or invalid, and what each
  one moves is among what the other depends on. This is repeated until nothing
  changes.
- Groups are computed in the order of the scene, enabled ones only. Each starts
  from the curves (blinking and lip sync included) and the results of the groups
  before it. Result = curve × (1 − b) + solved × b, with b from the blend curve of
  the group's first marker.
- Frames between two whole ones are mixed linearly from the results of these two.
- Frozen scenes do not compute controllers.

## 4. The solver

**[code]** `pc/d` (partly from the bytecode), **[ran]** on 205 arms of our own with
one to five joints and one or two goals: 97 % and more end within 0.001 of the
range of a parameter of ours, all within 0.02. The rest are goals out of reach,
where many poses are equally close.

Places are divided by the size of the canvas and multiplied by 1024, per axis.
At most 50 rounds:

1. Stop when the largest miss is below 0.1.
2. Jacobian: each parameter goes 1 % of its range × d, backwards when it would
   reach its maximum. If nothing moved at all, d doubles and the next round begins;
   that round does not count for the damping.
3. A miss of length L > 102.4 is shortened by (2 − 102.4/L) · 102.4/L.
4. Weights W: per parameter, 1 at first, doubled (up to 65536) whenever a step went
   over an end of the range; all times the largest |column of the first goal| /
   range, at least 1e-6.
5. Step = W⁻¹Jᵀ (J W⁻¹ Jᵀ + λI)⁻¹ · miss, with λ = s + (2400 − s)(round/50)⁵; s is 2
   for one goal and 125 for more.
6. All steps are scaled down together so that none is above 0.1 of its range.
7. Stop when all steps are below 0.001 of their ranges.

Repeating parameters never move in the reference: a condition ends early for
them. **[ours]** They move, and go on at the other end of the range.

## 5. Keys

**[code]** Baking writes one key per frame from the start to the end of the track,
with the default curve type. Motion files contain controllers only as such keys;
videos contain them anyway.

**[ours]** `bake_controllers` thins the keys out like `bake_physics`, and turns the
controllers off so that they do not work twice. The export of a motion says when
controllers were not baked.

## 6. In this project

- `crates/project/src/reach.rs`: the solver. `scripts/reach-oracle.sh` lets the
  reference bend the arms of the test.
- `crates/project/src/controllers.rs`: reading, triangles, groups, `Following` for
  the poses of a scene. `l2d_eval::Model::few` computes only the meshes that count.
- `crates/edit/src/animation/controllers.rs`: `set_controller`,
  `delete_controller`, `bake_controllers`, and `reach`, which sets keys so that a
  point is at given places of the scene. `reach` starts the solver up to three
  times, because rule 7 can end a pixel or two too early on large canvases.
- `set_controller` also takes the keys of its weight, because the id of that curve is only
  known afterwards.
- `crates/edit/src/animation/gaze.rs`: `look_at`. **[ours]** The reference has nothing like
  it; people set these keys by hand, or put a target on a point of the head, which says
  where the head is but not where it looks. For each frame: the way from the middle of the
  meshes that `ParamEyeBallX` moves to the goal, divided by `reach` (up and down by 0.75 of
  it), bent by tanh so that far goals stay inside of the ranges. The eyes follow it within
  0.1 seconds, the head within `calm`, the body within 2.5 × `calm`, each through two
  low-pass steps; the more the head has turned, the less the eyes do. The keys are thinned
  out like all others.
