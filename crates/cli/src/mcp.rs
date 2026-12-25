//! `l2d mcp`: the same functions for agents, over the Model Context Protocol.
//!
//! One JSON-RPC message per line on standard input and output. Pictures come
//! back in the answer, so an agent sees what it did.

use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use crate::Outcome;

const VERSIONS: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];
const ABOUT: &str = "Tools for Live2D Cubism models and projects. Start with `info` to see \
    what a file contains, `list_objects` to find parts of a modeling project, and `render` to \
    look at it. Paths are paths on this machine. Projects are .cmo3 (model) and .can3 \
    (animation); .model3.json is what players load.";

/// A text answer, and a picture when there is one.
type Answer = Outcome<(Value, Option<Vec<u8>>)>;

struct Tool {
    name: &'static str,
    about: &'static str,
    /// Changes no file, unless one is named in the arguments.
    reads_only: bool,
    /// Property, JSON type, meaning; the first `required` ones are needed.
    fields: &'static [(&'static str, &'static str, &'static str)],
    required: usize,
    run: fn(&Map<String, Value>) -> Answer,
}

const TOOLS: &[Tool] = &[
    Tool {
        name: "info",
        about: "What .model3.json, .moc3, .cmo3 or .can3 files contain: parameters with ranges, \
                parts, motions, expressions, scenes, counts.",
        reads_only: true,
        fields: &[("files", "strings", "Files to describe")],
        required: 1,
        run: info,
    },
    Tool {
        name: "list_objects",
        about: "Find objects of a modeling project (.cmo3) with their place, keys and size. `box` is \
                left, top, width and height on the canvas. All \
                conditions have to match.",
        reads_only: true,
        fields: &[
            ("project", "string", "The .cmo3 file"),
            ("kind", "string", "part, mesh, line, warp, rotation or glue"),
            ("text", "string", "In the id or the name, in any case"),
            ("part", "string", "Id of a part it is in, at any depth"),
            (
                "deformer",
                "string",
                "Id of a deformer it is below, at any depth",
            ),
            (
                "param",
                "string",
                "Has keys on this parameter: ID, or ID=KEY for one key",
            ),
            ("visible", "boolean", "Can be seen (true) or cannot (false)"),
        ],
        required: 1,
        run: list,
    },
    Tool {
        name: "render",
        about: "Draw a model at given parameter values and see the picture.",
        reads_only: true,
        fields: &[
            ("model", "string", "A .cmo3 or .model3.json file"),
            (
                "params",
                "numbers",
                "Parameter values by id; others have their default",
            ),
            ("parts", "numbers", "Opacity of parts by id, 0 to 1"),
            (
                "poses",
                "strings",
                "Several pictures side by side, each like \"ParamAngleX=30,ParamAngleY=-10\": values \
                 that differ from `params`; \"\" for none. The values are written in the pictures",
            ),
            ("columns", "integer", "Pictures in a row"),
            (
                "area",
                "string",
                "canvas (default), figure (what is visible) or X,Y,W,H in canvas pixels",
            ),
            (
                "width",
                "integer",
                "Width in pixels (default 600, or 300 for each of `poses`)",
            ),
            ("background", "string", "RRGGBB (default FFFFFF) or none"),
            SHOW,
            OF,
            FADE,
            (
                "onion",
                "string",
                "PARAMETER=VALUE,VALUE: the same model at other values shines through, blue below \
                 the present value, red above",
            ),
            (
                "trace",
                "strings",
                "Draw the way of the middle of these meshes or deformers, or of a point (ID#3), \
                 while the parameter of `onion` moves",
            ),
            ("out", "string", "Also keep the picture in this .png file"),
        ],
        required: 1,
        run: render,
    },
    Tool {
        name: "play",
        about: "Play motions and expressions with physics. The answer shows moments side by side. \
                With `out` it writes a movie (.gif .apng .mp4 .webm), parameter curves (.json), a \
                sheet (.png) or a folder of frames instead.",
        reads_only: true,
        fields: &[
            ("model", "string", "A .cmo3 or .model3.json file"),
            (
                "motions",
                "strings",
                "Played one after another: Group/0 or a name from info, a \
                .motion3.json or .mtn file, or project.can3/scene",
            ),
            (
                "expressions",
                "strings",
                "Names from info, or .exp3.json files",
            ),
            ("params", "numbers", "Parameter values to hold, by id"),
            (
                "seconds",
                "number",
                "Length (default: that of the motions, or 3)",
            ),
            ("fps", "number", "Frames per second (default 30)"),
            (
                "frames",
                "integer",
                "Moments in a sheet, 1 to 200 (default 8). A single one shows the end: `seconds` chooses it",
            ),
            ("physics", "boolean", "Default true"),
            (
                "sound",
                "string",
                "A sound file: the mouth follows it, and videos are not silent. Sounds of motions are \
                 taken by themselves",
            ),
            ("blink", "boolean", "Blink while no motion plays"),
            ("breath", "boolean", "Breathe"),
            (
                "area",
                "string",
                "canvas, figure (default) or X,Y,W,H in canvas pixels",
            ),
            (
                "width",
                "integer",
                "Width of one moment in pixels (default 240)",
            ),
            ("background", "string", "RRGGBB (default FFFFFF) or none"),
            SHOW,
            OF,
            FADE,
            (
                "ghosts",
                "string",
                "COUNT or COUNT,FRAMES: moments before (blue) and after (red) shine through",
            ),
            (
                "trace",
                "strings",
                "Draw the way of the middle of these meshes or deformers, or of a point (ID#3)",
            ),
            ("out", "string", "File or folder to write instead"),
        ],
        required: 1,
        run: play,
    },
    Tool {
        name: "operations",
        about: "The operations `edit` and `create` understand, with their arguments.",
        reads_only: true,
        fields: &[(
            "kind",
            "string",
            "model for .cmo3 (default), animation for .can3, runtime for .model3.json",
        )],
        required: 0,
        run: |args| {
            let kind = args.get("kind").and_then(Value::as_str);
            Ok((crate::edit::operations(kind.unwrap_or("model"))?, None))
        },
    },
    Tool {
        name: "edit",
        about: "Change a modeling project (.cmo3), an animation project (.can3) or a runtime model \
                (.model3.json; expressions, motions, pose) with a list of \
                operations, all or none. See `operations` for what there is. Look at the result \
                with `render` or `render_scene`.",
        reads_only: false,
        fields: &[
            ("project", "string", "The .cmo3, .can3 or .model3.json file"),
            (
                "operations",
                "objects",
                "Such as {\"do\": \"add_keys\", \"object\": \"ArtMesh1\", \
                \"parameter\": \"ParamAngleX\", \"count\": 3}",
            ),
            ("out", "string", "Where to write; can be the project itself"),
            ("replace", "boolean", "`out` may exist (default false)"),
        ],
        required: 3,
        run: edit,
    },
    Tool {
        name: "create",
        about: "A new modeling project (.cmo3) or animation project (.can3), and what a list of \
                operations makes of it. Models are usually made with `import_psd` instead.",
        reads_only: false,
        fields: &[
            ("out", "string", "The .cmo3 or .can3 file to write"),
            (
                "operations",
                "objects",
                "Such as {\"do\": \"create_scene\", \"name\": \"idle\", \"model\": \
                \"/path/model.cmo3\", \"length\": 120} for a .can3",
            ),
            (
                "name",
                "string",
                "Name of the model (default: that of the file)",
            ),
            (
                "size",
                "string",
                "W,H of the canvas of the model (default 1000,1000)",
            ),
            (
                "target",
                "string",
                "What an animation is for: unity (default, right for all runtimes), sdk, \
                after effects or movie",
            ),
            ("replace", "boolean", "`out` may exist (default false)"),
        ],
        required: 1,
        run: create,
    },
    Tool {
        name: "list_scenes",
        about: "Scenes of an animation project (.can3) with their tracks, curves and keys. \
                Without `text` only curves that have keys are listed.",
        reads_only: true,
        fields: &[
            ("project", "string", "The .can3 file"),
            (
                "scene",
                "string",
                "Only this one: its name, or its number like #1",
            ),
            ("track", "string", "Only this one"),
            (
                "text",
                "string",
                "Only curves with this in the id or the name, in any case",
            ),
            (
                "keys",
                "boolean",
                "All keys, in the form set_keys takes; else only their number and range",
            ),
        ],
        required: 1,
        run: |args| {
            let mut o = Options(Vec::new());
            let names = [
                ("scene", "--scene"),
                ("track", "--track"),
                ("text", "--text"),
                ("keys", "--keys"),
            ];
            o.take(args, &names);
            let project = Path::new(text(args, "project"));
            Ok((crate::timeline::list(project, &o.strs())?, None))
        },
    },
    Tool {
        name: "render_scene",
        about: "A scene of an animation project (.can3) with all its tracks. The answer shows \
                moments side by side. With `out` it writes a movie (.gif .apng .mp4 .webm; videos \
                with sound), parameter curves (.json), a sheet (.png) or a folder of frames.",
        reads_only: true,
        fields: &[
            ("project", "string", "The .can3 file"),
            (
                "scene",
                "string",
                "Its name, or its number like #1; needed if there are several",
            ),
            (
                "range",
                "string",
                "FIRST,LAST frame (default: the work area of the scene)",
            ),
            (
                "fps",
                "number",
                "Frames per second of a movie (default: as in the scene)",
            ),
            (
                "frames",
                "integer",
                "Moments in a sheet, 1 to 200 (default 8). A single one shows the first frame of `range`",
            ),
            (
                "physics",
                "boolean",
                "Let physics move the models (default true); it is not in the keys",
            ),
            (
                "area",
                "string",
                "canvas (default) or X,Y,W,H in pixels of the scene",
            ),
            (
                "width",
                "integer",
                "Width of one moment in pixels (default 320)",
            ),
            ("background", "string", "RRGGBB (default FFFFFF) or none"),
            ("out", "string", "File or folder to write instead"),
        ],
        required: 1,
        run: |args| {
            let mut o = Options(Vec::new());
            let names = [
                ("scene", "--scene"),
                ("range", "--range"),
                ("fps", "--fps"),
                ("frames", "--frames"),
            ];
            o.take(args, &names);
            o.take(args, &FRAMING);
            o.default(args, "frames", "--frames", "8");
            o.default(args, "width", "--width", "320");
            o.default(args, "background", "--background", "FFFFFF");
            if args.get("physics") != Some(&Value::Bool(false)) {
                o.0.push("--physics".into());
            }
            let project = Path::new(text(args, "project"));
            picture(args, |out| crate::timeline::run(project, out, &o.strs()))
        },
    },
    Tool {
        name: "list_physics",
        about: "The pendulums of a modeling project with inputs, vertices and outputs, in the \
                form the operation create_pendulum takes.",
        reads_only: true,
        fields: &[("project", "string", "The .cmo3 file")],
        required: 1,
        run: |args| {
            Ok((
                crate::edit::physics(Path::new(text(args, "project")))?,
                None,
            ))
        },
    },
    Tool {
        name: "list_motion_sync",
        about: "The motion sync settings of a modeling project, in the form that the operation \
                set_motion_sync takes.",
        reads_only: true,
        fields: &[("project", "string", "The .cmo3 file")],
        required: 1,
        run: |args| {
            Ok((
                crate::edit::motion_sync(Path::new(text(args, "project")))?,
                None,
            ))
        },
    },
    Tool {
        name: "report",
        about: "Numbers about a modeling project, and what may go wrong with it: masks that vanish, \
                points outside of their warp deformer, parameters nothing uses, meshes that are \
                not exported because they are on no texture atlas, and gaps: places where two \
                meshes that touch get apart when a parameter goes to its end. The picture shows \
                these at the worst pose, magenta where nothing is. An arm may leave the body; \
                where a hole or a cut shows, the layer behind has to go on under the one in front.",
        reads_only: true,
        fields: &[
            ("project", "string", "The .cmo3 file"),
            (
                "tolerance",
                "number",
                "How far points may be outside of a deformer, where 1 is its size (default 0)",
            ),
            (
                "gaps",
                "boolean",
                "Look for gaps, which takes a second or two (default true)",
            ),
        ],
        required: 1,
        run: |args| {
            let mut o = Options(Vec::new());
            o.take(args, &[("tolerance", "--tolerance")]);
            let gaps = args.get("gaps") != Some(&Value::Bool(false));
            let out = std::env::temp_dir().join(format!("l2d-gaps-{}.png", std::process::id()));
            match gaps {
                true => {
                    o.0.extend(["--picture".into(), out.to_string_lossy().into_owned()])
                }
                false => o.0.push("--no-gaps".into()),
            }
            let answer = crate::report::run(Path::new(text(args, "project")), &o.strs());
            // There is none without gaps.
            let picture = std::fs::read(&out).ok();
            let _ = std::fs::remove_file(&out);
            Ok((answer?, picture))
        },
    },
    Tool {
        name: "import_psd",
        about: "A new modeling project from a layered picture. Groups become parts, layers become \
                meshes on a texture atlas, with the usual parameters to move them. The picture is a \
                .psd file, or an .svg file that you can write yourself: every element with an id \
                is a layer with all that is in it, a group in which everything has an id and some \
                are groups is a part, and later elements are in front; data-clip=\"1\" shows a \
                layer only where the one below it is, data-name gives another name, \
                mix-blend-mode is kept, and <image> brings pictures in. With `project`, a \
                changed picture for a project instead: meshes, keys and all else stay, new layers \
                become new meshes. The notes say what was lost.",
        reads_only: false,
        fields: &[
            ("picture", "string", "The .psd, .psb or .svg file"),
            ("out", "string", "The .cmo3 file to write"),
            (
                "name",
                "string",
                "Name of the project (default: that of the picture)",
            ),
            (
                "project",
                "string",
                "A .cmo3 file that was made from an older state of this picture; it is only read",
            ),
            (
                "old_picture",
                "string",
                "Which picture of `project` to replace, if it has several",
            ),
            (
                "add",
                "boolean",
                "The picture is another one for `project`, not a changed one (default false)",
            ),
            (
                "mesh",
                "string",
                "Points for new layers: standard (default), coarse, fine or none",
            ),
            ("replace", "boolean", "`out` may exist (default false)"),
        ],
        required: 2,
        run: |args| {
            let mut o = Options(Vec::new());
            let names = [
                ("name", "--name"),
                ("project", "--into"),
                ("old_picture", "--old"),
                ("add", "--add"),
                ("mesh", "--mesh"),
                ("replace", "--replace"),
            ];
            o.take(args, &names);
            let (file, out) = (text(args, "picture"), text(args, "out"));
            Ok((
                crate::psd::import(Path::new(file), Path::new(out), &o.strs())?,
                None,
            ))
        },
    },
    Tool {
        name: "convert",
        about: "Bring files of Cubism 2 into the present formats: a .model.json into a folder with \
                a project and everything players load, a .moc or a .cmox into a .cmo3 project, or \
                one .mtn, .exp.json or .pose.json file.",
        reads_only: false,
        fields: &[
            ("file", "string", "The old file"),
            ("out", "string", "The folder or file to write"),
            (
                "keep_ids",
                "boolean",
                "Do not turn PARAM_ANGLE_X into ParamAngleX (default false)",
            ),
            ("replace", "boolean", "`out` may exist (default false)"),
        ],
        required: 2,
        run: |args| {
            let mut o = Options(Vec::new());
            o.take(
                args,
                &[("keep_ids", "--keep-ids"), ("replace", "--replace")],
            );
            let (file, out) = (text(args, "file"), text(args, "out"));
            Ok((
                crate::convert::run(Path::new(file), Path::new(out), &o.strs())?,
                None,
            ))
        },
    },
    Tool {
        name: "export_psd",
        about: "A model as a .psd file with one layer per mesh, at given parameter values.",
        reads_only: false,
        fields: &[
            ("model", "string", "A .cmo3 or .model3.json file"),
            ("out", "string", "The .psd file to write; it is replaced"),
            ("params", "numbers", "Parameter values by id"),
            (
                "scale",
                "number",
                "Size of the picture (default 1, that of the canvas)",
            ),
            ("groups", "boolean", "Layers of the same part in a group"),
        ],
        required: 2,
        run: |args| {
            let mut o = Options(Vec::new());
            let names = [
                ("params", "--param"),
                ("scale", "--scale"),
                ("groups", "--groups"),
            ];
            o.take(args, &names);
            let (model, out) = (text(args, "model"), text(args, "out"));
            Ok((
                crate::psd::write(Path::new(model), Path::new(out), &o.strs())?,
                None,
            ))
        },
    },
    Tool {
        name: "export",
        about: "Write the files players load. A .cmo3 becomes moc3, textures and settings, a \
                .can3 becomes one motion3.json per scene. The notes say what was left out.",
        reads_only: false,
        fields: &[
            ("project", "string", "The .cmo3 or .can3 file"),
            (
                "folder",
                "string",
                "Where to write; files with the same names are replaced",
            ),
            (
                "name",
                "string",
                "Name of the model files (default: that of the project)",
            ),
            (
                "target",
                "string",
                "3.0, 3.3, 4.0, 4.2, 5.0 or 5.3 (default: that of the last export)",
            ),
            (
                "texture_scale",
                "integer",
                "Divide the size of the textures by this",
            ),
            ("scenes", "strings", "Only these scenes of a .can3"),
        ],
        required: 2,
        run: export,
    },
    Tool {
        name: "check",
        about: "Read files, write them in memory and compare. Finds damaged or unknown data.",
        reads_only: true,
        fields: &[("files", "strings", ".moc3, .cmo3 or .can3 files")],
        required: 1,
        run: check,
    },
];

fn schema(tool: &Tool) -> Value {
    let field = |&(name, kind, about): &(&str, &str, &str)| {
        let mut s = match kind {
            "strings" => json!({ "type": "array", "items": { "type": "string" } }),
            "objects" => json!({ "type": "array", "items": { "type": "object" } }),
            "numbers" => {
                json!({ "type": "object", "additionalProperties": { "type": "number" } })
            }
            _ => json!({ "type": kind }),
        };
        s["description"] = about.into();
        (name.to_owned(), s)
    };
    let needed = tool.fields[..tool.required].iter().map(|f| f.0);
    json!({
        "type": "object",
        "properties": tool.fields.iter().map(field).collect::<Map<_, _>>(),
        "required": needed.collect::<Vec<_>>(),
        "additionalProperties": false,
    })
}

/// Arguments that are wrong are better refused than ignored.
fn verify(tool: &Tool, args: &Map<String, Value>) -> Outcome<()> {
    for (name, value) in args {
        let Some((_, kind, _)) = tool.fields.iter().find(|f| f.0 == name) else {
            let names: Vec<&str> = tool.fields.iter().map(|f| f.0).collect();
            return Err(format!("unknown argument {name}; there are {}", names.join(", ")).into());
        };
        let fits = match *kind {
            "string" => value.is_string(),
            "integer" => value.is_u64(),
            "number" => value.is_number(),
            "boolean" => value.is_boolean(),
            "strings" => value
                .as_array()
                .is_some_and(|l| l.iter().all(Value::is_string)),
            "objects" => value
                .as_array()
                .is_some_and(|l| l.iter().all(Value::is_object)),
            _ => value
                .as_object()
                .is_some_and(|o| o.values().all(Value::is_number)),
        };
        if !fits {
            return Err(format!("{name} has to be of the type {kind}").into());
        }
    }
    for (name, ..) in &tool.fields[..tool.required] {
        if !args.contains_key(*name) {
            return Err(format!("{name} is missing").into());
        }
    }
    Ok(())
}

// --- From arguments to the options of the commands -----------------------------

struct Options(Vec<String>);

impl Options {
    fn put(&mut self, option: &str, value: impl Into<String>) {
        self.0.push(option.into());
        self.0.push(value.into());
    }

    /// Arguments that are options of the same meaning.
    fn take(&mut self, args: &Map<String, Value>, names: &[(&str, &str)]) {
        for (name, option) in names {
            match args.get(*name) {
                Some(Value::String(s)) => self.put(option, s),
                Some(Value::Bool(true)) => self.0.push((*option).into()),
                Some(Value::Number(n)) => self.put(option, n.to_string()),
                Some(Value::Array(list)) => {
                    for s in list.iter().filter_map(Value::as_str) {
                        self.put(option, s);
                    }
                }
                Some(Value::Object(map)) => {
                    for (id, v) in map {
                        self.put(option, format!("{id}={v}"));
                    }
                }
                _ => {}
            }
        }
    }

    fn default(&mut self, args: &Map<String, Value>, name: &str, option: &str, value: &str) {
        if !args.contains_key(name) {
            self.put(option, value);
        }
    }

    fn strs(&self) -> Vec<&str> {
        self.0.iter().map(String::as_str).collect()
    }
}

fn text<'a>(args: &'a Map<String, Value>, name: &str) -> &'a str {
    args.get(name).and_then(Value::as_str).unwrap_or_default()
}

fn files(args: &Map<String, Value>) -> Vec<&str> {
    let list = args.get("files").and_then(Value::as_array);
    list.into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect()
}

fn info(args: &Map<String, Value>) -> Answer {
    Ok((crate::each(&files(args), crate::info)?.0, None))
}

fn check(args: &Map<String, Value>) -> Answer {
    Ok((crate::each(&files(args), crate::check)?.0, None))
}

fn list(args: &Map<String, Value>) -> Answer {
    let mut o = Options(Vec::new());
    o.take(
        args,
        &[
            ("kind", "--kind"),
            ("text", "--text"),
            ("part", "--part"),
            ("deformer", "--deformer"),
            ("param", "--param"),
        ],
    );
    match args.get("visible").and_then(Value::as_bool) {
        Some(true) => o.0.push("--visible".into()),
        Some(false) => o.0.push("--hidden".into()),
        None => {}
    }
    Ok((
        crate::list::run(Path::new(text(args, "project")), &o.strs())?,
        None,
    ))
}

/// Run something that writes a picture, and take the picture along.
fn picture(args: &Map<String, Value>, run: impl Fn(&Path) -> Outcome<Value>) -> Answer {
    if let Some(out) = args.get("out").and_then(Value::as_str) {
        let out = Path::new(out);
        let answer = run(out)?;
        let is_png = out.extension().is_some_and(|e| e == "png");
        let data = is_png.then(|| std::fs::read(out)).transpose()?;
        return Ok((answer, data));
    }
    let name = format!("l2d-mcp-{}.png", std::process::id());
    let out: PathBuf = std::env::temp_dir().join(name);
    let answer = run(&out);
    let data = std::fs::read(&out);
    let _ = std::fs::remove_file(&out);
    let mut answer = answer?;
    // The file is gone, so its name would only mislead.
    if let Some(map) = answer.as_object_mut() {
        map.retain(|_, v| v.as_str() != out.to_str());
    }
    Ok((answer, Some(data?)))
}

const SHOW: (&str, &str, &str) = (
    "show",
    "string",
    "Draw over the picture, separated by commas: grid (canvas coordinates), names, meshes, points, \
     numbers (of points), boxes, deformers (only .cmo3)",
);
const OF: (&str, &str, &str) = (
    "of",
    "strings",
    "Only for these meshes and deformers; deformers then show all their lines",
);
const FADE: (&str, &str, &str) = (
    "fade",
    "number",
    "Strength of the picture below that, 0 to 1 (default 0.6)",
);
const OVER: [(&str, &str); 6] = [
    ("show", "--show"),
    ("of", "--of"),
    ("fade", "--fade"),
    ("onion", "--onion"),
    ("ghosts", "--ghosts"),
    ("trace", "--trace"),
];

const FRAMING: [(&str, &str); 3] = [
    ("area", "--area"),
    ("width", "--width"),
    ("background", "--background"),
];

fn render(args: &Map<String, Value>) -> Answer {
    let mut o = Options(Vec::new());
    o.take(
        args,
        &[
            ("params", "--param"),
            ("parts", "--part"),
            ("poses", "--pose"),
            ("columns", "--columns"),
        ],
    );
    o.take(args, &FRAMING);
    o.take(args, &OVER);
    let wide = if args.contains_key("poses") {
        "300"
    } else {
        "600"
    };
    o.default(args, "width", "--width", wide);
    o.default(args, "background", "--background", "FFFFFF");
    let model = Path::new(text(args, "model"));
    picture(args, |out| crate::render::run(model, out, &o.strs()))
}

fn play(args: &Map<String, Value>) -> Answer {
    let mut o = Options(Vec::new());
    o.take(
        args,
        &[
            ("motions", "--motion"),
            ("expressions", "--expression"),
            ("params", "--param"),
            ("seconds", "--seconds"),
            ("fps", "--fps"),
            ("frames", "--frames"),
            ("sound", "--sound"),
            ("blink", "--blink"),
            ("breath", "--breath"),
        ],
    );
    o.take(args, &FRAMING);
    o.take(args, &OVER);
    o.default(args, "area", "--area", "figure");
    o.default(args, "width", "--width", "240");
    o.default(args, "frames", "--frames", "8");
    o.default(args, "background", "--background", "FFFFFF");
    if args.get("physics") == Some(&Value::Bool(false)) {
        o.0.push("--no-physics".into());
    }
    let model = Path::new(text(args, "model"));
    picture(args, |out| crate::motion::run(model, out, &o.strs()))
}

fn edit(args: &Map<String, Value>) -> Answer {
    let (project, out) = (text(args, "project"), text(args, "out"));
    let replace = args.get("replace") == Some(&Value::Bool(true));
    let script = &args["operations"];
    let answer = crate::edit::apply(Path::new(project), Path::new(out), script, replace)?;
    Ok((answer, None))
}

fn create(args: &Map<String, Value>) -> Answer {
    let mut o = Options(Vec::new());
    let names = [
        ("name", "--name"),
        ("size", "--size"),
        ("target", "--target"),
        ("replace", "--replace"),
    ];
    o.take(args, &names);
    if let Some(script) = args.get("operations") {
        o.0.push("--do".into());
        o.0.push(script.to_string());
    }
    let answer = crate::edit::new(Path::new(text(args, "out")), &o.strs())?;
    Ok((answer, None))
}

fn export(args: &Map<String, Value>) -> Answer {
    let mut o = Options(Vec::new());
    o.take(
        args,
        &[
            ("name", "--name"),
            ("target", "--target"),
            ("texture_scale", "--texture-scale"),
            ("scenes", "--scene"),
        ],
    );
    let (project, folder) = (text(args, "project"), text(args, "folder"));
    let answer = crate::export::run(Path::new(project), Path::new(folder), &o.strs())?;
    Ok((answer, None))
}

// --- Protocol --------------------------------------------------------------------

pub fn base64(data: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let mut bytes = [0; 4];
        bytes[1..=chunk.len()].copy_from_slice(chunk);
        let bits = u32::from_be_bytes(bytes);
        for i in 0..4 {
            let letter = LETTERS[(bits >> (18 - 6 * i)) as usize & 63];
            out.push(if i > chunk.len() { '=' } else { letter as char });
        }
    }
    out
}

fn call(params: &Value) -> Result<Value, (i32, String)> {
    let name = params["name"].as_str().unwrap_or_default();
    let tool = TOOLS.iter().find(|t| t.name == name);
    let tool = tool.ok_or_else(|| (-32602, format!("there is no tool {name}")))?;
    let none = Map::new();
    let args = params["arguments"].as_object().unwrap_or(&none);
    // One bad file must not end the session.
    let run = std::panic::AssertUnwindSafe(|| verify(tool, args).and_then(|()| (tool.run)(args)));
    let answer = std::panic::catch_unwind(run)
        .unwrap_or_else(|_| Err(format!("{name} failed inside; the message is on stderr").into()));
    Ok(match answer {
        Ok((value, picture)) => {
            let mut content = vec![json!({ "type": "text", "text": format!("{value:#}") })];
            if let Some(data) = picture {
                content.push(json!({
                    "type": "image", "data": base64(&data), "mimeType": "image/png",
                }));
            }
            json!({ "content": content, "isError": false })
        }
        Err(e) => json!({
            "content": [{ "type": "text", "text": e.to_string() }],
            "isError": true,
        }),
    })
}

fn answer(method: &str, params: &Value) -> Result<Value, (i32, String)> {
    match method {
        "initialize" => {
            let wanted = params["protocolVersion"].as_str().unwrap_or_default();
            let version = VERSIONS.iter().find(|v| **v == wanted);
            Ok(json!({
                "protocolVersion": version.unwrap_or(&VERSIONS[0]),
                "capabilities": { "tools": {} },
                "serverInfo": { "name": "l2d", "version": env!("CARGO_PKG_VERSION") },
                "instructions": ABOUT,
            }))
        }
        "ping" => Ok(json!({})),
        "tools/list" => {
            let tool = |t: &Tool| {
                json!({
                    "name": t.name,
                    "description": t.about,
                    "inputSchema": schema(t),
                    "annotations": { "readOnlyHint": t.reads_only, "openWorldHint": false },
                })
            };
            Ok(json!({ "tools": TOOLS.iter().map(tool).collect::<Vec<_>>() }))
        }
        "tools/call" => call(params),
        _ => Err((-32601, format!("unknown method {method}"))),
    }
}

fn respond(line: &str) -> Option<Value> {
    let fail = |id: &Value, code: i32, message: String| json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } });
    let request: Value = match serde_json::from_str(line) {
        Ok(v) => v,
        Err(e) => return Some(fail(&Value::Null, -32700, e.to_string())),
    };
    let Some(method) = request["method"].as_str() else {
        // An answer to something that was never asked, or no message at all.
        let is_answer = request.get("result").is_some() || request.get("error").is_some();
        return (!is_answer).then(|| fail(&request["id"], -32600, "no method".into()));
    };
    // Notifications want no answer.
    let id = request.get("id")?;
    Some(match answer(method, &request["params"]) {
        Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
        Err((code, message)) => fail(id, code, message),
    })
}

/// Answer until the input ends.
pub fn serve() -> Outcome<()> {
    let mut out = std::io::stdout().lock();
    for line in std::io::stdin().lock().lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        if let Some(message) = respond(&line) {
            writeln!(out, "{message}")?;
            out.flush()?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_has_the_right_padding() {
        for (data, text) in [
            ("", ""),
            ("f", "Zg=="),
            ("fo", "Zm8="),
            ("foo", "Zm9v"),
            ("foobar", "Zm9vYmFy"),
        ] {
            assert_eq!(base64(data.as_bytes()), text);
        }
    }

    #[test]
    fn messages_are_answered_by_the_rules() {
        let ask = |s: &str| respond(s);
        let hello = ask(
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26"}}"#,
        );
        let hello = hello.unwrap();
        assert_eq!(hello["result"]["protocolVersion"], "2025-03-26");
        assert!(ask(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#).is_none());
        assert_eq!(ask("{").unwrap()["error"]["code"], -32700);
        let unknown = ask(r#"{"jsonrpc":"2.0","id":"a","method":"x"}"#).unwrap();
        assert_eq!(unknown["error"]["code"], -32601);
        assert_eq!(unknown["id"], "a");

        let list = ask(r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#).unwrap();
        let tools = list["result"]["tools"].as_array().unwrap();
        assert_eq!(tools.len(), TOOLS.len());
        assert_eq!(tools[0]["inputSchema"]["required"], json!(["files"]));
    }

    #[test]
    fn wrong_arguments_are_refused() {
        let call = |args: Value| {
            let params = json!({ "name": "render", "arguments": args });
            let r = call(&params).unwrap();
            assert_eq!(r["isError"], true);
            r["content"][0]["text"].as_str().unwrap().to_owned()
        };
        assert_eq!(call(json!({})), "model is missing");
        assert!(call(json!({ "model": "a", "widht": 3 })).contains("unknown argument widht"));
        assert!(call(json!({ "model": "a", "width": "3" })).contains("integer"));
        assert!(call(json!({ "model": "/nowhere.model3.json" })).contains("nowhere"));
    }
}
