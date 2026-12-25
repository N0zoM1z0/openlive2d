# Animation projects and motions

How `.can3` files hold scenes and how the reference writes them as
`motion3.json`. Read from its exporter and checked with the 22 motions shipped
with four sample projects: 19 are equal byte for byte. The other three differ
in 14 numbers, where the shipped files are older than the projects.

## The project

The document's main object is a `CAnimation`, stored as a reference to a shared
object. It lists scenes (`CSceneSource`); a scene has a canvas, a `movieInfo`
and tracks in a flat list, each with the guid of its group.

| Field of `movieInfo` | Meaning |
| --- | --- |
| `duration`, `fps` | length in frames, frame rate |
| `workspaceStart`, `workspaceEnd` | the work area |
| `fadeInMSec`, `fadeOutMSec` | fades, −1 when not set |
| `isBezierRestricted` | handles stay between their keys |

A model track has groups of attributes, called effects: parameters
(`live2dParam_ID`), opacities of parts (`live2DPartsOpacity_ID`), eye blinking,
lip sync, and the placement of the picture (position, scale, rotation,
opacity). `optionParam` of an attribute can hold its own fade times. `userData`
of the track holds texts at frames, the events of a motion.

An attribute has a base value, keys and one curve type per key, which belongs
to the way to the next key. A key is a point with two handles; the point is at
a whole frame, handles are at fractions stored in single precision.

| Curve | Between two keys |
| --- | --- |
| `LINEAR` | straight |
| `STEP` | the left value until the right key |
| `INVERSE_STEP` | the right value from the first moment |
| `BEZIER` | cubic, handles set by a person |
| `SMOOTH` | cubic, handles set by the editor |

The time on a cubic curve is found by halving it up to 20 times, until it is
within 0.01 frames. Before the first and after the last key the value stays.
Keys may lie outside of the scene: people put them there to make loops smooth.

## The motion

- What is exported: curves with keys, by default. The reference also offers
  all, those that change, those not hidden, those not frozen. The vendor's own
  motions were made with "work area only".
- Order in the file: opacity, eye blinking and lip sync of the model, then
  parameters, then parts. They are written in another order: parameters, parts,
  model. This matters because of the next point.
- Numbers have at most three decimals, opacities two. The duration uses what
  the last curve used, so a motion with part opacities has a duration with two
  decimals (4.7 for 141 frames of 30, 5.93 for 178).
- A curve without keys, or with none inside, is a straight line.
- Before the first key and after the last one a straight segment is added, so
  that every curve covers the whole time.
- A cubic curve over the start or the end is cut there exactly, in single
  precision. A straight curve over the start is not: it begins with the value
  of the key before the start.
- `Loop` is always true.

## Not done

- Eye blinking and lip sync are written as curves of the model. The reference
  can also bake them into the parameters while it exports; here the operation
  `bake_effects` does that before. Frame steps are not applied to motions.
- Image sequences read PNG files only. Everything else a scene shows (placement,
  pictures, groups, other scenes, sounds) is read and drawn (document 19).
