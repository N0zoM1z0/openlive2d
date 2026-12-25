# How the reference edits animation projects (.can3)

Working notes for the edit layer of animation projects. Own words; no code of
the reference. Complements `10-animation-projects.md` (reading, motion export)
and `13-curves.md` part B (keys and handles of one curve); both are not
repeated here.

Marks: **[code: Class.method]** read in the class. **[data]** seen in the four
sample projects (`hiyori_free_t03`, `hiyori_pro_t04`, `ren_t01`, `simple_t01`;
27 scenes, each with one model track). **[checked]** compared by a script.
**[derived]** follows by reasoning. **[unclear]** not settled. **[error]** a
mistake of the reference that we should not copy.

"New" values are what the reference stores in an object it has just created.
Fields are listed in the order in which they are written.

---

# 1. Creating

## 1.1 The document: `CAnimation` (version 4)

[code: CAnimation; data]

| field | new value |
| --- | --- |
| `name` | "Untitled Animation" |
| `file` | the file of the project itself, absolute |
| `_scenes` | one scene named "Scene1" |
| `currentScene` | reference to that scene |
| `resourceManager` | 1.8 |
| `editorEdition` | number of the edition (samples 15) |
| `sceneBlendingSettings` | new guid, empty `playlists`, empty `sceneGroups` |
| `hideAbsolutePathIfLinkError` | false |
| `targetVersion` | see 1.2 |
| `isSmoothCurveLegacyMode` | false (a missing field means true) |

Repairs on loading that an editor must not provoke: tracks that lie in the list
of one scene but are linked in the tree of another are moved there, tracks that
no tree links are removed, and child lists are cleaned. [code:
verify_UnlinkedTrackSource]

## 1.2 The target

Four targets: `FOR_MOVIE`, `FOR_UNITY_SDK`, `FOR_SDK`, `FOR_AE_PLUGIN`, and
`UNSELECTED`. After "new animation" a dialog asks for it. Preselected: the
animation's own target; without one `FOR_SDK` if all scenes have that, otherwise
`FOR_UNITY_SDK`. The choice goes to the animation and, with "apply to the
existing scenes" (ticked for a new project; not ticked when all scenes already
have a target), to every scene.

Setting the target of a scene [code]:

| target | `movieInfo.isBezierRestricted` | also |
| --- | --- | --- |
| `FOR_UNITY_SDK` | true | all handles of all curves of all tracks get their x at a third (13-curves B.4) |
| `FOR_SDK`, `FOR_AE_PLUGIN` | false | |
| `FOR_MOVIE` | false | form editing stays allowed |

All but `FOR_MOVIE` turn off `isApplyEditResult` of the form edit effect of the
model tracks (form animation, not needed by us). Field and flag agree in all 27
scenes. [checked]

## 1.3 A scene: `CSceneSource` (version 3)

| field | new value |
| --- | --- |
| `sceneName` | "new scene" by the menu, "Scene1" in a new project |
| `canvas` | `CImageCanvas`: `pixelWidth` 1280, `pixelHeight` 720, `background` |
| `guid` | new |
| `tag` | "" |
| `trackSourceSet` | `_sources`: every track of the scene, flat, root first |
| `rootTrack` | the root group, 1.5 |
| `movieInfo` | 1.4 |
| `_animation` | the document |
| `marker` | map frame → text, empty |
| `defaultParameterCurveType` | `SMOOTH` |
| `defaultPartCurveType` | `STEP` |
| `fixAspect` | true |
| `targetVersion` | that of the animation |
| `lockMarker` | false |
| `onionSkinMarker`, `lockOnionSkinMarker` | empty list, false |
| attribute `exportMotionFile` | true |
| `parameterBookmarkCarrierTrackSet` | `_owner` = the scene, `_trackSortInfo` empty |
| attribute `loopMotionEditAssist` | false |
| `paramCtrlCalculationOrderSet` | written only with content |

When reading: a missing `targetVersion` is `FOR_UNITY_SDK` if the scene is
restricted, else `FOR_SDK`; `exportMotionFile` true; loop assist false.

A new scene goes to the end of `_scenes` and gets the target rule of 1.2.
Deleting a scene removes it from the list, nothing else. A copy gets new guids
for the scene and its tracks. **[error]** The copy does not take over
`fixAspect`.

**New scene with a model** (used for "random pose" and similar; the most useful
recipe for us) [code: CAnimation.setSceneAndCreateModelTrack]: canvas = canvas
of the model; the given name, frame rate (default 30) and `duration`; work area
0..`duration`; the model track of 1.6 with `duration` of the scene; a key of
`xy` at frame 0 with the centre of the model canvas.

## 1.4 `CMvMovieInfo` (version 3)

| field | new value | meaning, limits |
| --- | --- | --- |
| attribute `durationLock` | false | the timeline does not change the length by dragging |
| `width`, `height` | 320, 240 | unused; the size is in the canvas [checked, 27 of 27] |
| `duration` | 100 | **number of the last frame**, ≥ 0 |
| `fps` | 30.0 | f64, 1..120 in the inspector |
| `workspaceStart` | 0 | first frame of the work area |
| `workspaceEnd` | 100 | last frame of the work area, inclusive; -1 = none |
| `background` | a `CColor` without content | |
| `fadeInMSec`, `fadeOutMSec` | -1, -1 | milliseconds, -1 = not set |
| `isBezierRestricted` | true, then 1.2 | |
| `isLoopMotion` | false | |
| `startFrame` | 0 | only an offset of the displayed numbers, 0..18000 in the inspector |
| `frameIndexType` | `ZERO_INDEX` | `ONE_INDEX` adds 1 to displayed numbers |

- The scene has the frames `0..duration`, that is `duration + 1` frames. The
  user interface shows and asks for the count ("length" = `duration + 1`, end of
  the work area = `workspaceEnd + 1`).
- Setters: `duration` first, because it pulls the work area in: `workspaceEnd`
  to at most `duration` (not if -1), `workspaceStart` to at most
  `duration - 1`. Start and end are clamped to `0..duration`. Setting a start
  behind the end moves the end along, and the other way round.
- "Set start/end of the work area" uses the current frame.
- Inspector: name and tag are free texts (not checked for doubles); width and
  height 16..10000, with `fixAspect` the other side is
  `round(new * old ratio)`. Changing the size moves no track. Changing `fps`
  changes only the number; no key is moved.
- Changing the length moves no key and no track. With loop assist (2.9) the
  copies are made anew for the new length.

## 1.5 Tracks: common fields

[code: ICMvTrack_Source; data: 54 tracks]

`name`, `isUserRenamed` false, `guid` new, `start` 0, `internalOffset` 0,
`duration` 50, `editable` true, `visible` true, `mute` false, `isGuide` false,
`isRepeat` false, `soloSwitch` false, `visualHandler`{track},
`soundHandler`{track}, `soundEffect` null, `visualEffect`,
`effectManager`{`effectList`}, `parentGuid`, `_sceneSource`, `userData` (map
frame → text: the events of the motion), `keys` null. Linked tracks (model,
image, sound) add `_resourceGuid`.

A track covers the frames `start .. start + duration - 1`. A track that covers a
whole scene therefore needs `duration + 1` frames; the samples have either
number. [checked]

Rules that keep the file consistent:

- The root is a `CMvTrack_Group_Source` named "Root" with the **fixed guid**
  `a769b6c2-a77d-4315-8545-66aa48c21cab` in every scene of every file [checked,
  27 of 27], `parentGuid` null, duration 50, no effects, not visible in the
  timeline.
- Every other track has `parentGuid` = guid of its group, is in that group's
  `_childTrackGuids` exactly once, and is in `trackSourceSet._sources` exactly
  once. Adding and removing change all three.
- Adding appends to the child list; the timeline always gives index 0, so a new
  track is the first row (on top, see 5.1).
- Every effect has `track`, every attribute has `track`, every value sequence
  has `attr`: back references that must point to the owner.
- After a change the reference sets the "last modified" time of the scene (not
  stored).

**Track limits** at the current frame `f`:

```
set start of the track:  duration = max(1, end - f + 1); start = f
set end of the track:    n = f - start + 1
                         n > 0: duration = n      else: start = f - 1; duration = 1
move track to frame f:   d = f - start; the whole track moves by d (2.4)
```

[code: command handlers; ICMvTrack_Source.end] The first two do not touch keys.

## 1.6 A model track: `CMvTrack_Live2DModel_Source`

[code: Companion factory, InternalCtrl_TimelinePalette; data]

1. Name = file name without extension.
2. Resource: the entry whose file equals this file, otherwise a new
   `CResource_Linked_Model` (1.8). `_resourceGuid` = its guid.
3. Effects, in the stored order:
   `CMvEffect_EyeBlink` (only if the model's group `EyeBlink` has parameters),
   `CMvEffect_LipSync` (only if `LipSync` has), `CMvEffect_Live2DParameter`,
   `CMvEffect_Live2DPartsVisible`, `CMvEffect_VisualDefault`. A
   `CMvEffect_ParamCtrlGroups` comes before them only if the track has such
   groups. All 27 sample tracks have this order. [checked]
4. Insert into the root at index 0.

Fields after the linked track's: `keyParamEffect`, `partsVisibleEffect`,
`lipSyncEffect`, `eyeBlinkEffect` (references to the effects of the list, null
if missing), `formEditEffect` null, `formAnimationSet`{`formMapOnGlobal`,
`formMapOnLocal`, `trackSource`}, `bounds` (0, 0, width, height of the model
canvas), `parameterBookmarkLabelSet`{`labels` empty}; `paramCtrlGroupEffect` and
`paramCtrlGroupSet` only with content.

Length: a track dropped on a scene keeps the default 50; "scene with a model"
sets the length of the scene. [code; that nothing stretches a dropped track
later is derived from the list of callers] We should use the whole scene.

### Effects

Fields: `id`, `isActive` true, `canDelete`, `attrList`, `attrMap` (id → the same
attributes), `track`.

| effect | id | `canDelete` |
| --- | --- | --- |
| parameters | `Effects:Live2DParam` | false |
| parts | `live2DPartsOpacity_` (old files `live2DPartsOpacity:`) | false |
| lip sync | `Effects:LipSync` | true |
| eye blink | `Effects:EyeBlink` | true |
| placement | `VisualDefault` | false |
| sound | `SoundDefault` | false |

The parameter effect also has `parameterGroupList`, one `CMvParameter_Group` per
parameter group of the model, the root group included: `guid` = guid of the
group, `isShyMode`, `isFreezeMode` false, `id`, `attrFrameStep` null.

### Attributes

Common: `isShyMode` false (true = hidden), `isFreezeMode` false, `id`, `name`,
`guid`, `isActive` true, `adaptType`{`text`} (`Absolute` or `Relative`),
`optionParam`, `track`. `CMvAttrF` adds `valueData`, `rangeMin`, `rangeMax`,
`isRepeat`, `repeatMin`, `repeatMax` (∓ the largest f64 if not repeating),
`linked_keyFormsForObject`. `CMvAttrI`: `valueData`, whole `rangeMin`,
`rangeMax`. `CMvAttrPt`: `valueDataXY`.

**Parameters**: depth first through the tree of parameter groups. `CMvAttrF`,
`Absolute`, `CMutableSequence`; id `live2dParam_` + parameter id; name, range and
guid of the parameter; `baseValue` = default value. Repeating parameters:
`isRepeat` true, range ∓ the largest f64, `repeatMin/Max` = range of the
parameter. `optionParam`: `KEY_PARAM_ID` = the id as `CParameterId`,
`KEY_ATTR_FADE_IN` -1, `KEY_ATTR_FADE_OUT` -1.

**Parts**: depth first without the root part (2 of 9 checked tracks have an
additional first attribute for the root part, `live2DPartsOpacity___RootPart__`;
read and keep it, do not create it). `CMvAttrF`, `Absolute`,
`CMutableSequence`; id `live2DPartsOpacity_` + part id; range 0..1; `baseValue`
1 if the part is visible in the model, else 0; guid of the part; `optionParam`:
`KEY_PARTS_VISIBLE_ID` = the id as `CPartId`. (Parts that are added later get a
plain text there. Read both.)

**Eye blink** (`Relative`): `eyeOpen` 1 (0..1), `effectLevel` 100 (0..100), both
`CMutableSequence`. The effect has `effectParameterAttrIds` = `live2dParam_ID` of
the group's parameters **in the order of the model's parameter list**, `invert`
false, `relative` true.

**Lip sync** (`Relative`): `soundLevel` 0 (0..1, `CMutableSequence`),
`lipSyncScale` 2 (-4..4, `CFixedSequence`), `lipSyncBase` 0 (0..1,
`CFixedSequence`), `lipSyncLevel` 100 (0..100, `CMutableSequence`). The effect
has `effectParameterAttrIds`, `syncTrackGuid` null, `isInvert` false,
`isRelative` true.

**Placement** (`Relative`), in this order:

| id | new value | range, kind |
| --- | --- | --- |
| `xy` | centre of the scene | `CMvAttrPt` |
| `scalex`, `scaley` | 100, 100 | percent |
| `rotate` | 0 | degrees |
| `shear` | 0 | |
| `anchor` | centre of the picture (model canvas, image) | `CMvAttrPt` |
| `opacity` | 1 | 0..1 |
| `artPathWidth` | 100 | percent |
| `frameStep` | 1 | whole, 0..100, `CIntSequence` |

Older files have `frameStep` before `artPathWidth`, ranges of ∓ infinity, and
some have an opacity range 0..100. The reference shows a warning for files with a
format version below 301000000 whose opacity is above 1.

Checked on all samples: 1540 parameter attributes, 827 part attributes, 27 effects
each of eye blink, lip sync and placement have the kinds, ids, ranges and
options above (4 parameters of `simple_t01` have only `KEY_PARAM_ID`).

## 1.7 Other tracks

**Image** (`CMvTrack_Image_Source`): name = file name without extension;
`CResource_Linked_Image`; `duration` = `(int) fps`, one second; one placement
effect with the anchor in the centre of the image; root, index 0.

**Sound** (`CMvTrack_JavaSoundTrack_Source`): fields `speed` 100.0, `startFrame`
0, `defaultVolume`; effect `SoundDefault` with the attribute `volume` (dB, 0,
range -48..6, `CFixedSequence`, `Absolute`);
`duration = max(1, (int)(seconds * speed * 0.01 * fps))`; root, index 0.

**Group** (`CMvTrack_Group_Source`): `_childTrackGuids`, `bounds` (0, 0, 640,
480 by the class; the size of the scene when made in the timeline); a placement
effect; root, index 0.

**Image sequence** (`CMvTrack_GuideImage_Source`, `CResource_Linked_GuideImages`) [code]:
the folder is linked, not each file. Files belong together when their names begin like
the first one without the digits at its end; they are sorted by that number, and numbers
that are missing are empty pictures. The placement effect has its anchor in the centre of
the first picture; a second effect `CMvEffect_GuideImageDefault` has the curve
`guideimageno` ("Time Remapping", `Absolute`, range 0..n-1). `isGuide` marks tracks to
draw after, which no export contains.

**Scene** (`CMvTrack_Scene_Source`) [code]: fields `resourceGuid` (the guid of the scene),
`isWorkAreaReferenced`, `startFrame`, `sceneTrackEffect` (null, or with a time remap a
`CMvEffect_SceneTrackDefault` with the curve `sceneFrameNo`, which then also is the first
effect of the track). Anchor in the centre of the inner scene, scale 100 %. A remapped
track is mute.

**Scenes from sounds** (command `CREATE_SCENE_FROM_SOUNDS`): per sound a scene
with the name of the file, 30 frames per second (not the rate of the current
scene), the canvas of the current scene, a model track whose `xy`, `anchor` and
scale are copied from the current scene's track of that model, the sound at
index 0, keys for lip sync (4.3), and length of scene, work area and model track
= length of the sound.

**Import of scenes from another project**: tracks are copied with new guids; a
linked file is looked up by its file name in the resources of the target
project, otherwise the entry for its path or a new one is used.

## 1.8 Links to files

[code: CResourceManager, CResourceGroup, CResourceData, ACResource_File; data]

```
CResourceManager
  rootGroup            CResourceGroup, parentGuid null, name "素材データ",
                       fixed guid 2d05fd78-9ac1-4eb0-bb6a-5cf21147e7b7 [4 of 4 files]
                       _childGuids: guids of resources and groups in it
  _resourceRefList     CResourceData, one per file
  resourceGuidMap      guid → the same CResourceData
  _resourceGroupList   groups made by the user (not the root)
  resourceGroupGuidMap
  _sceneSource         the scene that was open last
CResourceData
  parentGuid           guid of the group; _resourceManager
  customName           null, or a name given by the user
  resourceRef          CResource_Linked_Model | _Image | _Sound ...
                         srcFile  absolute path
                         guid     new; the track's _resourceGuid
                         name     file name with extension
```

- The guid of an entry is the guid of its `resourceRef`: four places (list of
  the group, map key, `resourceRef.guid`, `_resourceGuid` of the tracks) must
  agree. The map is rebuilt when an entry is not found.
- Entries are shared: the same file means the same entry (`srcFile` equal).
- Setting `srcFile` also sets `name`.

**Finding a file when a project is opened** [code: movie.res.a]:

1. The path relative to the folder of the project **where it was saved**
   (`CAnimation.file`), applied to the folder where it is now.
2. The stored absolute path.
3. A folder that the user chose for another missing file of the same old folder.
4. A question to the user.

So a project that is moved together with its models stays intact, and step 1 wins
over 2. For us: write `file` and `srcFile` as a consistent pair of absolute
paths.

---

# 2. Keys

The rules of one curve (new key, moved key, removed key, change of type, handles)
are in `13-curves.md` B.6. Here: the commands on top of them.

## 2.1 Where keys live

| attribute | sequence | keys |
| --- | --- | --- |
| `CMvAttrF` | `CMutableSequence` | `points` (`CBezierPt`) + `curveTypes`, one per key |
| `CMvAttrF`, no animation possible | `CFixedSequence` | none, only `baseValue` |
| `CMvAttrI` (`frameStep`) | `CIntSequence` | `points` (`CSeqPt`: `pos`, value) |
| `CMvAttrPt` (`xy`, `anchor`) | `CXY_TNSSequence` | `points` (`CPtTNS`: x, y, `pos`, `isCorner`) |

No keys: the attribute has its `baseValue` (`basePt`) everywhere. The first key
makes the base value meaningless, removing the last one brings it back. Setting
a value in the inspector always sets a key at the current frame, never the base
value.

- `CIntSequence` holds the value of the last key until the next one; before the
  first key the first value. Set = insert or replace, remove = drop. No types.
- `CXY_TNSSequence`: set and remove likewise. The way between keys is computed
  from the keys alone:

```
n = 1: constant.  n = 2: straight, constant speed.
n >= 3:  P_i, t_i;  dt_i = t_{i+1} - t_i;  unit(v) = v / |v|
  m_i (inner) = unit( unit(P_{i+1} - P_i) - unit(P_{i-1} - P_i) )
  m_0         = ( 3 (P_1 - P_0) / dt_0 - m_1 ) / 2
  m_{n-1}     = ( 3 (P_{n-1} - P_{n-2}) / dt_{n-2} - m_{n-2} ) / 2
  repeat 3 times, all from the old values:
     out(i) = ( 3 (P_{i+1} - P_i) / dt_i     - m_{i+1} ) / 2
     in(i)  = ( 3 (P_i - P_{i-1}) / dt_{i-1} - m_{i-1} ) / 2
     m_i     = ( in(i) dt_i + out(i) dt_{i-1} ) / (dt_{i-1} + dt_i)
     m_0 = out(0);  m_{n-1} = in(n-1)
     then for inner i:  A = |P_i - P_{i-1}|² / dt_{i-1}
                        B = |P_{i+1} - P_i|² / dt_i
                        if A + B != 0:  m_i *= 4 A B / (A + B)²
  segment i: cubic with the control points
     P_i,  P_i + m_i dt_i / 3,  P_{i+1} - m_{i+1} dt_i / 3,  P_{i+1}
  point at frame f: parameter u = (f - t_i) / dt_i of this cubic
```

  [code: attr.xy.a; not tested against output] Points are computed at whole
  frames; between two frames linear. `isCorner` keeps two tangents at a key; the
  reference never sets it and no sample has it (52 points). [checked] Ignore it.
  There is no kind of curve for a point, so the reference cannot store a step. Ours: `set_keys`
  makes one with a second key on the neighbouring frame (two equal points in a row have no
  tangent, so nothing moves between them) and refuses linear, bezier and handles.

**Frame step** (`frameStep` of the placement effect, or `attrFrameStep` of a
parameter group, which wins for its parameters): makes the motion jerky on
purpose. Curves are read at another frame:

```
no keys: f stays (the base value has no effect)
k = last key with frame <= f (none: f stays), s = its value
s = 0: read at k          else: read at k + floor((f - k) / s) * s
```

"Set key for the whole effect or track" leaves the frame step out (a setting, on
by default).

## 2.2 Set or remove a key by command

- *Toggle* on one attribute: key present → remove, else add with the value of
  the curve at this frame.
- *On an effect, track or group* (with children): if none of the attributes has a
  key at this frame, all editable ones get one, else the key is removed
  everywhere.
- Not editable: a locked track or parent (`editable`), or a frozen attribute
  while freezing is on (2.7). Such attributes are left out silently.

## 2.3 Copy, cut, paste

**Timeline** [code: Utils.f]. Copying remembers the selected frame range
`h..i` and per attribute row: id, frames, values, types, and for each pair of
neighbouring copied keys the two inner handles; also the range of the attribute.

**Paste** at the frame `c` (the current one or a given one) [code: Utils.f, one
method read as bytecode]: the target is the first selected track, or the track of
the current row. Each copied row goes to the attribute **with the same id** (old
and new prefixes of parameter and part ids count as equal), so it works between
tracks, scenes and models; ids that the target does not have are left out.

```
for each matched attribute that is editable:
   remove all target keys in c .. c + (i - h)
   for each copied key at k:  set (c + k - h, value, its type)
      give the segments of this key the default handle length (a third), but not
      before the first and not after the last pasted key;
      then the remembered inner handles, shifted by c - h, values unchanged
   update
```

Values are not adapted; the clip of 13-curves B.3 applies.

**Paste to other attributes** (a command of its own): the number of selected rows
must equal the number of copied rows, and rows are matched **by order, not by
id**. The same steps, with `mode(value)` for keys and handles:

```
if some target's range differs from its source's, ask once for all:
   as it is | clamp to the target's range | scale linearly from range to range
                                            (the last one is preselected)
```

A source range of length 0 leaves the value. Repeating parameters, `scalex`,
`scaley` and form edit attributes are left out with a message, as source and as
target, because they have no range.

**Graph editor** [code: Utils.d]. One curve; handles are kept normalized as in
B.6. Keys in `c .. c + (end - begin)` of the target are removed first. Values are
**always** scaled from the source attribute's range to the target's, if the
source range is over 0.01: `v' = lo_t + (v - lo_s) / (hi_s - lo_s) * (hi_t - lo_t)`,
handle offsets by the same factor.

**Delete a range**: removes every key in `h..i` of the selected rows, also those
with frames that are not shown.

## 2.4 Move

Selected keys: all are taken out, then each is put in at `frame + d` with its
value (graph editor: `+ dv`), type and normalized handles. Keys that were not
selected and lie on a target frame are replaced. One `update` at the end.

A whole track (`move track to the indicator`, dragging the bar) [code: V]:
`start += d`; sound and scene tracks also `startFrame += d`; all keys of all
attributes with their handles, the frame steps of parameter groups and the
frames of `userData` `+= d`; children of a group too. A track that is locked is
skipped. Dragging only the ends of the bar changes `start` and `duration`, no
keys.

## 2.5 Scale and reverse

**Scale by percent `p`** (timeline) [code: Utils.f]:

```
n = (int)((i - h) * p * 0.01)
remember keys (frame, value, type) of the selected rows in h..i
remove the keys in h .. h + n
set each at h + (int)((k - h) * p * 0.01), in order
```

**[error]** With `p < 100` the old keys in `h + n + 1 .. i` stay. With both cases
later keys overwrite earlier ones that round to the same frame, and `BEZIER`
handles are lost (reset by the insertion). Better: remove `h..max(i, h+n)`, and
use the rule of the box below.

**Box in the graph editor** (scale and mirror in both directions, one curve)
[code: Utils.d]. A box around the selected keys is dragged from `(x1, y1, x2, y2)`
to `(x1', y1', x2', y2')`; the sides may pass each other:

```
g(x) = x1' + (x - x1) / (x2 - x1) * (x2' - x1')       a width below 0.001 counts as 1
the same for values
keys and both handles go through g;  a new frame = round(g(k))
new keys in ascending order of g: if a frame is not greater than the one before,
    it is the one before + 1                            (no key gets lost)
all selected keys are taken out, then put in; others on the same frame go
mirrored in time (new width < 0):
    prev and next of a key change places
    key j gets the type of the selected key before it (the first: of the last one)
then update
```

So *reverse in time* = this with `x1' = x2`, `x2' = x1`. *Reverse the values*
(timeline command) is another rule: for each key in the range
`v' = clamp(2 * base - v, rangeMin, rangeMax)`, mirrored at the **default value**
of the attribute, not at the middle of the range; types stay. Only `CMvAttrF`;
others are reported.

## 2.6 Bake and thin out

*One key per frame, straight*: values at all frames of the range are read, all
keys removed, one `LINEAR` key per frame set.

*One key per frame, cubic*: the same with `BEZIER`; the four values at
`f, f+1/3, f+2/3, f+1` give the handles by the formula of 4.4 (cubic through four
points).

*Thin out keys* in a range (at least 3 frames long): keys are set at both ends if missing,
the curve is computed anew by 4.4 (fit) and 4.5 (thinning), and the part inside
of the range replaces the old keys; the outer handles of both end keys stay. If
the number of keys in the range does not change, nothing is done.

## 2.7 Freeze

[code: Utils.c, ICMvAttr.isEditable] Freezing holds attributes still while the
rest plays, to pose against a fixed picture.

- Stored: `isFreezeMode` of each attribute and of each parameter group (not of
  the root group). The scene's switch (freezing on) and the frozen frame are
  **not** stored: after loading nothing is frozen, only marked.
- While the switch is on, marked attributes are read at the frame where it was
  turned on, and cannot be edited. Neither motion export (except by its option)
  nor rendering of a loaded project is affected.
- Commands: *all* marks every parameter, part and placement attribute except the
  frame step, and turns the switch on. *Selected* / *not selected*: clears all
  marks, sets these, turns the switch on. A parameter group is marked by
  "selected" if it is selected, by "not selected" if all its attributes are.
  *Unfreeze all* clears the marks and the switch.

Headless: only the marks are worth a command.

## 2.8 Fades, markers, events

**Fades.** In milliseconds; the dialog takes seconds: `(int)(s * 1000)`, empty =
-1 = not set. Two places:

- scene: `movieInfo.fadeInMSec`, `fadeOutMSec`;
- attribute: `optionParam` `KEY_ATTR_FADE_IN`, `KEY_ATTR_FADE_OUT`, whole
  numbers. Only `CMvAttrF`. The dialog offers "scene", "selected attributes" and
  "attributes in the selected area" (preselected).

*Copy fades to other scenes* (`REFLECT_FADE`): from one model track to chosen
scenes: both numbers of the scene, and for every model track there **with the
same model file** the two options of every attribute with the same id (only if
the source has both options). Attributes missing there are left out.

**Markers**: `scene.marker`, frame → text. Setting an empty text removes the
marker. Moving one onto another replaces it. `lockMarker` blocks changes in the
user interface only. Markers have no effect on playing or export.

**Events** of a motion are `userData` of the model track (frame → text), the
same map logic.

**Part opacity**: an ordinary curve 0..1 with the default type
`defaultPartCurveType` (`STEP`), values rounded to 2 decimals. The visibility of
the part in the model only gives the base value.

## 2.9 Loop editing support

`loopMotionEditAssist` of a scene [code: loopAnimation.a]. While it is on, the
keys outside of the scene are copies made by the program, so that smooth curves
pass the ends of a loop evenly. With `D = duration + 1`:

```
after every change, for every CMvAttrF, CMvAttrI, CMvAttrPt sequence of the model,
image, group and scene tracks (parameters, parts, placement, lip sync, eye blink,
parameter control groups):
    M = keys with 0 <= frame <= duration
    sequence = (M shifted by -D) + M + (M shifted by +D),  types and handles too
    update
```

- Editing inside of a copy works the same way from that copy: `M` is taken from
  the third where the edit was.
- Turning it on throws away all keys outside of `0..duration` and makes the
  copies. Turning it off keeps the copies as ordinary keys.
- Changing the length from `d` to `d'`: `M` = keys in `0..min(d, d')`, then
  copies with the new `D`.
- A selection cannot be moved over the border of a third.

Checked: `ren_t01` has one such scene; all 71 sequences with keys (parameters,
parts, placement) equal this rule exactly. For us: every key command has to end
with this step when the flag is set; without it the project shows stale copies.

---

# 3. Import of motions, replacing files

## 3.1 `motion3.json` into a model track

[code: animation.io.s; started from the menu of a selected model track] The file
is read into the existing track; no new scene. The checks: `Version` must be 3,
otherwise a message and nothing changes.

```
F = Meta.Fps, T = Meta.Duration
UserData: for each entry with a number Time and a text Value:
    userData[(int)(f32(Time) * F)] = Value
for the effects parameters, parts, placement, lip sync, eye blink:
  for each attribute:
    name = parameter id | part id | "Opacity" | "LipSync" | "EyeBlink"
           (of placement only opacity, of lip sync only soundLevel, of blinking only eyeOpen)
    curve = the first curve of the file with Id = name            (Target is not looked at)
    no such curve: the attribute keeps its keys
    else: clear the keys, read the segments, then the fades
movieInfo.duration = round(T * F)
FadeInTime or FadeOutTime >= 0 in Meta: both scene fades = (int)(s * 1000), a missing one = -1
loop assist (2.9), update
```

Segments: the first point is a key at frame **0** (its time is not read). Each
segment adds a key at `round(time * F)` with the value; the type of a key is the
type of the segment that follows it: 0 `LINEAR`, 1 `BEZIER`, 2 `STEP`,
3 `INVERSE_STEP`; the last key gets `SMOOTH`. Handles of a cubic segment:
`x = (f32)(time * F)`, value as it is; the first belongs to `next` of the previous
key, the second to `prev` of the new one. Curve fades `FadeInTime`,
`FadeOutTime`: `(int)(s * 1000)` into the options of the attribute; missing ones
keep the old number.

Values go through the rounding of 13-curves B.6 (3 decimals, opacities 2).

What it does not do, or does wrong:

- The frame rate of the scene is not changed, while all keys are placed with the
  rate of the file. With different rates the motion plays at another speed. (The
  model viewer sets `fps` itself after reading.) Ours should set the rate or
  convert.
- `AreBeziersRestricted` is ignored in the timeline; the flag of the scene
  stays, so a restricted scene moves the handles of a free motion to the thirds.
- **[error]** Events are cut off, not rounded. Exported times have three
  decimals, so 838 of the first 1800 frames at 30 or 60 frames per second (600
  at 24) come back one frame early. [checked by calculation] Use rounding.
- **[error]** A part and a parameter with the same id get the same curve. Compare
  `Target` too.
- **[error]** Two points that round to the same frame: the later one replaces the
  earlier; if that happens with the first key, the attribute is left half read.
- The work area only shrinks (through the setter of `duration`), it does not
  grow to the new length. The track's own `duration` stays as well.
- `Meta` counts and `Loop` are not used. Smooth curves come back as `BEZIER`:
  the shape is the same, the automatic handles are gone.

## 3.2 Replacing the model of a track

Three commands [code: appCtrlImpl.bx, Utils.I]:

| command | effect |
| --- | --- |
| reload model | read the same file again; all tracks of all scenes with this resource are updated |
| replace model file | new `srcFile` in the **resource**, then the same: every track with this resource changes |
| replace model | only the selected track: it gets the resource of the other file (existing or new); if the old resource has no user left, the user is asked whether to remove it |

Update of a track to a model (new, or changed on disk):

Name: file name without extension, unless `isUserRenamed`.

**Parameters** (old attributes `A`, model parameters `P`):

```
1 remove the attributes that match no parameter, neither by id nor by guid
2 add an attribute for each parameter that matches none, neither by id nor by guid
3 same id:    take the guid; refresh name, range, repeat, baseValue
4 same guid:  take the id;   refresh the same
5 a guid that now occurs twice: the attribute that had it before but with another
  id is dropped and reported
6 add attributes for guids that are still missing
7 order = depth first through the parameter groups; parameterGroupList anew
```

So a match by id wins over one by guid, which makes both renamed parameters and
other models with the usual ids work.

**Parts**: the same, `baseValue` from the visibility.

**Lip sync, eye blink**: the effect is removed if the model's group is empty (its
keys are lost), created if it is new, otherwise only `effectParameterAttrIds` is
made anew.

Kept: all keys and types of matched attributes, `optionParam`, freeze and hide
marks, placement. Lost: keys of removed attributes, without a question. Not
adapted: values to another range (the clip of 13-curves B.3 cuts them at the next
update) and `xy`, scale, `anchor` for another canvas size; only `bounds` is set to
the new canvas. Ours should list what is lost before it does it.

Checked: in `ren_t01` and `simple_t01`, whose model files are at hand, all 608
parameter attributes (9 tracks) have the id, name, range, guid of the model, the
default value as `baseValue`, and the depth-first order. Of 425 part attributes
424 are right; one has another base value (its part was hidden later). The parts
are in depth-first order too, two tracks with the root part in front. The
resource guids of all 27 tracks lead to an entry that is in the root group.

## 3.3 Other files

Image, sound, image sequence: the resource entry of the new file (existing or
new) goes to the track; name as above; keys, `start` and `duration` stay. Image:
the anchor stays too [unclear: not followed into the last call]. Sound: the
computed level curve for lip sync is made anew.

# 4. Generators

## 4.1 Swinging ("Yure", Auto Generation of Sway Motion)

This is a command of the **modeling** view. It makes no curves: it makes the forms
of warp deformers at three keys of a parameter. The curve of that parameter comes
from physics or by hand. [code: autoYure.e, .U, .ad, .E, .f, PanelForSingleConf]

**Settings**, stored on the warp as an extension `CAutoYureConfigExtension` with
`paramToConfigMap`: parameter guid → `AutoYureConfig`:

| field | new | range in the dialog |
| --- | --- | --- |
| `leftYureConfig`, `rightYureConfig` | two `YureDeformConfig` | |
| . `scalePercentX` (f) | 8.0 | 0..25 |
| . `scalePercentY` (f) | 6.0 | -5..20 |
| . `expandScale` (f) | 0.0 | -4..4 |
| . `decayLevel` (d) | 3.0 | 1..8 |
| `syncLeftRight` (b) | true | copies left to right |
| `rootDirection` | `TOP` | `TOP`, `RIGHT`, `BOTTOM`, `LEFT` |
| `isFlip` (b) | false | |

**Keys.** The parameter needs exactly three keys on the warp. Normal parameter: no
keys → three are added (min, middle of the range, max: 11-editing.md 1.2); three →
used as they are; any other number → question, then all removed and three added.
Blend parameter: min < 0 < max is required; the distinct keys must be three with 0
in the middle, otherwise question, removal, keys at min and max.

**Forms.** Let `k0 < k1 < k2` be the keys, the other parameters at their defaults.

```
B  = points of the form at k1, in canvas space (through all parents)
form(k0) = toParent(settle(B + offsets(left config,  left = true)))
form(k2) = toParent(settle(B + offsets(right config, left = false)))
```

`offsets`, with `tl, tr, bl, br` the corners of `B`, lattice of `rows` x `cols`
points:

```
w = |tr - tl|,  h = |br - tr|
root RIGHT or LEFT: swap (rows, cols) and (w, h)
X = max(h * scalePercentX / 100, 5)          pixels
Y = -(h * scalePercentY / 100)
R = sqrt(X*X + Y*Y);  y0 = -0.15 * Y
for j in 0..cols-1:   s = j / (cols-1)
    ys[j] = y0 + s^1.3 * (Y - y0)
    xs[j] = sqrt(R*R - ys[j]^2)
cell = w / (cols-1)
for j = cols-1 down to 1:  xs[j-1] = min(xs[j-1], cell + xs[j])
W = expand >= 0 ? w * (1 + expand/10) : w / (1 + |expand|/10)
xs[j] += (2*s - 1) * (W - w) / 2
mirror = (isFlip != left)
angle  = direction (atan2) of the root edge:
         TOP tl->tr, RIGHT tr->br, BOTTOM br->bl, LEFT bl->tl
         negative if mirror
(xs, ys) = rotated by angle
mirror: xs = reversed(-xs), ys = reversed(ys)
decay[i] = (i / (rows-1)) ^ decayLevel
point p of the lattice (row r, column c; R0 rows, C0 columns before the swap):
    TOP    i = r          j = c
    RIGHT  i = C0-1-c     j = r
    BOTTOM i = R0-1-r     j = C0-1-c
    LEFT   i = c          j = R0-1-r
    offset = (xs[j] * decay[i], ys[j] * decay[i])
if the warp is seen from behind (cross(tr - tl, br - tr) < 0):
    reverse the offsets within each row and negate them
```

`settle` keeps neighbours from crossing. In place, one group after the other:
first for every row and every start column `0 .. cols-4` the four neighbours
`a, b, c, d`: if `b` and `c` lie on different sides of the line `a-d`, the **y** of
both is put on that line (x stays); then for every column and start row
`0 .. rows-4` the same with **x** put on the line. A changed point counts for the
next group.

Checked on the 11 warps of `ren_t01.cmo3` that carry these settings (22 forms, 792
points; parents evaluated by our own rules at their defaults, points compared in canvas
space): in 5 warps all points agree within 0.02 pixels, with offsets up to 153 pixels,
mirrored warps and settled points included. A sixth agrees fully with both scales times
0.75, so it was scaled afterwards. The other five agree near the
root and differ below without a pattern [derived: forms edited by hand
afterwards]. The mapping for `LEFT` is supported only by two of these five,
`RIGHT` and `BOTTOM` by none: read in code only.

The settings are only a memory for the dialog. Nothing is computed from them on
loading.

## 4.2 Blinking

There is **no** command that makes keys for blinking [checked: users of the
attribute `eyeOpen` in the class files: motion import, evaluation, the timeline
row]. Keys are set by hand on `EyeBlink/eyeOpen` or come from the curve of a
`motion3.json` (3.1). The automatic blinking of the viewer is a random preview,
not written to a file. An own generator is therefore free in its choice.

Evaluation, needed for baking. `p` is the value of the parameter's own curve,
`f` the frame, all attributes read at `f`:

```
eye blink:  level = effectLevel * 0.01;   c = 1 - eyeOpen
  relative: q = p - c * (max - min)              invert: p + c * (max - min)
  absolute: q = max - c * (max - min)            invert: min + c * (max - min)
lip sync:   level = lipSyncLevel * 0.01
            x = clamp((soundLevel - lipSyncBase) * lipSyncScale, 0, 1)
  relative: q = p + x * (max - min)              invert: p - x * (max - min)
  absolute: q = min + x * (max - min)            invert: x is replaced by 1 - x
result = clamp(p + (q - p) * level, min, max)
```

It applies to the parameters in `effectParameterAttrIds` while the effect is
active. [code: CMvEffect_EyeBlink, CMvEffect_LipSync .calcDoubleValue]

## 4.3 Lip sync from a sound

Command "Apply Lip-sync from the Audio File"; also run for scenes made from
sounds. The dialog has two lists, model tracks and sound tracks of the scene
(first entry chosen, last track first), and **no other setting**. The model must
have a lip sync group, otherwise a message. [code: timeline.a.a, .j]

```
for f in sound.start .. sound.start + sound.duration - 1:
    remove the key at f of LipSync/soundLevel
    if (f - sound.start) is even:
        set key at f, value = level((f - sound.startFrame) / fps)
thin out by 4.6 "extremes"
```

Keys outside of the sound stay. `startFrame` is the frame of the sound's time 0;
it differs from `start` when the beginning was trimmed.

**Level** [code: MovieSoundLevel, jp.noids.movie.a.b.b]. The sound is converted
to signed 16 bit, little endian, rate and channels kept. A table with 60 values
per second, `(int)(60 * seconds)` of them, is made; `level(t)` = entry
`(int)(60 * t)` / 255, 0 outside. An entry for time `T = i / 60`:

```
n0 = (int)(rate * (T + 0.1))                     0.1 s ahead of the picture
x[0..511] = 512 values, one per 4 bytes, from frame n0:  sample / 32767
m = mean of |x|
S = (|X0| + |X256| + sum over k = 1..255 of |re Xk| + |im Xk|) / 256
      Xk = plain discrete Fourier transform of x, not scaled, no window
level = (clamp(0.75 * S, 0, 1) + 5 * m) / 2
entry = (int)(level * 255) and 255               nothing left: 0
```

Do not copy [error]: (1) `level` reaches up to 3 and the byte **wraps**: above 1
a loud sound gives a small value; clamp to 1. (2) "one per 4 bytes" is the left
channel of a stereo sound, but every second sample of a mono one. (3) At the end
of the sound the rest of `x` holds numbers of the last transform; use 0. (4) The
0.1 s ahead look like a correction for playback in the timeline; keep it only as
an option. The level curve that the timeline draws uses the same table.

## 4.4 Fitting a curve to samples

Used by "thin out" (2.6) and by baking of effects (4.7).
Tolerance `tol` = 0.005 in all calls, **absolute** in units of the value. Input:
samples `s[0..last]`, three per frame (`s[i]` at frame `i/3`); all pieces begin and
end on whole frames. [code: graphics3d.type.a.a]

```
i = 0
while i < last:
    (end, type) = piece(i)
    not BEZIER: key at i/3 with s[i] and the type
    BEZIER: list = [cubic(i, end)]
            for each entry (b, e) in turn:
                err = max over p = b, b+3, .. e of |s[p] - y((p-b)/(e-b))|
                mid = 3 * floor((b + (e-b)/2) / 3)
                err < tol or mid == b: accept, next entry
                else replace the entry by cubic(b, mid), cubic(mid, e)
            each entry: key at b/3, value s[b], BEZIER, next = its first handle;
            its second handle becomes prev of the key that follows
    i = end
key at last/3, value s[last], BEZIER
```

`y(t)` is the cubic in its parameter, right because x is at thirds.

`piece(i)`, with `a = s[i], b = s[i+3]`:

- `a != b` and `s[i+1] == s[i+2] == a` → one frame, `STEP`;
- `a != b` and `s[i+1] == s[i+2] == b` → one frame, `INVERSE_STEP`;
- else go on frame by frame, until the sign (-1, 0, 1) of the change per frame
  differs from the one before, or the next frame is a step of either kind; or to
  the end. `LINEAR` if **all** samples are within `tol` of the straight line,
  else `BEZIER`.

`cubic(b, e)` passes through four points, `p1 = s[b + (e-b)/3]`,
`p2 = s[b + 2(e-b)/3]`:

```
x1 = b + (e-b)/3      y1 = (-5 s[b] + 18 p1 -  9 p2 + 2 s[e]) / 6
x2 = e - (e-b)/3      y2 = ( 2 s[b] -  9 p1 + 18 p2 - 5 s[e]) / 6
```

A whole curve: move it so that its first key is at frame 0 (handles too), sample
`value(i/3)` up to its last key, fit, move it back.

Do not copy [error]: the **last** key never gets its `prev` handle; it stays
level with the key, so the end of the curve is bent. Set it like the others.

Tried with a script of these rules, 96 frames: a damped swing (size 30) gives 18
keys, a sine of size 1 gives 8; the largest error at whole frames is 0.0040 and
0.0030. With the last handle left level it is 0.110 and 0.082, at the end.

## 4.5 Thinning by deviation

[code: CMutableSequence.Companion.a with a list and a count] After 4.4; at most
**two** rounds, a round without a removal ends it. One round, for 3 keys or more:

```
protected = first, last, and every key strictly above or below both neighbours
kept = first key
for every inner key k with next key n:
    protected: kept = k
    else dev = max over whole frames strictly between kept and n of
               |v(f) - straight line from kept to n|
         big = max(|v(k) - v(kept)|, |v(n) - v(k)|, 0.001)
         dev <= 0.005 * big: k goes        else kept = k
remove all of them at once, with their types; update
```

The rest keep types and handles. The deviation is measured to a straight line,
so in a curve that is really bent nothing goes: this removes keys on straight
parts only. The frame rate given to it is not used.

## 4.6 Thinning to extremes

The older one, marked in the reference as "for physics, low precision", and in
use for physics and for lip sync from a sound. **No tolerance.** [code:
CMutableSequence.Companion.a with a progress]

```
v(f) for all frames from the first to the last key
keep the first and the last key, and frame f-1 whenever at f
    a rise ends or a fall ends (from rising to falling, from not rising to rising)
    a level part begins or ends (v(f) == v(f-1) exactly, or no longer)
all kept keys get the default curve type of the curve
```

Precisely, with `up` = "v rose at the last step" (true at the start), `u = v(f-1)`,
`t = v(f-2)`: up: keep if `v < u`, or exactly one of `v == u`, `u == t` holds;
not up: keep if `v > u`, or exactly one of them holds. With `BEZIER` as default
type the handles are level at a third, with `SMOOTH` they follow (13-curves).

So between two extremes only an S-shape is left. Better for ours: 4.4 with a
tolerance relative to the range of the parameter, then 4.5.
(Same two curves, level handles: 6 and 5 keys, largest error 6.6 of 30 and 0.24
of 1.)

## 4.7 Baking of effects into parameters

Command "Bake Lip-sync", and the same for lip sync and blinking in the export of
motions. For each parameter of the effect [code: timeline.Utils.V]:

```
n = (max(last key, end of track) - 1) * 3 + 1
s[i] = curve value at i/3, i = 0..n-1; inside of the track the formula of 4.2
curve of the parameter = fit(s)                       (4.4)
```

The command then removes the keys of the effect's attributes. Errors not to copy:
the last frame is missing because of the `- 1`, and keys before frame 0 are lost.

## 4.8 Baking of physics

[code: appCtrlImpl.ui.a.a] One model track with physics settings. The dialog:

| setting | default |
| --- | --- |
| list of the parameters that are outputs of physics | all on |
| way of setting keys | "Automatically create optimal curves" (4.6); other: a key in every frame |
| frame rate for baking | that of the physics settings (`settingFPS`), if set, otherwise that of the scene |
| duplicate and retain the scene | off |

If physics reads a parameter that is controlled by a target, only a hint is shown.

```
F0 = min(start of track, first key of any parameter of the track)
F1 = max(end of track,   last key of any parameter of the track)
dt = 1 / rate of the calculation
pass 1 and pass 2, the state of the pendulums goes on between them:
    chosen outputs: value = default; curve cleared, one key at F0 with the default
    tScene = tPhysics = 0
    for f in F0 .. F1    (pass 1 of a scene that does not loop: .. F1 + 100)
        all parameters = their curves at f
             (at F0 for the 100 frames after F1: the first pose is held)
        tScene += 1 / fps of the scene
        while tPhysics + dt <= tScene:
             tPhysics += dt;  one physics step of length dt
        if there was a step: record (f, value) of every chosen output
    write the records as keys, default curve type
then, for "optimal curves": 4.6 on every written curve
```

What follows from it:

- Pass 1 only settles the pendulums. A scene that **loops** runs through once, so
  pass 2 begins with the state of the end and the seam fits. Any other one holds
  the first pose for 100 frames and starts at rest.
- Values are recorded **after** the step of the frame, so at `F0` one step has
  been done already.
- If physics runs slower than the scene, frames without a step get no key.
- A step is the one of the editor (same formulas as at runtime, 07-playback). All
  input is read from the parameters, so outputs that feed a later setting work.
  An output with a weight below 100 mixes with the value that the parameter has,
  which for a chosen output is its default at the start of each frame.
- Times add up in single precision. With equal rates both sums are the same and
  every frame has one step. Ours should count steps by whole numbers.
- The pendulums are not put to rest before pass 1 (no such call): they start as
  the last preview left them. Ours: start at rest, so results can be repeated.
- [derived] The physics of the model stays on. At runtime it overwrites a baked
  output (weight 100), so a baked motion is for models played without physics.

# 5. Rendering a scene

## 5.1 Order

Children of a group are listed from index 0; index 0 is the first row of the
timeline and is drawn **last**, on top. [code: CMvTrack_Group_Instance (each
track gets a running number `z` in list order and is sorted by `-z`, ascending),
component.a.b, rendering.e]

```
draw(group):  for child in reversed(children): draw picture of child, blend it
```

The number `transform.z` that is given to model tracks elsewhere is not what
decides. Sound tracks draw nothing. No sample has two visual tracks in one
scene, so the order is read in code only.

**Every track is a picture of its own** [code: ICMvTrack_Instance,
GGroupRenderer, shader `groupRendering`]: it is drawn into an empty transparent
buffer of the size of the output, and this buffer is put onto what is below with
the plain formula for premultiplied colors, `dst = src * o + dst * (1 - src.a * o)`,
`o` = opacity of the track, clamped to 0..1. Hence:

- Opacity fades the finished picture, never mesh by mesh. (The opacity of a mesh
  or part inside of the model still works as in the model.)
- Meshes that add or multiply act **only on the picture of their own track**, not
  on tracks below.
- A group is such a picture made of the pictures of its children, so its opacity
  multiplies with theirs. The same for a scene used as a track.
- Tracks have no blend modes.

## 5.2 Placement and visibility

Matrix of a track, applied to points of its own space (model: canvas pixels;
image: pixels, `(0,0)` upper left; group and scene: pixels of the scene), `y` down:

```
M = T(xy) * R(rotate) * Shear(shear, 0) * S(scalex/100, scaley/100) * T(-anchor)
Shear: x' = x + shear * y       R: positive angles turn clockwise on the screen
to the scene = M(root) ... M(parent) * M(track)            the root has none
```

[code: CVisualHandler.a, CMvTrack_Group_Instance.setupTransform; the direction
follows from `y` down, derived] All values at the frame of the scene after "frame
step" (2.1), only `opacity` at the plain frame. Positions are frames of the
scene: `start` and `internalOffset` do **not** shift the curves of a track.

Moving the anchor to `a'` on the same picture: `xy' = M * a'`. The command sets
keys for both at the current frame.

A track is drawn at frame `f` if all of this holds:

- `start <= f <= start + duration - 1`. For the group around it the same; the
  root has no limits.
- `soloOrVisible`: its `visible` is on, and either no visible track of the scene
  has `soloSwitch`, or the track itself or a group around it has it.
- For groups only `visible` counts, not solo; a hidden group hides its content.
- Image sequences marked `isGuide` are left out of exports. No other kind of
  track looks at the mark.
- Its file is there.

**Image sequence**: the picture with the number `(int)(value of guideimageno)`;
outside of the list the **last** one.

**Scene as a track** [code: CMvTrack_Scene_Source.getLocalPos]: the inner frame is

```
g = f
isRepeat:  a, b = first and last inner frame (start, startFrame + inner length;
                  with time remap the first and last key)
           g = (f - a) mod (b - a + 1) + a
time remap (sceneFrameNo): value of that curve at g, minus the startFrame of the scene
else:      g - startFrame of the track + (isWorkAreaReferenced ? workspaceStart : 0)
```

`f` has the frame step applied. It counts in frames, **not** in time: an inner
scene with another frame rate plays at the wrong speed (the reference warns when
it is added). Outside of `0..duration` (or the work area) of the inner scene
nothing is drawn. The inner canvas has its own size; it does not clip: the inner scene
is a child like any other, and none of its classes knows a frame [code:
CMvTrack_Scene_Instance, CSceneInstance].

Sounds of the inner scene are heard once, also when it repeats, moved by `startFrame -
workspaceStart` and cut by the scene track and, if it is set, by the work area [code].
Physics does not move the models of an inner scene [code].

**Size of the output** other than the canvas: the whole scene is scaled by
`out width / width` and `out height / height`, drawn at that size, not resampled
(GIF with "high quality": twice the size, then reduced).

## 5.3 Which frames a file contains

First and last frame are **inclusive**. [code: appCtrlImpl.a, .w, .A, .u;
dialogs ui.d, animation.io.a]

| | all | work area | default choice |
| --- | --- | --- | --- |
| video | `0 .. duration` | `workspaceStart .. workspaceEnd` | work area |
| PNG sequence | `0 .. duration` | the same | all; also: current frame, a range (its end is limited to `duration`) |
| GIF | `0 .. duration - 1` | `workspaceStart .. workspaceEnd` | all |

`workspaceEnd = -1`: video uses `duration - 1`; GIF and PNG take the -1 as it is
and nothing useful comes out [error]. By 1.4 a scene has `duration + 1` frames, so GIF "all"
loses the last one. For a scene that loops this is right by chance (frame
`duration` shows frame 0 again), while a looping video repeats one frame. Ours:
one rule for all formats, all frames `0..duration`, and for `isLoopMotion`
without the last one if the file is meant to repeat.

**PNG**: one picture per frame of the scene, no conversion of the rate. Name
`<scene>_%0Nd.png`, the displayed frame number (`f + startFrame`, `+ 1` for
`ONE_INDEX`) or a counter with a start of choice; N at least 3. Transparent
unless the canvas is shown.

**Video**: the frames are written as pictures at the rate of the scene, cut to a
whole number (`fpsInt`: 29.97 becomes 29 [error]), and the encoder then changes
to the rate of the dialog (default: that of the scene) by repeating or dropping
pictures. No frame is drawn in between. Background black unless "Show Canvas".

Sounds of the video, per sound track that is not muted and visible with all
groups around it (`F, L` = first and last frame, `zero` = its `startFrame`):

```
b = max(zero, start of the track and of all groups around it, F)
e = min(zero + length of the sound - 1, end of the track and of its groups, L)
used if b < e:  begins in the sound at (b - zero) / fpsInt
                lasts (e - b) / fpsInt            one frame short [error]
                placed at (b - F) / fpsInt        F = 0 for "all"
volume = base value of `volume` in dB, constant
```

`speed` of the track is not applied [code: not used there]. All are mixed to
stereo; 31 at most.

**GIF**: rate of the dialog, default `min(fpsInt, 16)`.

```
step = fps / rate
picture 0 = frame F;   p = F + step
while p <= L:  picture of frame min((int)(p + 0.5), L);  p += step
a picture equal to the one before is left out
shown frames of a picture = frame number of the next one - its own
                            (the last one: up to L inclusive)
delay = (int)(0.5 + 1000 * shown / fps) ms, stored as delay / 10, cut off
```

So the pictures are the nearest frames of the scene, not evenly spaced (30 → 16:
frames 0, 2, 4, 6, 8, 9, 11, 13), but each keeps its true time. Do not copy
[error]: cutting off to hundredths makes the file run too fast. Calculated for 3
seconds: 2.70 s for 30 → 16 and 30 → 30, 2.76 s for 60 → 16, 2.88 s for 24 → 16.
Carry the rest over to the next picture. With a rate above that of the scene
frames double; they are found equal and dropped, which does no harm.

Fades of the motion (`fadeInMSec`, `fadeOutMSec`) and physics have no effect on
these pictures [derived: neither is used by the update of the tracks]; to have
physics in a video it must be baked first (4.8).

---

# What this project does differently

`crates/edit/src/animation/`, `crates/cli/src/timeline.rs`.

- Curves are solved exactly (to 1e-7 frames) when keys are divided, fitted or
  baked. Players and the reference stop at 1 % of a frame.
- Values of new keys have three decimals, handles are not rounded.
- Setting, moving, stretching and pasting keys go through one function, so
  copies of a looping scene and handles at thirds are always kept up to date.
- Lip sync takes the loudness of every second frame and then thins the keys out
  (deviation 0.02), instead of a key per syllable; blinking is irregular, but
  the same for the same seed.
- Baked physics makes steps of at most 1/60 second, like our player, unless the
  physics has a rate of its own. With steps of the scene (30 per second) the hair
  of the sample swings about half as far as in a game that runs at 60.
  *Measured: baked and played values of the sample differ by 0.006 at most,
  which is what thinning allows.*
- A track that is baked stays on its physics in players that have physics; the
  description of the operation says so.
- The rate of a GIF is that of the scene, at most 30, and rests of the delays are
  carried over.
- Movies are converted with the matrix of BT.709 and say so. Without a tag players guess
  by the size of the picture. *Checked: decoded colors match those of the PNG.*
- Values of a scene as `.json` have those of physics, too, with `--physics`.
- Scenes can be drawn between frames, for movies with another rate.
- Image sequences and scenes as tracks (`nested.rs`): the pictures have to be PNG files.
  A scene that would contain itself is refused, and so is deleting a scene that another
  one shows; scenes that come from another project bring the scenes they show. With
  `--physics` inner scenes swing, too, which they do not in the reference. A work area
  that ends before it begins counts as the whole scene.
  *Checked: the reference reads and writes such a project without a new complaint; the
  frames shown at a rate, backwards and in repeats are those of the rules in 5.2.*
- Blinking in a scene closes the eyes by a share of the range of the parameter,
  while a player multiplies the value. With a range up to 1.2 these are not the
  same (0.13 at most in the sample). This is so in the reference, too; we keep
  the rule of the editor for scenes and that of the player for motions.

# Open points

- Single points marked [unclear] in the text of sections 1 to 3 and 5.2.
- Order of tracks, opacity of groups, solo: read in code; no sample has more than
  one visual track per scene.
- Yure with root `RIGHT` or `BOTTOM` (`LEFT` only weakly checked), `isFlip`, `expandScale` other than 0, and
  blend parameters: read in code, no sample.
- Sound level, lip sync keys, physics baking and the frames of video and GIF:
  read in code; there is no output of the reference to compare with.
