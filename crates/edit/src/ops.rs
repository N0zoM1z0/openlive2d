//! Edits as data: a list of JSON objects, for scripts and agents.
//!
//! Each has the name of an operation under `do` and its arguments. Unknown
//! names and arguments are errors.

use std::collections::HashMap;

use l2d_play::{Follower, MotionSync, SHAPES};
use l2d_project::model::{Model, Motion};
use l2d_project::texture::Picture;
use serde_json::{Map, Value, json};

use crate::auto::{self, Guess, Plan, Role};
use crate::face::{FaceMotion, FacePart, Strength};
use crate::features::{Eye, Mouth};
use crate::glue::{self, Hold};
use crate::hit::HitArea;
use crate::physics::{self, Pendulum};
use crate::shapes::{Brush, Distort, Paste, Pull};
use crate::skin::{Bending, Bent};
use crate::sway::{Side, Sway, Swing};
use crate::turn::{self, Depth, Turn};
use crate::{
    Atlas, AtlasMove, AtlasSpot, BrushChange, BrushInfo, BrushKind, CORNERS, Change, DeformPath,
    Editor, Error, Fit, Fitted, FormChange, Keys, LineChange, LineCurve, LinePoint, MeshEdit,
    MeshSettings, Mirror, Movement, ObjectChange, OrderFrom, Place, PointChange, Reflection,
    Removal, Resize, Strip, Style, Template, fail,
};

pub struct Operation<E = Editor> {
    pub name: &'static str,
    pub about: &'static str,
    /// Argument, type, meaning. A type with `?` can be left out.
    pub arguments: &'static [(&'static str, &'static str, &'static str)],
    pub(crate) run: fn(&mut E, &Args) -> Result<Value, Error>,
}

const OBJECT: (&str, &str, &str) = ("object", "id", "A mesh, deformer, part or glue");
const PARAMETER: (&str, &str, &str) = ("parameter", "id", "The parameter");
const PLACE_IN: (&str, &str, &str) = ("group", "id?", "Put it at the end of this group");
const PLACE_AFTER: (&str, &str, &str) = ("after", "id?", "Put it behind this parameter");

const AT: (&str, &str, &str) = (
    "at",
    "keys?",
    "Keys of the forms, like {\"ParamAngleX\": 30}. Parameters that are not named can have any key",
);
const GRID: (&str, &str, &str) = (
    "grid",
    "numbers?",
    "[columns, rows] of the coarse grid (default [2, 2]); it has one knot more each way",
);
const INPUT_PRESET: (&str, &str, &str) = ("input_preset", "string?", "head, body or bust");
const INPUTS: (&str, &str, &str) = (
    "inputs",
    "objects?",
    "Parameters that swing it: `parameter`, `type` (x, y, angle), `weight` in percent, `reflect`",
);
const PRESET: (&str, &str, &str) = (
    "preset",
    "string?",
    "Vertices: short hair, long hair, double hair, triple hair, light clothes, heavy clothes, \
     small bust, big bust, 10 vertices, 20 vertices",
);
const VERTICES: (&str, &str, &str) = (
    "vertices",
    "objects?",
    "From the top, without the fixed point: `mobility` (0.01 to 1), `delay`, `acceleration` \
     (0.01 to 10), `length` (0.1 to 100)",
);
const OUTPUTS: (&str, &str, &str) = (
    "outputs",
    "objects?",
    "Parameters it moves: `parameter`, `vertex` (from 1; default the next one), `scale`, \
     `weight` in percent, `reflect`, `type`",
);
const POSITION: (&str, &str, &str) = (
    "position",
    "numbers?",
    "Minimum, middle and maximum that x and y inputs are brought to (default -10, 0, 10)",
);
const ANGLE: (&str, &str, &str) = ("angle", "numbers?", "The same for angles");
const LINE_CURVE: (&str, &str, &str) = (
    "curve",
    "string?",
    "even (default) bends as little as possible, local bends only near its points",
);
const LINE_BRUSH: (&str, &str, &str) = (
    "brush",
    "string?",
    "The id of a brush that paints the line; \"\" for none",
);
const POINT_FIELDS: [&str; 6] = ["at", "width", "opacity", "color", "tint", "corner"];
const BRUSH_KIND: (&str, &str, &str) = (
    "kind",
    "string?",
    "tips (the ends of the picture at the ends of the line, its middle part in between forth and \
     back), repeat (only the middle part), edges (repeat, with strips of a fixed width at both \
     sides), stamps (small pictures turned at random). Default: tips for one picture, stamps for \
     more",
);
const BRUSH_NAME: (&str, &str, &str) = ("name", "string?", "");
const BRUSH_ACROSS: (&str, &str, &str) = (
    "across",
    "numbers?",
    "Heights in the picture from 0 (top) to 1: upper side, end of the upper strip, middle, start \
     of the lower strip, lower side (default [0, 0.3, 0.5, 0.7, 1])",
);
const BRUSH_ALONG: (&str, &str, &str) = (
    "along",
    "numbers?",
    "Places in the picture from 0 (left) to 1: start of the first tip, start and end of the \
     repeated part, end of the last tip (default [0, 0.1, 0.6, 1])",
);
const BRUSH_EDGES: (&str, &str, &str) = (
    "edges",
    "numbers?",
    "Widths of the upper and the lower strip in pixels, for tips and edges (default [1, 1])",
);
const BRUSH_DENSITY: (&str, &str, &str) = (
    "density",
    "number?",
    "How close stamps lie, 0 to 10 (default 4)",
);
const BRUSH_DETAIL: (&str, &str, &str) = (
    "detail",
    "number?",
    "Larger numbers pick larger stamps for the same width (default 1)",
);
const BRUSH_WIDTH: (&str, &str, &str) = (
    "width_factor",
    "number?",
    "Lines with the brush are so many times as wide (default 1)",
);
const MESHES_SEEN: (&str, &str, &str) = (
    "meshes",
    "ids?",
    "Which meshes (default: all that can be seen)",
);
const NETWORKS: (&str, &str, &str) = (
    "networks",
    "string?",
    "Folder with the .onnx files of the reference (default: the variable L2D_NETWORKS, then \
     ~/.config/l2d/networks)",
);
const CLASSIFIER: &str = "classifier_for_auto_deformer.onnx";
const INDEX: (&str, &str, &str) = (
    "index",
    "integer?",
    "Place in the list from 0; pendulums run in this order",
);

fn spot(s: &AtlasSpot) -> Value {
    json!({
        "atlas": s.atlas, "meshes": s.meshes, "box": s.area, "scale": s.scale, "turn": s.turn,
    })
}

fn guessed(g: &Guess) -> Value {
    let sure = f64::from((g.sure * 100.0).round()) / 100.0;
    json!({ "mesh": g.mesh, "role": g.role.name(), "sure": sure, "or": g.or.name() })
}

pub const OPERATIONS: &[Operation] = &[
    Operation {
        name: "add_keys",
        about: "Give an object forms at parameter values. New forms lie between the present ones, \
                so nothing moves until a form is changed. Beyond its first and last key an object is \
                not drawn at all; the answer tells it as `only_seen_between`.",
        arguments: &[
            OBJECT,
            PARAMETER,
            ("at", "numbers?", "The values"),
            (
                "count",
                "integer?",
                "Instead of values: 2 for both ends, 3 for ends and middle",
            ),
        ],
        run: |e, a| {
            let keys = match (a.numbers("at")?, a.integer("count")?) {
                (Some(v), None) => Keys::At(v),
                (None, Some(2)) => Keys::Two,
                (None, Some(3)) => Keys::Three,
                _ => return fail("add_keys needs either `at` or a `count` of 2 or 3"),
            };
            let (object, parameter) = (a.text("object")?, a.text("parameter")?);
            let mut answer = json!({ "added": e.add_keys(object, parameter, &keys)? });
            if let Some(range) = e.seen_between(object, parameter)? {
                answer["only_seen_between"] = json!(range);
            }
            Ok(answer)
        },
    },
    Operation {
        name: "remove_keys",
        about: "Remove keys with their forms, or cut the object off the parameter.",
        arguments: &[
            OBJECT,
            PARAMETER,
            ("at", "numbers?", "The keys; without it all of them go"),
            (
                "keep",
                "number?",
                "When all go: the look at this value stays (default: the parameter's default)",
            ),
        ],
        run: |e, a| {
            let (object, parameter) = (a.text("object")?, a.text("parameter")?);
            match a.numbers("at")? {
                Some(values) => {
                    for v in values {
                        e.remove_key(object, parameter, v)?;
                    }
                }
                None => e.remove_all_keys(object, parameter, a.number("keep")?)?,
            }
            Ok(json!({}))
        },
    },
    Operation {
        name: "change_keys",
        about: "Move keys to other values; their forms go along.",
        arguments: &[
            OBJECT,
            PARAMETER,
            ("from", "numbers", "Present keys"),
            ("to", "numbers", "Their new values, in the same order"),
        ],
        run: |e, a| {
            let (from, to) = (a.numbers("from")?, a.numbers("to")?);
            let (from, to) = (from.unwrap_or_default(), to.unwrap_or_default());
            if from.len() != to.len() {
                return fail("`from` and `to` need the same number of values");
            }
            let changes: Vec<(f32, f32)> = from.into_iter().zip(to).collect();
            e.change_keys(a.text("object")?, a.text("parameter")?, &changes)?;
            Ok(json!({}))
        },
    },
    Operation {
        name: "reverse_keys",
        about: "Mirror the keys, so that both ends of the parameter change roles.",
        arguments: &[OBJECT, PARAMETER],
        run: |e, a| {
            e.reverse_keys(a.text("object")?, a.text("parameter")?)?;
            Ok(json!({}))
        },
    },
    Operation {
        name: "move_keys",
        about: "Let another parameter do what this one does to an object.",
        arguments: &[
            OBJECT,
            ("from", "id", "The parameter that has the keys"),
            ("to", "id", "The parameter that gets them"),
        ],
        run: |e, a| {
            e.move_keys(a.text("object")?, a.text("from")?, a.text("to")?)?;
            Ok(json!({}))
        },
    },
    Operation {
        name: "set_curve",
        about: "Let points move on a curve between the keys of a parameter instead of on straight \
                lines. Needs 3 keys.",
        arguments: &[
            OBJECT,
            PARAMETER,
            (
                "kind",
                "string",
                "ellipse (keys are angles), smooth or linear",
            ),
            (
                "points",
                "integer?",
                "Keys put between two, 1 to 20 (default 5)",
            ),
            (
                "scale",
                "number?",
                "ellipse: degrees per unit of the parameter (default 1)",
            ),
        ],
        run: |e, a| {
            let kind = match a.text("kind")? {
                "ellipse" => "ELLIPSE",
                "smooth" => "SNS_CURVE",
                "linear" => "LINEAR",
                other => {
                    return fail(format!(
                        "kind can be ellipse, smooth or linear, not {other}"
                    ));
                }
            };
            let count = a.integer("points")?.unwrap_or(5);
            let scale = a.number("scale")?.unwrap_or(1.0);
            e.set_curve(a.text("object")?, a.text("parameter")?, kind, count, scale)?;
            Ok(json!({}))
        },
    },
    Operation {
        name: "create_parameter",
        about: "A new parameter, from -30 to 30 unless told otherwise. Answers its id.",
        arguments: &[
            ("id", "id?", "Default: the next free one"),
            ("name", "string?", "For people"),
            ("description", "string?", "For people"),
            ("min", "number?", ""),
            ("max", "number?", ""),
            ("default", "number?", ""),
            (
                "repeat",
                "boolean?",
                "The end is the beginning again, like an angle",
            ),
            ("blend", "boolean?", "Drives blend shapes instead of keys"),
            (
                "decimals",
                "integer?",
                "1 to 5 (default 3). Values closer to a key than 10^-decimals count as the key: with few of them movements jump",
            ),
            PLACE_IN,
            PLACE_AFTER,
        ],
        run: |e, a| {
            let id = e.create_parameter(&a.change("id")?, &a.place()?)?;
            Ok(json!({ "id": id }))
        },
    },
    Operation {
        name: "change_parameter",
        about: "Change settings of a parameter. Keys stay where they are; the answer names objects \
                with keys outside of the range.",
        arguments: &[
            PARAMETER,
            ("id", "id?", "A new id. Motions made before do not know it"),
            ("name", "string?", ""),
            ("description", "string?", ""),
            ("min", "number?", ""),
            ("max", "number?", ""),
            ("default", "number?", ""),
            ("repeat", "boolean?", ""),
            ("blend", "boolean?", "Only while no object has keys on it"),
            (
                "combined",
                "boolean?",
                "Shown as a plane with the parameter behind it",
            ),
            ("decimals", "integer?", ""),
        ],
        run: |e, a| {
            let outside = e.change_parameter(a.text("parameter")?, &a.change("id")?)?;
            Ok(json!({ "keys_outside": outside }))
        },
    },
    Operation {
        name: "delete_parameter",
        about: "Delete a parameter with its keys. Objects keep the look they have at its default.",
        arguments: &[PARAMETER],
        run: |e, a| {
            e.delete_parameter(a.text("parameter")?)?;
            Ok(json!({}))
        },
    },
    Operation {
        name: "duplicate_parameter",
        about: "A second parameter with the same settings and no keys. Answers its id.",
        arguments: &[PARAMETER],
        run: |e, a| Ok(json!({ "id": e.duplicate_parameter(a.text("parameter")?)? })),
    },
    Operation {
        name: "move_parameter",
        about: "Put a parameter elsewhere in the palette; without a place, at the end.",
        arguments: &[PARAMETER, PLACE_IN, PLACE_AFTER],
        run: |e, a| {
            e.move_parameter(a.text("parameter")?, &a.place()?)?;
            Ok(json!({}))
        },
    },
    Operation {
        name: "set_effect",
        about: "Say which parameters blinking or lip sync moves in the program that shows the model.",
        arguments: &[
            ("effect", "string", "blink or lip_sync"),
            ("parameters", "ids", "[] for none"),
        ],
        run: |e, a| {
            let effect = match a.text("effect")? {
                "blink" => "EYE_BLINK",
                "lip_sync" => "LIPSYNC",
                other => return fail(format!("effect can be blink or lip_sync, not {other}")),
            };
            let parameters = a.texts("parameters")?;
            let parameters = parameters.ok_or_else(|| Error("parameters is missing".into()))?;
            e.set_effect(effect, &parameters)?;
            Ok(json!({}))
        },
    },
    Operation {
        name: "create_group",
        about: "A new group of parameters. Answers its id.",
        arguments: &[("name", "string", "For people"), ("id", "id?", "")],
        run: |e, a| Ok(json!({ "id": e.create_group(a.text("name")?, a.maybe("id")?)? })),
    },
    Operation {
        name: "change_group",
        about: "Rename a group of parameters.",
        arguments: &[
            ("group", "id", "The group"),
            ("name", "string?", ""),
            ("id", "id?", "A new id"),
        ],
        run: |e, a| {
            e.change_group(a.text("group")?, a.maybe("name")?, a.maybe("id")?)?;
            Ok(json!({}))
        },
    },
    Operation {
        name: "delete_group",
        about: "Delete a group and all parameters in it. Answers their ids.",
        arguments: &[("group", "id", "The group")],
        run: |e, a| Ok(json!({ "deleted": e.delete_group(a.text("group")?)? })),
    },
    Operation {
        name: "change_object",
        about: "Settings of a mesh, part, deformer or glue.",
        arguments: &[
            OBJECT,
            ("id", "id?", "A new id"),
            ("name", "string?", "For people"),
            ("visible", "boolean?", "Hidden objects are not exported"),
            ("locked", "boolean?", "Only a mark for people"),
            (
                "order",
                "integer?",
                "Draw order in all forms, 0 to 1000, higher is in front",
            ),
            ("masks", "ids?", "Meshes that clip it; [] for none"),
            (
                "invert_masks",
                "boolean?",
                "Show what lies outside of the masks",
            ),
            (
                "color_blend",
                "string?",
                "NORMAL, ADD, MULTIPLY, SCREEN, OVERLAY, ...",
            ),
            (
                "alpha_blend",
                "string?",
                "OVER, ATOP, OUT, CONJOINT or DISJOINT",
            ),
            ("sketch", "boolean?", "Parts: a drawing aid, not exported"),
            ("group", "boolean?", "Parts: sort the content by itself"),
            (
                "offscreen",
                "boolean?",
                "Parts: draw the content on a picture of its own",
            ),
            ("culling", "boolean?", "Meshes: the back cannot be seen"),
            ("user_data", "string?", "Meshes: a note for the player"),
        ],
        run: |e, a| {
            let text = |name| a.maybe(name).map(|t| t.map(str::to_owned));
            let change = ObjectChange {
                id: text("id")?,
                name: text("name")?,
                visible: a.flag("visible")?,
                locked: a.flag("locked")?,
                order: a.integer("order")?,
                sketch: a.flag("sketch")?,
                group: a.flag("group")?,
                offscreen: a.flag("offscreen")?,
                masks: a.texts("masks")?,
                invert_masks: a.flag("invert_masks")?,
                color_blend: text("color_blend")?,
                alpha_blend: text("alpha_blend")?,
                culling: a.flag("culling")?,
                user_data: text("user_data")?,
            };
            e.change_object(a.text("object")?, &change)?;
            Ok(json!({}))
        },
    },
    Operation {
        name: "move_object",
        about: "Put an object into another part or to another place in its part.",
        arguments: &[
            OBJECT,
            ("part", "id?", "Default: the root"),
            (
                "index",
                "integer?",
                "Place from the front, 0 (default) is first",
            ),
        ],
        run: |e, a| {
            let index = a.integer("index")?.unwrap_or(0).max(0) as usize;
            e.move_object(a.text("object")?, a.maybe("part")?, index)?;
            Ok(json!({}))
        },
    },
    Operation {
        name: "create_part",
        about: "A new part, with objects in it if some are named. Answers its id.",
        arguments: &[
            ("name", "string", "For people"),
            ("id", "id?", ""),
            (
                "part",
                "id?",
                "The part around it (default: where the first object is, or the root)",
            ),
            ("objects", "ids?", "What to put in"),
        ],
        run: |e, a| {
            let objects = a.texts("objects")?.unwrap_or_default();
            let id = e.create_part(a.text("name")?, a.maybe("id")?, a.maybe("part")?, &objects)?;
            Ok(json!({ "id": id }))
        },
    },
    Operation {
        name: "create_warp",
        about: "A lattice around objects that hang on the same deformer; it bends them. Nothing \
                moves until its forms change. Answers its id.",
        arguments: &[
            ("objects", "ids", "Meshes and deformers"),
            ("id", "id?", ""),
            ("name", "string?", ""),
            ("columns", "integer?", "2 to 100, default 5"),
            ("rows", "integer?", "2 to 100, default 5"),
        ],
        run: |e, a| {
            let size = [
                a.integer("columns")?.unwrap_or(5),
                a.integer("rows")?.unwrap_or(5),
            ];
            let objects = a.texts("objects")?.unwrap_or_default();
            let id = e.create_warp(&objects, a.maybe("id")?, a.maybe("name")?, size)?;
            Ok(json!({ "id": id }))
        },
    },
    Operation {
        name: "create_rotation",
        about: "A joint above objects that hang on the same deformer. Nothing moves until its forms \
                change. Answers its id.",
        arguments: &[
            ("objects", "ids", "Meshes and deformers"),
            ("id", "id?", ""),
            ("name", "string?", ""),
            (
                "origin",
                "point?",
                "[x, y] on the canvas; default: the middle of the objects",
            ),
        ],
        run: |e, a| {
            let objects = a.texts("objects")?.unwrap_or_default();
            let origin = a.point("origin")?;
            let id = e.create_rotation(&objects, a.maybe("id")?, a.maybe("name")?, origin)?;
            Ok(json!({ "id": id }))
        },
    },
    Operation {
        name: "set_deformer",
        about: "Hang an object below another deformer. It stays where it is at its own keys.",
        arguments: &[OBJECT, ("deformer", "id?", "Default: none, the canvas")],
        run: |e, a| {
            e.set_deformer(a.text("object")?, a.maybe("deformer")?)?;
            Ok(json!({}))
        },
    },
    Operation {
        name: "delete",
        about: "Delete objects. Parts go with everything in them, meshes with their glues. Answers \
                all that is gone.",
        arguments: &[
            ("objects", "ids", ""),
            (
                "children",
                "string?",
                "What hangs on a deleted deformer: keep (default) its place, apply the movement \
                 of the deformer to it, or delete it",
            ),
        ],
        run: |e, a| {
            let how = match a.maybe("children")? {
                None | Some("keep") => Removal::Keep,
                Some("apply") => Removal::Apply,
                Some("delete") => Removal::WithChildren,
                Some(other) => {
                    return fail(format!(
                        "children can be keep, apply or delete, not {other}"
                    ));
                }
            };
            let objects = a.texts("objects")?.unwrap_or_default();
            Ok(json!({ "deleted": e.delete_objects(&objects, how)? }))
        },
    },
    Operation {
        name: "delete_empty",
        about: "Delete parts without content and deformers that move nothing.",
        arguments: &[],
        run: |e, _| Ok(json!({ "deleted": e.delete_empty()? })),
    },
    Operation {
        name: "generate_mesh",
        about: "New points for meshes, along the border and inside of what can be seen of their \
                pictures. Forms at all keys are carried over. Answers the numbers of points.",
        arguments: &[
            ("objects", "ids?", "Meshes (default: all that can be seen)"),
            (
                "preset",
                "string?",
                "standard (default), coarse for things that hardly bend, fine for mouths and eyelids",
            ),
            ("outer", "integer?", "Pixels between points on the border"),
            ("inner", "integer?", "Pixels between points inside"),
            ("margin", "integer?", "Pixels around the picture"),
            (
                "inner_margin",
                "integer?",
                "Pixels from the border to the first points inside",
            ),
            (
                "threshold",
                "integer?",
                "Alpha up to this counts as empty, 0 to 254",
            ),
        ],
        run: |e, a| {
            let mut s = match a.maybe("preset")? {
                None | Some("standard") => MeshSettings::STANDARD,
                Some("coarse") => MeshSettings::COARSE,
                Some("fine") => MeshSettings::FINE,
                Some(other) => {
                    return fail(format!(
                        "preset can be standard, coarse or fine, not {other}"
                    ));
                }
            };
            for (name, field, low, high) in [
                ("outer", &mut s.outer, 10, 200),
                ("inner", &mut s.inner, 10, 200),
                ("margin", &mut s.margin, 0, 50),
                ("inner_margin", &mut s.inner_margin, 0, 50),
                ("threshold", &mut s.threshold, 0, 254),
            ] {
                if let Some(v) = a.integer(name)? {
                    if !(low..=high).contains(&v) {
                        return fail(format!("{name} lies between {low} and {high}"));
                    }
                    *field = v;
                }
            }
            let ids = a.texts("objects")?.unwrap_or_else(|| e.visible_meshes());
            let counts = e.generate_mesh(&ids, &s)?;
            let points: Map<String, Value> = ids
                .into_iter()
                .zip(counts.into_iter().map(Value::from))
                .collect();
            Ok(json!({ "points": points }))
        },
    },
    Operation {
        name: "create_atlas",
        about: "Put the pictures of meshes on a new texture and let the meshes use it. Only meshes \
                on an atlas are exported. Answers what came out.",
        arguments: &[
            ("name", "string?", ""),
            (
                "objects",
                "ids?",
                "Meshes and parts (default: all that can be seen and is on no atlas)",
            ),
            (
                "size",
                "point?",
                "[width, height], powers of two (default: as large as needed, at most 4096)",
            ),
            (
                "scale",
                "number?",
                "Size of the pictures there (default: as large as fits, at most 1)",
            ),
            (
                "margin",
                "integer?",
                "Between pictures, 0 to 50 (default 3)",
            ),
            (
                "rotate",
                "boolean?",
                "Pictures may lie on their side (default true)",
            ),
        ],
        run: |e, a| {
            let size = a.point("size")?.map(|s| s.map(|v| v as i32));
            let made = e.create_atlas(&Atlas {
                name: a.maybe("name")?.map(str::to_owned),
                size,
                margin: a.integer("margin")?.unwrap_or(3),
                scale: a.number("scale")?,
                rotate: a.flag("rotate")?.unwrap_or(true),
                objects: a.texts("objects")?,
            })?;
            Ok(json!({
                "name": made.name,
                "size": made.size,
                "scale": made.scale,
                "pictures": made.pictures,
                "left_out": made.left_out,
            }))
        },
    },
    Operation {
        name: "atlas_places",
        about: "What lies where on the atlases: the meshes of each picture, its box in pixels, its \
                scale and turn. Changes nothing.",
        arguments: &[],
        run: |e, _| Ok(e.atlas_places()?.iter().map(spot).collect()),
    },
    Operation {
        name: "place_on_atlas",
        about: "Lay the pictures of meshes elsewhere on their atlas, or on another one. Answers \
                the new places, and pairs that lie on each other.",
        arguments: &[(
            "places",
            "objects",
            "For each picture: `mesh` (one that uses it) and what changes of `at` ([x, y] of the \
             left top corner of its box), `scale`, `turn` (degrees, clockwise), `atlas` (name)",
        )],
        run: |e, a| {
            let fields = ["mesh", "at", "scale", "turn", "atlas"];
            let mut moves = Vec::new();
            for p in a.objects("places", &fields)?.unwrap_or_default() {
                moves.push(AtlasMove {
                    mesh: p.text("mesh")?.to_owned(),
                    atlas: p.maybe("atlas")?.map(str::to_owned),
                    at: p.point("at")?,
                    scale: p.number("scale")?,
                    turn: p.number("turn")?,
                });
            }
            if moves.is_empty() {
                return fail("place_on_atlas needs `places`");
            }
            let (places, over) = e.place_on_atlas(&moves)?;
            let places: Vec<Value> = places.iter().map(spot).collect();
            Ok(json!({ "places": places, "overlaps": over }))
        },
    },
    Operation {
        name: "delete_atlas",
        about: "Take a texture away. Its meshes use the pictures of their layers again, and can go \
                on another atlas.",
        arguments: &[("name", "string", "")],
        run: |e, a| {
            e.delete_atlas(a.text("name")?)?;
            Ok(json!({}))
        },
    },
    Operation {
        name: "change_forms",
        about: "Change what an object looks like at some keys: values, or a movement on the canvas. \
                Without `at` all forms change. Answers how many did.",
        arguments: &[
            OBJECT,
            (
                "at",
                "keys?",
                "Parameter values that are keys, as {\"ParamAngleX\": 30}; parameters not named can \
                 have any key",
            ),
            ("move", "point?", "[x, y] canvas pixels, y down"),
            ("rotate", "number?", "Degrees, clockwise"),
            ("scale_by", "point?", "[x, y] factors, 1 for no change"),
            (
                "about",
                "point?",
                "Center of turning and scaling (default: the middle)",
            ),
            ("opacity", "number?", "0 to 1"),
            ("order", "integer?", "Draw order, 0 to 1000"),
            (
                "multiply",
                "color?",
                "[r, g, b], 0 to 1; white changes nothing",
            ),
            (
                "screen",
                "color?",
                "[r, g, b], 0 to 1; black changes nothing",
            ),
            ("angle", "number?", "Rotation deformers: the stored angle"),
            ("scale", "number?", "Rotation deformers: the stored scale"),
            ("intensity", "number?", "Glues: 0 to 1"),
            (
                "positions",
                "numbers?",
                "All points, x and y in turns, in the space of its deformer",
            ),
        ],
        run: |e, a| {
            let (change, movement) = (a.form_change()?, a.movement()?);
            if change == FormChange::default() && movement.is_none() {
                return fail("change_forms needs something to change");
            }
            let object = a.text("object")?;
            let forms = e.change_forms(object, &a.keys("at")?, &change, movement.as_ref())?;
            Ok(json!({ "forms": forms }))
        },
    },
    Operation {
        name: "synthesize_corners",
        about: "Make the forms where two parameters are both at an end from those where only one \
                is, by adding what each of them does. Needs 3 keys on both; forms at the four \
                corners are overwritten. Answers how many per object.",
        arguments: &[
            (
                "parameters",
                "ids",
                "Two parameters, such as ParamAngleX and ParamAngleY",
            ),
            (
                "objects",
                "ids?",
                "Meshes, deformers, parts, glues (default: all meshes and deformers with these \
                 keys that are visible and not locked)",
            ),
            (
                "corners",
                "strings?",
                "Only some: \"--\", \"-+\", \"+-\", \"++\" for the lower and upper ends",
            ),
            (
                "center",
                "boolean?",
                "Start from the middle of the ranges, not from the default values",
            ),
            (
                "at",
                "keys?",
                "Values of other parameters (default: their defaults)",
            ),
        ],
        run: |e, a| {
            let parameters = a.texts("parameters")?.unwrap_or_default();
            let [first, second] = parameters.as_slice() else {
                return fail("corners need two parameters");
            };
            let corners = match a.texts("corners")? {
                None => CORNERS.to_vec(),
                Some(names) => {
                    let corner = |name: &String| match name.as_str() {
                        "--" => Ok([false, false]),
                        "-+" => Ok([false, true]),
                        "+-" => Ok([true, false]),
                        "++" => Ok([true, true]),
                        other => fail(format!("{other} is no corner: --, -+, +- or ++")),
                    };
                    names.iter().map(corner).collect::<Result<_, _>>()?
                }
            };
            let objects = a.texts("objects")?;
            let center = a.flag("center")?.unwrap_or(false);
            let pair = [first.as_str(), second.as_str()];
            let done =
                e.synthesize_corners(pair, objects.as_deref(), &corners, center, &a.keys("at")?)?;
            let forms = done.into_iter().map(|(id, n)| (id, n.into()));
            Ok(json!({ "forms": forms.collect::<Map<String, Value>>() }))
        },
    },
    Operation {
        name: "mirror_motion",
        about: "Make the other side of a movement: from what objects do at one value of a \
                parameter, what they do at the same distance on the other side of its default. \
                The key is added if there is none; a form there is overwritten. Name all objects \
                that move, deformers too. Answers the value.",
        arguments: &[
            (
                "objects",
                "ids",
                "Meshes and deformers with a key at `from`",
            ),
            PARAMETER,
            ("from", "number", "The value where the movement is finished"),
            (
                "direction",
                "string?",
                "horizontal (default): left and right change places; vertical: top and bottom",
            ),
            (
                "axis",
                "number?",
                "Canvas position of the axis, x or y (default: the middle)",
            ),
            (
                "at",
                "keys?",
                "Values of other parameters (default: their defaults)",
            ),
        ],
        run: |e, a| {
            let Some(from) = a.number("from")? else {
                return fail("mirror_motion needs `from`");
            };
            let vertical = match a.maybe("direction")? {
                None | Some("horizontal") => false,
                Some("vertical") => true,
                Some(other) => return fail(format!("{other}: horizontal or vertical")),
            };
            let axis = a.number("axis")?;
            let how = Mirror { vertical, axis };
            let objects = a.texts("objects")?.unwrap_or_default();
            let to = e.mirror_motion(&objects, a.text("parameter")?, from, &a.keys("at")?, how)?;
            Ok(json!({ "to": to }))
        },
    },
    Operation {
        name: "reflect",
        about: "Turn finished objects over in all their forms, with everything below them. The \
                axis is the middle of the canvas, or of the deformer above. Answers all objects \
                with changed forms.",
        arguments: &[
            ("objects", "ids", "Meshes and deformers"),
            (
                "horizontal",
                "boolean?",
                "Left and right change places (default true)",
            ),
            (
                "vertical",
                "boolean?",
                "Top and bottom change places (default false)",
            ),
            (
                "places",
                "boolean?",
                "Rotation deformers named here move to the other side (default true)",
            ),
            (
                "reverse",
                "ids?",
                "Parameters whose keys are reversed, so that a turned over arm still goes up \
                 with the same values",
            ),
        ],
        run: |e, a| {
            let how = Reflection {
                horizontal: a.flag("horizontal")?.unwrap_or(true),
                vertical: a.flag("vertical")?.unwrap_or(false),
                places: a.flag("places")?.unwrap_or(true),
                reverse: a.texts("reverse")?.unwrap_or_default(),
            };
            let changed = e.reflect(&a.texts("objects")?.unwrap_or_default(), &how)?;
            Ok(json!({ "changed": changed }))
        },
    },
    Operation {
        name: "duplicate",
        about: "Copy objects with their forms and keys, each in front of its original. Parts bring \
                their content. Pictures are shared. Together with `reflect` this makes the other \
                arm. Answers the new id for every old one.",
        arguments: &[
            ("objects", "ids", "Meshes, deformers, parts, glues"),
            (
                "below",
                "boolean?",
                "Also what hangs on the deformers (default true)",
            ),
            (
                "rename",
                "strings?",
                "Two texts: the first one becomes the second one in ids and names, as [\"L\", \"R\"]",
            ),
        ],
        run: |e, a| {
            let rename = a.texts("rename")?;
            let rename = match rename.as_deref() {
                None => None,
                Some([from, to]) => Some([from.as_str(), to.as_str()]),
                Some(_) => return fail("`rename` needs two texts"),
            };
            let below = a.flag("below")?.unwrap_or(true);
            let made = e.duplicate(&a.texts("objects")?.unwrap_or_default(), below, rename)?;
            Ok(json!({ "copies": pairs(made) }))
        },
    },
    Operation {
        name: "resize",
        about: "Change the size of the canvas, or of the model on it. Pictures and textures stay \
                as they are.",
        arguments: &[
            ("size", "point?", "[width, height] of the canvas in pixels"),
            ("scale", "number?", "Factor for the model"),
            (
                "anchor",
                "point?",
                "The place of the canvas that stays: [0, 0] left and top, [1, 1] right and \
                 bottom (default [0.5, 0.5])",
            ),
        ],
        run: |e, a| {
            let size = a.point("size")?.map(|s| s.map(|v| v as u32));
            let scale = a.number("scale")?;
            if size.is_none() && scale.is_none() {
                return fail("resize needs `size` or `scale`");
            }
            e.resize(&Resize {
                size,
                scale: scale.unwrap_or(1.0),
                anchor: a.point("anchor")?.unwrap_or([0.5; 2]),
            })?;
            Ok(json!({ "canvas": e.canvas()? }))
        },
    },
    Operation {
        name: "convert_ids",
        about: "Write the ids of parameters and parts like ParamAngleX or like PARAM_ANGLE_X. \
                Files outside of the project that use them do not change. Answers old and new ids.",
        arguments: &[
            (
                "style",
                "string",
                "words (since version 3.0) or capitals (version 2.1)",
            ),
            ("parameters", "boolean?", "Default true"),
            ("parts", "boolean?", "Default true"),
        ],
        run: |e, a| {
            let style = match a.text("style")? {
                "words" => Style::Words,
                "capitals" => Style::Capitals,
                other => return fail(format!("{other}: words or capitals")),
            };
            let (parameters, parts) = (a.flag("parameters")?, a.flag("parts")?);
            let ids = e.convert_ids(style, parameters.unwrap_or(true), parts.unwrap_or(true))?;
            Ok(json!({ "ids": pairs(ids) }))
        },
    },
    Operation {
        name: "rename_project",
        about: "Exported files get this name.",
        arguments: &[("name", "string", "")],
        run: |e, a| {
            e.set_name(a.text("name")?);
            Ok(json!({}))
        },
    },
    Operation {
        name: "import_table",
        about: "Take ids, names, ranges and groups from a CSV table, as `l2d table` writes them. \
                Rows with an empty GUID make new parameters and groups. Answers how many rows \
                changed something that was there, and new ids.",
        arguments: &[("csv", "string", "The text of the table, with its header")],
        run: |e, a| {
            let done = e.import_table(a.text("csv")?)?;
            Ok(json!({ "changed": done.changed, "created": done.created }))
        },
    },
    Operation {
        name: "create_pendulum",
        about: "A new pendulum of the physics: inputs swing it, its vertices move outputs. A \
                preset comes first, then the entries of the list. Answers its id.",
        arguments: &[
            ("name", "string", "A name no other pendulum has"),
            INPUT_PRESET,
            INPUTS,
            PRESET,
            VERTICES,
            OUTPUTS,
            POSITION,
            ANGLE,
            INDEX,
        ],
        run: |e, a| {
            let p = a.pendulum(e)?;
            Ok(json!({ "id": e.create_pendulum(a.text("name")?, &p)? }))
        },
    },
    Operation {
        name: "change_pendulum",
        about: "Change a pendulum. Lists that are given replace the old ones.",
        arguments: &[
            ("pendulum", "string", "Its name"),
            ("name", "string?", "A new name"),
            INPUT_PRESET,
            INPUTS,
            PRESET,
            VERTICES,
            OUTPUTS,
            POSITION,
            ANGLE,
            INDEX,
        ],
        run: |e, a| {
            let p = a.pendulum(e)?;
            e.change_pendulum(a.text("pendulum")?, &p)?;
            Ok(json!({}))
        },
    },
    Operation {
        name: "delete_pendulums",
        about: "Delete pendulums of the physics.",
        arguments: &[("pendulums", "strings", "Their names")],
        run: |e, a| {
            e.delete_pendulums(&a.texts("pendulums")?.unwrap_or_default())?;
            Ok(json!({}))
        },
    },
    Operation {
        name: "physics_rate",
        about: "Steps per second of the physics.",
        arguments: &[(
            "fps",
            "integer?",
            "10 to 120; without it one step per picture",
        )],
        run: |e, a| {
            e.set_physics_rate(a.integer("fps")?)?;
            Ok(json!({}))
        },
    },
    Operation {
        name: "fit_physics",
        about: "Set the scales of pendulum outputs so that their parameters just reach their ends, \
                while motions play or in a test movement of all inputs. Answers what became of each.",
        arguments: &[
            ("pendulums", "strings?", "Names; default: all"),
            (
                "motions",
                "strings?",
                "Paths of .motion3.json files (default: waves of three speeds, then sudden turns)",
            ),
            (
                "only",
                "string?",
                "increase: only scales that are too small; decrease: only those too large",
            ),
        ],
        run: |e, a| {
            let mut motions = Vec::new();
            for path in a.texts("motions")?.unwrap_or_default() {
                let bad = |x: &dyn std::fmt::Display| Error(format!("{path}: {x}"));
                let data = std::fs::read(&path).map_err(|x| bad(&x))?;
                motions.push(l2d_play::Motion::read(&data).map_err(|x| bad(&x))?);
            }
            let which = match a.maybe("only")? {
                None => Fit::Both,
                Some("increase") => Fit::Increase,
                Some("decrease") => Fit::Decrease,
                Some(other) => return fail(format!("only is increase or decrease, not {other}")),
            };
            let names = a.texts("pendulums")?;
            let short = |v: f32| (f64::from(v) * 1e3).round() / 1e3;
            let done = e.fit_physics(names.as_deref(), &motions, which)?;
            let one = |f: &Fitted| {
                json!({
                    "pendulum": f.pendulum, "parameter": f.parameter, "vertex": f.vertex,
                    "reached": short(f.reached), "old": short(f.old), "new": short(f.new),
                })
            };
            Ok(done.iter().map(one).collect())
        },
    },
    Operation {
        name: "import_physics",
        about: "Replace all pendulums by those of a physics3.json file. Answers what could not \
                be taken.",
        arguments: &[("physics", "object", "The content of the file")],
        run: |e, a| {
            let file = a.0.get("physics").unwrap_or(&Value::Null);
            Ok(json!({ "notes": e.import_physics(file)? }))
        },
    },
    Operation {
        name: "set_motion_sync",
        about: "Say which shape the mouth has for each vowel, so that it follows a voice: a new \
                motion sync setting, or changes to the one of the name. Exported as \
                motionsync3.json; `motion_sync` in animations uses it as well. Answers the \
                parameters it moves and those of the preset that the model lacks.",
        arguments: &[
            ("name", "string", "Its name"),
            ("rename", "string?", "A new name"),
            (
                "preset",
                "string?",
                "basic: ParamMouthForm and ParamMouthOpenY; vowels: ParamMouthOpenY and the blend \
                 shapes ParamA, ParamI, ParamU, ParamE, ParamO. Replaces the parameters. A new \
                 setting starts from basic, also if there are `parameters`",
            ),
            (
                "parameters",
                "objects?",
                "More parameters than the preset has, or changes to them: {parameter, values: for silence, a, i, u, e, o, \
                 smooth: how much of the last value stays in each frame, in percent (25), damper: \
                 smaller changes are left out (0)}",
            ),
            ("remove", "strings?", "Parameters to leave out"),
            (
                "scales",
                "object?",
                "How easily each sound wins, {Silence, A, I, U, E, O}, 0.1 to 10; usual are 1, \
                 0.3, 1, 1.5, 6, 8",
            ),
            ("off", "strings?", "Sounds that do not count"),
            (
                "blend",
                "number?",
                "How much weaker vowels mix in, 0 to 1 (0.5)",
            ),
            ("smoothing", "integer?", "1 to 100 (60)"),
            ("rate", "number?", "Shapes per second, 1 to 120 (30)"),
        ],
        run: |e, a| {
            let name = a.text("name")?;
            let old = motion_syncs(e)?.into_iter().find(|s| s.name == name);
            let new = old.is_none();
            let mut s = old.unwrap_or_else(|| MotionSync::new("", name));
            let mut missing = Vec::new();
            // Whoever only shapes one parameter still wants the mouth to open.
            let preset = a.maybe("preset")?.or(new.then_some("basic"));
            if let Some(p) = preset {
                let all = MotionSync::preset(p)?;
                (s.followers, missing) = e.known_followers(all);
            }
            let fields = ["parameter", "values", "smooth", "damper"];
            for p in a.objects("parameters", &fields)?.unwrap_or_default() {
                let id = p.text("parameter")?;
                e.parameter(id)?;
                let at = s.followers.iter().position(|f| f.id == id);
                let mut f = match (at, p.array("values")?) {
                    (Some(at), None) => s.followers[at].clone(),
                    (_, Some(values)) => {
                        let f = Follower::new(id, id, [f32::MIN, f32::MAX], values);
                        e.known_followers(vec![f]).0.remove(0)
                    }
                    _ => return fail(format!("{id} needs six values")),
                };
                f.smooth = p.integer("smooth")?.unwrap_or(f.smooth).clamp(0, 100);
                f.damper = p.number("damper")?.unwrap_or(f.damper).max(0.0);
                match at {
                    Some(at) => s.followers[at] = f,
                    None => s.followers.push(f),
                }
            }
            for id in a.texts("remove")?.unwrap_or_default() {
                s.followers.retain(|f| f.id != id);
            }
            let sound = |name: &str| {
                let found = SHAPES.iter().position(|s| *s == name);
                found.ok_or_else(|| Error(format!("sounds are {}", SHAPES.join(", "))))
            };
            for (name, v) in a.object("scales")?.into_iter().flatten() {
                let v = v.as_f64().filter(|v| (0.1..=10.0).contains(v));
                let v = v.ok_or_else(|| Error("scales are from 0.1 to 10".into()))?;
                s.weights[sound(name)?].scale = v as f32;
            }
            if let Some(off) = a.texts("off")? {
                s.weights.iter_mut().for_each(|w| w.enabled = true);
                for name in off {
                    s.weights[sound(&name)?].enabled = false;
                }
            }
            s.blend = a.number("blend")?.unwrap_or(s.blend);
            s.smoothing = a.integer("smoothing")?.unwrap_or(s.smoothing);
            s.rate = a.number("rate")?.unwrap_or(s.rate);
            s.name = a.maybe("rename")?.unwrap_or(name).to_owned();
            let id = e.put_motion_sync(name, &s)?;
            let moved: Vec<&String> = s.followers.iter().map(|f| &f.id).collect();
            Ok(json!({ "id": id, "parameters": moved, "missing": missing }))
        },
    },
    Operation {
        name: "delete_motion_sync",
        about: "Delete motion sync settings.",
        arguments: &[("names", "strings", "Their names")],
        run: |e, a| {
            e.delete_motion_sync(&a.texts("names")?.unwrap_or_default())?;
            Ok(json!({}))
        },
    },
    Operation {
        name: "import_motion_sync",
        about: "Replace all motion sync settings by those of a motionsync3.json file. Answers \
                their names.",
        arguments: &[("motion_sync", "object", "The content of the file")],
        run: |e, a| {
            let file = a.0.get("motion_sync").unwrap_or(&Value::Null).to_string();
            let all = MotionSync::read_all(file.as_bytes())?;
            Ok(json!({ "names": e.import_motion_sync(&all)? }))
        },
    },
    Operation {
        name: "bind_glue",
        about: "Glue the edges of two meshes together: vertices that are near each other become \
                pairs that meet in the middle. Answers the glue and the number of new pairs.",
        arguments: &[
            ("first", "id", "A mesh"),
            ("second", "id", "Another mesh"),
            (
                "first_vertices",
                "numbers?",
                "Vertex numbers to choose from (default all)",
            ),
            (
                "second_vertices",
                "numbers?",
                "The same for the second mesh",
            ),
            (
                "distance",
                "number?",
                "How far apart two vertices may be, in pixels (default 40)",
            ),
            (
                "join",
                "boolean?",
                "Move both vertices to their middle in the meshes, too, so that pictures with a \
                 gap are not stretched (default false)",
            ),
        ],
        run: |e, a| {
            let (first, second) = (
                a.vertices("first_vertices")?,
                a.vertices("second_vertices")?,
            );
            let (glue, pairs) = e.bind_glue(
                [a.text("first")?, a.text("second")?],
                [first.as_deref(), second.as_deref()],
                a.number("distance")?.unwrap_or(40.0),
                a.flag("join")?.unwrap_or(false),
            )?;
            Ok(json!({ "glue": glue, "pairs": pairs }))
        },
    },
    Operation {
        name: "unbind_glue",
        about: "Loosen vertices of a mesh from a glue. A glue without pairs is deleted. Answers \
                how many pairs are left.",
        arguments: &[
            ("glue", "id", "The glue"),
            ("mesh", "id", "One of its meshes"),
            ("vertices", "numbers", "Vertex numbers of this mesh"),
        ],
        run: |e, a| {
            let vertices = a.vertices("vertices")?.unwrap_or_default();
            let left = e.unbind_glue(a.text("glue")?, a.text("mesh")?, &vertices)?;
            Ok(json!({ "left": left }))
        },
    },
    Operation {
        name: "hold_glue",
        about: "Say which mesh of a glue keeps its place. 1: the second one comes to the first; \
                0: the first one comes to the second; 0.5: they meet in the middle. One number, \
                one for each pair, or two with places between which it changes evenly.",
        arguments: &[
            ("glue", "id", "The glue"),
            ("first", "numbers", "Strength of the first mesh, 0 to 1"),
            (
                "from",
                "point?",
                "With two numbers: [x, y] on the canvas for the first one",
            ),
            ("to", "point?", "The same for the second one"),
        ],
        run: |e, a| {
            let v = a.numbers("first")?.unwrap_or_default();
            let hold = match (v.as_slice(), a.point("from")?, a.point("to")?) {
                ([v], None, None) => Hold::All(*v),
                ([v, w], Some(p), Some(q)) => Hold::Ramp([(p, *v), (q, *w)]),
                (_, None, None) => Hold::Each(v),
                _ => return fail("`from` and `to` come together, with two numbers"),
            };
            Ok(json!({ "pairs": e.hold_glue(a.text("glue")?, &hold)? }))
        },
    },
    Operation {
        name: "show_glue",
        about: "The pairs of a glue: vertex numbers, places on the canvas, strength of the first \
                mesh. Changes nothing.",
        arguments: &[("glue", "id", "The glue")],
        run: |e, a| {
            let (meshes, pairs) = e.glue_pairs(a.text("glue")?)?;
            let one = |p: &glue::Pair| {
                json!({
                    "vertices": p.vertices, "places": p.places, "weights": p.weights,
                })
            };
            let pairs: Value = pairs.iter().map(one).collect();
            Ok(json!({ "meshes": meshes, "pairs": pairs }))
        },
    },
    Operation {
        name: "create_chain",
        about: "Rotation deformers along a line, for hair, ribbons, arms and tails: one at each \
                point and one half way between two, each below the one before, starting below the \
                deformer of the mesh. Each gets a parameter that turns it. The mesh itself does \
                not change; `skin` makes it follow. Answers all new ids.",
        arguments: &[
            ("mesh", "id", "The mesh"),
            (
                "line",
                "points?",
                "[[x, y], ...] on the canvas, from the root to the tip (default: its deform path)",
            ),
            (
                "angle",
                "number?",
                "Range of the parameters in degrees to both sides (default 45, 0 for none)",
            ),
        ],
        run: |e, a| {
            let angle = a.number("angle")?.unwrap_or(45.0);
            if !(0.0..=360.0).contains(&angle) {
                return fail("the angle lies between 0 and 360");
            }
            let line = a.points("line")?;
            let angle = (angle > 0.0).then_some(angle);
            let c = e.create_chain(a.text("mesh")?, line.as_deref(), angle)?;
            Ok(json!({
                "part": c.part, "deformers": c.deformers,
                "group": c.group, "parameters": c.parameters,
            }))
        },
    },
    Operation {
        name: "skin",
        about: "Make a mesh follow a chain of rotation deformers softly: it is cut into a piece \
                for each deformer, and neighbours are glued. The mesh stays, hidden. `gaps` \
                counts edges that can open; then the mesh needs smaller triangles or the chain \
                longer steps. What is wide compared with its bends, like a bushy tail, tears: put \
                some warp deformers around it and `bend` them instead.",
        arguments: &[
            ("mesh", "id", "The mesh"),
            (
                "deformers",
                "ids",
                "Two or more rotation deformers, one below the other",
            ),
        ],
        run: |e, a| {
            let deformers = a.texts("deformers")?.unwrap_or_default();
            let s = e.skin(a.text("mesh")?, &deformers)?;
            Ok(json!({ "part": s.part, "meshes": s.meshes, "glues": s.glues, "gaps": s.gaps }))
        },
    },
    Operation {
        name: "bend",
        about: "Bend a mesh or a warp deformer along a line, in its forms at some keys. What is \
                near the line turns with it. Answers the number of forms.",
        arguments: &[
            ("object", "id", "A mesh or a warp deformer"),
            ("at", "keys?", "Keys of the forms, like for `change_form`"),
            (
                "line",
                "points?",
                "[[x, y], ...] on the canvas as it is now (default: the deform path of the mesh)",
            ),
            ("to", "points?", "Where these points go"),
            (
                "by",
                "number?",
                "In place of `to`: degrees that the end of the line turns, clockwise, and less and \
                 less towards its start. For tails, hair and cloth",
            ),
            (
                "from",
                "number?",
                "With `by`: share of the line at its start that stays (default 0)",
            ),
            (
                "width",
                "number?",
                "Beyond this many pixels points only move and do not turn (default 200)",
            ),
            (
                "hardness",
                "number?",
                "Share of the width that turns fully, 0 to 1 (default 0.5)",
            ),
        ],
        run: |e, a| {
            let bending = Bending {
                path: a.points("line")?,
                to: match (a.points("to")?, a.number("by")?) {
                    (Some(to), None) => Bent::To(to),
                    (None, Some(degrees)) => Bent::By {
                        degrees,
                        from: a.number("from")?.unwrap_or(0.0),
                    },
                    _ => return fail("say either where the line goes, `to`, or `by` how much"),
                },
                width: a.number("width")?.unwrap_or(200.0),
                hardness: a.number("hardness")?.unwrap_or(0.5),
            };
            let forms = e.bend(a.text("object")?, &a.keys("at")?, &bending)?;
            Ok(json!({ "forms": forms }))
        },
    },
    Operation {
        name: "show_mesh",
        about: "Points of a mesh on the canvas at the default values, its border and inner edges \
                and triangles, all by vertex number. Changes nothing.",
        arguments: &[("mesh", "id", "The mesh")],
        run: |e, a| {
            let v = e.mesh_view(a.text("mesh")?)?;
            Ok(json!({
                "points": v.points, "border": v.border, "inner": v.inner,
                "triangles": v.triangles,
            }))
        },
    },
    Operation {
        name: "edit_mesh",
        about: "Change points and edges of a finished mesh; forms at all keys and the picture \
                follow. The border closes over points that go, and points outside of it become a \
                part of it. Triangles are completed. Numbers are those of `show_mesh`, new points \
                go on counting; afterwards the numbers can be others. Answers the number of points.",
        arguments: &[
            ("mesh", "id", "The mesh"),
            ("delete", "numbers?", "Points that go"),
            ("move", "objects?", "`point` and `to` [x, y] on the canvas"),
            ("add", "points?", "New points [[x, y], ...]"),
            ("connect", "pairs?", "New edges [[vertex, vertex], ...]"),
            ("disconnect", "pairs?", "Edges that go"),
            (
                "rebuild",
                "boolean?",
                "Forget all inner edges and connect anew (default false)",
            ),
        ],
        run: |e, a| {
            let mut moves = Vec::new();
            for m in a.objects("move", &["point", "to"])?.unwrap_or_default() {
                let point = m.integer("point")?.and_then(|p| usize::try_from(p).ok());
                match (point, m.point("to")?) {
                    (Some(p), Some(to)) => moves.push((p, to)),
                    _ => return fail("a move needs `point` and `to`"),
                }
            }
            let edit = MeshEdit {
                delete: a.vertices("delete")?.unwrap_or_default(),
                moves,
                add: a.points("add")?.unwrap_or_default(),
                connect: a.pairs("connect")?.unwrap_or_default(),
                disconnect: a.pairs("disconnect")?.unwrap_or_default(),
                rebuild: a.flag("rebuild")?.unwrap_or(false),
            };
            Ok(json!({ "points": e.edit_mesh(a.text("mesh")?, &edit)? }))
        },
    },
    Operation {
        name: "refine_mesh",
        about: "Four triangles for each one of a mesh. Old points keep their numbers and glues. \
                Answers the number of points.",
        arguments: &[("mesh", "id", "The mesh")],
        run: |e, a| Ok(json!({ "points": e.refine_mesh(a.text("mesh")?)? })),
    },
    Operation {
        name: "draw_mesh",
        about: "Replace a mesh by one of your own: an outline with points in it, or points and \
                edges that enclose something. Only what lies inside is drawn later.",
        arguments: &[
            ("mesh", "id", "The mesh"),
            (
                "outline",
                "points?",
                "[[x, y], ...] around the picture, in order",
            ),
            (
                "points",
                "points?",
                "Points inside, or all points when there is no outline",
            ),
            (
                "edges",
                "pairs?",
                "[[a, b], ...] between points; the outline is counted first",
            ),
        ],
        run: |e, a| {
            let mut points = a.points("outline")?.unwrap_or_default();
            let n = points.len();
            let mut edges: Vec<[usize; 2]> = (0..n).map(|i| [i, (i + 1) % n]).collect();
            points.extend(a.points("points")?.unwrap_or_default());
            edges.extend(a.pairs("edges")?.unwrap_or_default());
            e.draw_mesh(a.text("mesh")?, &points, &edges)?;
            Ok(json!({ "points": points.len() }))
        },
    },
    Operation {
        name: "stroke_mesh",
        about: "Replace a mesh by a band along a line, for lashes, brows, strands and strings. \
                Answers the number of points.",
        arguments: &[
            ("mesh", "id", "The mesh"),
            (
                "line",
                "points",
                "[[x, y], ...] along the middle of the picture",
            ),
            ("width", "number", "Pixels from the line to each side"),
            (
                "step",
                "number?",
                "Pixels between two points along the line (default 20)",
            ),
            (
                "centre",
                "boolean?",
                "Points on the line, too (default false)",
            ),
        ],
        run: |e, a| {
            let count = e.stroke_mesh(
                a.text("mesh")?,
                &a.points("line")?.unwrap_or_default(),
                a.number("width")?.unwrap_or(0.0),
                a.number("step")?.unwrap_or(20.0),
                match a.flag("centre")? {
                    Some(true) => Strip::Three,
                    _ => Strip::Two,
                },
            )?;
            Ok(json!({ "points": count }))
        },
    },
    Operation {
        name: "create_line",
        about: "Draw a line with a pen: a smooth curve through points, with its own width, color and \
                opacity at each of them. It can have keys and deformers like a mesh; `change_forms`, \
                `distort` and others move its points. An export makes meshes of lines. Answers the id.",
        arguments: &[
            (
                "points",
                "objects",
                "On the canvas: `at` [x, y], `width` in pixels (0 for a sharp end), `color` RRGGBB, \
                 `opacity`, `corner` (straight on both sides), `tint` (0 to 1: how far the color \
                 replaces those of the brush). What a point does not say is taken from the one \
                 before (default width 6, black, tint 1)",
            ),
            ("id", "id?", ""),
            ("name", "string?", ""),
            ("part", "id?", "Default: the root part"),
            ("deformer", "id?", "The deformer that moves it"),
            (
                "closed",
                "boolean?",
                "The last point is joined to the first one",
            ),
            LINE_CURVE,
            LINE_BRUSH,
        ],
        run: |e, a| {
            let mut points = Vec::new();
            let mut last = LinePoint::default();
            for o in a.objects("points", &POINT_FIELDS)?.unwrap_or_default() {
                let c = point_change(&o)?;
                last = LinePoint {
                    at: c.at.ok_or_else(|| Error("a point has no `at`".into()))?,
                    width: c.width.unwrap_or(last.width),
                    opacity: c.opacity.unwrap_or(last.opacity),
                    color: c.color.unwrap_or(last.color),
                    tint: c.tint.unwrap_or(last.tint),
                    corner: c.corner.unwrap_or(false),
                };
                points.push(last);
            }
            let id = e.create_line(
                &points,
                a.maybe("id")?,
                a.maybe("name")?,
                a.maybe("part")?,
                a.maybe("deformer")?,
                &line_change(a)?,
            )?;
            Ok(json!({ "id": id }))
        },
    },
    Operation {
        name: "outline",
        about: "Draw a line around what can be seen of a mesh. It is in front of everything in its \
                part and hangs on the same deformer. Answers the id.",
        arguments: &[
            ("mesh", "id", "The mesh"),
            ("id", "id?", ""),
            ("width", "number?", "In pixels (default 6)"),
            ("color", "string?", "RRGGBB (default black)"),
            (
                "tolerance",
                "number?",
                "How far the points may leave the outline, in pixels (default 3)",
            ),
        ],
        run: |e, a| {
            let mesh = a.text("mesh")?;
            let places = e.outline_points(mesh, a.number("tolerance")?.unwrap_or(3.0).max(0.5))?;
            let one = LinePoint {
                width: a.number("width")?.unwrap_or(6.0),
                color: a.maybe("color")?.map_or(Ok([0.0; 3]), color)?,
                ..LinePoint::default()
            };
            let points: Vec<LinePoint> = places
                .into_iter()
                .map(|at| LinePoint { at, ..one })
                .collect();
            let id = e.outline_line(mesh, a.maybe("id")?, &points)?;
            Ok(json!({ "id": id, "points": points.len() }))
        },
    },
    Operation {
        name: "show_line",
        about: "Points of a line on the canvas, at the default values or at others.",
        arguments: &[
            ("line", "id", "The line"),
            ("pose", "keys?", "Values of parameters"),
        ],
        run: |e, a| {
            let points = e.line_points(a.text("line")?, &a.keys("pose")?)?;
            let one = |p: &LinePoint| {
                let [r, g, b] = p.color.map(|c| (c * 255.0).round() as u8);
                let short = |v: f32| (f64::from(v) * 1e3).round() / 1e3;
                json!({
                    "at": p.at.map(short), "width": short(p.width), "opacity": short(p.opacity),
                    "color": format!("{r:02X}{g:02X}{b:02X}"), "tint": short(p.tint),
                    "corner": p.corner,
                })
            };
            Ok(points.iter().map(one).collect())
        },
    },
    Operation {
        name: "change_line",
        about: "Change a line or its points.",
        arguments: &[
            ("line", "id", "The line"),
            AT,
            (
                "points",
                "objects?",
                "Like in create_line, with `index`: one number or a list, without it all points. \
                 Corners are the same at all keys",
            ),
            (
                "closed",
                "boolean?",
                "The last point is joined to the first one",
            ),
            LINE_CURVE,
            LINE_BRUSH,
        ],
        run: |e, a| {
            let mut points = Vec::new();
            let known: Vec<&str> = POINT_FIELDS.iter().copied().chain(["index"]).collect();
            for o in a.objects("points", &known)?.unwrap_or_default() {
                let mut c = point_change(&o)?;
                c.points = match o.0.get("index") {
                    Some(Value::Array(_)) => o.vertices("index")?,
                    _ => o.integer("index")?.map(|i| vec![i.max(0) as usize]),
                };
                points.push(c);
            }
            e.change_line(a.text("line")?, &line_change(a)?, &a.keys("at")?, &points)?;
            Ok(json!({}))
        },
    },
    Operation {
        name: "add_line_point",
        about: "Put another point on a line, at all keys, without bending it much.",
        arguments: &[
            ("line", "id", "The line"),
            (
                "index",
                "integer",
                "Its number: 1 is between the first two points; their number at the seam of a \
                 closed line",
            ),
            (
                "share",
                "number?",
                "Where between its neighbours, 0 to 1 (default 0.5)",
            ),
        ],
        run: |e, a| {
            let index = a.integer("index")?.unwrap_or(0).max(0) as usize;
            let share = a.number("share")?.unwrap_or(0.5);
            e.add_line_point(a.text("line")?, index, share)?;
            Ok(json!({}))
        },
    },
    Operation {
        name: "delete_line_points",
        about: "Take points out of a line, at all keys.",
        arguments: &[("line", "id", "The line"), ("points", "integers", "From 0")],
        run: |e, a| {
            let points = a.vertices("points")?.unwrap_or_default();
            e.delete_line_points(a.text("line")?, &points)?;
            Ok(json!({}))
        },
    },
    Operation {
        name: "create_brush",
        about: "Make a brush for lines from .png files. One picture lies along the line from left to \
                right; many are stamped on it. Lines use it with `brush`. Answers the id.",
        arguments: &[
            ("pictures", "strings", "Paths of .png files"),
            ("id", "id?", ""),
            BRUSH_NAME,
            BRUSH_KIND,
            BRUSH_ACROSS,
            BRUSH_ALONG,
            BRUSH_EDGES,
            BRUSH_DENSITY,
            BRUSH_DETAIL,
            BRUSH_WIDTH,
        ],
        run: |e, a| {
            let mut pictures = Vec::new();
            for path in a.texts("pictures")?.unwrap_or_default() {
                let bad = |x: &dyn std::fmt::Display| Error(format!("{path}: {x}"));
                let data = std::fs::read(&path).map_err(|x| bad(&x))?;
                pictures.push(Picture::read_png(&data).map_err(|x| bad(&x))?);
            }
            let id = e.create_brush(pictures, a.maybe("id")?, &brush_change(a)?)?;
            Ok(json!({ "id": id }))
        },
    },
    Operation {
        name: "change_brush",
        about: "Change how a brush paints.",
        arguments: &[
            ("brush", "string", "Its id"),
            BRUSH_NAME,
            BRUSH_KIND,
            BRUSH_ACROSS,
            BRUSH_ALONG,
            BRUSH_EDGES,
            BRUSH_DENSITY,
            BRUSH_DETAIL,
            BRUSH_WIDTH,
        ],
        run: |e, a| {
            e.change_brush(a.text("brush")?, &brush_change(a)?)?;
            Ok(json!({}))
        },
    },
    Operation {
        name: "show_brushes",
        about: "The brushes for lines and which lines use them.",
        arguments: &[],
        run: |e, _| {
            // Shortest numbers, as they are in the file.
            let short = |v: f32| v.to_string().parse::<f64>().unwrap_or(0.0);
            let list = |v: &[f32]| v.iter().map(|v| short(*v)).collect::<Vec<f64>>();
            let one = |b: &BrushInfo| {
                let c = &b.settings;
                json!({
                    "id": b.id, "name": c.name, "kind": c.kind.map(BrushKind::name),
                    "size": b.size, "stamps": b.stamps, "lines": b.lines,
                    "across": c.across.map(|v| list(&v)), "along": c.along.map(|v| list(&v)),
                    "edges": c.edges.map(|v| list(&v)), "density": c.density.map(short),
                    "detail": c.detail.map(short), "width_factor": c.width_factor.map(short),
                })
            };
            Ok(e.show_brushes()?.iter().map(one).collect())
        },
    },
    Operation {
        name: "lines_to_meshes",
        about: "Turn lines into meshes with a picture, as an export does by itself. They keep ids, \
                keys, deformers and masks. Color and opacity along a line are then those at the \
                default values. The meshes need a place on an atlas before an export.",
        arguments: &[("lines", "ids?", "Default: all lines")],
        run: |e, a| {
            let lines = match a.texts("lines")? {
                Some(l) => l,
                None => e.line_ids(),
            };
            let notes = e.lines_to_meshes(&lines)?;
            Ok(json!({ "meshes": lines, "notes": notes }))
        },
    },
    Operation {
        name: "set_path",
        about: "Draw a deform path on a mesh. `bend` and `create_chain` use it when they get no \
                line, and people can drag it in the reference. For a chain it runs from the tip \
                to the root.",
        arguments: &[
            ("mesh", "id", "The mesh"),
            ("points", "points", "[[x, y], ...] on the canvas"),
            (
                "corners",
                "numbers?",
                "Numbers of points where the line has a corner",
            ),
            (
                "closed",
                "boolean?",
                "The line goes back to its first point (default false)",
            ),
            (
                "width",
                "number?",
                "Pixels beyond which points only move (default 200)",
            ),
            (
                "hardness",
                "number?",
                "Share of the width that turns fully, 0 to 1 (default 0.5)",
            ),
            (
                "level",
                "integer?",
                "Editing level that shows it: 2 (default), 3, or 0 for all",
            ),
        ],
        run: |e, a| {
            let path = DeformPath {
                level: a.integer("level")?.unwrap_or(2),
                points: a.points("points")?.unwrap_or_default(),
                corners: a.vertices("corners")?.unwrap_or_default(),
                closed: a.flag("closed")?.unwrap_or(false),
                width: a.number("width")?.unwrap_or(200.0),
                hardness: a.number("hardness")?.unwrap_or(0.5),
            };
            e.set_path(a.text("mesh")?, &path)?;
            Ok(json!({}))
        },
    },
    Operation {
        name: "show_paths",
        about: "Deform paths of a mesh. Changes nothing.",
        arguments: &[("mesh", "id", "The mesh")],
        run: |e, a| {
            let one = |p: &DeformPath| {
                json!({
                    "level": p.level, "points": p.points, "corners": p.corners,
                    "closed": p.closed, "width": p.width, "hardness": p.hardness,
                })
            };
            let paths: Value = e.paths(a.text("mesh")?)?.iter().map(one).collect();
            Ok(json!({ "paths": paths }))
        },
    },
    Operation {
        name: "delete_path",
        about: "Delete deform paths of a mesh.",
        arguments: &[
            ("mesh", "id", "The mesh"),
            ("level", "integer?", "Only the one of this level"),
        ],
        run: |e, a| Ok(json!({ "deleted": e.delete_path(a.text("mesh")?, a.integer("level")?)? })),
    },
    Operation {
        name: "paste_form",
        about: "Give forms the shape that an object has at some pose, whole or in part. The pose \
                does not have to be a key. Answers the number of forms.",
        arguments: &[
            ("object", "id", "The object that changes"),
            AT,
            (
                "from",
                "id?",
                "Another object of the same kind (default: the same one)",
            ),
            (
                "pose",
                "keys?",
                "Parameter values of the shape to take (default: the defaults)",
            ),
            ("weight", "number?", "1 all of it, 0.5 half way (default 1)"),
            ("points", "numbers?", "Only these vertices"),
            (
                "shape_only",
                "boolean?",
                "Leave opacity and colors as they are (default true)",
            ),
            (
                "on_canvas",
                "boolean?",
                "Take the place on the canvas instead of that in the deformer (default false)",
            ),
        ],
        run: |e, a| {
            let p = Paste {
                from: a.maybe("from")?.map(str::to_owned),
                pose: a.keys("pose")?,
                weight: a.number("weight")?.unwrap_or(1.0),
                points: a.vertices("points")?,
                shape_only: a.flag("shape_only")?.unwrap_or(true),
                on_canvas: a.flag("on_canvas")?.unwrap_or(false),
            };
            Ok(json!({ "forms": e.paste_form(a.text("object")?, &a.keys("at")?, &p)? }))
        },
    },
    Operation {
        name: "restore_form",
        about: "Put forms back to the shape the object had before it was formed. Answers the \
                number of forms.",
        arguments: &[("object", "id", "A mesh or deformer"), AT],
        run: |e, a| Ok(json!({ "forms": e.restore_form(a.text("object")?, &a.keys("at")?)? })),
    },
    Operation {
        name: "divide_warp",
        about: "Give a warp deformer other numbers of columns and rows. Its forms keep their shape.",
        arguments: &[
            ("warp", "id", "The warp deformer"),
            ("size", "numbers", "[columns, rows], 1 to 100"),
        ],
        run: |e, a| {
            let size = a
                .size("size")?
                .ok_or_else(|| Error("size is missing".into()))?;
            e.divide_warp(a.text("warp")?, size)?;
            Ok(json!({}))
        },
    },
    Operation {
        name: "cover_with_warp",
        about: "Add columns and rows to a warp deformer until everything below it lies inside. \
                Nothing moves. Answers the new size.",
        arguments: &[("warp", "id", "The warp deformer")],
        run: |e, a| Ok(json!({ "size": e.cover_with_warp(a.text("warp")?)? })),
    },
    Operation {
        name: "pull_warp",
        about: "Form a warp deformer with few handles: a coarse grid lies over it, and its lattice \
                follows the pulled knots smoothly. Finer details stay. Answers the number of forms.",
        arguments: &[
            ("warp", "id", "The warp deformer"),
            AT,
            GRID,
            (
                "pull",
                "objects",
                "`knot` [column, row] from [0, 0] left and top; `to` [x, y] on the canvas or `by` \
                 [x, y] from where it is; with `handle` (up, down, left, right) the handle of the \
                 knot in this direction instead, which bends the lines",
            ),
            (
                "reach",
                "integer?",
                "How far lines through a knot are made smooth: 1 at the knot, 2 up to its \
                 neighbours (default), more goes farther",
            ),
        ],
        run: |e, a| {
            let mut pulls = Vec::new();
            for p in a
                .objects("pull", &["knot", "to", "by", "handle"])?
                .unwrap_or_default()
            {
                let handle = match p.maybe("handle")? {
                    None => None,
                    Some(name) => {
                        let sides = ["up", "down", "left", "right"];
                        let side = sides.iter().position(|s| *s == name);
                        Some(side.ok_or_else(|| Error(format!("there is no handle {name:?}")))?)
                    }
                };
                let (to, relative) = match (p.point("to")?, p.point("by")?) {
                    (Some(to), None) => (to, false),
                    (None, Some(by)) => (by, true),
                    _ => return fail("a pull needs either `to` or `by`"),
                };
                pulls.push(Pull {
                    knot: p
                        .size("knot")?
                        .ok_or_else(|| Error("knot is missing".into()))?,
                    to,
                    relative,
                    handle,
                });
            }
            let forms = e.pull_warp(
                a.text("warp")?,
                &a.keys("at")?,
                a.size("grid")?.unwrap_or([2, 2]),
                &pulls,
                a.integer("reach")?.unwrap_or(2).max(0) as usize,
            )?;
            Ok(json!({ "forms": forms }))
        },
    },
    Operation {
        name: "smooth_warp",
        about: "Take everything out of a warp deformer that is finer than a coarse grid. Answers \
                the number of forms.",
        arguments: &[("warp", "id", "The warp deformer"), AT, GRID],
        run: |e, a| {
            let grid = a.size("grid")?.unwrap_or([2, 2]);
            Ok(json!({ "forms": e.smooth_warp(a.text("warp")?, &a.keys("at")?, grid)? }))
        },
    },
    Operation {
        name: "distort",
        about: "Put a mesh or warp deformer into another frame: the box around it becomes a grid \
                of new places. Four corners make a perspective, more points a smooth surface. \
                Answers the number of forms.",
        arguments: &[
            ("object", "id", "A mesh or warp deformer"),
            AT,
            (
                "to",
                "points",
                "New places, row by row: left to right, then the next row down",
            ),
            (
                "grid",
                "numbers?",
                "[columns, rows] of cells (default [1, 1], the four corners)",
            ),
            (
                "frame",
                "numbers?",
                "[x, y, width, height] of the box (default: around the object)",
            ),
        ],
        run: |e, a| {
            let forms = e.distort(a.text("object")?, &a.keys("at")?, &a.distort()?)?;
            Ok(json!({ "forms": forms }))
        },
    },
    Operation {
        name: "brush",
        about: "Move, turn or scale the points around a place, less and less outwards. Answers \
                the number of forms.",
        arguments: &[
            ("object", "id", "A mesh or warp deformer"),
            AT,
            ("centre", "point", "[x, y] on the canvas"),
            ("radius", "number", "Pixels up to where it acts"),
            (
                "hardness",
                "number?",
                "Share of the radius that moves fully, 0 to 1 (default 0)",
            ),
            ("shift", "point?", "[x, y] in pixels"),
            ("scale", "number?", "Factor for distances to the centre"),
            ("turn", "number?", "Degrees, clockwise on the screen"),
        ],
        run: |e, a| {
            let forms = e.brush(a.text("object")?, &a.keys("at")?, &a.brush()?)?;
            Ok(json!({ "forms": forms }))
        },
    },
    Operation {
        name: "turn",
        about: "Make a drawing look around: forms at the keys of two parameters are made from the \
                one in the middle by turning it in space. Objects without keys on the parameters \
                get three. Drawn heads look right with a range of about 10 degrees, one ball for \
                the face and everything on it, the same ball with an offset for hair in front, \
                and a ball with a small negative depth for hair behind. Answers the number of \
                forms.",
        arguments: &[
            ("objects", "ids", "Meshes, warp and rotation deformers"),
            (
                "x",
                "id?",
                "Parameter for left and right (default ParamAngleX)",
            ),
            (
                "y",
                "id?",
                "Parameter for up and down (default ParamAngleY)",
            ),
            (
                "only",
                "string?",
                "x, y or corners: only forms away from the middle this way",
            ),
            (
                "range",
                "point?",
                "Degrees at the ends of the two parameters (default [30, 30])",
            ),
            (
                "centre",
                "point?",
                "What stays in place (default: the middle of the canvas)",
            ),
            (
                "camera",
                "point?",
                "The place right in front of the viewer (default: the centre)",
            ),
            ("perspective", "number?", "0 to 1 (default 1)"),
            (
                "depth",
                "numbers?",
                "Pixels towards the viewer for each point of the object",
            ),
            (
                "ball",
                "numbers?",
                "Depth from the front of a ball: [x, y, half width, half height, depth]",
            ),
            (
                "drawn",
                "keys?",
                "Depth from the form that is drawn at these keys already",
            ),
            (
                "offset",
                "number?",
                "Pixels to add to the depth, like for hair over a face",
            ),
            ("order", "string?", "together (default), x_first or y_first"),
        ],
        run: |e, a| {
            let depth = match (a.numbers("depth")?, a.array::<5>("ball")?, a.keys("drawn")?) {
                (None, None, at) if !at.is_empty() => Depth::Drawn(at),
                (Some(z), None, at) if at.is_empty() => Depth::Each(z),
                (None, Some([x, y, w, h, z]), at) if at.is_empty() => Depth::Ball {
                    centre: [x, y],
                    axes: [w, h, z],
                },
                (None, None, _) => Depth::Flat,
                _ => return fail("either `depth`, `ball` or `drawn`"),
            };
            let default = Turn::default();
            let name = |k: &str, i: usize| -> Result<Option<String>, Error> {
                Ok(a.maybe(k)?
                    .map(str::to_owned)
                    .or(default.parameters[i].clone()))
            };
            let t = Turn {
                parameters: [name("x", 0)?, name("y", 1)?],
                range: a.point("range")?.unwrap_or(default.range),
                centre: a.point("centre")?,
                camera: a.point("camera")?,
                perspective: a.number("perspective")?.unwrap_or(default.perspective),
                depth,
                offset: a.number("offset")?.unwrap_or(0.0),
                order: match a.maybe("order")? {
                    None | Some("together") => turn::Order::Together,
                    Some("x_first") => turn::Order::XFirst,
                    Some("y_first") => turn::Order::YFirst,
                    Some(other) => return fail(format!("there is no order {other:?}")),
                },
                which: match a.maybe("only")? {
                    None => turn::Which::All,
                    Some("x") => turn::Which::X,
                    Some("y") => turn::Which::Y,
                    Some("corners") => turn::Which::Corners,
                    Some(other) => return fail(format!("only: {other:?} is not x, y or corners")),
                },
            };
            let objects = a.texts("objects")?.unwrap_or_default();
            Ok(json!({ "forms": e.turn(&objects, &t)? }))
        },
    },
    Operation {
        name: "create_hit_area",
        about: "An invisible rectangle that programs ask whether it was clicked. Answers its id. \
                Like all meshes it has to be on an atlas to be exported, so make atlases after it.",
        arguments: &[
            ("frame", "numbers?", "[x, y, width, height] on the canvas"),
            (
                "around",
                "ids?",
                "Instead of a frame: the box around these objects (default: the middle of the canvas)",
            ),
            ("deformer", "id?", "The deformer it moves with"),
            ("part", "id?", "(default: the root)"),
            (
                "id",
                "id?",
                "(default: HitArea and a number, which is what viewers look for)",
            ),
            ("name", "string?", ""),
        ],
        run: |e, a| {
            let id = e.create_hit_area(&HitArea {
                id: a.maybe("id")?.map(str::to_owned),
                name: a.maybe("name")?.map(str::to_owned),
                frame: a.array("frame")?,
                around: a.texts("around")?.unwrap_or_default(),
                deformer: a.maybe("deformer")?.map(str::to_owned),
                part: a.maybe("part")?.map(str::to_owned),
            })?;
            Ok(json!({ "id": id }))
        },
    },
    Operation {
        name: "limit_blend_shape",
        about: "Let another parameter scale the blend shapes of objects on a parameter. The \
                smallest of several limits counts.",
        arguments: &[
            ("objects", "ids", "Objects with keys on the parameter"),
            ("parameter", "id", "The parameter of the blend shapes"),
            ("by", "id", "The parameter that limits them"),
            (
                "weights",
                "points",
                "[value of `by`, weight from 0 to 1], in between straight lines; an empty list \
                 takes the limit away",
            ),
        ],
        run: |e, a| {
            let weights = a.points("weights")?.unwrap_or_default();
            for id in a.texts("objects")?.unwrap_or_default() {
                e.limit_blend_shape(&id, a.text("parameter")?, a.text("by")?, &weights)?;
            }
            Ok(json!({}))
        },
    },
    Operation {
        name: "bring",
        about: "Copy objects of another project into this one, with their forms, keys, pictures \
                and the parameters that are missing here. Objects whose deformer stays behind hang \
                on the canvas. Atlases have to be made anew afterwards. Answers the ids there and \
                here.",
        arguments: &[
            ("project", "string", "Path of the other .cmo3 file"),
            ("objects", "ids", "What to copy; parts bring their content"),
            (
                "below",
                "boolean?",
                "Also what hangs on the deformers (default true)",
            ),
            ("part", "id?", "Where to put them (default: the root)"),
        ],
        run: |e, a| {
            let path = a.text("project")?;
            let data = std::fs::read(path).map_err(|x| Error(format!("{path}: {x}")))?;
            let ids = a.texts("objects")?.unwrap_or_default();
            let below = a.flag("below")?.unwrap_or(true);
            let got = e.bring(Editor::open(&data)?, &ids, below, a.maybe("part")?)?;
            let objects = got.objects.iter();
            let objects: Vec<Value> = objects
                .map(|(a, b)| json!({ "from": a, "id": b }))
                .collect();
            Ok(json!({ "objects": objects, "parameters": got.parameters, "notes": got.notes }))
        },
    },
    Operation {
        name: "close_eye",
        about: "Let an eye that is drawn open close, with and without a smile: the upper lashes come \
                down as a bent line, the white shrinks behind them, the lower lashes vanish. Needs a \
                layer for the white. Answers the parameters and how many operations it took; look at \
                the forms afterwards.",
        arguments: &[
            ("white", "id", "The white of the eye"),
            ("upper", "ids", "Upper lashes, the line of the closed eye"),
            ("lower", "ids?", "Lower lashes"),
            ("crease", "ids?", "Folds of the lid"),
            (
                "inside",
                "ids?",
                "Iris, pupil, lights: only shown where the white is",
            ),
            (
                "open",
                "id?",
                "Default: ParamEyeLOpen or ParamEyeROpen, by the place",
            ),
            (
                "smile",
                "id?",
                "Default: ParamEyeLSmile or ParamEyeRSmile; \"\" for none",
            ),
        ],
        run: |e, a| {
            let white = a.text("white")?;
            let side = if e.is_left(white)? { 'L' } else { 'R' };
            let usual = |name: &str, word: &str| -> Result<String, Error> {
                let id = a.maybe(name)?.map(str::to_owned);
                Ok(id.unwrap_or_else(|| format!("ParamEye{side}{word}")))
            };
            let list = |name: &str| a.texts(name).map(Option::unwrap_or_default);
            let eye = Eye {
                white: white.to_owned(),
                upper: list("upper")?,
                lower: list("lower")?,
                crease: list("crease")?,
                inside: list("inside")?,
                open: usual("open", "Open")?,
                smile: Some(usual("smile", "Smile")?).filter(|s| !s.is_empty()),
            };
            let n = e.close_eye(&eye)?;
            Ok(json!({ "open": eye.open, "smile": eye.smile, "operations": n }))
        },
    },
    Operation {
        name: "shape_mouth",
        about: "Give a mouth that is drawn open and smiling its six forms: open and closed, each \
                sad, plain and smiling. Needs a layer for the inside of the mouth. Answers how many \
                operations it took; look at the forms afterwards.",
        arguments: &[
            (
                "inside",
                "id",
                "The dark inside; teeth and tongue only show on it",
            ),
            ("upper", "ids?", "Line of the upper lip"),
            ("lower", "ids?", "Line of the lower lip"),
            ("teeth", "ids?", "Upper teeth"),
            ("tongue", "ids?", ""),
            ("open", "id?", "Default ParamMouthOpenY"),
            ("form", "id?", "Default ParamMouthForm"),
        ],
        run: |e, a| {
            let list = |name: &str| a.texts(name).map(Option::unwrap_or_default);
            let mouth = Mouth {
                inside: a.text("inside")?.to_owned(),
                upper: list("upper")?,
                lower: list("lower")?,
                teeth: list("teeth")?,
                tongue: list("tongue")?,
                open: a.maybe("open")?.unwrap_or("ParamMouthOpenY").to_owned(),
                form: a.maybe("form")?.unwrap_or("ParamMouthForm").to_owned(),
            };
            Ok(json!({ "operations": e.shape_mouth(&mouth)? }))
        },
    },
    Operation {
        name: "guess_roles",
        about: "Let the network of the reference guess what meshes show (arm, eye, mouth, ...). \
                Changes nothing; look at the answers with a low `sure` before building deformers.",
        arguments: &[MESHES_SEEN, NETWORKS],
        run: |e, a| {
            let meshes = a.texts("meshes")?;
            let net = auto::network(a.maybe("networks")?, CLASSIFIER)?;
            Ok(e.classify(&net, meshes.as_deref())?
                .iter()
                .map(guessed)
                .collect())
        },
    },
    Operation {
        name: "build_deformers",
        about: "Give a drawing without deformers those that a figure or a face needs, with meshes \
                on them: body, breath, arms, neck, head, eyes, brows, mouth and so on. Nothing \
                moves yet. Roles that are not given are guessed by the network of the reference.",
        arguments: &[
            (
                "roles",
                "object?",
                "What meshes, or all meshes of a part, show: {\"ArtMesh3\": \"eye L\"}. One of none, arm, \
                 upper body, lower body, head (hair and what else is not in the face), face, brow, eye, \
                 eyeball, nose, mouth, ear, neck; L and R are the sides of the character, without \
                 them the place decides",
            ),
            (
                "guess",
                "boolean?",
                "Ask the network about the other meshes (default: only without `roles`)",
            ),
            (
                "tree",
                "string?",
                "figure (default), or face: only warps for the parts of the face, beside their meshes",
            ),
            (
                "symmetric",
                "boolean?",
                "Make both sides equal (default false)",
            ),
            ("columns", "integer?", "Of the warps, default 5"),
            ("rows", "integer?", "Default 5"),
            NETWORKS,
        ],
        run: |e, a| {
            let mut roles = Vec::new();
            for (id, v) in a.object("roles")?.into_iter().flatten() {
                let name = v
                    .as_str()
                    .ok_or_else(|| Error(format!("the role of {id} is a text")))?;
                let (role, left) = Role::read(name)?;
                roles.push((id.clone(), role, left));
            }
            let mut guesses = Vec::new();
            if a.flag("guess")?.unwrap_or(roles.is_empty()) {
                let given: Vec<String> = roles.iter().map(|r| r.0.clone()).collect();
                let given = e.mesh_ids_in(&given)?;
                let net = auto::network(a.maybe("networks")?, CLASSIFIER)?;
                let mut rest = e.visible_meshes();
                rest.retain(|m| !given.contains(m));
                guesses = e.classify(&net, Some(&rest))?;
                roles.extend(guesses.iter().map(|g| (g.mesh.clone(), g.role, None)));
            }
            let plan = Plan {
                face_only: match a.maybe("tree")? {
                    None | Some("figure") => false,
                    Some("face") => true,
                    Some(other) => {
                        return fail(format!("tree: {other} is neither figure nor face"));
                    }
                },
                symmetric: a.flag("symmetric")?.unwrap_or(false),
                cells: [
                    a.integer("columns")?.unwrap_or(5),
                    a.integer("rows")?.unwrap_or(5),
                ],
            };
            let built = e.build_deformers(&roles, &plan)?;
            let built: Vec<Value> = built
                .iter()
                .map(|b| json!({ "deformer": b.id, "name": b.name, "meshes": b.meshes }))
                .collect();
            let guesses: Vec<Value> = guesses.iter().map(guessed).collect();
            Ok(json!({ "deformers": built, "guesses": guesses }))
        },
    },
    Operation {
        name: "turn_face",
        about: "Make a face turn sideways, up and down: the networks of the reference move the warp \
                deformers of its parts. They get keys at both ends and the resting value of the two \
                parameters. Needs face, both eyes, both brows and the mouth; ears and nose if there \
                are any. Names of `build_deformers` are found by themselves.",
        arguments: &[
            (
                "parts",
                "object?",
                "The warp deformers: {\"face\": id, \"eye L\": id, \"eye R\", \"brow L\", \"brow R\", \
                 \"mouth\", \"ear L\", \"ear R\", \"nose\"}",
            ),
            ("angle_x", "id?", "Default ParamAngleX"),
            ("angle_y", "id?", "Default ParamAngleY"),
            (
                "strengths",
                "object?",
                "[movement, deformation] of parts, 0 to 25; 10 is what the network says, and for the \
                 nose [10, 0]",
            ),
            (
                "only",
                "string?",
                "turns: leave the corners alone; corners: only these, from the forms at the ends",
            ),
            (
                "replace",
                "boolean?",
                "Replace other keys on the two parameters",
            ),
            NETWORKS,
        ],
        run: |e, a| {
            let part = |name: &str| {
                let found = FacePart::ALL.iter().find(|(n, ..)| *n == name);
                let names = FacePart::ALL.map(|(n, ..)| n).join(", ");
                found
                    .map(|f| f.1)
                    .ok_or_else(|| Error(format!("{name} is none of {names}")))
            };
            let mut how = FaceMotion {
                parts: Vec::new(),
                parameters: [("angle_x", "ParamAngleX"), ("angle_y", "ParamAngleY")]
                    .map(|(n, usual)| Ok(a.maybe(n)?.unwrap_or(usual).to_owned()))
                    .into_iter()
                    .collect::<Result<Vec<String>, Error>>()?
                    .try_into()
                    .expect("two of them"),
                strengths: Vec::new(),
                replace: a.flag("replace")?.unwrap_or(false),
            };
            for (name, v) in a.object("parts")?.into_iter().flatten() {
                let id = v
                    .as_str()
                    .ok_or_else(|| Error(format!("{name} needs an id")))?;
                how.parts.push((part(name)?, id.to_owned()));
            }
            for (name, v) in a.object("strengths")?.into_iter().flatten() {
                let list = v
                    .as_array()
                    .map(|l| l.iter().filter_map(Value::as_f64).collect());
                match list.unwrap_or_else(Vec::new)[..] {
                    [m, d] if [m, d].iter().all(|v| (0.0..=25.0).contains(v)) => {
                        let (movement, deformation) = (m as f32, d as f32);
                        how.strengths.push((
                            part(name)?,
                            Strength {
                                movement,
                                deformation,
                            },
                        ));
                    }
                    _ => return fail(format!("the strengths of {name} are two numbers, 0 to 25")),
                }
            }
            let (turns, corners) = match a.maybe("only")? {
                None => (true, true),
                Some("turns") => (true, false),
                Some("corners") => (false, true),
                Some(other) => return fail(format!("only: {other} is neither turns nor corners")),
            };
            let folder = a.maybe("networks")?;
            let net = |wanted: bool, file: &str| -> Result<_, Error> {
                wanted.then(|| auto::network(folder, file)).transpose()
            };
            let turn = net(turns, "face_deformer_xy.onnx")?;
            let corner = net(corners, "face_deformer_4corner.onnx")?;
            let changed = e.move_face(&how, turn.as_ref(), corner.as_ref())?;
            Ok(json!({ "changed": changed }))
        },
    },
    Operation {
        name: "apply_template",
        about: "Make a model move like a finished one: its meshes get the deformers, keys, masks and \
                parts of the matching meshes of a template, with forms that fit to their own shape. \
                Missing parameters and pendulums come along. Answers the pairs; look at those whose \
                `apart` is above 0.05.",
        arguments: &[
            (
                "template",
                "string",
                "Path of a .cmo3 file; any finished model will do",
            ),
            (
                "meshes",
                "ids?",
                "Which meshes take part (default: all that can be seen)",
            ),
            (
                "pairs",
                "object?",
                "Fixed pairs, {\"mesh here\": \"mesh of the template\"}, or null to leave one alone",
            ),
            (
                "match",
                "string?",
                "How the others find partners: both (default; equal names first, then place, shape \
                 and color), names, places, none",
            ),
            (
                "order",
                "string?",
                "Draw orders: drawing (default; as it is now), template, keep",
            ),
            (
                "generate_meshes",
                "boolean?",
                "Give rectangles a real mesh first (default true)",
            ),
            ("masks", "boolean?", "Take over masks (default true)"),
            (
                "blending",
                "boolean?",
                "Take over blend modes and culling (default true)",
            ),
            (
                "scale",
                "number?",
                "Size of the template on this canvas (default: as large as fits)",
            ),
            (
                "move",
                "point?",
                "Moves the template from the middle, in pixels",
            ),
        ],
        run: |e, a| {
            let path = a.text("template")?;
            let data = std::fs::read(path).map_err(|x| Error(format!("{path}: {x}")))?;
            let mut pairs = HashMap::new();
            match a.0.get("pairs") {
                None | Some(Value::Null) => {}
                Some(Value::Object(all)) => {
                    for (mesh, v) in all {
                        let to = match v {
                            Value::Null => None,
                            Value::String(s) => Some(s.clone()),
                            _ => return fail("pairs has ids or null"),
                        };
                        pairs.insert(mesh.clone(), to);
                    }
                }
                Some(_) => return fail("pairs is an object"),
            }
            let (names, places) = match a.maybe("match")? {
                None | Some("both") => (true, true),
                Some("names") => (true, false),
                Some("places") => (false, true),
                Some("none") => (false, false),
                Some(o) => return fail(format!("match is both, names, places or none, not {o}")),
            };
            let how = Template {
                pairs,
                names,
                places,
                order: match a.maybe("order")? {
                    None | Some("drawing") => OrderFrom::Drawing,
                    Some("template") => OrderFrom::Template,
                    Some("keep") => OrderFrom::Kept,
                    Some(o) => return fail(format!("order is drawing, template or keep, not {o}")),
                },
                meshes: a.flag("generate_meshes")?.unwrap_or(true),
                masks: a.flag("masks")?.unwrap_or(true),
                blending: a.flag("blending")?.unwrap_or(true),
                scale: a.number("scale")?,
                shift: a.point("move")?.unwrap_or_default(),
            };
            let meshes = a.texts("meshes")?;
            let done = e.apply_template(Editor::open(&data)?, meshes.as_deref(), &how)?;
            let pairs = done.pairs.iter().map(|p| {
                let apart = (f64::from(p.apart) * 1e4).round() / 1e4;
                json!({ "mesh": p.mesh, "template": p.template, "by": p.why, "apart": apart })
            });
            Ok(json!({
                "pairs": pairs.collect::<Value>(), "alone": done.alone, "objects": done.objects,
                "parameters": done.parameters, "pendulums": done.pendulums, "notes": done.notes,
            }))
        },
    },
    Operation {
        name: "sway",
        about: "Swinging forms for a warp deformer, for hair and cloth: at both ends of a parameter \
                the far side swings out, the near side stays. Adds three keys when there are none. \
                Answers the keys. Physics can move the parameter then.",
        arguments: &[
            ("warp", "id", "The warp deformer"),
            ("parameter", "id", "A normal or blend shape parameter"),
            (
                "side",
                "number?",
                "Percent of the length that the tip goes aside (default 8)",
            ),
            (
                "lift",
                "number?",
                "Percent that it goes towards the root (default 6)",
            ),
            (
                "widen",
                "number?",
                "-4 to 4: the tip gets narrower or wider (default 0)",
            ),
            (
                "decay",
                "number?",
                "1 bends evenly, more only near the tip (default 3)",
            ),
            (
                "root",
                "string?",
                "The side that stays: top (default), right, bottom, left",
            ),
            ("flip", "boolean?", "Swap the two directions"),
        ],
        run: |e, a| {
            let usual = Swing::default();
            let swing = Swing {
                reach: [
                    a.number("side")?.unwrap_or(usual.reach[0]),
                    a.number("lift")?.unwrap_or(usual.reach[1]),
                ],
                widen: a.number("widen")?.unwrap_or(usual.widen),
                decay: a.number("decay")?.map_or(usual.decay, f64::from),
            };
            let s = Sway {
                ends: [swing; 2],
                root: match a.maybe("root")? {
                    None | Some("top") => Side::Top,
                    Some("right") => Side::Right,
                    Some("bottom") => Side::Bottom,
                    Some("left") => Side::Left,
                    Some(other) => return fail(format!("there is no side {other:?}")),
                },
                flip: a.flag("flip")?.unwrap_or(false),
            };
            Ok(json!({ "keys": e.sway(a.text("warp")?, a.text("parameter")?, &s)? }))
        },
    },
];

fn pairs(list: Vec<(String, String)>) -> Map<String, Value> {
    list.into_iter().map(|(a, b)| (a, b.into())).collect()
}

pub(crate) struct Args<'a>(pub(crate) &'a Map<String, Value>);

impl<'a> Args<'a> {
    /// A list of objects that know only these arguments.
    pub(crate) fn objects(
        &self,
        name: &str,
        known: &[&str],
    ) -> Result<Option<Vec<Args<'a>>>, Error> {
        let bad = || Error(format!("{name} has to be a list of objects"));
        let list = match self.0.get(name) {
            None | Some(Value::Null) => return Ok(None),
            Some(v) => v.as_array().ok_or_else(bad)?,
        };
        let mut out = Vec::new();
        for v in list {
            let map = v.as_object().ok_or_else(bad)?;
            if let Some(other) = map.keys().find(|k| !known.contains(&k.as_str())) {
                let known = known.join(", ");
                return fail(format!("{name} have no {other}, but {known}"));
            }
            out.push(Args(map));
        }
        Ok(Some(out))
    }

    /// An object that knows only these arguments.
    pub(crate) fn inner(&self, name: &str, known: &[&str]) -> Result<Option<Args<'a>>, Error> {
        let Some(map) = self.object(name)? else {
            return Ok(None);
        };
        match map.keys().find(|k| !known.contains(&k.as_str())) {
            Some(other) => fail(format!("{name} has no {other}, but {}", known.join(", "))),
            None => Ok(Some(Args(map))),
        }
    }

    /// Numbers of vertices.
    pub(crate) fn vertices(&self, name: &str) -> Result<Option<Vec<usize>>, Error> {
        let bad = || Error(format!("{name} has to be a list of vertex numbers"));
        let Some(list) = self.numbers(name)? else {
            return Ok(None);
        };
        let one = |v: &f32| (*v >= 0.0 && v.fract() == 0.0).then_some(*v as usize);
        let list: Option<Vec<usize>> = list.iter().map(one).collect();
        list.map(Some).ok_or_else(bad)
    }

    /// Two whole numbers.
    pub(crate) fn size(&self, name: &str) -> Result<Option<[usize; 2]>, Error> {
        let bad = || Error(format!("{name} has to be two whole numbers"));
        let list = self.vertices(name)?;
        list.map(|v| <[usize; 2]>::try_from(v).map_err(|_| bad()))
            .transpose()
    }

    /// Pairs of vertex numbers.
    pub(crate) fn pairs(&self, name: &str) -> Result<Option<Vec<[usize; 2]>>, Error> {
        let bad = || Error(format!("{name} has to be a list of [vertex, vertex]"));
        let Some(list) = self.points(name)? else {
            return Ok(None);
        };
        let one = |p: &[f32; 2]| {
            let whole = p.iter().all(|v| *v >= 0.0 && v.fract() == 0.0);
            whole.then_some(p.map(|v| v as usize))
        };
        let list: Option<Vec<[usize; 2]>> = list.iter().map(one).collect();
        list.map(Some).ok_or_else(bad)
    }

    /// Values of forms, as `change_forms` names them.
    pub(crate) fn form_change(&self) -> Result<FormChange, Error> {
        Ok(FormChange {
            opacity: self.number("opacity")?,
            order: self.integer("order")?,
            multiply: self.color("multiply")?,
            screen: self.color("screen")?,
            angle: self.number("angle")?,
            scale: self.number("scale")?,
            intensity: self.number("intensity")?,
            positions: self.numbers("positions")?,
        })
    }

    /// A movement on the canvas, if there is one.
    pub(crate) fn movement(&self) -> Result<Option<Movement>, Error> {
        let still = Movement {
            about: self.point("about")?,
            ..Movement::default()
        };
        let m = Movement {
            shift: self.point("move")?.unwrap_or(still.shift),
            turn: self.number("rotate")?.unwrap_or(still.turn),
            scale: self.point("scale_by")?.unwrap_or(still.scale),
            about: still.about,
        };
        Ok(Some(m).filter(|m| *m != still))
    }

    pub(crate) fn brush(&self) -> Result<Brush, Error> {
        let centre = self.point("centre")?;
        Ok(Brush {
            centre: centre.ok_or_else(|| Error("centre is missing".into()))?,
            radius: self.number("radius")?.unwrap_or(0.0),
            hardness: self.number("hardness")?.unwrap_or(0.0),
            shift: self.point("shift")?.unwrap_or_default(),
            scale: self.number("scale")?.unwrap_or(1.0),
            turn: self.number("turn")?.unwrap_or(0.0),
        })
    }

    pub(crate) fn distort(&self) -> Result<Distort, Error> {
        Ok(Distort {
            frame: self.array("frame")?,
            grid: self.size("grid")?.unwrap_or([1, 1]),
            to: self.points("to")?.unwrap_or_default(),
        })
    }

    /// Points on the canvas.
    pub(crate) fn points(&self, name: &str) -> Result<Option<Vec<[f32; 2]>>, Error> {
        let bad = || Error(format!("{name} has to be a list of [x, y]"));
        let list = match self.0.get(name) {
            None | Some(Value::Null) => return Ok(None),
            Some(v) => v.as_array().ok_or_else(bad)?,
        };
        let one = |v: &Value| {
            let v = v.as_array().filter(|v| v.len() == 2)?;
            let p = [v[0].as_f64()? as f32, v[1].as_f64()? as f32];
            p.iter().all(|v| v.is_finite()).then_some(p)
        };
        let list: Option<Vec<[f32; 2]>> = list.iter().map(one).collect();
        list.map(Some).ok_or_else(bad)
    }

    pub(crate) fn motion(&self) -> Result<Option<Motion>, Error> {
        match self.maybe("type")? {
            None => Ok(None),
            Some("x") => Ok(Some(Motion::X)),
            Some("y") => Ok(Some(Motion::Y)),
            Some("angle") => Ok(Some(Motion::Angle)),
            Some(other) => fail(format!("the type {other:?} is not x, y or angle")),
        }
    }

    pub(crate) fn pendulum(&self, e: &Editor) -> Result<Pendulum, Error> {
        let mut inputs = match self.maybe("input_preset")? {
            Some(p) => Some(e.input_preset(p)?),
            None => None,
        };
        if let Some(list) = self.objects("inputs", &["parameter", "type", "weight", "reflect"])? {
            let inputs = inputs.get_or_insert_default();
            for i in list {
                let parameter = i.text("parameter")?.to_owned();
                // The rule of the reference.
                let kind = match parameter.ends_with('Z') {
                    true => Motion::Angle,
                    false => Motion::X,
                };
                inputs.push(physics::Input {
                    kind: i.motion()?.unwrap_or(kind),
                    weight: i.number("weight")?.unwrap_or(100.0),
                    reflect: i.flag("reflect")?.unwrap_or(false),
                    parameter,
                });
            }
        }
        let mut vertices = match self.maybe("preset")? {
            Some(p) => Some(physics::pendulum_preset(p)?),
            None => None,
        };
        let fields = ["mobility", "delay", "acceleration", "length"];
        if let Some(list) = self.objects("vertices", &fields)? {
            let vertices = vertices.get_or_insert_default();
            for v in list {
                vertices.push(physics::Vertex {
                    mobility: v.number("mobility")?.unwrap_or(0.95),
                    delay: v.number("delay")?.unwrap_or(1.0),
                    acceleration: v.number("acceleration")?.unwrap_or(1.0),
                    length: v.number("length")?.unwrap_or(10.0),
                });
            }
        }
        let fields = ["parameter", "vertex", "type", "scale", "weight", "reflect"];
        let outputs = match self.objects("outputs", &fields)? {
            None => None,
            Some(list) => {
                let mut outputs = Vec::new();
                for o in list {
                    outputs.push(physics::Output {
                        parameter: o.text("parameter")?.to_owned(),
                        vertex: o.integer("vertex")?,
                        kind: o.motion()?.unwrap_or(Motion::Angle),
                        scale: o.number("scale")?.unwrap_or(1.0),
                        weight: o.number("weight")?.unwrap_or(100.0),
                        reflect: o.flag("reflect")?.unwrap_or(false),
                    });
                }
                Some(outputs)
            }
        };
        Ok(Pendulum {
            name: self.maybe("name")?.map(str::to_owned),
            inputs,
            outputs,
            vertices,
            position: self.array("position")?,
            angle: self.array("angle")?,
            index: self.integer("index")?.map(|i| i.max(0) as usize),
        })
    }

    pub(crate) fn maybe(&self, name: &str) -> Result<Option<&'a str>, Error> {
        match self.0.get(name) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::String(s)) => Ok(Some(s)),
            Some(_) => fail(format!("{name} has to be a text")),
        }
    }

    pub(crate) fn text(&self, name: &str) -> Result<&'a str, Error> {
        self.maybe(name)?
            .ok_or_else(|| Error(format!("{name} is missing")))
    }

    pub(crate) fn number(&self, name: &str) -> Result<Option<f32>, Error> {
        match self.0.get(name) {
            None | Some(Value::Null) => Ok(None),
            Some(v) => match v.as_f64().map(|v| v as f32).filter(|v| v.is_finite()) {
                Some(v) => Ok(Some(v)),
                None => fail(format!("{name} has to be a number")),
            },
        }
    }

    pub(crate) fn numbers(&self, name: &str) -> Result<Option<Vec<f32>>, Error> {
        let bad = || Error(format!("{name} has to be a list of numbers"));
        let number = |v: &Value| v.as_f64().map(|v| v as f32).filter(|v| v.is_finite());
        match self.0.get(name) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::Array(list)) => {
                let list: Option<Vec<f32>> = list.iter().map(number).collect();
                list.map(Some).ok_or_else(bad)
            }
            Some(v) => number(v).map(|v| Some(vec![v])).ok_or_else(bad),
        }
    }

    pub(crate) fn array<const N: usize>(&self, name: &str) -> Result<Option<[f32; N]>, Error> {
        let Some(list) = self.numbers(name)? else {
            return Ok(None);
        };
        let list = <[f32; N]>::try_from(list.as_slice());
        list.map(Some)
            .map_err(|_| Error(format!("{name} has to be {N} numbers")))
    }

    pub(crate) fn point(&self, name: &str) -> Result<Option<[f32; 2]>, Error> {
        self.array(name)
    }

    pub(crate) fn color(&self, name: &str) -> Result<Option<[f32; 3]>, Error> {
        self.array(name)
    }

    pub(crate) fn texts(&self, name: &str) -> Result<Option<Vec<String>>, Error> {
        let bad = || Error(format!("{name} has to be a list of texts"));
        match self.0.get(name) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::String(s)) => Ok(Some(vec![s.clone()])),
            Some(Value::Array(list)) => {
                let one = |v: &Value| v.as_str().map(str::to_owned);
                let list: Option<Vec<String>> = list.iter().map(one).collect();
                list.map(Some).ok_or_else(bad)
            }
            Some(_) => Err(bad()),
        }
    }

    /// Parameter values by id.
    pub(crate) fn keys(&self, name: &str) -> Result<Vec<(String, f32)>, Error> {
        let bad = || {
            Error(format!(
                "{name} has to be an object with a number per parameter"
            ))
        };
        match self.0.get(name) {
            None | Some(Value::Null) => Ok(Vec::new()),
            Some(Value::Object(map)) => {
                let one = |(k, v): (&String, &Value)| Some((k.clone(), v.as_f64()? as f32));
                map.iter().map(one).collect::<Option<_>>().ok_or_else(bad)
            }
            Some(_) => Err(bad()),
        }
    }

    pub(crate) fn integer(&self, name: &str) -> Result<Option<i32>, Error> {
        match self.0.get(name) {
            None | Some(Value::Null) => Ok(None),
            Some(v) => match v.as_i64().and_then(|v| i32::try_from(v).ok()) {
                Some(v) => Ok(Some(v)),
                None => fail(format!("{name} has to be a whole number")),
            },
        }
    }

    /// An object with any names.
    pub(crate) fn object(&self, name: &str) -> Result<Option<&'a Map<String, Value>>, Error> {
        match self.0.get(name) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::Object(m)) => Ok(Some(m)),
            Some(_) => fail(format!("{name} is an object")),
        }
    }

    pub(crate) fn flag(&self, name: &str) -> Result<Option<bool>, Error> {
        match self.0.get(name) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::Bool(v)) => Ok(Some(*v)),
            Some(_) => fail(format!("{name} has to be true or false")),
        }
    }

    pub(crate) fn place(&self) -> Result<Place, Error> {
        match (self.maybe("group")?, self.maybe("after")?) {
            (None, None) => Ok(Place::End),
            (Some(g), None) => Ok(Place::In(g.to_owned())),
            (None, Some(p)) => Ok(Place::After(p.to_owned())),
            _ => fail("either `group` or `after`, not both"),
        }
    }

    pub(crate) fn change(&self, id: &str) -> Result<Change, Error> {
        let text = |name| self.maybe(name).map(|t| t.map(str::to_owned));
        Ok(Change {
            id: text(id)?,
            name: text("name")?,
            description: text("description")?,
            min: self.number("min")?,
            max: self.number("max")?,
            default: self.number("default")?,
            repeat: self.flag("repeat")?,
            blend: self.flag("blend")?,
            combined: self.flag("combined")?,
            decimals: self.integer("decimals")?,
        })
    }
}

fn color(text: &str) -> Result<[f32; 3], Error> {
    let hex = text.trim_start_matches('#');
    let v = u32::from_str_radix(hex, 16).ok().filter(|_| hex.len() == 6);
    let v = v.ok_or_else(|| Error(format!("{text:?} is no color like FF8800")))?;
    let [_, r, g, b] = v.to_be_bytes();
    Ok([r, g, b].map(|c| f32::from(c) / 255.0))
}

fn point_change(a: &Args) -> Result<PointChange, Error> {
    Ok(PointChange {
        points: None,
        at: a.point("at")?,
        width: a.number("width")?,
        opacity: a.number("opacity")?,
        color: a.maybe("color")?.map(color).transpose()?,
        tint: a.number("tint")?,
        corner: a.flag("corner")?,
    })
}

fn brush_change(a: &Args) -> Result<BrushChange, Error> {
    Ok(BrushChange {
        name: a.maybe("name")?.map(str::to_owned),
        kind: match a.maybe("kind")? {
            None => None,
            Some(k) => {
                Some(BrushKind::named(k).ok_or_else(|| {
                    Error(format!("kind is tips, repeat, edges or stamps, not {k}"))
                })?)
            }
        },
        across: some_numbers(a, "across")?,
        along: some_numbers(a, "along")?,
        edges: some_numbers(a, "edges")?,
        density: a.number("density")?,
        detail: a.number("detail")?,
        width_factor: a.number("width_factor")?,
    })
}

/// A list that has to have a certain length.
fn some_numbers<const N: usize>(a: &Args, name: &str) -> Result<Option<[f32; N]>, Error> {
    let Some(all) = a.numbers(name)? else {
        return Ok(None);
    };
    match all.try_into() {
        Ok(all) => Ok(Some(all)),
        Err(_) => fail(format!("{name} has {N} numbers")),
    }
}

fn line_change(a: &Args) -> Result<LineChange, Error> {
    Ok(LineChange {
        closed: a.flag("closed")?,
        curve: match a.maybe("curve")? {
            None => None,
            Some("even") => Some(LineCurve::Even),
            Some("local") => Some(LineCurve::Local),
            Some(other) => return fail(format!("curve is even or local, not {other}")),
        },
        brush: a.maybe("brush")?.map(str::to_owned),
    })
}

/// All pendulums, in the form `create_pendulum` takes.
pub fn pendulums(e: &Editor) -> Result<Value, Error> {
    let kind = |m: Motion| match m {
        Motion::X => "x",
        Motion::Y => "y",
        Motion::Angle => "angle",
    };
    // Shortest numbers, as they are in the file.
    let number = |v: f32| v.to_string().parse::<f64>().unwrap_or(0.0);
    let list = |v: &[f32]| v.iter().map(|v| number(*v)).collect::<Vec<f64>>();
    let mut out = Vec::new();
    for name in e.pendulum_names() {
        let p = e.read_pendulum(&name)?;
        let inputs = p.inputs.iter().flatten().map(|i| {
            json!({ "parameter": i.parameter, "type": kind(i.kind), "weight": number(i.weight), "reflect": i.reflect })
        });
        let vertices = p.vertices.iter().flatten().map(|v| {
            json!({
                "mobility": number(v.mobility), "delay": number(v.delay),
                "acceleration": number(v.acceleration), "length": number(v.length),
            })
        });
        let outputs = p.outputs.iter().flatten().map(|o| {
            json!({
                "parameter": o.parameter, "vertex": o.vertex, "type": kind(o.kind),
                "scale": number(o.scale), "weight": number(o.weight), "reflect": o.reflect,
            })
        });
        out.push(json!({
            "name": name,
            "inputs": inputs.collect::<Value>(),
            "vertices": vertices.collect::<Value>(),
            "outputs": outputs.collect::<Value>(),
            "position": list(&p.position.unwrap_or_default()),
            "angle": list(&p.angle.unwrap_or_default()),
        }));
    }
    Ok(json!({ "pendulums": out }))
}

fn motion_syncs(e: &Editor) -> Result<Vec<MotionSync>, Error> {
    let model = Model::read(&e.document()).map_err(|e| Error(e.to_string()))?;
    Ok(model.motion_sync)
}

/// The motion sync settings of a project, in the form `set_motion_sync` takes.
pub fn motion_sync_list(e: &Editor) -> Result<Value, Error> {
    let number = |v: f32| v.to_string().parse::<f64>().unwrap_or(0.0);
    let one = |s: &MotionSync| {
        let parameters = s.followers.iter().map(|f| {
            json!({
                "parameter": f.id, "values": f.targets.map(number),
                "smooth": f.smooth, "damper": number(f.damper),
            })
        });
        let scales = SHAPES.iter().zip(&s.weights);
        let scales = scales.map(|(id, w)| ((*id).to_owned(), number(w.scale).into()));
        let off = SHAPES.iter().zip(&s.weights).filter(|(_, w)| !w.enabled);
        let mut out = json!({
            "name": s.name,
            "id": s.id,
            "parameters": parameters.collect::<Value>(),
            "scales": scales.collect::<Map<String, Value>>(),
            "off": off.map(|(id, _)| *id).collect::<Value>(),
            "blend": number(s.blend),
            "smoothing": s.smoothing,
            "rate": number(s.rate),
        });
        let gone = s.followers.iter().filter(|f| e.parameter(&f.id).is_err());
        let gone: Vec<&str> = gone.map(|f| f.id.as_str()).collect();
        if !gone.is_empty() {
            out["missing"] = json!(gone);
        }
        if let Err(e) = s.check() {
            out["trouble"] = e.0.into();
        }
        out
    };
    Ok(json!({ "motion_sync": motion_syncs(e)?.iter().map(one).collect::<Value>() }))
}

/// Run operations one after another. The answers come in the same order. After
/// an error the editor is half changed and should be thrown away.
pub fn run(editor: &mut Editor, script: &Value) -> Result<Vec<Value>, Error> {
    let answers = run_all(editor, OPERATIONS, script)?;
    editor.refresh_paths()?;
    Ok(answers)
}

pub(crate) fn run_all<E>(
    editor: &mut E,
    known: &[Operation<E>],
    script: &Value,
) -> Result<Vec<Value>, Error> {
    let one = std::slice::from_ref(script);
    let list = script.as_array().map_or(one, Vec::as_slice);
    let step = |(i, op): (usize, &Value)| {
        single(editor, known, op).map_err(|e| Error(format!("operation {}: {e}", i + 1)))
    };
    list.iter().enumerate().map(step).collect()
}

fn single<E>(editor: &mut E, known: &[Operation<E>], op: &Value) -> Result<Value, Error> {
    let Some(args) = op.as_object() else {
        return fail("not a JSON object");
    };
    let name = args.get("do").and_then(Value::as_str).unwrap_or_default();
    let Some(found) = known.iter().find(|o| o.name == name) else {
        let names: Vec<&str> = known.iter().map(|o| o.name).collect();
        return fail(format!(
            "there is no {name:?}; there are {}",
            names.join(", ")
        ));
    };
    let known = |k: &String| k == "do" || found.arguments.iter().any(|(n, ..)| n == k);
    if let Some(other) = args.keys().find(|k| !known(k)) {
        let names: Vec<&str> = found.arguments.iter().map(|(n, ..)| *n).collect();
        return fail(format!("{name} takes no {other}, but {}", names.join(", ")));
    }
    (found.run)(editor, &Args(args))
}
