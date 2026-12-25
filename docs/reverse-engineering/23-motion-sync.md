# Motion sync (Cubism 5.3.05)

Settings in the project, `.motionsync3.json`, the bake in the animation
workspace, what the reference's analysis engine returns, and ours, which takes
its place (part 7).

Marks: **[code: Class]** read in the class. **[data]** seen in a file.
**[ran]** measured by running the reference's own class or library.
**[derived]** follows by reasoning. **[unclear]** not settled.
Class names without a package are in `com.live2d.cubism.doc.model.motionSync`
(or its subpackage `data`). Names like `a.b` are obfuscated; "ui" stands for
`com.live2d.cubism.appCtrlImpl.ui.motionSync`.

## 0. Overview

- A model has a set of *motion sync settings*. A setting says which model
  parameters move (usually the mouth), which value each has for each of six
  mouth shapes, and how strongly the result is mixed and smoothed.
- The six shapes ("audio parameters") are always `Silence`, `A`, `I`, `U`, `E`,
  `O`, in this order.
- An engine (CRI LipSync, native library) hears 10 ms of sound at a time and
  returns the *finished parameter values*: shape weights times targets.
- Export writes `NAME.motionsync3.json` and names it in `model3.json`. The sound
  is then analysed at run time by the SDK's plug-in.
- In the animation workspace the same analysis is *baked* into ordinary
  parameter keys. There is no motion sync track or effect in `.can3`.


---

## 1. In the project (`.cmo3`)

### 1.1 Place and XML

`CModelSource` writes the field `motionSyncSettingsSet` last. Missing when
reading: an empty set. [code: CModelSource; data: three projects, all empty]

Empty set [data]:

```xml
<CMotionSyncSettingSourceSet xs.n="motionSyncSettingsSet">
  <linked_set xs.n="_settingSourceSetMotionSync" count="0" />
</CMotionSyncSettingSourceSet>
```

One setting, written by the reference's own serializer and shortened [ran]:

```xml
<CMotionSyncSettingSource>
  <CMotionSyncSettingId xs.n="id" idstr="MotionSyncSetting" />
  <s xs.n="name">Lip</s>
  <CEMotionSyncVersion xs.n="motionSyncVersion" v="MOTION_SYNC_1" />
  <CMotionSyncSettingGuid xs.n="guid" uuid="..." note="(no debug info)" />
  <MotionSyncPostProcSetting xs.n="postProcessingSetting">
    <f xs.n="blendPercentage">0.5</f>
    <i xs.n="smoothAmount">60</i>
    <f xs.n="sampleRate">30.0</f>
  </MotionSyncPostProcSetting>
  <MotionSyncMappingSetting xs.n="mapping">
    <SyncType xs.n="syncType" v="CRI" />
    <array_list xs.n="cubismParameters" count="2">
      <SyncCubismParam>
        <SyncCubismParamGuid xs.n="guid" uuid="..." note="(no debug info)" />
        <s xs.n="parameterId">ParamMouthForm</s>
        <s xs.n="name">Mouth Form</s>
        <f xs.n="min">-1.0</f>
        <f xs.n="max">1.0</f>
        <f xs.n="damper">0.0</f>
        <i xs.n="smooth">25</i>
      </SyncCubismParam>
      ...
    </array_list>
    <array_list xs.n="audioParameters" count="6">
      <SyncAudioParam>
        <SyncAudioParamGuid xs.n="guid" uuid="..." note="(no debug info)" />
        <s xs.n="audioId">Silence</s>
        <s xs.n="name">Silence</s>
        <f xs.n="min">0.0</f>
        <f xs.n="max">1.0</f>
        <f xs.n="scale">1.0</f>
        <b xs.n="enabled">true</b>
      </SyncAudioParam>
      ...
    </array_list>
    <linked_map xs.n="mappingMap" count="6" keyType="string">
      <MappingItem xs.n="Silence">
        <s xs.n="audioId">Silence</s>
        <SettingType xs.n="type" v="Shape" />
        <linked_map xs.n="details" count="2" keyType="string">
          <ShapeMappingDetail xs.n="ParamMouthForm">
            <AMappingDetail xs.n="super">
              <s xs.n="_audioId">Silence</s>
            </AMappingDetail>
            <f xs.n="target">0.0</f>
          </ShapeMappingDetail>
          ...
```

The test wrote the set as a root object, so ids and guids are inline. In a
project the general rules for shared objects apply (`xs.ref` into `<shared>`).
[derived]

### 1.2 Fields

`CMotionSyncSettingSource` [code]:

| field | type | when missing |
| --- | --- | --- |
| `id` | `CMotionSyncSettingId` (`idstr`; no superclass written) | `__NotInitialized__` |
| `name` | string | `__NotInitialized__` |
| `motionSyncVersion` | enum | **`MOTION_SYNC_0`** (not the current one) |
| `guid` | `CMotionSyncSettingGuid` | required |
| `postProcessingSetting` | see below | defaults |
| `mapping` | see below | new default mapping |

Versions: `MOTION_SYNC_0` = Editor 5.0.00, `MOTION_SYNC_1` = Editor 5.0.01 and
later. New settings get `MOTION_SYNC_1`.

`MotionSyncPostProcSetting` [code]:

| field | type | default | allowed |
| --- | --- | --- | --- |
| `blendPercentage` | float | 0.5 | 0..1 |
| `smoothAmount` | int | 60 | 1..100 |
| `sampleRate` | float | 30 | 1..120 |

`sampleRate` is the number of results per second that is kept, not the rate of
the sound.

`MotionSyncMappingSetting` [code]:

| field | type | note |
| --- | --- | --- |
| `syncType` | enum, only `CRI` | |
| `cubismParameters` | list of `SyncCubismParam` | order = order of the values |
| `audioParameters` | list of `SyncAudioParam` | always the six |
| `mappingMap` | ordered map, audio id to `MappingItem` | |

It also has a *use case* (`Mouth` or `Common`, default `Mouth`) that is **not
saved** in the project; after loading it is `Mouth` again. A new object holds the
six audio parameters (name = id, 0..1, scale 1, enabled) and six empty items.

`SyncCubismParam` [code]:

| field | type | default of a new one | when missing |
| --- | --- | --- | --- |
| `guid` | `SyncCubismParamGuid` | random | required |
| `parameterId` | string | | `__NotInitialized_ID__` |
| `name` | string | "" | `__NotInitialized__` |
| `min`, `max` | float | -30, 30 | required |
| `damper` | float | 0 | required |
| `smooth` | int | 25 | required |

`SyncAudioParam` [code]: `guid`, `audioId`, `name`, `min` (may be null), `max`
(may be null), `scale` (1; 0.1..10), `enabled` (true).

`MappingItem` [code]: `audioId`, `type` (`Shape`, or `Influency`), `details`
(ordered map, parameter id to detail). `ShapeMappingDetail` has `target` and, in
its superclass element, `_audioId`. `InfluencyMappingDetail` exists (`influence`,
`scale`, `isReverse`) but nothing implements it; the program throws. Do not write
it.

Quirk: `_audioId` holds the audio id if the setting came from a preset, but the
*parameter* id if it was read from a JSON file. Nothing reads it back; use the
keys of the maps. [code]

### 1.3 Checks

[code: `verify()` of the setting and of the mapping, enum `d`; ran for five of them]

| result | meaning |
| --- | --- |
| `MATCHED` | good |
| `ANALYSIS_TYPE_NOT_MATCHED` | not exactly six audio parameters, or an unknown id |
| `MAPPING_NUMBER_NOT_MATCHED` | number of items differs from number of audio parameters |
| `MAPPING_INPUT_NOT_MATCHED` | an item's audio id is not among the audio parameters |
| `MAPPING_OUTPUT_NOT_MATCHED` | number of details differs from number of parameters |
| `MAPPING_DETAIL_NOT_MATCHED` | detail not `Shape`, target outside min..max, or parameter unknown |
| `MAPPING_EMPTY_PARAMETER` | no parameters at all; only in the check before export |
| `BLEND_RATIO_INCORRECT` | outside 0..1 |
| `SMOOTH_AMOUNT_INCORRECT` | smoothing outside 1..100 |
| `SAMPLE_RATE_INCORRECT` | sample rate outside 1..120 |

- The order of the audio parameters does not matter. [ran]
- After loading a project, settings that fail (`MAPPING_EMPTY_PARAMETER` aside) are **removed**
  and logged (CUB3-3609).
- Whether the parameters exist in the model is not part of the check.

### 1.4 Correction of version 0

After opening a model, every `MOTION_SYNC_0` setting gets **half its
`blendPercentage`** and version 1; one message tells the user (CUB3-3659, 3660).
[code: ui.b, called by `appCtrlImpl.ar` right after the document is set up]

For models used in an animation the program asks first (CUB3-3661..3663). Yes:
the models are opened, which corrects them. No: only the version is raised.
[code: ui.b, called when the bake dialog opens]

### 1.5 New setting

[code: ui dialogs `t`, `x`, `O`, `V`; `MotionSyncPresetManager`]

- The target version of the model must be Cubism 5.0 or later; else the program
  offers to change it (CUB3-3655).
- Id: base `MotionSyncSetting`. If taken: split off the digits at the end, start
  with these or with `2`, count up as text until free. So the second is
  `MotionSyncSetting2`. [code: com.live2d.core.id.a, com.live2d.util.b.c]
- Name: the user must type one; not blank, unique in the model.
- Analysis type: only "Lip-sync (CRI LipSync)".
- A preset must be chosen. The mapping is a deep copy of the preset's, the post
  processing has the defaults.
- **Nothing is matched to the model.** The ids are those of the preset. A
  parameter the model lacks is only shown in red (CUB3-3524, 3525). It counts as
  present if id, min and max are all equal.
- Choosing another preset later replaces the whole mapping, after a question
  (CUB3-3492).

Adding a parameter: a list shows the model's parameters that are not in the
setting. Each chosen one becomes a `SyncCubismParam` with the model's id, name,
min, max, damper 0, smooth 25, and gets a detail in *all six* items with the same
target: the parameter's default (initial choice), current, min or max value.

Rounding in the tables: target 2 decimals, clamped to min..max. Damper (shown as
"Threshold") 1 decimal, clamped to 0..max-min. Scale 1 decimal, 0.1..10. Blend
and sample rate 1 decimal, smoothing whole numbers. `smooth` of a parameter has
no column, so it stays 25 unless a file says otherwise.

### 1.6 Built-in presets [data: default_motion_sync_preset.xml]

Audio in both: 0..1, enabled, scales

| Silence | A | I | U | E | O |
| --- | --- | --- | --- | --- | --- |
| 1 | 0.3 | 1 | 1.5 | 6 | 8 |

`CRI_LIP_SYNC_DEFAULT_1` ("Basic"), damper 0, smooth 25:

| parameter | min..max | Silence | A | I | U | E | O |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `ParamMouthForm` | -1..1 | 0 | 1 | 1 | -1 | 1 | -1 |
| `ParamMouthOpenY` | 0..1 | 0 | 1 | 0.4 | 0.4 | 0.7 | 1 |

`CRI_LIP_SYNC_DEFAULT_2` ("Vowels Only (Blend Shape)"): `ParamMouthOpenY`,
`ParamA`, `ParamI`, `ParamU`, `ParamE`, `ParamO`, all 0..1, damper 0, smooth 25.
Silence: all 0. Each vowel: `ParamMouthOpenY` 1, its own parameter 1, others 0.

File layout: `motion_sync` / `preset` (`id`, `name`) / `mapping` (`type`) with
three lists, each with a `number` attribute:

| list | entry | content |
| --- | --- | --- |
| `cubism_params` | `param` (`id`, `name`) | `item` (`name`, `value`) for min, max, damper, smooth |
| `audio_params` | `param` (`id`, `name`) | `item` for min, max, scale, enabled |
| `mapping_list` | `mapping_item` (`id`, `type`) | `target` with one `item` per parameter: `name` = parameter id, `value` |

A name `##KEY` is looked up in the message table. The user's presets are in
`user_motion_sync_preset.xml` in the settings folder, same layout; one with the
same id replaces the built-in. New preset: id base `CRILipSync`, name base
`Preset`. Built-in presets cannot be deleted. [code: MotionSyncPresetManager]

---

## 2. `NAME.motionsync3.json`

### 2.1 When it is written

[code: doc.model.exporter.b]

- Export option `exportMotionSyncJson` (saved with the export settings, default
  true). The box can be ticked only if the model has a valid setting.
- Written after moc3, textures, physics, user data and display info, before
  `model3.json`, if at least one setting passes the check of 1.3, `MAPPING_EMPTY_PARAMETER`
  included. UTF-8.
- `model3.json`: `FileReferences.MotionSync` = file name, after `DisplayInfo`,
  before `TrackCursorInfo`. Without the file the key is absent.
- Settings that fail are left out; the menu asks first and lists their names
  (CUB3-3657).
- "Export Motion-sync Settings" in the menu writes the same file alone.
- `Motions[].MotionSync` in `model3.json` is the **name** (not the id) of a
  setting, between `Sound` and `FadeInTime`.

### 2.2 Keys, in order

| object | keys |
| --- | --- |
| root | `Version` = 1, `Meta`, `Settings` |
| `Meta` | `SettingCount`, `Dictionary`: list of `Id`, `Name` |
| `Settings[]` | `Id`, `AnalysisType` "CRI", `UseCase` "Mouth", `CubismParameters`, `AudioParameters`, `Mappings`, `PostProcessing` |
| `CubismParameters[]` | `Name`, `Id`, `Min`, `Max`, `Damper`, `Smooth` |
| `AudioParameters[]` | `Name`, `Id`, `Min`, `Max`, `Scale`, `Enabled` |
| `Mappings[]` | `Type` "Shape", `Id` (audio id), `Targets`: list of `Id` (parameter id), `Value` |
| `PostProcessing` | `BlendRatio`, `Smoothing`, `SampleRate` |

`Mappings` follows the order of the audio parameters. Null values are left out
(only `Min` and `Max` of an audio parameter can be null). `motionSyncVersion` and
the guids are not exported. [code: class `h`; ran]

### 2.3 Text [ran: the reference's writer on Linux]

- Indented with one **tab** per level, LF, `"Key": value`, every list entry on
  its own line, **no newline at the end**.
- Floats are widened to **double** and then written, always with a fraction:
  `0.3` becomes `0.30000001192092896`, `0.4` becomes `0.4000000059604645`,
  1 becomes `1.0`.
- Below 0.001 and from 10^7 on: Java style exponent (`1.0000000116860974E-7`,
  `1.0E7`, `-1.0E8`). `-0.0` keeps its sign.
- `Smooth`, `Smoothing`, `SettingCount`, `Version` are whole numbers.
- In strings `"` and `\` are escaped; `/` and letters outside ASCII are not.

```json
{
	"Version": 1,
	"Meta": {
		"SettingCount": 1,
		"Dictionary": [
			{
				"Id": "MotionSyncSetting",
				"Name": "Lip"
			}
		]
	},
	"Settings": [
		{
			"Id": "MotionSyncSetting",
			"AnalysisType": "CRI",
			"UseCase": "Mouth",
			"CubismParameters": [
				{
					"Name": "Mouth Form",
					"Id": "ParamMouthForm",
					"Min": -1.0,
					"Max": 1.0,
					"Damper": 0.0,
					"Smooth": 25
				},
...
			"PostProcessing": {
				"BlendRatio": 0.5,
				"Smoothing": 60,
				"SampleRate": 30.0
			}
		}
	]
}
```


No file made by the program itself was found: the sample projects and their
archives have none, nor has the install. [data]

### 2.4 Reading [code: class `h`; ran on 32 edited files]

| case | result |
| --- | --- |
| `Version` missing or not 1 | file refused |
| `Meta` missing | file refused |
| `Dictionary` missing, or id not in it | read; name `__NotInitialized__` |
| `SettingCount` wrong | ignored |
| `Settings` missing | nothing to import, refused (CUB3-3613) |
| `AnalysisType` missing or unknown | file refused |
| `UseCase` missing | `Common` (the writer always gives it) |
| `UseCase` unknown | file refused |
| `PostProcessing` missing | file refused |
| keys inside `PostProcessing` missing | 0.5, 60, 30 |
| keys of a parameter missing | name "", -30, 30, 0, 25; then usually fails the target check |
| keys of an audio parameter missing | name "", 0, 1, scale 1, enabled |
| `Type` of a mapping missing | `Shape` |
| `Type` = `Influency` | throws an error that is not caught here |
| `Targets` missing | empty; the setting fails the check |
| `Value` of a target missing | file refused |
| unknown keys | ignored |
| whole number for a float, number as a string, `60.0` for an int | accepted |
| `60.7` for an int | file refused |

"Refused" for the whole file means also its good settings are lost.

Afterwards each setting is checked (1.3). Bad ones are dropped, with a question
if a user is there (CUB3-3614). If none is left: CUB3-3613, nothing is imported.
Imported settings get the current version, so blend is never halved.

Import in the menu **replaces all settings** of the model, after a question
(CUB3-3501). If a single setting is added and its id exists, it gets a new id
as in 1.5. If its name exists: `name(1)`, `name(2)`, ...; a name that already
ends in `(digits)` is first cut before the last bracket.
[code: CMotionSyncSettingSourceSet]

A `model3.json` used as a track in an animation loads its
`FileReferences.MotionSync` the same way. [code]

---

## 3. Bake in the animation workspace

### 3.1 What is stored

Only keys on the parameters of the model track. The scene has a working copy of
the settings (`temporaryMotionSyncSettingMap`), used when the user changes a
setting in the bake dialog; it is marked as not serialized and is never saved.
The model's own settings stay as they are. [code: CSceneSource]

### 3.2 Command and dialog [code: ui classes]

- Needs a model track (project or moc3) whose model has settings, and a sound
  track. Else a hint (CUB3-3648, 3649).
- Start values: the selected track if it fits, else the first; the first visible
  sound track whose file exists; the first setting.
- None of the setting's parameters in the track: message CUB3-3533, stop.
- Lip sync effect of the track has keys on its sound level: question CUB3-3654;
  "no" stops.

| option | default | effect |
| --- | --- | --- |
| Automatically create optimal curves / Insert key to every frame | first | 3.5 step 9 |
| Match Track Duration to Audio Track | off | 3.5 step 10 |

`MotionSyncBakeSetting` also holds an audio level effect (0; its slider is not in
the dialog, so it is always 0), a level limit 0.01 and a microphone flag; the
last two are not used by the bake.

### 3.3 Analysis [code: ui.a.b, ui.a.d; bytecode]

1. Read the sound with Java Sound. If it is not 16000 Hz, mono, 16 bit, Java
   Sound converts it to that (signed, big endian).
2. Sample = 16 bit value / 32768, as float.
3. Open a context: rate 16000, bit depth 32, one row per mapping item: audio id,
   parameter ids, targets in the order of `cubismParameters` (NaN if a target is
   missing), scale, enabled.
4. From position 0: analyse with blend, smoothing and level effect of the setting,
   keep the returned values, advance by the number of samples used. Stop at the
   end, when 0 samples were used, or when the user cancels.
5. The list counts as **100 values per second** and is resampled to the setting's
   `sampleRate`.

Each call gets a new result object, filled with 0. If fewer than 160 samples are
left, the engine does nothing and uses 0 samples, so the list ends with **one
entry of plain zeros** (not the Silence targets). It is missing only if the
length is a multiple of 160. So there are ceil(samples / 160) entries. [code +
ran]

Resampling from rate F to rate T, for every parameter alone [code: ui.a.e]:

    ratio = F / T                      (float)
    n     = floor(count / ratio)
    x     = i * ratio                  for i = 0 .. n-1
    k     = whole part of x, f = x - k
    out   = in[k] * (1 - f) + in[min(k + 1, count - 1)] * f

There is no low-pass filter. From 100 to 30 per second most values are skipped.

### 3.4 Filter [code: ui.a.b.b]

Runs once per frame of the scene, for every parameter alone. State: `S`
(smoothed) and `L` (last output); both begin with the Silence target.

    s = ((100 - smooth) * raw + smooth * S) / 100
    S = s
    out = L   if |s - L| < damper,   else s
    L = out

`smooth` and `damper` are those of the parameter (25 and 0). If the raw value is
NaN, or there is no state, then S, L and out all become the raw value. A wrong
number of values: CUB3-3488, stop. As it runs per frame, the same setting is
smoother at a low frame rate.

### 3.5 Keys [code: ui.a.b.a; bytecode]

`start`/`end` of the sound track are frames in the scene, `startFrame` is where
its sound begins.

1. If `sampleRate` is not the scene's frame rate: resample again, from
   `sampleRate` to the frame rate. `len` = number of frames now.
2. first = max(0, track start, startFrame); last = min(track end, startFrame +
   len); offset = first - startFrame.
3. If last - first + 1 < len: question CUB3-3486. "Yes": first =
   max(startFrame, 0), last = startFrame + len - 1, offset = first - startFrame,
   and the track is extended in step 10.
4. dur = last - first. Less than 1: nothing. All that follows is one undo step.
5. delay = whole part of (0.14 * frame rate): 4 at 30, 8 at 60. The sum of two
   constants, 0.1 s (lip sync) and 0.04 s (motion sync). It moves the mouth
   *earlier*, because the engine is late (5.4).
6. Key at `first` with the Silence targets.
7. For i = 1 .. dur-1: raw = frame[i + offset], skip if there is none; run the
   filter; frame number f = first + i - delay; set the keys only if f > first.
   The filter runs also for the frames that set no key.
8. Key at first + dur - delay with the Silence targets (even if this is before
   `first`). If it is before first + dur: one more at first + dur.
   A missing value removes the key at that frame. Older keys in between that are
   not hit **stay**.
9. For every parameter touched, over its **whole curve**, not only the new part:
   - optimal curves: the older "thin to extremes" function, without tolerance
     (document 19, section 4.6);
   - every frame: a fitting function is called, but its result is thrown away.
     So the keys stay as set, one per frame.
10. newEnd = first + dur + 1. If extended in step 3: the sound track starts at
    startFrame at the latest and lasts to newEnd. If "Match Track Duration": the
    same for the model track, the scene grows to newEnd if shorter, and the work
    area becomes startFrame .. newEnd.

Any exception in the analysis gives an empty list and a line in the log.

### 3.6 Preview in the modeling workspace [code: ui.a.a.*]

Same analysis, at the setting's `sampleRate`. Entry 0 is Silence, the filter runs
from entry 1 on, between entries values are interpolated at the play position.
No 0.14 s shift and no resampling to a frame rate, so the filter works at
`sampleRate` here. The look differs a little from the bake.

---

## 4. Engine, seen from the Java side

[code: `com.live2d.sdk.cubism.motionsync`; data: export tables]

- `Live2DCubismMotionSync.jar` calls `Live2DCubismMotionSyncJNI.dll`, which loads
  `Live2DCubismMotionSyncEngine_CRI.dll` by path. On macOS a `.dylib`. **No Linux
  library** in the install.
- Name `Live2DCubismMotionSyncEngine_CRI`, version `0x05000003` (5.0.3; major in
  the top 8 bits, minor in the next 8, patch below). [ran]

| call | arguments | returns |
| --- | --- | --- |
| load, unload | path | handle |
| initialize, dispose | engine | 0 = failed |
| create context | engine, rows, sample rate, bit depth | context |
| delete context | engine, context | |
| analyse | engine, context, float samples, first index, blend ratio, smoothing, level effect, result | 1, or 0 if there was too little sound [ran] |

Row: audio id, parameter ids, targets (float), scale, enabled. Result: one float
per parameter, and the number of samples used.

Checks in Java: at least 6 rows, sample rate 16000..128000, blend 0..1,
smoothing 1..100, level effect 0..1, index inside the array.

The result has **no** weights, no volume and no "silent" flag. To see weights,
give six parameters and an identity matrix as targets. That is how part 5 was
measured.

---

## 5. Engine, measured

All [ran]. The two libraries were called as a black box from a small console
program under wine without a display. Nothing in them was disassembled.

### 5.1 Blocks

- One call uses 10 ms. At 16000 Hz exactly 160 samples each time.
- Other rates: the first block has 8 samples more (48000: 488, then 480; 24000:
  248, then 240), 44100: 448 at first, then mostly 440; 22050: 216, 224 or 232.
  Always about 100 calls per second.
- Fewer samples left than a block: returns 0, uses 0, values untouched.
- The state lives in the context. A new context gives the same result bit by bit.
  The order of the rows does not matter.

### 5.2 From raw weights to values

With identity targets, scale 1, blend 1, smoothing 1 the engine shows its raw
weights `w`: six numbers, sum 1, all multiples of 0.01. The rest is this chain:

    k   = smoothing / 200
    p   = (1 - k) * w + k * p_before         p starts as Silence = 1
    q_i = p_i * scale_i / sum(p_j * scale_j)     only enabled shapes
    r   = blend(q)
    value of a parameter = sum over shapes of r_i * target_i

`p` and `q` are rounded to 0.01 so that the sum stays 1. The exact rule for the
last hundredth is not known.

Blend with ratio b, where m is the largest weight of q:

- m is a vowel: Silence keeps its weight, every other vowel is multiplied by b,
  m gets what is missing to 1.
- m is Silence: all vowels are multiplied by b, then all six are divided by their
  sum. A tie counts as Silence, but ties in hundredths can fall either way.

How well this fits:

| part | check | result |
| --- | --- | --- |
| blend | 50 runs, 6 blend values, 5 sounds | exact, except 1 tie in 300 frames of one sound |
| targets | 5 sounds, also targets outside 0..1 | exact; NaN counts as 0; no clamping |
| scale | 30 runs, factor 3 on one shape | within 0.02 (rounding), except 1 frame |
| smoothing | 10 values, 3 sounds | within 0.02; k fitted 0.294 for 60, 0.495 for 100 |
| whole chain, preset scales, 0.5, 60 | 5 sounds | mean error 0.0002 to 0.006, 95 % below 0.01, all within 0.02 except 2 ties in 840 frames (off by 0.5) |

Order proven by comparison: smoothing comes *before* scale and enabled (mean error
0.004 against 0.014 the other way round), blend comes last.

Smoothing is weak even at 100: half of the old value per 10 ms.

A disabled shape drops out and the rest is normalised again. If nothing is left,
another enabled shape appears that had weight 0 (for A it was mostly O), so the
engine chooses among the enabled shapes. If Silence is disabled, the last vowel
is held during silence; before any vowel the result is still Silence.

### 5.3 Loudness

- Silence below about **-40.5 dB RMS**, for a vowel and for a sine alike (steps of
  1 dB: -41 is Silence, -40 is not). There is no slow transition.
- Above it the loudness changes nothing, up to full scale.
- White noise is mostly Silence at any level (0.84 to 0.91; the rest A and I).
- The level effect (always 0 in the editor) takes weight away from Silence when
  the sound is loud. Silence weight in the first half-heard block of a vowel:

| effect | RMS 0.025 | 0.05 | 0.1 | 0.2 |
| --- | --- | --- | --- | --- |
| 0 | 0.5 | 0.5 | 0.5 | 0.5 |
| 0.1 | 0.34 | 0.21 | 0.05 | 0 |
| 0.5 | 0.04 | 0 | 0 | 0 |

### 5.4 Timing

Sound is silence with a vowel in it, blocks counted from the vowel's first:

- Start: blocks 0..2 or 0..3 Silence, then one block 0.5, then the vowel. About
  **40 to 50 ms late**.
- End: the vowel stays for 10 more blocks, then one block 0.5, then Silence.
  About **100 ms late**.
- Gaps up to 60 ms are not seen at all. A gap of 70 ms gives two blocks of 0.5;
  from 80 ms on there is real Silence.
- A burst of 10 ms gives nothing, 20 ms gives 0.5 for 10 blocks, 30 ms and more
  the full vowel.
- Also from vowel to vowel the change passes through mixed weights.

### 5.5 Which shape for which sound

Raw weights, mean of the second half of 1 s. The vowels are a pulse train through
four resonances (Hz: a 800 1200 2500 3500, i 300 2300 3000 3600, u 350 1300 2300
3400, e 500 1900 2500 3500, o 500 850 2500 3500; for 200 and 280 Hz pitch all
times 1.17).

| sound | 100 Hz | 140 Hz | 200 Hz | 280 Hz |
| --- | --- | --- | --- | --- |
| a | A 1 | A 1 | A 1 | A 1 |
| i | U .36 I .33 A .29 | U 1 | I 1 | I 1 |
| u | U 1 | U .79 A .21 | U 1 | U .90 A .10 |
| e | U 1 | U .99 | A .94 E .06 | E .81 A .19 |
| o | U .90 A .10 | A .98 | A 1 | O .96 |

- E and O have raw weights near 0 in most cases. This explains the presets: scale
  6 and 8 for E and O, 0.3 for A.
- These are simple synthetic vowels. Do not read them as the quality for speech.

Sines at 0.3: 500 and 600 Hz U; 800 O; 1000 A .95 O .05; 1300 A; 2000 I .71 U .29;
3000 I. All others (100 to 400, 1600, 2500, 4000, 6000 Hz) give exactly A 0.5 and
I 0.5, which looks like an answer for "sound, but no vowel". [unclear]

---

## 6. Test data

`re-cache/oracle/motionsync` holds two files of the reference's writer and
results of its engine for five sounds: `raw__` (weights), `default__` (after
the chain with the usual settings) and `mouth__` (with the targets of the first
preset). The test in `crates/play/src/motion_sync.rs` writes the files again and
sends the weights through our chain. It allows 0.045, because the reference
rounds twice, and one frame in a hundred for ties.

---

## 7. Ours

### 7.1 The analyser

`crates/play/src/speech.rs`, `speech.txt`, `tools/voice`. A network with 80
inputs, 32 units and 6 outputs, trained by ourselves. For every 10 ms:

- 20 levels of the spectrum of 30 ms (triangles between 100 and 5500 Hz, evenly
  spaced for the ear, at least 300 Hz wide so that high voices do not fall
  between them), in dB around their mean;
- the same 40 ms before and after;
- their mean over all voiced moments, which tells a deep voice from a high one
  and one microphone from another. So a whole sound is needed, not a stream.

Below -40.5 dB it is silence, as in the engine. The six shares are then smoothed
over 50 ms. Any sample rate from 11 kHz on works as it is.

It learned from espeak-ng voices in eleven languages, an Open JTalk voice, vowels
of a pulse train through resonators, and LibriSpeech dev-clean-2 (CC BY 4.0). The
times of the sounds in recordings were found by alignment with the network
itself, in four rounds. How often it is right for single moments:

| sound | all | only vowels |
| --- | --- | --- |
| recordings, speakers it has not heard | 77 % | 69 % |
| espeak-ng, voices it has not heard | 88 % | |
| resonators | | 95 % |

English vowels often lie between two of the five, so nobody would get near 100 %
there. In Japanese sentences that were not in the training, rows of vowels had 89
mistakes in 384, mostly short vowels too many between two others, which the
smoothing hides.

### 7.2 What differs

- Our weights are true shares, so no vowel needs help. The scales of a setting are
  divided by the usual ones (1, 0.3, 1, 1.5, 6, 8) first; the usual setting
  changes nothing then. The rest of the chain is that of 5.2, without rounding.
- The mouth moves 0.07 s earlier instead of 0.14, because ours is not late.
- Keys are fitted within 2 % of the range instead of thinned to extremes. Keys
  between the first and the last frame of the sound are replaced.
- `motion_sync` has an argument `quiet`, which the reference lacks. A recording of a voice
  has breath and noise in its pauses, above the -40.5 dB of the engine (measured in one:
  -35 to -45 dB, words -20 to -33 dB), and the mouth trembled there. With `quiet` 16, what is
  16 dB softer than the loudest moment leaves the mouth closed: `Sound::spoken`, over
  frames, pauses up to 0.2 s belong to the words, sounds up to 0.1 s are clicks. In that
  recording 12 to 18 dB found the same words, and their curves did not change.
- `motion_sync` has an argument `hold`, also ours. A mouth of a few drawings changes when
  the parameter passes a limit; with fitted curves, 6 of 23 drawings of a sentence were seen
  for a single frame (measured). With `hold` 3 the frames are taken in groups, the farthest shape of a
  group stands for it in all parameters, and its keys are steps.
- `l2d motion --sound` uses `motionsync3.json` when the model has one, the
  loudness when not.
- The operation `set_motion_sync` takes ids, names and ranges from the model and
  leaves out parameters of a preset that the model lacks. A new setting starts from
  the preset `basic`, also when only one parameter is shaped: otherwise the mouth
  would take the form of the vowels without ever opening.
- Other than in the reference, a model without a setting can be baked: with the
  first preset.

---

## 8. Open

1. How the engine hears weights was not looked for.
2. It was not tried on real speech.
3. The rule that rounds weights to 0.01 and keeps the sum 1. It limits any
   comparison to about 0.02, and decides ties.
4. What happens when all weighted shapes are disabled, beyond the cases in 5.2.
   In one frame of `scale3E__speechlike` E was 1 where the raw weight was Silence
   1; not explained.
5. The formula of the level effect. Not needed for the editor.
6. Conversion of sound to 16000 Hz is done by Java Sound. Its filter was not
   studied.
7. No `.motionsync3.json` and no filled setting made by the program in normal use
   was seen. Both shown here come from its own writers, called by us.
8. Bit depth is always 32; other values were not tried.
9. The bake was read from bytecode, not run. The order of keys and the thinning
   should be compared with a project baked by the program, if one turns up.
10. Whether the two bake options are remembered between sessions: they are
    written to the configuration, reading them was not seen.
