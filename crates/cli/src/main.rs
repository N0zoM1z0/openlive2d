//! `l2d`: work with Cubism models and projects from the command line.
//!
//! Every command prints JSON, so scripts and agents can use the answers.

mod convert;
mod edit;
mod export;
mod list;
mod mcp;
mod motion;
mod output;
mod overlay;
mod psd;
mod render;
mod report;
mod scene;
mod serve;
mod timeline;
mod websocket;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use l2d_caff::Archive;
use l2d_moc3::{Count, Moc3, Sec};
use l2d_xml::Document;
use serde_json::{Value, json};

const USAGE: &str = r#"usage: l2d <command> ...

  info FILE...             what a .model3.json / .moc3 / .cmo3 / .can3 / .cabr file contains
  check FILE...            read, write and compare each file; fails on any difference
  extract ARCHIVE DIR      unpack the entries of a .cmo3 / .can3 / .cabr file
  mcp                      serve these functions to agents (Model Context Protocol
                           on standard input and output)
  render MODEL OUT.png [options]
                           draw a model: a .model3.json or a .cmo3 file
      --param ID=VALUE     set a parameter; may be repeated
      --part ID=OPACITY    set the opacity of a part; may be repeated
      --pose ID=VALUE,...  one of several pictures side by side, with its values written in
                           it; repeat it for each, "" is the pose of --param
      --columns N          of these pictures
      --show WHAT,...      draw over it: grid, names, meshes, points, numbers (of
                           points), boxes, deformers (only for a .cmo3)
      --of ID,...          only for these meshes and deformers
      --fade V             strength of the picture below, 0 to 1 (default 0.6)
      --onion ID=V,V,...   other values of a parameter shine through, blue below the
                           present one, red above
      --trace ID,...       the way of an object, or of a point (ID#3), over these values
  motion MODEL OUT [options]
                           play a model (for a .can3 see below); OUT decides what comes out:
                             .png   a sheet with some moments side by side
                             .gif .apng .mp4 .webm   a movie (videos need ffmpeg)
                             .json  the parameter values of every frame
                             a name without an ending: a folder of PNG files
      --motion NAME        Group/0, a name from `info`, a motion3.json file, or
                           PROJECT.can3/SCENE; several are played one after another
      --expression NAME    a name from `info`, or an exp3.json file
      --param ID=VALUE     hold a parameter; may be repeated
      --seconds S          length (default: that of the motions, or 3)
      --fps N              frames per second (default 30)
      --frames N           number of moments in a sheet (1 to 200, default 12); a single one
                           shows the end, so --seconds chooses it
      --loop               repeat the last motion
      --blink, --breath    blink when no motion plays; breathe
      --no-physics         leave out physics
      --sound FILE         somebody speaks: the mouth follows (shapes of the vowels if the
                           model has motion sync), and videos are not silent;
                           sounds of motions are taken by themselves
      --no-sound           leave these out
      --show, --of, --fade, --trace   as for render, over the whole movie
      --ghosts N[,FRAMES]  moments before and after shine through

  motion PROJECT.can3 OUT [options]
                           a scene with all its tracks; videos also get its sounds
      --scene NAME         or #1 for the first; needed if there are several
      --whole              the whole scene instead of its work area
      --range FIRST,LAST   these frames, looking as they do in the whole scene
      --fps N              frames per second (default: as in the scene, 30 at most for .gif)
      --frames N           number of moments in a sheet (1 to 200, default 12); a single one
                           shows the beginning of --range
      --physics            let physics move the models; without it only keys do. A .json file
                           then has the parameters that it moves, too

  psd MODEL OUT.psd [options]
                           a model as a layered picture, one layer per mesh
      --param, --part      as for render
      --scale N            size of the picture (default 1, that of the canvas)
      --groups             layers of the same part in a group
  import FILE.psd|FILE.svg OUT.cmo3 [options]
                           a new project: groups become parts, layers become meshes. In an SVG,
                           elements with an id are layers, and groups of groups are parts
      --name NAME          of the project (default: that of the file)
      --mesh PRESET        points for the layers: standard (default), coarse, fine or none
      --no-atlas           leave the texture atlas for later
      --into PROJECT.cmo3  change the picture of this project instead, and write it to OUT:
                           meshes, keys and all else stay, new layers become new meshes
      --old NAME           which picture of that project, if it has several
      --add                not a changed picture but another one: all layers are new
      --no-clipping        do not turn clipping layers into masks
      --replace            OUT may exist

  list PROJECT.cmo3 [filters]
                           objects of a modeling project; all filters have to match
      --kind KIND          part, mesh, line, warp, rotation or glue
      --text TEXT          in the id or the name
      --part ID, --deformer ID
                           inside or below it, at any depth
      --param ID[=KEY]     has keys on this parameter, or this very key
      --visible, --hidden  with the parts around it
  list PROJECT.can3 [options]
                           scenes with their tracks and curves
      --scene NAME, --track NAME
                           only this one
      --text TEXT          only curves with this in the id or the name, also without keys
      --keys               all keys, in the form `set_keys` takes
  report PROJECT.cmo3 [--tolerance T] [--picture OUT.png] [--no-gaps]
                           numbers about a project, and what may go wrong with it: masks
                           that vanish, points outside of their deformer by more than T
                           (1 is its size, default 0), unused parameters, and gaps: places
                           where two meshes that touch get apart when a parameter goes to
                           its end. The picture shows them, magenta where nothing is
  physics PROJECT.cmo3     pendulums with their inputs, vertices and outputs
  motion-sync PROJECT.cmo3 which shape the mouth has for each vowel
  table PROJECT.cmo3 objects|parameters OUT.csv
                           ids, names and ranges for a spreadsheet; `edit --table` reads it
  new OUT [SCRIPT.json | -] [options]
                           a new project, .cmo3 or .can3; the options of `edit`, and
      --size W,H           of the canvas of a model (default 1000,1000)
      --name NAME          of a model (default: that of the file)
      --target NAME        of an animation: unity (default; handles stay at a third), sdk,
                           after effects or movie (free handles)
  edit PROJECT OUT [SCRIPT.json | -] [options]
                           change a project, .cmo3 or .can3; a script is a list of operations
      --do JSON            one operation, such as
                           {"do":"add_keys","object":"ArtMesh1","parameter":"ParamAngleX","count":3}
      --table FILE.csv     take ids, names and ranges from a table
      --replace            OUT may exist, also as the project itself
  edit MODEL.model3.json SAME.model3.json [SCRIPT.json | -] [options]
                           change a runtime model in its folder: expressions, motions, pose
  operations [model | animation | runtime]
                           what `edit` can do with .cmo3 (default), .can3 or .model3.json, with
                           all arguments
  export PROJECT.cmo3 DIR [options]
                           write the files players load: moc3, textures and settings
      --name NAME          name of the files (default: that of the project)
      --target VERSION     3.0, 3.3, 4.0, 4.2, 5.0 or 5.3 (default: the last export's)
      --ppu N              canvas pixels per unit
      --origin X,Y         canvas position of the origin
      --texture-scale N    divide the size of the textures (default: as in the project)
      --hidden-parts, --hidden-meshes, --sketches
                           export these too

  convert OLD NEW [options]
                           bring files of Cubism 2 into the present formats
          x.model.json DIR     a whole model: the project, and a folder that players load
          x.model.json x.cmo3  the project alone; also from a .moc with its textures beside it
          x.cmox x.cmo3        a project of the old editor; also .cmo and .mo
          x.mtn, x.exp.json, x.pose.json
                               one motion3, exp3 or pose3 file. `motion` and `edit` take .mtn
                               files as they are
      --texture FILE       a texture of the model; repeat it in the order of their numbers
      --keep-ids           do not turn PARAM_ANGLE_X into ParamAngleX
      --replace            NEW may exist

  export PROJECT.can3 DIR [options]
                           write the scenes as motion3.json
      --scene NAME         only this scene; may be repeated (default: all marked for export)
      --whole              the whole scene instead of its work area
      --parameters WHICH   all, moving, keyed (default), visible, thawed or none
      --parts WHICH        the same for the opacity of parts
      --no-events          leave out the texts at frames

  serve [PROJECT...] [options]
                           answer programs that work with the reference's editor, such as face
                           trackers, on its WebSocket interface for other applications
      --port N             default 22033
      --remote             also from other computers
      --allow-all          any program may ask; without it see `allow`
      --programs FILE      the list of programs (default: in the configuration folder)
      --picture OUT.png    draw the first model anew whenever a program sets values
      --fps N              pictures per second at most (default 10)
      --seconds S          stop after this time
  allow [NAME | TOKEN] [--no-longer] [--programs FILE]
                           let a program ask that has registered; without a name all are listed

  Options for pictures:
      --width N            width in pixels (of one moment in a sheet)
      --area AREA          canvas (default), figure (what is visible),
                           or X,Y,W,H in canvas pixels
      --background RRGGBB  plain background, or none for transparent
      The variable L2D_THREADS says how many threads draw (default: a quarter of the processors,
      4 at most)
"#;

type Outcome<T> = Result<T, Box<dyn std::error::Error>>;

/// Print an answer. Nobody reads the rest when the pipe is closed.
fn print(value: &Value) {
    use std::io::Write;
    let _ = writeln!(std::io::stdout(), "{value:#}");
}

/// How many threads draw pictures: what L2D_THREADS says, or a quarter of the
/// processors, 4 at most, because others work on the computer, too.
fn threads() -> usize {
    let wanted = std::env::var("L2D_THREADS").ok();
    let wanted = wanted.and_then(|v| v.trim().parse().ok());
    wanted.unwrap_or_else(|| {
        let all = std::thread::available_parallelism().map_or(1, usize::from);
        (all / 4).clamp(1, 4)
    })
}

fn main() -> ExitCode {
    l2d_render::set_threads(threads());
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let result = match args.as_slice() {
        ["info", files @ ..] if !files.is_empty() => each(files, info),
        ["check", files @ ..] if !files.is_empty() => each(files, check),
        ["mcp"] => {
            return match mcp::serve() {
                Ok(()) => ExitCode::SUCCESS,
                Err(_) => ExitCode::FAILURE,
            };
        }
        ["convert", file, out, options @ ..] => {
            convert::run(Path::new(file), Path::new(out), options).map(|v| (v, true))
        }
        ["psd", model, out, options @ ..] => {
            psd::write(Path::new(model), Path::new(out), options).map(|v| (v, true))
        }
        ["import", file, out, options @ ..] => {
            psd::import(Path::new(file), Path::new(out), options).map(|v| (v, true))
        }
        ["operations"] => edit::operations("model").map(|v| (v, true)),
        ["operations", kind] => edit::operations(kind).map(|v| (v, true)),
        ["serve", options @ ..] => serve::run(options).map(|v| (v, true)),
        ["allow", options @ ..] => serve::allow(options).map(|v| (v, true)),
        ["new", out, options @ ..] => edit::new(Path::new(out), options).map(|v| (v, true)),
        ["edit", project, out, options @ ..] => {
            edit::run(Path::new(project), Path::new(out), options).map(|v| (v, true))
        }
        ["list", project, options @ ..] => {
            list::run(Path::new(project), options).map(|v| (v, true))
        }
        ["table", project, what, out] => {
            edit::table(Path::new(project), what, Path::new(out)).map(|v| (v, true))
        }
        ["physics", project] => edit::physics(Path::new(project)).map(|v| (v, true)),
        ["motion-sync", project] => edit::motion_sync(Path::new(project)).map(|v| (v, true)),
        ["report", project, options @ ..] => {
            report::run(Path::new(project), options).map(|v| (v, true))
        }
        ["export", project, dir, options @ ..] => {
            export::run(Path::new(project), Path::new(dir), options).map(|v| (v, true))
        }
        ["render", model, out, options @ ..] => {
            render::run(Path::new(model), Path::new(out), options).map(|v| (v, true))
        }
        ["motion", model, out, options @ ..] => {
            motion::run(Path::new(model), Path::new(out), options).map(|v| (v, true))
        }
        ["extract", file, dir] => extract(Path::new(file), Path::new(dir)).map(|v| (v, true)),
        [] | ["help" | "--help" | "-h"] => {
            print!("{USAGE}");
            return ExitCode::from(if args.is_empty() { 2 } else { 0 });
        }
        [command, ..] => {
            eprintln!(
                "l2d: {command} is unknown or lacks arguments; `l2d help` lists all commands"
            );
            return ExitCode::from(2);
        }
    };
    match result {
        Ok((value, ok)) => {
            print(&value);
            if ok {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            }
        }
        Err(e) => {
            print(&json!({ "error": e.to_string() }));
            ExitCode::FAILURE
        }
    }
}

/// Run a command on every file; an error in one does not stop the others.
fn each(files: &[&str], run: fn(&Path) -> Outcome<(Value, bool)>) -> Outcome<(Value, bool)> {
    let mut all_ok = true;
    let mut out = Vec::new();
    for file in files {
        let (value, ok) =
            run(Path::new(file)).unwrap_or_else(|e| (json!({ "error": e.to_string() }), false));
        all_ok &= ok;
        let mut entry = json!({ "file": file });
        if let (Value::Object(entry), Value::Object(value)) = (&mut entry, value) {
            entry.extend(value);
        }
        out.push(entry);
    }
    Ok((
        if out.len() == 1 {
            out.remove(0)
        } else {
            Value::Array(out)
        },
        all_ok,
    ))
}

/// Everything one can use in `render` and `motion`.
fn info_model3(path: &Path) -> Outcome<Value> {
    let scene = scene::Scene::open(path)?;
    let (s, moc) = (&scene.settings, scene.model.moc());
    let display: Value = match &s.display_info {
        Some(name) => serde_json::from_slice(&scene.file(name)?)?,
        None => Value::Null,
    };
    let name = |list: &str, id: &str| {
        let mut all = display[list].as_array().into_iter().flatten();
        all.find(|p| p["Id"] == id).map(|p| p["Name"].clone())
    };
    let state = l2d_play::State::new(moc);
    let parameters = moc.ids(Sec::ParameterId).iter().enumerate();
    let parameters = parameters.map(|(i, id)| {
        let [min, max, default] = state.range(i);
        json!({ "id": id, "name": name("Parameters", id), "min": min, "max": max, "default": default })
    });
    let parts = moc.ids(Sec::PartId).iter();
    let parts = parts.map(|id| json!({ "id": id, "name": name("Parts", id) }));
    let motions = s.motions.iter().map(|(group, motions)| {
        let motions = motions.iter().map(|m| {
            let length = scene
                .file(&m.file)
                .and_then(|d| Ok(l2d_play::Motion::read(&d)?));
            match length {
                Ok(read) => json!({ "file": m.file, "seconds": read.duration, "sound": m.sound }),
                Err(e) => json!({ "file": m.file, "error": e.to_string() }),
            }
        });
        (group.clone(), motions.collect::<Value>())
    });
    Ok(json!({
        "kind": "model3",
        "moc": s.moc,
        "canvas": [moc.canvas.width, moc.canvas.height],
        "textures": s.textures,
        "physics": s.physics,
        "motion_sync": s.motion_sync,
        "pose": s.pose,
        "motions": motions.collect::<serde_json::Map<_, _>>(),
        "expressions": s.expressions.iter().map(|(n, _)| n).collect::<Vec<_>>(),
        "groups": s.groups.iter().cloned().collect::<std::collections::BTreeMap<_, _>>(),
        "hit_areas": s.hit_areas.iter().map(|(id, n)| json!({ "id": id, "name": n })).collect::<Value>(),
        "parameters": parameters.collect::<Value>(),
        "parts": parts.collect::<Value>(),
    }))
}

fn info_model(m: &l2d_project::Model) -> Value {
    let parameter = |i: usize| {
        let p = &m.parameters[i];
        json!({ "id": p.id, "name": p.name, "min": p.min, "max": p.max, "default": p.default,
            "blend_shape": p.blend })
    };
    let part = |i: usize| {
        let p = &m.parts[i];
        json!({ "id": p.id, "name": p.name, "visible": p.visible, "children": p.own.children.len() })
    };
    json!({
        "name": m.name,
        "canvas": [m.width, m.height],
        "art_meshes": m.meshes.len(),
        "deformers": m.deformers.len(),
        "glues": m.glues.len(),
        "pendulums": m.physics.pendulums.len(),
        "atlases": m.atlases.iter()
            .map(|a| json!({ "name": a.name, "width": a.width, "height": a.height }))
            .collect::<Value>(),
        "parameters": m.parameter_order().into_iter().map(parameter).collect::<Value>(),
        "parts": m.part_order().into_iter().map(part).collect::<Value>(),
    })
}

fn info_track(all: &l2d_project::animation::Animation, t: &l2d_project::animation::Track) -> Value {
    use l2d_project::animation::TrackKind;
    let kind = match &t.kind {
        TrackKind::Model(_) => "model",
        TrackKind::Group(_) => "group",
        TrackKind::Image => "image",
        TrackKind::Pictures { .. } => "pictures",
        TrackKind::Scene(_) => "scene",
        TrackKind::Sound { .. } => "sound",
        TrackKind::Other(name) => name,
    };
    let mut out = json!({ "name": t.name, "kind": kind });
    if let TrackKind::Model(m) = &t.kind {
        let moving = m.parameters.iter().filter(|a| !a.keys.is_empty());
        out["parameters_with_keys"] = moving.count().into();
    }
    if let TrackKind::Scene(i) = &t.kind {
        let scene = all.scenes.iter().find(|s| s.guid == i.scene);
        out["shows"] = json!(scene.map(|s| &s.name));
        out["start"] = i.start.into();
        for (name, on) in [("work_area", i.work_area), ("repeat", i.repeat)] {
            if on {
                out[name] = true.into();
            }
        }
    }
    if let TrackKind::Sound { start, volume } = t.kind {
        out["start"] = start.into();
        out["volume"] = volume.into();
    }
    out
}

fn info_scene(all: &l2d_project::animation::Animation, s: &l2d_project::animation::Scene) -> Value {
    let seconds = |v: Option<i32>| v.map(|v| f64::from(v) / 1000.0);
    json!({
        "name": s.name,
        "tag": s.tag,
        "canvas": [s.width, s.height],
        "length": s.duration + 1,
        "fps": s.fps,
        "work_area": s.workspace,
        "fades": [seconds(s.fade_in), seconds(s.fade_out)],
        "loops": s.loops,
        "loop_keys": s.loop_keys,
        "export": s.export,
        "tracks": s.tracks.iter().map(|t| info_track(all, t)).collect::<Value>(),
    })
}

fn info(path: &Path) -> Outcome<(Value, bool)> {
    if path.to_string_lossy().ends_with(".model3.json") {
        return Ok((info_model3(path)?, true));
    }
    let data = std::fs::read(path)?;
    if Moc3::version_of(&data).is_some() {
        let m = Moc3::read(&data)?;
        let c = &m.canvas;
        return Ok((
            json!({
                "kind": "moc3",
                "version": m.version,
                "canvas": {
                    "width": c.width, "height": c.height, "pixels_per_unit": c.pixels_per_unit,
                    "origin": [c.origin_x, c.origin_y],
                },
                "parameters": m.count(Count::Parameters),
                "parts": m.count(Count::Parts),
                "deformers": { "warp": m.count(Count::Warps), "rotation": m.count(Count::Rotations) },
                "art_meshes": m.count(Count::Meshes),
                "vertices": m.i32(Sec::MeshVertexLen).iter().map(|&n| i64::from(n)).sum::<i64>(),
                "glues": m.count(Count::Glues),
                "offscreens": m.count(Count::Offscreens),
                "blend_shapes": m.count(Count::BlendGrids),
            }),
            true,
        ));
    }
    let a = Archive::read(&data)?;
    let mut out = json!({
        "kind": "caff",
        "obfuscated": a.key != 0,
        "entries": a.entries.len(),
        "bytes": a.entries.iter().map(|e| e.data.len()).sum::<usize>(),
    });
    if let Some(main) = a.main_xml() {
        let doc = Document::parse(std::str::from_utf8(&main.data)?)?;
        let mut elements = 0u64;
        doc.root.walk(&mut |_| elements += 1);
        out["root"] = json!(doc.main().map(|m| m.tag.to_string()));
        out["shared"] = json!(doc.shared().len());
        out["elements"] = json!(elements);
        out["dangling_references"] = json!(doc.graph().dangling(&doc).len());
        if let Ok(model) = l2d_project::Model::read(&doc) {
            out["model"] = info_model(&model);
        } else if let Ok(animation) = l2d_project::Animation::read(&doc) {
            out["scenes"] = animation
                .scenes
                .iter()
                .map(|s| info_scene(&animation, s))
                .collect();
        }
    }
    Ok((out, true))
}

/// Where two byte strings first differ.
fn first_difference(a: &[u8], b: &[u8]) -> Option<usize> {
    (a != b).then(|| {
        a.iter()
            .zip(b)
            .position(|(x, y)| x != y)
            .unwrap_or(a.len().min(b.len()))
    })
}

fn check(path: &Path) -> Outcome<(Value, bool)> {
    let data = std::fs::read(path)?;
    let mut problems = Vec::new();
    if Moc3::version_of(&data).is_some() {
        if let Some(at) = first_difference(&data, &Moc3::read(&data)?.write()?) {
            problems.push(format!("the rewritten file differs at byte {at:#x}"));
        }
    } else {
        // Compressed bytes depend on the compressor, so compare the contents.
        let a = Archive::read(&data)?;
        if Archive::read(&a.write())? != a {
            problems.push("the rewritten archive has other contents".into());
        }
        if let Some(main) = a.main_xml() {
            let doc = Document::parse(std::str::from_utf8(&main.data)?)?;
            if let Some(at) = first_difference(&main.data, doc.write().as_bytes()) {
                problems.push(format!(
                    "the rewritten {} differs at byte {at:#x}",
                    main.name
                ));
            }
            let dangling = doc.graph().dangling(&doc).len();
            if dangling > 0 {
                problems.push(format!("{dangling} references lead nowhere"));
            } else {
                let rebuilt = l2d_xml::Objects::read(doc)?.document().write();
                if let Some(at) = first_difference(&main.data, rebuilt.as_bytes()) {
                    problems.push(format!(
                        "{} numbers its objects differently at byte {at:#x}",
                        main.name
                    ));
                }
            }
        }
    }
    let ok = problems.is_empty();
    Ok((json!({ "ok": ok, "problems": problems }), ok))
}

fn extract(file: &Path, dir: &Path) -> Outcome<Value> {
    let a = Archive::read(&std::fs::read(file)?)?;
    std::fs::create_dir_all(dir)?;
    let mut out = Vec::new();
    for (i, e) in a.entries.iter().enumerate() {
        // Entry names come from the file: keep only harmless characters.
        let safe: String = e
            .name
            .chars()
            .map(|c| {
                if c.is_alphanumeric() || "._-".contains(c) {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let to: PathBuf = dir.join(format!("{i:04}_{safe}"));
        std::fs::write(&to, &e.data)?;
        out.push(json!({ "name": e.name, "tag": e.tag, "bytes": e.data.len(), "path": to }));
    }
    Ok(json!({ "entries": out }))
}
