//! Changes to animation projects as data, like [`crate::ops`] for models.

use std::collections::BTreeMap;
use std::path::Path;

use l2d_xml::Node;
use serde_json::{Map, Value, json};

use super::{
    Animator, Blinks, Change, Chosen, ControllerChange, Film, FrameForm, KeyFrame, Look, Paste,
    PhysicsBake, Reach, SceneChange, Shapes, Shown, Target, TrackChange, curve_of,
};
use crate::ops::{Args, Operation, run_all};
use crate::{Error, fail};

type Argument = (&'static str, &'static str, &'static str);

const SCENE: Argument = (
    "scene",
    "string?",
    "Name of the scene, or its number like #1; can be left out when there is only one",
);
const TRACK: Argument = (
    "track",
    "string?",
    "Name of the track; without it the only model of the scene",
);
const CURVES: Argument = (
    "curves",
    "strings?",
    "Ids of parameters and parts, or xy, scalex, scaley, rotate, shear, anchor, opacity, \
     frameStep, eyeOpen, effectLevel, soundLevel, lipSyncLevel; without it all of the track",
);
const FRAMES: Argument = ("frames", "numbers?", "[first, last]; without it all keys");
const FORMED: Argument = (
    "objects",
    "strings?",
    "Ids of the objects; without it all that have forms",
);
const NAME: Argument = (
    "name",
    "string?",
    "A name of its own; default: that of the file",
);
const AT: Argument = (
    "at",
    "numbers",
    "[x, y] in pixels of the canvas of the model, where the point is while all parameters have \
     their defaults",
);
const FILE: Argument = ("file", "string", "Path of the file");

const TAG: Argument = (
    "tag",
    "string?",
    "The group of the motion in the model's settings",
);
const SIZE: Argument = ("size", "numbers?", "[width, height] in pixels");
const FPS: Argument = ("fps", "number?", "Frames per second");
const LENGTH: Argument = ("length", "integer?", "Number of frames");
const WORK_AREA: Argument = (
    "work_area",
    "numbers?",
    "[first, last] frame that is exported and rendered",
);
const FADE_IN: Argument = (
    "fade_in",
    "number?",
    "Seconds; a negative number for none of its own",
);
const FADE_OUT: Argument = (
    "fade_out",
    "number?",
    "Seconds; a negative number for none of its own",
);
const LOOPS: Argument = ("loops", "boolean?", "The scene is meant to repeat");
const LOOP_KEYS: Argument = (
    "loop_keys",
    "boolean?",
    "Keep copies of all keys before and behind the scene, so that curves run on smoothly when it \
     repeats. Keys lie between 0 and length - 1; one length later comes the first frame again",
);
const EXPORT: Argument = (
    "export",
    "boolean?",
    "Whether it goes into the export of all motions",
);
const TARGET: Argument = (
    "target",
    "string?",
    "unity (all runtimes; handles stay at a third), sdk, after effects or movie (free handles)",
);

const SCENE_FIELDS: [Argument; 11] = [
    TAG, SIZE, FPS, LENGTH, WORK_AREA, FADE_IN, FADE_OUT, LOOPS, LOOP_KEYS, EXPORT, TARGET,
];

pub const OPERATIONS: &[Operation<Animator>] = &[
    Operation {
        name: "create_scene",
        about: "Make a new scene at the end, 100 frames at 30 per second if nothing else is said. \
                With a model it gets the size of the model and shows it for the whole length.",
        arguments: &[
            ("name", "string", "Its name; motions are exported under it"),
            ("model", "string?", "Path of a modeling project (.cmo3)"),
            SCENE_FIELDS[0],
            SCENE_FIELDS[1],
            SCENE_FIELDS[2],
            SCENE_FIELDS[3],
            SCENE_FIELDS[4],
            SCENE_FIELDS[5],
            SCENE_FIELDS[6],
            SCENE_FIELDS[7],
            SCENE_FIELDS[8],
            SCENE_FIELDS[9],
            SCENE_FIELDS[10],
        ],
        run: |a, x| {
            let mut change = scene_change(x)?;
            change.name = Some(x.text("name")?.to_owned());
            a.create_scene(&change, x.maybe("model")?.map(Path::new))?;
            Ok(json!({ "scene": format!("#{}", a.scenes().len()) }))
        },
    },
    Operation {
        name: "change_scene",
        about: "Change a scene. A new length keeps all keys; tracks that filled the scene still \
                do. A new rate keeps the numbers of the frames, so the scene gets faster or slower.",
        arguments: &[
            SCENE,
            ("name", "string?", "A new name"),
            ("index", "integer?", "New place among the scenes, from 0"),
            (
                "parameter_curve",
                "string?",
                "Kind of curve of new keys of parameters: smooth, linear, step, inverse_step or bezier",
            ),
            ("part_curve", "string?", "The same for the opacity of parts"),
            SCENE_FIELDS[0],
            SCENE_FIELDS[1],
            SCENE_FIELDS[2],
            SCENE_FIELDS[3],
            SCENE_FIELDS[4],
            SCENE_FIELDS[5],
            SCENE_FIELDS[6],
            SCENE_FIELDS[7],
            SCENE_FIELDS[8],
            SCENE_FIELDS[9],
            SCENE_FIELDS[10],
        ],
        run: |a, x| {
            let scene = a.scene(x.maybe("scene")?)?;
            let mut change = scene_change(x)?;
            change.name = x.maybe("name")?.map(str::to_owned);
            change.index = x.integer("index")?.map(|i| i.max(0) as usize);
            let kinds = [x.curve("parameter_curve")?, x.curve("part_curve")?];
            super::create::set_default_curves(a, scene, kinds);
            a.change_scene(scene, &change)?;
            Ok(json!({}))
        },
    },
    Operation {
        name: "copy_scene",
        about: "Copy a scene with all tracks and keys to the end.",
        arguments: &[SCENE, ("name", "string", "The name of the copy")],
        run: |a, x| {
            let scene = a.scene(x.maybe("scene")?)?;
            a.copy_scene(scene, x.text("name")?)?;
            Ok(json!({ "scene": format!("#{}", a.scenes().len()) }))
        },
    },
    Operation {
        name: "import_scenes",
        about: "Copy scenes of another animation project to the end, with everything in them.",
        arguments: &[
            ("file", "string", "Path of the .can3 file"),
            (
                "scenes",
                "strings?",
                "Their names, or numbers like #1; default: all",
            ),
        ],
        run: |a, x| {
            let names = x.texts("scenes")?;
            let names = a.import_scenes(Path::new(x.text("file")?), names.as_deref())?;
            Ok(json!({ "scenes": names }))
        },
    },
    Operation {
        name: "delete_scene",
        about: "Delete a scene.",
        arguments: &[SCENE],
        run: |a, x| {
            let scene = a.scene(x.maybe("scene")?)?;
            a.delete_scene(scene)?;
            Ok(json!({}))
        },
    },
    Operation {
        name: "set_marker",
        about: "Put a note on the timeline of a scene; it has no effect on the motion.",
        arguments: &[
            SCENE,
            ("frame", "integer", ""),
            ("text", "string", "An empty text takes the note away"),
        ],
        run: |a, x| {
            let scene = a.scene(x.maybe("scene")?)?;
            a.set_marker(scene, x.frame("frame")?, x.text("text")?)?;
            Ok(json!({}))
        },
    },
    Operation {
        name: "add_model",
        about: "Show a model in a scene, in the middle, small enough to be seen completely.",
        arguments: &[SCENE, FILE, NAME],
        run: |a, x| {
            let scene = a.scene(x.maybe("scene")?)?;
            let t = a.add_model(scene, Path::new(x.text("file")?), x.maybe("name")?)?;
            a.answer_track(t)
        },
    },
    Operation {
        name: "add_image",
        about: "Show a PNG picture in a scene, on top of the other tracks, for its whole length. \
                `change_track` with a higher `index` puts it behind them.",
        arguments: &[SCENE, FILE, NAME],
        run: |a, x| {
            let scene = a.scene(x.maybe("scene")?)?;
            let t = a.add_image(scene, Path::new(x.text("file")?), x.maybe("name")?)?;
            a.answer_track(t)
        },
    },
    Operation {
        name: "add_pictures",
        about: "Show the PNG files of a folder one after the other, on top of the other tracks: \
                drawn animation or single frames of a film. Files belong together when only the \
                number at the end of their names differs; a missing number is an empty picture. \
                The curve `guideimageno` says which one is shown, 0 is the first; `set_keys` can \
                change it.",
        arguments: &[
            SCENE,
            ("folder", "path", "The folder"),
            NAME,
            ("start", "integer?", "The frame where it begins (default 0)"),
            (
                "fps",
                "number?",
                "Pictures per second (default: one for each frame)",
            ),
            (
                "repeat",
                "boolean?",
                "Again and again until the end of the scene",
            ),
        ],
        run: |a, x| {
            let scene = a.scene(x.maybe("scene")?)?;
            let film = Film {
                name: x.maybe("name")?.map(str::to_owned),
                start: x.integer("start")?.unwrap_or(0),
                fps: x.number("fps")?.map(f64::from),
                repeat: x.flag("repeat")?.unwrap_or(false),
            };
            let (t, count) = a.add_pictures(scene, Path::new(x.text("folder")?), &film)?;
            let mut answer = a.answer_track(t)?;
            answer["pictures"] = count.into();
            answer["frames"] = a.e.number::<i32>(t, "duration")?.into();
            Ok(answer)
        },
    },
    Operation {
        name: "add_scene",
        about: "Show another scene of the project as a track of this one, on top of the others: \
                its own changes go on, and its sounds are heard. Both count in frames, so a scene \
                with another rate is faster or slower here. In motion files it does not appear.",
        arguments: &[
            SCENE,
            ("shows", "string", "Name of the scene to show"),
            NAME,
            ("start", "integer?", "The frame where it begins (default 0)"),
            ("work_area", "boolean?", "Only its work area"),
            (
                "repeat",
                "boolean?",
                "Again and again until the end of the outer scene",
            ),
            (
                "remap",
                "array?",
                "Which frame of it is shown when, as keys: [[0, 0], [30, 90]] is three times as \
                 fast, [[0, 90], [90, 0]] goes backwards. Its sounds are mute then. The curve is \
                 `sceneFrameNo`",
            ),
        ],
        run: |a, x| {
            let scene = a.scene(x.maybe("scene")?)?;
            let inner = a.scene(Some(x.text("shows")?))?;
            let list = match x.0.get("remap").filter(|v| !v.is_null()) {
                Some(v) => v
                    .as_array()
                    .ok_or_else(|| Error("remap is a list of keys".into()))?,
                None => &Vec::new(),
            };
            let shown = Shown {
                name: x.maybe("name")?.map(str::to_owned),
                start: x.integer("start")?.unwrap_or(0),
                work_area: x.flag("work_area")?.unwrap_or(false),
                repeat: x.flag("repeat")?.unwrap_or(false),
                remap: list
                    .iter()
                    .map(|v| key("remap", v))
                    .collect::<Result<_, _>>()?,
            };
            let t = a.add_scene(scene, inner, &shown)?;
            let mut answer = a.answer_track(t)?;
            answer["frames"] = a.e.number::<i32>(t, "duration")?.into();
            if (a.fps(scene)? - a.fps(inner)?).abs() > 1e-9 {
                answer["note"] =
                    "the rates of the scenes differ, so it has another speed here".into();
            }
            Ok(answer)
        },
    },
    Operation {
        name: "add_sound",
        about: "Put a sound into a scene (WAV; other formats if ffmpeg is there). It is heard in \
                videos, and `lip_sync` can move the mouth with it.",
        arguments: &[
            SCENE,
            FILE,
            NAME,
            ("start", "integer?", "The frame where it begins (default 0)"),
        ],
        run: |a, x| {
            let scene = a.scene(x.maybe("scene")?)?;
            let start = x.integer("start")?.unwrap_or(0);
            let t = a.add_sound(scene, Path::new(x.text("file")?), x.maybe("name")?, start)?;
            let mut answer = a.answer_track(t)?;
            answer["frames"] = a.e.number::<i32>(t, "duration")?.into();
            Ok(answer)
        },
    },
    Operation {
        name: "add_group",
        about: "Make an empty group of tracks; `change_track` with `group` puts tracks into it. \
                Its placement and opacity act on all of them.",
        arguments: &[SCENE, ("name", "string", "")],
        run: |a, x| {
            let scene = a.scene(x.maybe("scene")?)?;
            let t = a.add_group(scene, x.text("name")?)?;
            a.answer_track(t)
        },
    },
    Operation {
        name: "change_track",
        about: "Change a track without its keys.",
        arguments: &[
            SCENE,
            TRACK,
            ("name", "string?", "A new name"),
            ("visible", "boolean?", ""),
            ("mute", "boolean?", "For sounds"),
            ("locked", "boolean?", "Only a mark for people"),
            (
                "solo",
                "boolean?",
                "Only tracks with this are shown as soon as one has it",
            ),
            ("start", "integer?", "First frame where it is shown"),
            ("length", "integer?", "Number of frames"),
            (
                "group",
                "string?",
                "The group to put it in; an empty text for none",
            ),
            (
                "index",
                "integer?",
                "Place in its group; 0 is on top of the others",
            ),
        ],
        run: |a, x| {
            let (scene, track) = a.place(x)?;
            let change = TrackChange {
                name: x.maybe("name")?.map(str::to_owned),
                visible: x.flag("visible")?,
                mute: x.flag("mute")?,
                locked: x.flag("locked")?,
                solo: x.flag("solo")?,
                start: x.integer("start")?,
                frames: x.integer("length")?,
                group: x.maybe("group")?.map(str::to_owned),
                index: x.integer("index")?.map(|i| i.max(0) as usize),
            };
            a.change_track(scene, track, &change)?;
            Ok(json!({}))
        },
    },
    Operation {
        name: "move_track",
        about: "Move a track in time with all its keys and events, and everything in a group.",
        arguments: &[
            SCENE,
            TRACK,
            ("by", "integer", "Frames; negative is earlier"),
        ],
        run: |a, x| {
            let (scene, track) = a.place(x)?;
            a.move_track(scene, track, x.frame("by")?)?;
            Ok(json!({}))
        },
    },
    Operation {
        name: "delete_track",
        about: "Delete a track, a group with everything in it.",
        arguments: &[SCENE, ("track", "string", "Its name")],
        run: |a, x| {
            x.text("track")?;
            let (scene, track) = a.place(x)?;
            a.delete_track(scene, track)?;
            Ok(json!({}))
        },
    },
    Operation {
        name: "replace_model",
        about: "Bring a track to another model, or to the same one after it was edited: new \
                parameters get curves, those that are gone lose theirs (the answer names the ones \
                that had keys), all others keep their keys.",
        arguments: &[
            SCENE,
            TRACK,
            (
                "file",
                "string?",
                "Path of the modeling project; without it the present one",
            ),
        ],
        run: |a, x| {
            let (scene, track) = a.place(x)?;
            let file = match x.maybe("file")? {
                Some(f) => f.to_owned(),
                None => a.file_of(track)?,
            };
            let lost = a.replace_model(scene, track, Path::new(&file))?;
            Ok(json!({ "lost": lost }))
        },
    },
    Operation {
        name: "set_event",
        about: "Give the program that plays the motion a text at a frame.",
        arguments: &[
            SCENE,
            TRACK,
            ("frame", "integer", ""),
            ("text", "string", "An empty text takes the event away"),
        ],
        run: |a, x| {
            let (_, track) = a.place(x)?;
            a.set_event(track, x.frame("frame")?, x.text("text")?)?;
            Ok(json!({}))
        },
    },
    Operation {
        name: "set_keys",
        about: "Set keys of one curve or of several. Between two keys the kind of the first one \
                counts: smooth (the usual one: flat at highest and lowest keys, no overshooting), \
                linear, step (stays until the next key), inverse_step (the next value at once) or \
                bezier (own handles). xy and anchor always glide through their keys; step and \
                inverse_step get a second key beside the next or the present one, the others are \
                refused. For a cut: step for xy, scalex, scaley and opacity.",
        arguments: &[
            SCENE,
            TRACK,
            (
                "keys",
                "object",
                "For each curve a list of keys: [frame, value], [frame, value, kind] or an object \
                 with `frame`, `value`, `curve` and the handles `before` and `after` as [frame, \
                 value]. Values of xy and anchor are [x, y]. Like {\"ParamAngleX\": [[0, 0], [15, 20]]}",
            ),
            (
                "replace",
                "boolean?",
                "Take the present keys of these curves away first",
            ),
        ],
        run: |a, x| {
            let (scene, track) = a.place(x)?;
            let replace = x.flag("replace")?.unwrap_or(false);
            let Some(all) = x.0.get("keys").and_then(Value::as_object) else {
                return fail("keys has to be an object with a list for each curve");
            };
            for (name, list) in all {
                let list = list.as_array();
                let list = list.ok_or_else(|| Error(format!("the keys of {name} are no list")))?;
                let keys = list.iter().map(|k| key(name, k));
                let keys = keys.collect::<Result<Vec<_>, _>>()?;
                a.set_keys(scene, track, name, &keys, replace)?;
            }
            Ok(json!({}))
        },
    },
    Operation {
        name: "set_values",
        about: "Set the values that curves have when they have no key: the place, scale and \
                opacity of a track, or a pose that is held.",
        arguments: &[
            SCENE,
            TRACK,
            (
                "values",
                "object",
                "Like {\"xy\": [640, 360], \"scalex\": 50, \"ParamAngleX\": 10}",
            ),
        ],
        run: |a, x| {
            let (scene, track) = a.place(x)?;
            let Some(all) = x.0.get("values").and_then(Value::as_object) else {
                return fail("values has to be an object with a value for each curve");
            };
            for (name, v) in all {
                a.set_base(scene, track, name, &value(name, v)?)?;
            }
            Ok(json!({}))
        },
    },
    Operation {
        name: "delete_keys",
        about: "Delete keys.",
        arguments: &[SCENE, TRACK, CURVES, FRAMES],
        run: |a, x| a.change(x, &Change::Delete),
    },
    Operation {
        name: "move_keys",
        about: "Move keys in time, or raise their values. They replace others that lie there.",
        arguments: &[
            SCENE,
            TRACK,
            CURVES,
            FRAMES,
            ("by", "integer?", "Frames; negative is earlier"),
            ("raise", "number?", "Added to the values"),
        ],
        run: |a, x| {
            let change = Change::Move {
                by: x.integer("by")?.unwrap_or(0),
                raise: x.exact("raise")?.unwrap_or(0.0),
            };
            a.change(x, &change)
        },
    },
    Operation {
        name: "stretch_keys",
        about: "Bring the keys of a range of frames to another one: faster, slower or backwards. \
                Values can be scaled, -1 turns a movement around.",
        arguments: &[
            SCENE,
            TRACK,
            CURVES,
            ("frames", "numbers", "[first, last]"),
            ("to", "numbers?", "The new [first, last]; default: the same"),
            ("reverse", "boolean?", "Backwards"),
            ("scale", "number?", "Values become value * scale + raise"),
            ("raise", "number?", ""),
        ],
        run: |a, x| {
            let frames = x.range("frames")?;
            let frames = frames.ok_or_else(|| Error("frames is missing".into()))?;
            let change = Change::Stretch {
                to: x.range("to")?.unwrap_or(frames),
                reverse: x.flag("reverse")?.unwrap_or(false),
                scale: x.exact("scale")?.unwrap_or(1.0),
                shift: x.exact("raise")?.unwrap_or(0.0),
            };
            a.change(x, &change)
        },
    },
    Operation {
        name: "copy_keys",
        about: "Copy keys to another time, curve, track or scene. Curves go to those of the same \
                name; keys that lie in the target range are replaced.",
        arguments: &[
            SCENE,
            TRACK,
            CURVES,
            (
                "frames",
                "numbers?",
                "[first, last]; default: the whole scene",
            ),
            ("to_scene", "string?", "Default: the same scene"),
            (
                "to_track",
                "string?",
                "Default: the same track, or the model of the other scene",
            ),
            (
                "at",
                "integer?",
                "Where the first frame of the range goes (default: the same frame)",
            ),
            (
                "rename",
                "object?",
                "Other names there, like {\"ParamAngleX\": \"ParamBodyAngleX\"}",
            ),
            (
                "fit",
                "boolean?",
                "Bring values from the range of one parameter to that of the other",
            ),
        ],
        run: |a, x| {
            let from = a.place(x)?;
            let to_scene = match x.maybe("to_scene")? {
                Some(s) => a.scene(Some(s))?,
                None => from.0,
            };
            let to_track = match (x.maybe("to_track")?, to_scene == from.0) {
                (None, true) => from.1,
                (name, _) => a.track(to_scene, name)?,
            };
            let frames = x.range("frames")?;
            let rename = match x.0.get("rename") {
                None | Some(Value::Null) => Vec::new(),
                Some(v) => {
                    let map = v.as_object().into_iter().flatten();
                    let pair =
                        |(k, v): (&String, &Value)| Some((k.clone(), v.as_str()?.to_owned()));
                    let all: Option<Vec<_>> = map.map(pair).collect();
                    all.filter(|_| v.is_object())
                        .ok_or_else(|| Error("rename has to be an object with texts".into()))?
                }
            };
            let paste = Paste {
                curves: x.texts("curves")?,
                frames,
                at: x.integer("at")?.unwrap_or(frames.map_or(0, |f| f[0])),
                rename,
                fit: x.flag("fit")?.unwrap_or(false),
            };
            let (curves, missing) = a.copy_keys([from.0, from.1], [to_scene, to_track], &paste)?;
            Ok(json!({ "curves": curves, "missing": missing }))
        },
    },
    Operation {
        name: "change_curves",
        about: "Give the ways between keys another kind.",
        arguments: &[
            SCENE,
            TRACK,
            CURVES,
            FRAMES,
            (
                "curve",
                "string",
                "smooth, linear, step, inverse_step or bezier",
            ),
        ],
        run: |a, x| {
            let curve = x
                .curve("curve")?
                .ok_or_else(|| Error("curve is missing".into()))?;
            a.change(x, &Change::Curve(curve))
        },
    },
    Operation {
        name: "bake_keys",
        about: "Set a key on every frame without changing the curves.",
        arguments: &[
            SCENE,
            TRACK,
            CURVES,
            FRAMES,
            (
                "curve",
                "string?",
                "linear (default) or bezier, which is also exact between the frames",
            ),
        ],
        run: |a, x| {
            let curve = x.curve("curve")?;
            a.change(
                x,
                &Change::Bake(curve.unwrap_or(l2d_project::animation::Curve::Linear)),
            )
        },
    },
    Operation {
        name: "simplify_keys",
        about: "Take away keys that are not needed for the shape of the curves.",
        arguments: &[
            SCENE,
            TRACK,
            CURVES,
            FRAMES,
            (
                "deviation",
                "number?",
                "What may change, in percent of the range of a parameter (default 0.5)",
            ),
        ],
        run: |a, x| {
            let share = x.exact("deviation")?.unwrap_or(0.5) / 100.0;
            if share <= 0.0 {
                return fail("the deviation has to be above 0");
            }
            a.change(x, &Change::Simplify(share))
        },
    },
    Operation {
        name: "mark_curves",
        about: "Give curves their own fades, or marks for people who open the project.",
        arguments: &[
            SCENE,
            TRACK,
            CURVES,
            FADE_IN,
            FADE_OUT,
            ("hidden", "boolean?", "Not shown in the timeline"),
            ("frozen", "boolean?", "Held still while freezing is on"),
        ],
        run: |a, x| {
            let (_, track) = a.place(x)?;
            let fades = [x.exact("fade_in")?, x.exact("fade_out")?];
            let names = x.texts("curves")?;
            let n = a.mark_curves(
                track,
                names.as_deref(),
                x.flag("hidden")?,
                x.flag("frozen")?,
                fades,
            )?;
            Ok(json!({ "curves": n }))
        },
    },
    Operation {
        name: "import_motion",
        about: "Read a motion3.json, or a .mtn of Cubism 2, into the track of a model. Curves with the same names are \
                replaced. The scene takes the rate and length of the motion.",
        arguments: &[
            SCENE,
            TRACK,
            FILE,
            (
                "keep_rate",
                "boolean?",
                "Keep the rate of the scene; times are brought to it",
            ),
        ],
        run: |a, x| {
            let (scene, track) = a.place(x)?;
            let keep = x.flag("keep_rate")?.unwrap_or(false);
            let r = a.import_motion(scene, track, Path::new(x.text("file")?), keep)?;
            Ok(json!({ "curves": r.curves, "unknown": r.unknown, "notes": r.notes }))
        },
    },
    Operation {
        name: "lip_sync",
        about: "Set keys of soundLevel from a sound track of the scene; the mouth follows it when \
                the model has parameters for lip sync.",
        arguments: &[
            SCENE,
            TRACK,
            (
                "sound",
                "string?",
                "Name of the sound track; default: the only one",
            ),
        ],
        run: |a, x| {
            let (scene, track) = a.place(x)?;
            let n = a.lip_sync(scene, track, x.maybe("sound")?)?;
            Ok(json!({ "keys": n }))
        },
    },
    Operation {
        name: "motion_sync",
        about: "Set keys so that the mouth has the shapes of the vowels of a sound track: \
                ParamMouthForm and ParamMouthOpenY, or whatever the motion sync settings of the \
                model say. Looks better than `lip_sync`, which only knows loud and soft; use one of \
                them.",
        arguments: &[
            SCENE,
            TRACK,
            (
                "sound",
                "string?",
                "Name of the sound track; default: the only one",
            ),
            (
                "setting",
                "string?",
                "Name of a motion sync setting of the model; default: the first one, or the usual \
                 shapes",
            ),
            (
                "quiet",
                "number?",
                "Decibels: sound that much softer than the loudest moment is breath or noise and \
                 leaves the mouth closed; 16 suits most recordings. Default: every sound moves it",
            ),
            (
                "every_frame",
                "boolean?",
                "A key in every frame instead of as few as possible",
            ),
            (
                "hold",
                "integer?",
                "Each shape stays that many frames and then jumps, like the drawings of an animated \
                 film; 2 or 3 for a mouth that consists of a few pictures, which flickers otherwise",
            ),
        ],
        run: |a, x| {
            let (scene, track) = a.place(x)?;
            let shapes = match (x.integer("hold")?, x.flag("every_frame")?) {
                (Some(_), Some(true)) => return fail("either hold or every_frame"),
                (Some(n), _) => Shapes::Held(n),
                (None, Some(true)) => Shapes::All,
                _ => Shapes::Few,
            };
            let (sound, setting) = (x.maybe("sound")?, x.maybe("setting")?);
            let quiet = x.number("quiet")?.map(f64::from);
            let done = a.motion_sync(scene, track, sound, setting, quiet, shapes)?;
            Ok(json!({ "keys": done.into_iter().collect::<Map<String, Value>>() }))
        },
    },
    Operation {
        name: "blink",
        about: "Let the eyes blink at irregular times: keys of eyeOpen, which multiplies nothing \
                but closes the eyes from where their own curves have them.",
        arguments: &[
            SCENE,
            TRACK,
            FRAMES,
            (
                "pause",
                "numbers?",
                "Shortest and longest time between two blinks in seconds (default [2, 5])",
            ),
            (
                "times",
                "numbers?",
                "Seconds for closing, closed, opening (default [0.08, 0.04, 0.16])",
            ),
            ("seed", "integer?", "Another number gives other times"),
        ],
        run: |a, x| {
            let (scene, track) = a.place(x)?;
            let mut b = Blinks {
                frames: x.range("frames")?,
                ..Blinks::default()
            };
            if let Some(v) = x.array::<2>("pause")? {
                b.pause = v.map(f64::from);
            }
            if let Some(v) = x.array::<3>("times")? {
                b.times = v.map(f64::from);
            }
            if let Some(v) = x.integer("seed")? {
                b.seed = v as u64;
            }
            Ok(json!({ "at": a.blink(scene, track, &b)? }))
        },
    },
    Operation {
        name: "bake_effects",
        about: "Write what blinking and lip sync do into the keys of the parameters, and take the \
                keys of the effects away.",
        arguments: &[SCENE, TRACK],
        run: |a, x| {
            let (scene, track) = a.place(x)?;
            Ok(json!({ "parameters": a.bake_effects(scene, track)? }))
        },
    },
    Operation {
        name: "bake_physics",
        about: "Write what the physics of the model does into keys, for players without physics \
                and for videos. A player with physics moves these parameters itself.",
        arguments: &[
            SCENE,
            TRACK,
            (
                "parameters",
                "strings?",
                "Only these; default: all that physics moves",
            ),
            (
                "loops",
                "boolean?",
                "The end fits the beginning; default: when the scene repeats",
            ),
        ],
        run: |a, x| {
            let (scene, track) = a.place(x)?;
            let bake = PhysicsBake {
                parameters: x.texts("parameters")?,
                loops: x.flag("loops")?,
            };
            Ok(json!({ "parameters": a.bake_physics(scene, track, &bake)? }))
        },
    },
    Operation {
        name: "reach",
        about: "Bring a point of a model to places in the scene, like a hand to a cup: the \
                parameters that do it get keys. Answers how many pixels are left at each frame; \
                what is out of reach is only approached.",
        arguments: &[
            SCENE,
            TRACK,
            ("mesh", "string", "Id of the mesh with the point"),
            AT,
            (
                "parameters",
                "strings",
                "Ids of the parameters that may move; without them the error names those that can",
            ),
            (
                "goals",
                "array",
                "List of [frame, [x, y]] in pixels of the scene",
            ),
            (
                "path",
                "boolean?",
                "The point goes on a smooth line through the goals; else only the parameters are \
                 smooth between them",
            ),
            (
                "curve",
                "string?",
                "smooth (default), linear, step, inverse_step or bezier",
            ),
        ],
        run: |a, x| {
            let (scene, track) = a.place(x)?;
            let goals = x.goals()?;
            let r = Reach {
                mesh: x.text("mesh")?.to_owned(),
                at: x
                    .array("at")?
                    .ok_or_else(|| Error("at is missing".into()))?,
                parameters: x.texts("parameters")?.unwrap_or_default(),
                goals: goals.ok_or_else(|| Error("goals is missing".into()))?,
                path: x.flag("path")?.unwrap_or(false),
                curve: x.curve("curve")?,
            };
            let left = a.reach(scene, track, &r)?;
            let shown = |f: &i32| r.goals.contains_key(f);
            let all = left.iter().filter(|(f, _)| shown(f));
            let all = all.map(|(f, d)| (f.to_string(), json!((d * 10.0).round() / 10.0)));
            Ok(json!({ "left": all.collect::<Map<String, Value>>() }))
        },
    },
    Operation {
        name: "look_at",
        about: "Let a model look at something that moves, or at places: keys for its eyes, which \
                go first, and for the head and a little of the body, which come after. For \
                ParamEyeBallX and Y, ParamAngleX, Y and Z and ParamBodyAngleX, as far as the model \
                has them; their keys in these frames are replaced. Answers their ids.",
        arguments: &[
            SCENE,
            TRACK,
            (
                "follows_track",
                "string?",
                "Name of the track that is looked at; it is seen where its anchor is",
            ),
            (
                "goals",
                "array?",
                "Or a list of [frame, [x, y]] in pixels of the scene; the eyes jump to each one at \
                 its frame",
            ),
            (
                "frames",
                "numbers?",
                "[first, last]; without it the whole scene, or from the first goal on",
            ),
            (
                "reach",
                "number?",
                "Pixels of the scene from the eyes where the look comes near its limits (default: \
                 half of the height of the scene)",
            ),
            (
                "strength",
                "number?",
                "Share of the range of the parameters, 0 to 1 (default 0.9)",
            ),
            (
                "calm",
                "number?",
                "Seconds that the head takes to come after the eyes (default 0.3)",
            ),
        ],
        run: |a, x| {
            let (scene, track) = a.place(x)?;
            let look = Look {
                follows: x
                    .maybe("follows_track")?
                    .map(|t| a.track(scene, Some(t)))
                    .transpose()?,
                goals: x.goals()?.unwrap_or_default(),
                frames: x.range("frames")?,
                reach: x.number("reach")?.map(f64::from),
                strength: x.number("strength")?.map_or(0.9, f64::from),
                calm: x.number("calm")?.map_or(0.3, f64::from),
            };
            Ok(json!({ "parameters": a.look_at(scene, track, &look)? }))
        },
    },
    Operation {
        name: "set_controller",
        about: "A point or a line of a model that can follow another one, also of another model: a \
                hand stays on a cup while both move. Points go to points or to the closest place of \
                a line; lines aim at points or turn like other lines. First make the one that is \
                followed, which needs only a name and a place, then the follower with `follows` and \
                `parameters`. Changes only what is given when the name exists. Works in rendered \
                scenes; for motion files use `bake_controllers`. Answers the curve with its weight, \
                for later changes with `set_keys`.",
        arguments: &[
            SCENE,
            TRACK,
            ("name", "string", "Name of the controller"),
            ("mesh", "string?", "Id of the mesh with the point"),
            ("at", "numbers?", AT.2),
            ("to", "numbers?", "The other end, for a line"),
            (
                "to_mesh",
                "string?",
                "The mesh of the other end, when it is another one",
            ),
            (
                "follows",
                "string?",
                "Name of another controller, or empty for none",
            ),
            (
                "follows_track",
                "string?",
                "Name of its track, when it is another one",
            ),
            (
                "parameters",
                "strings?",
                "Ids of the parameters that may move; without them the error names those that can",
            ),
            (
                "before",
                "boolean?",
                "Lines go on before their start (default true)",
            ),
            (
                "after",
                "boolean?",
                "Lines go on behind their end (default true)",
            ),
            (
                "alone",
                "boolean?",
                "Never computed together with controllers that move the same parameters",
            ),
            ("enabled", "boolean?", "Whether it works"),
            (
                "weight",
                "array?",
                "How much it does, 0 to 1, as keys like those of `set_keys`: [[20, 0], [35, 1]]. \
                 They replace the present ones. Always 1 when nothing is said",
            ),
        ],
        run: |a, x| {
            let (scene, track) = a.place(x)?;
            let change = ControllerChange {
                mesh: x.maybe("mesh")?.map(str::to_owned),
                at: x.array("at")?,
                to: x.array("to")?,
                to_mesh: x.maybe("to_mesh")?.map(str::to_owned),
                follows: x.maybe("follows")?.map(str::to_owned),
                follows_track: x.maybe("follows_track")?.map(str::to_owned),
                parameters: x.texts("parameters")?,
                alone: x.flag("alone")?,
                before: x.flag("before")?,
                after: x.flag("after")?,
                enabled: x.flag("enabled")?,
            };
            let curve = a.set_controller(scene, track, x.text("name")?, &change)?;
            if let Some(list) = x.0.get("weight").filter(|v| !v.is_null()) {
                let list = list.as_array();
                let list = list.ok_or_else(|| Error("weight is a list of keys".into()))?;
                let keys = list.iter().map(|v| key("weight", v));
                let keys = keys.collect::<Result<Vec<_>, _>>()?;
                a.set_keys(scene, track, &curve, &keys, true)?;
            }
            Ok(json!({ "curve": curve }))
        },
    },
    Operation {
        name: "delete_controller",
        about: "Take a controller away. What followed it stays where its curves have it.",
        arguments: &[SCENE, TRACK, ("name", "string", "Name of the controller")],
        run: |a, x| {
            let (scene, track) = a.place(x)?;
            a.delete_controller(scene, track, x.text("name")?)?;
            Ok(json!({}))
        },
    },
    Operation {
        name: "set_form",
        about: "Give a mesh, deformer or part another look at a frame, without a parameter: for \
                what the keys of the model cannot do, like a sleeve that catches on something. \
                What is stored is the difference to what the parameters say there. It changes \
                evenly to that of the next frame with a form, and stays before the first and \
                after the last one, so set an untouched form (with `reset`) where it shall begin \
                and end. Shown in rendered scenes only; motion files cannot hold it. Values are \
                as in `change_forms`.",
        arguments: &[
            SCENE,
            TRACK,
            ("object", "string", "Id of a mesh, a deformer or a part"),
            ("frame", "integer", "Of the scene"),
            (
                "reset",
                "boolean?",
                "Start from what the parameters say, not from the present form; alone it sets a \
                 form without a difference",
            ),
            (
                "move",
                "point?",
                "[x, y] pixels of the canvas of the model, y down",
            ),
            ("rotate", "number?", "Degrees, clockwise"),
            ("scale_by", "point?", "[x, y] factors, 1 for no change"),
            (
                "about",
                "point?",
                "Center of turning and scaling (default: the middle)",
            ),
            (
                "distort",
                "object?",
                "A frame that gets another shape: `to`, `grid` and `frame` as in the operation \
                 `distort` of models",
            ),
            (
                "brush",
                "object?",
                "Points around a place: `centre`, `radius`, `hardness`, `shift`, `scale` and \
                 `turn` as in the operation `brush` of models",
            ),
            ("opacity", "number?", "0 to 1"),
            ("order", "integer?", "Draw order, 0 to 1000"),
            ("multiply", "color?", "[r, g, b], 0 to 1"),
            ("screen", "color?", "[r, g, b], 0 to 1"),
            ("angle", "number?", "Rotation deformers: the angle itself"),
            ("scale", "number?", "Rotation deformers: the scale itself"),
            (
                "positions",
                "numbers?",
                "All points, x and y in turns, in the space of its deformer",
            ),
            (
                "on_canvas",
                "boolean?",
                "Add the difference on the canvas: the deformers above do not turn or bend it",
            ),
            (
                "curve",
                "string?",
                "The way to the next form: linear (default), smooth, step or inverse_step",
            ),
        ],
        run: |a, x| {
            let (scene, track) = a.place(x)?;
            let distort = x.inner("distort", &["to", "grid", "frame"])?;
            let known = ["centre", "radius", "hardness", "shift", "scale", "turn"];
            let brush = x.inner("brush", &known)?;
            let form = FrameForm {
                object: x.text("object")?.to_owned(),
                frame: x.frame("frame")?,
                reset: x.flag("reset")?.unwrap_or(false),
                change: x.form_change()?,
                movement: x.movement()?,
                distort: distort.map(|d| d.distort()).transpose()?,
                brush: brush.map(|b| b.brush()).transpose()?,
                on_canvas: x.flag("on_canvas")?.unwrap_or(false),
                curve: x.curve("curve")?,
            };
            a.set_form(scene, track, &form)?;
            Ok(json!({}))
        },
    },
    Operation {
        name: "move_forms",
        about: "Bring forms at frames to other frames, or copies of them. Answers how many.",
        arguments: &[
            SCENE,
            TRACK,
            FORMED,
            FRAMES,
            ("by", "integer", "Frames, negative for earlier"),
            ("copy", "boolean?", "Leave the old ones where they are"),
        ],
        run: |a, x| {
            let (_, track) = a.place(x)?;
            let copy = x.flag("copy")?.unwrap_or(false);
            let n = a.move_forms(track, &x.chosen()?, x.frame("by")?, copy)?;
            Ok(json!({ "forms": n }))
        },
    },
    Operation {
        name: "delete_forms",
        about: "Take forms at frames away. Answers how many.",
        arguments: &[SCENE, TRACK, FORMED, FRAMES],
        run: |a, x| {
            let (_, track) = a.place(x)?;
            Ok(json!({ "forms": a.delete_forms(track, &x.chosen()?)? }))
        },
    },
    Operation {
        name: "bake_controllers",
        about: "Write what all controllers of a scene do into the keys of the parameters, and turn \
                the controllers off. Motion files need this.",
        arguments: &[
            SCENE,
            (
                "every_frame",
                "boolean?",
                "A key in every frame instead of as few as possible",
            ),
        ],
        run: |a, x| {
            let scene = a.scene(x.maybe("scene")?)?;
            let every = x.flag("every_frame")?.unwrap_or(false);
            Ok(json!({ "parameters": a.bake_controllers(scene, every)? }))
        },
    },
];

impl Animator {
    fn place(&self, x: &Args) -> Result<(Node, Node), Error> {
        let scene = self.scene(x.maybe("scene")?)?;
        Ok((scene, self.track(scene, x.maybe("track")?)?))
    }

    fn answer_track(&self, track: Node) -> Result<Value, Error> {
        Ok(json!({ "track": self.e.text(track, "name") }))
    }

    fn change(&mut self, x: &Args, change: &Change) -> Result<Value, Error> {
        let (scene, track) = self.place(x)?;
        let names = x.texts("curves")?;
        let n = self.change_keys(scene, track, names.as_deref(), x.range("frames")?, change)?;
        Ok(json!({ "keys": n }))
    }
}

/// One number, or two.
fn value(name: &str, v: &Value) -> Result<Vec<f64>, Error> {
    let one = v.as_f64().map(|v| vec![v]);
    let list = || v.as_array()?.iter().map(Value::as_f64).collect();
    one.or_else(list)
        .ok_or_else(|| Error(format!("{v} is no value for {name}")))
}

fn key(name: &str, v: &Value) -> Result<KeyFrame, Error> {
    let bad = || Error(format!("{v} is no key for {name}"));
    let frame = |v: &Value| {
        v.as_i64()
            .and_then(|v| i32::try_from(v).ok())
            .ok_or_else(bad)
    };
    let kind = |v: &Value| match v {
        Value::Null => Ok(None),
        v => v.as_str().and_then(curve_of).map(Some).ok_or_else(bad),
    };
    if let Some(list) = v.as_array() {
        if !(2..=3).contains(&list.len()) {
            return Err(bad());
        }
        return Ok(KeyFrame {
            frame: frame(&list[0])?,
            value: value(name, &list[1])?,
            curve: kind(list.get(2).unwrap_or(&Value::Null))?,
            ..KeyFrame::default()
        });
    }
    let map = v.as_object().ok_or_else(bad)?;
    let known = ["frame", "value", "curve", "before", "after"];
    if map.keys().any(|k| !known.contains(&k.as_str())) {
        return Err(bad());
    }
    let handle = |k: &str| match &v[k] {
        Value::Null => Ok(None),
        h => <[f64; 2]>::try_from(value(name, h)?)
            .map(Some)
            .map_err(|_| bad()),
    };
    Ok(KeyFrame {
        frame: frame(&v["frame"])?,
        value: value(name, &v["value"])?,
        curve: kind(&v["curve"])?,
        before: handle("before")?,
        after: handle("after")?,
    })
}

fn scene_change(x: &Args) -> Result<SceneChange, Error> {
    let target = match x.maybe("target")? {
        None => None,
        Some(t) => {
            let found = Target::NAMES.iter().find(|(n, _)| *n == t);
            let names = Target::NAMES.map(|(n, _)| n).join(", ");
            Some(
                found
                    .ok_or_else(|| Error(format!("the target is one of {names}")))?
                    .1,
            )
        }
    };
    Ok(SceneChange {
        name: None,
        tag: x.maybe("tag")?.map(str::to_owned),
        size: x.array::<2>("size")?.map(|v| v.map(|v| v as i32)),
        fps: x.exact("fps")?,
        frames: x.integer("length")?,
        work_area: x.range("work_area")?,
        fade_in: x.exact("fade_in")?,
        fade_out: x.exact("fade_out")?,
        loops: x.flag("loops")?,
        loop_keys: x.flag("loop_keys")?,
        export: x.flag("export")?,
        target,
        index: None,
    })
}

impl Args<'_> {
    /// A number in full precision.
    fn exact(&self, name: &str) -> Result<Option<f64>, Error> {
        match self.0.get(name) {
            None | Some(Value::Null) => Ok(None),
            Some(v) => match v.as_f64().filter(|v| v.is_finite()) {
                Some(v) => Ok(Some(v)),
                None => fail(format!("{name} has to be a number")),
            },
        }
    }

    /// Places in the scene by frame.
    fn goals(&self) -> Result<Option<BTreeMap<i32, [f64; 2]>>, Error> {
        let Some(list) = self.0.get("goals").filter(|v| !v.is_null()) else {
            return Ok(None);
        };
        let list = list.as_array();
        let list = list.ok_or_else(|| Error("goals is a list of [frame, [x, y]]".into()))?;
        let one = |v: &Value| {
            let k = key("goals", v)?;
            match <[f64; 2]>::try_from(k.value) {
                Ok(at) => Ok((k.frame, at)),
                Err(_) => fail(format!("{v} is no goal; they are [frame, [x, y]]")),
            }
        };
        list.iter().map(one).collect::<Result<_, _>>().map(Some)
    }

    /// Some forms at frames.
    fn chosen(&self) -> Result<Chosen, Error> {
        Ok(Chosen {
            objects: self.texts("objects")?,
            frames: self.range("frames")?,
        })
    }

    fn frame(&self, name: &str) -> Result<i32, Error> {
        self.integer(name)?
            .ok_or_else(|| Error(format!("{name} is missing")))
    }

    /// First and last frame.
    fn range(&self, name: &str) -> Result<Option<[i32; 2]>, Error> {
        let Some(v) = self.array::<2>(name)? else {
            return Ok(None);
        };
        if v.iter().any(|v| v.fract() != 0.0) || v[0] > v[1] {
            return fail(format!("{name} has to be [first, last]"));
        }
        Ok(Some(v.map(|v| v as i32)))
    }

    fn curve(&self, name: &str) -> Result<Option<l2d_project::animation::Curve>, Error> {
        let Some(text) = self.maybe(name)? else {
            return Ok(None);
        };
        curve_of(text).map(Some).ok_or_else(|| {
            Error(format!(
                "{name} is one of smooth, linear, step, inverse_step, bezier"
            ))
        })
    }
}

/// Run operations one after another. The answers come in the same order. After
/// an error the editor is half changed and should be thrown away.
pub fn run(animator: &mut Animator, script: &Value) -> Result<Vec<Value>, Error> {
    run_all(animator, OPERATIONS, script)
}
