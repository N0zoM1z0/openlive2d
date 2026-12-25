//! `l2d convert`: files of Cubism 2 in the present formats.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use l2d_edit::old_model::{NewIds, Old, convert_moc};
use l2d_edit::{Editor, ops};
use l2d_play::old;
use l2d_project::texture::Picture;
use serde_json::{Map, Value, json};

use crate::Outcome;

/// How far curves of motions may be off, in parts of their range.
const ALLOWED: f64 = 0.001;

#[derive(Default)]
struct Choice {
    textures: Option<Vec<PathBuf>>,
    keep_ids: bool,
    replace: bool,
}

pub fn run(file: &Path, out: &Path, options: &[&str]) -> Outcome<Value> {
    let mut choice = Choice::default();
    let mut rest = options.iter();
    while let Some(&option) = rest.next() {
        match option {
            "--texture" => {
                let v = rest.next().ok_or("--texture needs a file")?;
                choice.textures.get_or_insert_default().push(v.into());
            }
            "--keep-ids" => choice.keep_ids = true,
            "--replace" => choice.replace = true,
            _ => return Err(format!("unknown option {option}").into()),
        }
    }
    if out.exists() && !choice.replace {
        return Err(format!("{} exists; --replace overwrites it", out.display()).into());
    }
    let data = fs::read(file)?;
    if data.starts_with(b"moc") {
        let textures = match &choice.textures {
            Some(t) => t.clone(),
            None => beside(file)?,
        };
        let (e, _, notes) = project(&data, name_of(file), &textures, HashSet::new(), &choice)?;
        fs::write(out, e.write())?;
        return Ok(json!({ "output": out, "textures": textures, "notes": notes }));
    }
    let ending = file.extension().and_then(|e| e.to_str());
    if l2d_moc2::is_project(&data) || matches!(ending, Some("cmo" | "mo")) {
        let old = l2d_moc2::Project::read(&data)?;
        let mut how = Old::of(&old)?;
        how.keep_ids = choice.keep_ids;
        if how.name.is_empty() {
            how.name = name_of(file).to_owned();
        }
        let (e, _, more) = convert_moc(&old.model, &how)?;
        fs::write(out, e.write())?;
        let textures: Vec<&String> = old.textures.iter().map(|(n, _)| n).collect();
        let notes = [old.notes, more].concat();
        return Ok(json!({ "output": out, "textures": textures, "notes": notes }));
    }
    if old::is_old(&data) {
        let value = old::motion3(&data, ALLOWED)?;
        fs::write(out, format!("{value:#}\n"))?;
        let meta = &value["Meta"];
        return Ok(
            json!({ "output": out, "seconds": meta["Duration"], "curves": meta["CurveCount"] }),
        );
    }
    let v: Value = serde_json::from_slice(data.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&data))
        .map_err(|e| format!("{} is no file of Cubism 2: {e}", file.display()))?;
    if v["model"].is_string() {
        return folder(file, &v, out, &choice);
    }
    // Without a model nobody knows its ids, but the usual ones can be told.
    let value = if v["params"].is_array() {
        old::expression3(&data, &old::new_id)?
    } else if v["parts_visible"].is_array() {
        old::pose3(&data, &old::new_id)?
    } else if v["FileReferences"].is_object() {
        return Err("this model is not one of Cubism 2".into());
    } else {
        return Err(format!("{} is no file of Cubism 2 that is known", file.display()).into());
    };
    fs::write(out, format!("{value:#}\n"))?;
    Ok(json!({ "output": out }))
}

/// `haru` for `haru.moc`, `haru.model.json` and `haru.1024.model.json`.
fn name_of(file: &Path) -> &str {
    let name = file.file_name().and_then(|n| n.to_str()).unwrap_or("model");
    let name = name.split('.').next().unwrap_or_default();
    if name.is_empty() { "model" } else { name }
}

/// The pictures of a `.moc` are in a folder beside it that has its name.
fn beside(file: &Path) -> Outcome<Vec<PathBuf>> {
    let stem = file.file_stem().and_then(|n| n.to_str()).unwrap_or("");
    let dir = file.parent().filter(|p| !p.as_os_str().is_empty());
    let mut folders = Vec::new();
    for e in fs::read_dir(dir.unwrap_or(Path::new(".")))? {
        let e = e?;
        let fits = e.file_name().to_string_lossy().contains(stem);
        if fits && e.file_type()?.is_dir() {
            folders.push(e.path());
        }
    }
    folders.sort();
    let mut out = Vec::new();
    if let Some(dir) = folders.first() {
        for e in fs::read_dir(dir)? {
            let path = e?.path();
            let png = path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("png"));
            if png {
                out.push(path);
            }
        }
    }
    out.sort();
    if out.is_empty() {
        return Err("no pictures beside the .moc; name them with --texture".into());
    }
    Ok(out)
}

fn project(
    moc: &[u8],
    name: &str,
    textures: &[PathBuf],
    needed: HashSet<String>,
    choice: &Choice,
) -> Outcome<(Editor, NewIds, Vec<String>)> {
    let mut pictures = Vec::new();
    for t in textures {
        let data = fs::read(t).map_err(|e| format!("{}: {e}", t.display()))?;
        let stem = t.file_stem().and_then(|n| n.to_str()).unwrap_or("texture");
        let picture = Picture::read_png(&data).map_err(|e| format!("{}: {e}", t.display()))?;
        pictures.push((stem.to_owned(), picture));
    }
    let how = Old {
        name: name.to_owned(),
        textures: pictures,
        keep_ids: choice.keep_ids,
        needed,
        ..Old::default()
    };
    let model = l2d_moc2::Model::read(moc)?;
    Ok(convert_moc(&model, &how)?)
}

/// What an old physics file moves, as pendulums. The old formula is another
/// one, so they swing alike and not the same.
fn pendulums(v: &Value, ids: &NewIds, notes: &mut Vec<String>) -> Vec<Value> {
    let mut names = HashSet::new();
    let mut out = Vec::new();
    for (i, hair) in v["physics_hair"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
    {
        let label = ["comment", "label"].iter().find_map(|k| hair[k].as_str());
        let mut name = label.map_or_else(|| format!("Physics {}", i + 1), str::to_owned);
        while !names.insert(name.clone()) {
            name.push('+');
        }
        let entry = |p: &Value| -> Option<(String, String, f64)> {
            // A file can name parameters that this model does not have.
            let id = ids.parameters.get(p["id"].as_str()?)?.clone();
            let kind = p["ptype"].as_str().unwrap_or("x").to_owned();
            Some((id, kind, p["scale"].as_f64().unwrap_or(1.0)))
        };
        let entries = |k: &str| hair[k].as_array().into_iter().flatten().filter_map(entry);
        let sources: Vec<_> = entries("src").collect();
        let inputs = sources.iter().map(|(id, kind, scale)| {
            // Weights of one kind add up to 100.
            let same = sources
                .iter()
                .filter(|(_, k, _)| (k == "angle") == (kind == "angle"));
            json!({
                "parameter": id, "type": kind, "reflect": *scale < 0.0,
                "weight": 100.0 / same.count() as f64,
            })
        });
        let outputs = entries("targets").map(|(id, kind, scale)| {
            if kind != "angle" {
                notes.push(format!("{name}: {id} follows the angle, not {kind}"));
            }
            json!({ "parameter": id, "vertex": 1, "type": "angle", "reflect": scale < 0.0 })
        });
        let (inputs, outputs): (Vec<Value>, Vec<Value>) = (inputs.collect(), outputs.collect());
        if inputs.is_empty() || outputs.is_empty() {
            notes.push(format!("the physics {name} moves nothing here"));
            continue;
        }
        // Lengths are in meters.
        let long = hair["setup"]["length"].as_f64().unwrap_or(0.0) > 0.25;
        out.push(json!({
            "do": "create_pendulum", "name": name, "inputs": inputs,
            "outputs": outputs, "preset": if long { "long hair" } else { "short hair" },
        }));
    }
    out
}

/// A file name that is not taken yet.
fn fresh(used: &mut HashSet<String>, stem: &str, end: &str) -> String {
    let more = (2..).map(|n| format!("{stem}_{n}{end}"));
    let mut all = std::iter::once(format!("{stem}{end}")).chain(more);
    let name = all.find(|n| !used.contains(n));
    let name = name.expect("there is always another number");
    used.insert(name.clone());
    name
}

/// Everything a `.model.json` names: into a project alone, or into a folder
/// with the project and the files players load.
fn folder(file: &Path, v: &Value, out: &Path, choice: &Choice) -> Outcome<Value> {
    let dir = file.parent().unwrap_or(Path::new(""));
    let mut notes = Vec::new();
    let textures = match &choice.textures {
        Some(t) => t.clone(),
        None => {
            let all = v["textures"].as_array().into_iter().flatten();
            all.filter_map(|t| Some(dir.join(t.as_str()?))).collect()
        }
    };

    // Hidden parts that a motion or the pose shows have to be there.
    let mut read = |what: &str, path: &Value| -> Option<Vec<u8>> {
        let path = path.as_str()?;
        match fs::read(dir.join(path)) {
            Ok(data) => Some(data),
            Err(e) => {
                notes.push(format!("{what} {path}: {e}"));
                None
            }
        }
    };
    let pose = read("pose", &v["pose"]);
    let physics = read("physics", &v["physics"]);
    let mut motions = Vec::new();
    for (group, all) in v["motions"].as_object().into_iter().flatten() {
        for m in all.as_array().into_iter().flatten() {
            if let Some(data) = read("motion", &m["file"]) {
                motions.push((group, m, data));
            }
        }
    }
    let mut expressions = Vec::new();
    for e in v["expressions"].as_array().into_iter().flatten() {
        if let Some(data) = read("expression", &e["file"]) {
            expressions.push((e, data));
        }
    }
    let mut needed: HashSet<String> = HashSet::new();
    if let Some(pose) = &pose {
        needed.extend(old::pose_parts(pose)?);
    }
    for (.., data) in &motions {
        needed.extend(old::shown_parts(data));
    }

    let moc = dir.join(v["model"].as_str().unwrap_or_default());
    let data = fs::read(&moc).map_err(|e| format!("{}: {e}", moc.display()))?;
    let name = name_of(file);
    let (mut e, new, more) = project(&data, name, &textures, needed, choice)?;
    notes.extend(more);
    let ids = |id: &str, part: bool| {
        let known: &HashMap<String, String> = if part { &new.parts } else { &new.parameters };
        known
            .get(id)
            .cloned()
            .unwrap_or_else(|| old::new_id(id, part))
    };

    if let Some(data) = &physics {
        let data = data.strip_prefix(b"\xef\xbb\xbf").unwrap_or(data);
        let all: Value = serde_json::from_slice(data).map_err(|e| format!("physics: {e}"))?;
        let mut script = pendulums(&all, &new, &mut notes);
        if !script.is_empty() {
            script.push(json!({ "do": "fit_physics" }));
            ops::run(&mut e, &script.into())?;
            notes.push(
                "the physics swings alike, not the same: Cubism 2 had another formula".into(),
            );
        }
    }

    if out.extension().is_some_and(|e| e == "cmo3") {
        fs::write(out, e.write())?;
        return Ok(json!({ "output": out, "notes": notes }));
    }

    fs::create_dir_all(out)?;
    let model = out.join(format!("{name}.cmo3"));
    fs::write(&model, e.write())?;
    let done = crate::export::run(&model, out, &["--name", name])?;
    let path = out.join(format!("{name}.model3.json"));
    let mut settings: Value = serde_json::from_slice(&fs::read(&path)?)?;
    let mut used = HashSet::new();
    let mut write = |sub: &str, stem: &str, end: &str, data: &[u8]| -> Outcome<String> {
        let stem = stem.replace(|c: char| c.is_control() || "/\\:*?\"<>|".contains(c), "_");
        let file = fresh(&mut used, &format!("{sub}/{stem}"), end);
        fs::create_dir_all(out.join(sub))?;
        fs::write(out.join(&file), data)?;
        Ok(file)
    };
    let files = &mut settings["FileReferences"];
    if let Some(pose) = &pose {
        let file = format!("{name}.pose3.json");
        fs::write(out.join(&file), format!("{:#}\n", old::pose3(pose, &ids)?))?;
        files["Pose"] = file.into();
    }
    let mut list = Vec::new();
    for (e, data) in &expressions {
        let value = old::expression3(data, &ids)?;
        let stem = name_of(Path::new(e["file"].as_str().unwrap_or_default())).to_owned();
        let file = write(
            "expressions",
            &stem,
            ".exp3.json",
            format!("{value:#}\n").as_bytes(),
        )?;
        list.push(json!({ "Name": e["name"].as_str().unwrap_or(&stem), "File": file }));
    }
    let (count, mut moved) = (list.len(), 0);
    if count > 0 {
        files["Expressions"] = list.into();
    }
    let mut groups: Map<String, Value> = Map::new();
    for (group, m, data) in &motions {
        let from = m["file"].as_str().unwrap_or_default();
        let value = match old::motion3_with(data, ALLOWED, &ids) {
            Ok(v) => v,
            Err(x) => {
                notes.push(format!("motion {from}: {x}"));
                continue;
            }
        };
        let text = format!("{value:#}\n");
        let file = write(
            "motions",
            name_of(Path::new(from)),
            ".motion3.json",
            text.as_bytes(),
        )?;
        let mut entry = json!({ "File": file });
        for (old, new) in [("fade_in", "FadeInTime"), ("fade_out", "FadeOutTime")] {
            if let Some(ms) = m[old].as_f64().filter(|v| *v >= 0.0) {
                entry[new] = (ms / 1000.0).into();
            }
        }
        if let Some(sound) = m["sound"].as_str() {
            let from = dir.join(sound);
            let end = from.extension().and_then(|e| e.to_str()).unwrap_or("");
            match fs::read(&from) {
                Ok(data) => {
                    let end = format!(".{end}");
                    entry["Sound"] = write("sounds", name_of(&from), &end, &data)?.into();
                }
                Err(x) => notes.push(format!("sound {sound}: {x}")),
            }
        }
        let list = groups.entry(group.as_str()).or_insert_with(|| json!([]));
        list.as_array_mut().expect("made as a list").push(entry);
        moved += 1;
    }
    if !groups.is_empty() {
        files["Motions"] = groups.into();
    }
    let mut areas = Vec::new();
    for a in v["hit_areas"].as_array().into_iter().flatten() {
        let id = a["id"].as_str().unwrap_or_default();
        match new.meshes.get(id) {
            Some(new) => areas.push(json!({ "Id": new, "Name": a["name"] })),
            None => notes.push(format!("the hit area {id} does not exist")),
        }
    }
    if !areas.is_empty() {
        settings["HitAreas"] = areas.into();
    }
    if v["layout"].is_object() {
        settings["Layout"] = v["layout"].clone();
    }
    fs::write(&path, format!("{settings:#}\n"))?;
    let more = done["notes"].as_array().cloned().unwrap_or_default();
    let notes: Vec<Value> = notes.into_iter().map(Value::from).chain(more).collect();
    Ok(json!({
        "model": path, "project": model, "motions": moved, "expressions": count,
        "notes": notes,
    }))
}
