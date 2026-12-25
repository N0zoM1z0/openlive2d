//! The folder of a runtime model: expressions, poses, motions, sounds, fade
//! times and hit areas in `model3.json` and the files next to it. Rules:
//! `docs/reverse-engineering/21-external-api-and-viewer-files.md`, part B.

use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

use l2d_moc3::{Moc3, Sec};
use l2d_project::motion::number;
use l2d_project::settings;
use serde_json::{Map, Value, json};

use crate::ops::{Args, Operation};
use crate::{Error, fail};

/// Keys of `FileReferences` in the order the reference writes them.
const FILES: [&str; 10] = [
    "Moc",
    "Textures",
    "Physics",
    "UserData",
    "Pose",
    "DisplayInfo",
    "MotionSync",
    "TrackCursorInfo",
    "Expressions",
    "Motions",
];

/// A runtime model that is being changed.
pub struct Folder {
    dir: PathBuf,
    /// The name of the settings file.
    file: String,
    settings: Value,
    /// Files to write, with paths from the folder.
    changed: BTreeMap<String, Vec<u8>>,
    parameters: Vec<(String, [f32; 3])>,
    parts: Vec<String>,
    /// Meshes that are hit areas, in the order of the reference.
    areas: Vec<String>,
}

fn read(path: &Path) -> Result<Vec<u8>, Error> {
    std::fs::read(path).map_err(|e| Error(format!("{}: {e}", path.display())))
}

fn parse(path: &Path) -> Result<Value, Error> {
    let data = read(path)?;
    let data = data.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&data);
    serde_json::from_slice(data).map_err(|e| Error(format!("{}: {e}", path.display())))
}

/// Seconds as the viewer stores them.
fn seconds(name: &str, v: f32) -> Result<Value, Error> {
    match (0.0..=10.0).contains(&v) {
        true => Ok(number(f64::from(v), 3)),
        false => fail(format!("{name} is from 0 to 10 seconds")),
    }
}

/// The way from one folder to a file, both absolute, or nothing when there
/// is none.
fn relative(from: &Path, to: &Path) -> Option<String> {
    let (a, b): (Vec<Component>, Vec<Component>) =
        (from.components().collect(), to.components().collect());
    let same = a.iter().zip(&b).take_while(|(a, b)| a == b).count();
    if same == 0 {
        return None;
    }
    let up = a[same..].iter().map(|_| "..".to_owned());
    let down = b[same..]
        .iter()
        .map(|c| c.as_os_str().to_string_lossy().into_owned());
    Some(up.chain(down).collect::<Vec<_>>().join("/"))
}

fn stem<'a>(path: &'a str, ending: &str) -> &'a str {
    let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
    name.strip_suffix(ending).unwrap_or(name)
}

impl Folder {
    pub fn open(model3: &Path) -> Result<Self, Error> {
        let path = std::path::absolute(model3).map_err(|e| Error(e.to_string()))?;
        let settings = parse(&path)?;
        if settings["Version"] != 3 {
            return fail(format!("{} is no model3.json of version 3", path.display()));
        }
        let dir = path.parent().unwrap_or(Path::new("/")).to_owned();
        let moc = settings["FileReferences"]["Moc"].as_str();
        let moc = moc.ok_or_else(|| Error("the model has no moc3".into()))?;
        let moc = Moc3::read(&read(&dir.join(moc))?).map_err(|e| Error(format!("{moc}: {e}")))?;
        let ranges = moc
            .f32(Sec::ParameterMin)
            .iter()
            .zip(moc.f32(Sec::ParameterMax));
        let ranges = ranges.zip(moc.f32(Sec::ParameterDefault));
        let ranges = ranges.map(|((a, b), c)| [*a, *b, *c]);
        let parameters = moc
            .ids(Sec::ParameterId)
            .iter()
            .cloned()
            .zip(ranges)
            .collect();
        Ok(Folder {
            file: path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
            parts: moc.ids(Sec::PartId).to_vec(),
            areas: areas(&moc),
            changed: BTreeMap::new(),
            parameters,
            settings,
            dir,
        })
    }

    /// Write the files that have changed, the settings last. `name` is another
    /// name for the settings.
    pub fn write(&self, name: Option<&str>) -> Result<Vec<PathBuf>, Error> {
        let mut out = Vec::new();
        let settings = settings::text(&self.settings).into_bytes();
        let own = (name.unwrap_or(&self.file).to_owned(), settings);
        for (file, data) in self.changed.iter().chain([(&own.0, &own.1)]) {
            let path = self.dir.join(file);
            let bad = |e: std::io::Error| Error(format!("{}: {e}", path.display()));
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir).map_err(bad)?;
            }
            // First a new file, so that a full disk does not cost the old one.
            let part = path.with_extension("part");
            std::fs::write(&part, data).map_err(bad)?;
            std::fs::rename(&part, &path).map_err(bad)?;
            out.push(path);
        }
        Ok(out)
    }

    fn references(&mut self) -> &mut Map<String, Value> {
        let root = self.settings.as_object_mut().expect("checked when opened");
        let files = root.entry("FileReferences").or_insert_with(|| json!({}));
        if !files.is_object() {
            *files = json!({});
        }
        files.as_object_mut().expect("made just now")
    }

    /// Set or remove an entry; the known ones stay in the usual order.
    fn refer(&mut self, key: &str, value: Option<Value>) {
        let files = self.references();
        let Some(value) = value else {
            files.shift_remove(key);
            return;
        };
        if let Some(old) = files.get_mut(key) {
            *old = value;
            return;
        }
        let rank = |k: &str| FILES.iter().position(|f| *f == k);
        let mut new = Some(value);
        for (k, v) in std::mem::take(files) {
            if rank(&k) > rank(key)
                && let Some(new) = new.take()
            {
                files.insert(key.to_owned(), new);
            }
            files.insert(k, v);
        }
        if let Some(new) = new {
            files.insert(key.to_owned(), new);
        }
    }

    fn list(&self, key: &str) -> Vec<Value> {
        let list = self.settings["FileReferences"][key].as_array();
        list.cloned().unwrap_or_default()
    }

    /// The content of a file as it will be.
    fn content(&self, file: &str) -> Result<Value, Error> {
        match self.changed.get(file) {
            Some(data) => serde_json::from_slice(data).map_err(|e| Error(format!("{file}: {e}"))),
            None => parse(&self.dir.join(file)),
        }
    }

    fn put(&mut self, file: &str, value: &Value) {
        self.changed
            .insert(file.to_owned(), settings::text(value).into_bytes());
    }

    fn range(&self, id: &str) -> Result<[f32; 3], Error> {
        let found = self.parameters.iter().find(|(p, _)| p == id);
        found
            .map(|(_, r)| *r)
            .ok_or_else(|| Error(format!("the model has no parameter {id}")))
    }

    /// A file from anywhere: files outside of the folder are copied into it.
    fn take(&mut self, path: &str, into: &str) -> Result<String, Error> {
        let inside = self.dir.join(path);
        let outside = std::path::absolute(path).map_err(|e| Error(e.to_string()))?;
        let found = [inside, outside].into_iter().find(|p| p.is_file());
        let path = found.ok_or_else(|| Error(format!("there is no file {path}")))?;
        let way = relative(&self.dir, &path).filter(|w| !w.starts_with("../"));
        if let Some(way) = way {
            return Ok(way);
        }
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let name = match into {
            "" => name.into_owned(),
            _ => format!("{into}/{name}"),
        };
        let data = read(&path)?;
        let there = self.dir.join(&name);
        if there.exists() && read(&there)? != data {
            return fail(format!("{name} is there already, and it is another file"));
        }
        self.changed.insert(name.clone(), data);
        Ok(name)
    }

    /// Bring a motion of Cubism 2 into the present format.
    fn old_motion(&mut self, path: &str) -> Result<String, Error> {
        let name = Path::new(path).file_stem().unwrap_or_default();
        let name = format!("motions/{}.motion3.json", name.to_string_lossy());
        let inside = self.dir.join(path);
        let data = read(if inside.is_file() {
            &inside
        } else {
            Path::new(path)
        })?;
        let value = l2d_play::old::motion3(&data, 0.001);
        let value = value.map_err(|e| Error(format!("{path}: {e}")))?;
        if self.dir.join(&name).exists() || self.changed.contains_key(&name) {
            return fail(format!("{name} is there already"));
        }
        self.changed
            .insert(name.clone(), format!("{value:#}\n").into_bytes());
        Ok(name)
    }

    // --- Expressions ---------------------------------------------------------------------

    fn expression(&self, name: &str) -> Option<usize> {
        let list = self.list("Expressions");
        list.iter().position(|e| e["Name"] == name)
    }

    /// Make or change an expression. Values are what a parameter shall reach
    /// from its default; `None` takes it out.
    pub fn set_expression(
        &mut self,
        name: &str,
        parameters: &[(String, Option<f32>)],
        blend: Option<&str>,
        fades: [Option<Option<f32>>; 2],
    ) -> Result<String, Error> {
        if name.trim().is_empty() || name.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|']) {
            return fail(format!("{name:?} cannot be the name of an expression"));
        }
        let mut list = self.list("Expressions");
        let (file, mut value) = match self.expression(name) {
            Some(i) => {
                let file = list[i]["File"].as_str().unwrap_or_default().to_owned();
                let value = self.content(&file)?;
                (file, value)
            }
            None => {
                let file = format!("expressions/{name}.exp3.json");
                if self.dir.join(&file).exists() {
                    return fail(format!("{file} exists; add it instead"));
                }
                list.push(json!({ "Name": name, "File": file }));
                self.refer("Expressions", Some(list.into()));
                (
                    file,
                    json!({ "Version": 3, "Type": "Live2D Expression", "Parameters": [] }),
                )
            }
        };
        let mut entries = value["Parameters"].as_array().cloned().unwrap_or_default();
        for (id, target) in parameters {
            let place = entries.iter().position(|p| p["Id"] == id.as_str());
            let Some(target) = target else {
                if let Some(i) = place {
                    entries.remove(i);
                }
                continue;
            };
            let [min, max, default] = self.range(id)?;
            if !(min..=max).contains(target) {
                return fail(format!("{id} runs from {min} to {max}"));
            }
            let old = place.and_then(|i| entries[i]["Blend"].as_str().map(str::to_owned));
            let blend = blend.map(str::to_owned).or(old).unwrap_or("Add".into());
            let v = match &*blend {
                "Add" => target - default,
                "Multiply" if default == 0.0 => {
                    return fail(format!(
                        "{id} is 0 by default, and players multiply that; use Add"
                    ));
                }
                "Multiply" => target / default,
                "Overwrite" => *target,
                other => return fail(format!("blend is Add, Multiply or Overwrite, not {other}")),
            };
            let entry = json!({ "Id": id, "Value": number(f64::from(v), 3), "Blend": blend });
            match place {
                Some(i) => entries[i] = entry,
                None => entries.push(entry),
            }
        }
        value["Parameters"] = entries.into();
        self.set_fades(&mut value, fades)?;
        self.put(&file, &value);
        Ok(file)
    }

    /// `Some(None)` takes a time away.
    fn set_fades(&self, value: &mut Value, fades: [Option<Option<f32>>; 2]) -> Result<(), Error> {
        let Some(object) = value.as_object_mut() else {
            return fail("the file is no JSON object");
        };
        for (key, fade) in ["FadeInTime", "FadeOutTime"].into_iter().zip(fades) {
            match fade {
                None => {}
                Some(None) => {
                    object.shift_remove(key);
                }
                Some(Some(v)) => {
                    let v = seconds(key, v)?;
                    if !object.contains_key(key) && object.contains_key("Parameters") {
                        // In front of the parameters, like the viewer.
                        let parameters = object.shift_remove("Parameters");
                        object.insert(key.into(), v);
                        object.insert("Parameters".into(), parameters.unwrap_or_default());
                    } else {
                        object.insert(key.into(), v);
                    }
                }
            }
        }
        Ok(())
    }

    /// The first values of a motion as an expression.
    pub fn expression_from_motion(
        &mut self,
        motion: &str,
        name: Option<&str>,
    ) -> Result<String, Error> {
        let path = [self.dir.join(motion), PathBuf::from(motion)];
        let path = path.into_iter().find(|p| p.is_file());
        let path = path.ok_or_else(|| Error(format!("there is no file {motion}")))?;
        let value = parse(&path)?;
        let name = name.unwrap_or(stem(motion, ".motion3.json")).to_owned();
        if self.expression(&name).is_some() {
            return fail(format!("there is an expression {name} already"));
        }
        let mut targets = Vec::new();
        for c in value["Curves"].as_array().into_iter().flatten() {
            let first = c["Segments"][1].as_f64();
            if let (Some("Parameter"), Some(id), Some(v)) =
                (c["Target"].as_str(), c["Id"].as_str(), first)
                && let Ok([min, max, _]) = self.range(id)
            {
                targets.push((id.to_owned(), Some((v as f32).max(min).min(max))));
            }
        }
        self.set_expression(&name, &targets, None, [None, None])?;
        Ok(name)
    }

    pub fn delete_expression(&mut self, name: &str) -> Result<(), Error> {
        let i = self.expression(name);
        let i = i.ok_or_else(|| Error(format!("there is no expression {name}")))?;
        let mut list = self.list("Expressions");
        let gone = list.remove(i);
        if let Some(file) = gone["File"].as_str() {
            self.changed.remove(file);
        }
        self.refer("Expressions", (!list.is_empty()).then(|| list.into()));
        Ok(())
    }

    // --- Motions ---------------------------------------------------------------------------

    fn motions(&self) -> Map<String, Value> {
        let all = self.settings["FileReferences"]["Motions"].as_object();
        all.cloned().unwrap_or_default()
    }

    fn set_motions(&mut self, all: Map<String, Value>) {
        self.refer("Motions", (!all.is_empty()).then(|| all.into()));
    }

    fn motion(&self, group: &str, index: usize) -> Result<Value, Error> {
        let all = self.motions();
        let list = all.get(group).and_then(Value::as_array);
        let found = list.and_then(|l| l.get(index)).cloned();
        found.ok_or_else(|| Error(format!("there is no motion {group}/{index}")))
    }

    pub fn add_motion(
        &mut self,
        file: &str,
        group: &str,
        how: &MotionChange,
    ) -> Result<usize, Error> {
        let file = if file.to_lowercase().ends_with(".mtn") {
            self.old_motion(file)?
        } else if file.ends_with(".motion3.json") {
            self.take(file, "motions")?
        } else {
            return fail(format!("{file} is no .motion3.json"));
        };
        let mut entry = json!({ "File": file });
        self.fill_motion(&mut entry, how)?;
        let mut all = self.motions();
        let list = all.entry(group).or_insert_with(|| json!([]));
        let list = list.as_array_mut();
        let list = list.ok_or_else(|| Error(format!("{group} is no group of motions")))?;
        list.push(entry);
        let place = list.len() - 1;
        self.set_motions(all);
        Ok(place)
    }

    fn fill_motion(&mut self, entry: &mut Value, how: &MotionChange) -> Result<(), Error> {
        for (key, v) in [("Sound", &how.sound), ("MotionSync", &how.sync)] {
            let v = match v {
                None => continue,
                Some(v) if v.is_empty() => {
                    entry.as_object_mut().map(|e| e.shift_remove(key));
                    continue;
                }
                Some(v) if key == "Sound" => self.take(v, "sounds")?,
                Some(v) => v.clone(),
            };
            entry[key] = v.into();
        }
        self.set_fades(entry, how.fades)
    }

    pub fn change_motion(
        &mut self,
        group: &str,
        index: usize,
        how: &MotionChange,
    ) -> Result<(), Error> {
        let mut entry = self.motion(group, index)?;
        self.fill_motion(&mut entry, how)?;
        let mut all = self.motions();
        match how.group.as_deref().filter(|g| *g != group) {
            None => all[group][index] = entry,
            Some(other) => {
                all[group].as_array_mut().map(|l| l.remove(index));
                if all[group].as_array().is_some_and(Vec::is_empty) {
                    all.shift_remove(group);
                }
                let list = all.entry(other).or_insert_with(|| json!([]));
                if let Some(l) = list.as_array_mut() {
                    l.push(entry);
                }
            }
        }
        self.set_motions(all);
        Ok(())
    }

    pub fn delete_motion(&mut self, group: &str, index: usize) -> Result<(), Error> {
        self.motion(group, index)?;
        let mut all = self.motions();
        all[group].as_array_mut().map(|l| l.remove(index));
        if all[group].as_array().is_some_and(Vec::is_empty) {
            all.shift_remove(group);
        }
        self.set_motions(all);
        Ok(())
    }

    /// Another name for a group; one that exists takes the motions in.
    pub fn rename_motion_group(&mut self, group: &str, name: &str) -> Result<(), Error> {
        let old = self.motions();
        let own = old.get(group).and_then(Value::as_array).cloned();
        let own = own.ok_or_else(|| Error(format!("there is no group {group:?}")))?;
        if group == name {
            return Ok(());
        }
        let joined = old.contains_key(name);
        let mut all = Map::new();
        for (k, mut v) in old {
            if k == name {
                if let Some(l) = v.as_array_mut() {
                    l.extend(own.clone());
                }
                all.insert(k, v);
            } else if k != group {
                all.insert(k, v);
            } else if !joined {
                all.insert(name.to_owned(), own.clone().into());
            }
        }
        self.set_motions(all);
        Ok(())
    }

    /// Fade times of all motions or expressions at once. `only` picks those
    /// with a value, or those without one. Answers how many have changed.
    pub fn set_all_fades(
        &mut self,
        expressions: bool,
        fades: [Option<Option<f32>>; 2],
        only: Option<Option<f32>>,
    ) -> Result<usize, Error> {
        let mut count = 0;
        let mut change = |me: &Self, v: &mut Value| -> Result<bool, Error> {
            let mut some = [None, None];
            for (i, key) in ["FadeInTime", "FadeOutTime"].into_iter().enumerate() {
                let now = v[key].as_f64().map(|v| v as f32);
                if only.is_none_or(|o| o == now) {
                    some[i] = fades[i];
                }
            }
            let before = v.clone();
            me.set_fades(v, some)?;
            let changed = *v != before;
            count += usize::from(changed);
            Ok(changed)
        };
        if expressions {
            for e in self.list("Expressions") {
                let file = e["File"].as_str().unwrap_or_default().to_owned();
                let mut value = self.content(&file)?;
                if change(self, &mut value)? {
                    self.put(&file, &value);
                }
            }
        } else {
            let mut all = self.motions();
            for list in all.values_mut().filter_map(Value::as_array_mut) {
                for m in list {
                    change(self, m)?;
                }
            }
            self.set_motions(all);
        }
        Ok(count)
    }

    // --- Pose, hit areas, whole files ------------------------------------------------------

    /// Groups of parts of which one is shown at a time, the first one at the
    /// beginning. Links are parts that follow another one.
    pub fn set_pose(
        &mut self,
        groups: &[Vec<String>],
        links: &BTreeMap<String, Vec<String>>,
        fade: Option<f32>,
    ) -> Result<String, Error> {
        let named = groups.iter().flatten().chain(links.values().flatten());
        for id in named.clone() {
            if !self.parts.contains(id) {
                return fail(format!("the model has no part {id}"));
            }
        }
        let members: Vec<&String> = groups.iter().flatten().collect();
        if let Some(id) = (0..members.len()).find(|i| members[..*i].contains(&members[*i])) {
            return fail(format!("{} is in two groups", members[id]));
        }
        if let Some(id) = links.keys().find(|k| !members.contains(k)) {
            return fail(format!("{id} has links but is in no group"));
        }
        let one =
            |id: &String| json!({ "Id": id, "Link": links.get(id).cloned().unwrap_or_default() });
        let groups: Vec<Vec<Value>> = groups.iter().map(|g| g.iter().map(one).collect()).collect();
        let mut value = json!({ "Version": 3, "Type": "Live2D Pose" });
        if let Some(v) = fade {
            value["FadeInTime"] = seconds("the fade time", v)?;
        }
        value["Groups"] = json!(groups);
        let old = self.settings["FileReferences"]["Pose"]
            .as_str()
            .map(str::to_owned);
        let file =
            old.unwrap_or_else(|| format!("{}.pose3.json", stem(&self.file, ".model3.json")));
        self.put(&file, &value);
        self.refer("Pose", Some(file.clone().into()));
        Ok(file)
    }

    pub fn delete_pose(&mut self) {
        self.refer("Pose", None);
    }

    /// Hit areas are the meshes whose ids start with `HitArea`; only their
    /// names are free.
    pub fn set_hit_areas(&mut self, names: &BTreeMap<String, String>) -> Result<Value, Error> {
        if let Some(id) = names.keys().find(|k| !self.areas.contains(k)) {
            return fail(format!(
                "{id} is no hit area; the ids of their meshes start with HitArea, and there are {:?}",
                self.areas
            ));
        }
        let old = self.settings["HitAreas"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        let name = |id: &String| {
            let old = old.iter().find(|a| a["Id"] == id.as_str());
            let old = old.and_then(|a| a["Name"].as_str().map(str::to_owned));
            names.get(id).cloned().or(old).unwrap_or_default()
        };
        let all = self.areas.iter();
        let all: Value = all
            .map(|id| json!({ "Id": id, "Name": name(id) }))
            .collect();
        self.settings["HitAreas"] = all.clone();
        Ok(all)
    }

    /// Take files in by their endings.
    pub fn add_files(&mut self, files: &[String], group: &str) -> Result<Vec<Value>, Error> {
        let mut out = Vec::new();
        for f in files {
            let known = |ending: &str| f.to_lowercase().ends_with(ending);
            if known(".motion3.json") || known(".mtn") {
                let i = self.add_motion(f, group, &MotionChange::default())?;
                out.push(json!({ "file": f, "motion": format!("{group}/{i}") }));
            } else if known(".exp3.json") {
                let file = self.take(f, "expressions")?;
                let name = stem(&file, ".exp3.json").to_owned();
                let mut list = self.list("Expressions");
                if list
                    .iter()
                    .any(|e| e["Name"] == name.as_str() || e["File"] == file.as_str())
                {
                    return fail(format!("there is an expression {name} already"));
                }
                list.push(json!({ "Name": name, "File": file }));
                self.refer("Expressions", Some(list.into()));
                out.push(json!({ "file": f, "expression": name }));
            } else {
                let kinds = [
                    (".pose3.json", "Pose"),
                    (".userdata3.json", "UserData"),
                    (".physics3.json", "Physics"),
                    (".cdi3.json", "DisplayInfo"),
                    (".motionsync3.json", "MotionSync"),
                ];
                let Some((_, key)) = kinds.into_iter().find(|(e, _)| known(e)) else {
                    return fail(format!("{f}: nothing is known about such files"));
                };
                let file = self.take(f, "")?;
                self.refer(key, Some(file.into()));
                out.push(json!({ "file": f, "as": key }));
            }
        }
        Ok(out)
    }

    /// Take the moc3, the textures and all that a new export of the project
    /// has; expressions, motions, the pose and names stay.
    pub fn update_from(&mut self, model3: &str) -> Result<(), Error> {
        let new = Folder::open(Path::new(model3))?;
        for key in ["Moc", "Physics", "UserData", "DisplayInfo", "MotionSync"] {
            let file = new.settings["FileReferences"][key].as_str();
            let file = file.map(|f| self.adopt(&new.dir, f)).transpose()?;
            self.refer(key, file.map(Value::from));
        }
        let textures = new.list("Textures");
        let textures = textures.iter().filter_map(Value::as_str);
        let textures = textures.map(|t| self.adopt(&new.dir, t));
        let textures = textures.collect::<Result<Vec<_>, _>>()?;
        self.refer("Textures", Some(textures.into()));
        let groups = new.settings.get("Groups").cloned();
        if let Some(root) = self.settings.as_object_mut() {
            match groups {
                Some(g) => {
                    root.insert("Groups".into(), g);
                }
                None => {
                    root.shift_remove("Groups");
                }
            }
        }
        (self.parameters, self.parts, self.areas) = (new.parameters, new.parts, new.areas);
        self.set_hit_areas(&BTreeMap::new())?;
        Ok(())
    }

    fn adopt(&mut self, dir: &Path, file: &str) -> Result<String, Error> {
        if *dir != self.dir {
            self.changed.insert(file.to_owned(), read(&dir.join(file))?);
        }
        Ok(file.to_owned())
    }
}

/// Hit areas in the order of the tree of parts: child parts first, then the
/// meshes of a part.
fn areas(moc: &Moc3) -> Vec<String> {
    let (parts, meshes) = (moc.i32(Sec::PartParent), moc.i32(Sec::MeshPart));
    let ids = moc.ids(Sec::MeshId);
    let mut out = Vec::new();
    fn visit(at: i32, parts: &[i32], meshes: &[i32], ids: &[String], out: &mut Vec<String>) {
        for (i, _) in parts.iter().enumerate().filter(|(_, p)| **p == at) {
            visit(i as i32, parts, meshes, ids, out);
        }
        let own = ids.iter().zip(meshes).filter(|(_, p)| **p == at);
        out.extend(
            own.map(|(id, _)| id.clone())
                .filter(|id| id.starts_with("HitArea")),
        );
    }
    visit(-1, parts, meshes, ids, &mut out);
    out
}

/// What to change of a motion's entry.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MotionChange {
    pub group: Option<String>,
    /// A sound file; an empty text takes it away.
    pub sound: Option<String>,
    /// The name of a setting for motion sync.
    pub sync: Option<String>,
    /// Fade in and out in seconds; `Some(None)` leaves them to the motion.
    pub fades: [Option<Option<f32>>; 2],
}

// --- Operations ---------------------------------------------------------------------------

type Row = (&'static str, &'static str, &'static str);
const FADE_IN: Row = ("fade_in", "number?", "Seconds; null takes the time away");
const FADE_OUT: Row = ("fade_out", "number?", "Seconds; null takes the time away");
const GROUP: Row = (
    "group",
    "string",
    "Group of the motion, such as Idle or TapBody",
);
const INDEX: Row = ("index", "integer", "Its number in the group, from 0");
const SOUND: Row = (
    "sound",
    "string?",
    "A sound file that plays along; \"\" for none",
);
const SYNC: Row = (
    "motion_sync",
    "string?",
    "Name of a motion sync setting; \"\" for none",
);

fn fades(a: &Args) -> Result<[Option<Option<f32>>; 2], Error> {
    let one = |name: &str| match a.0.get(name) {
        Some(Value::Null) => Ok(Some(None)),
        _ => a.number(name).map(|v| v.map(Some)),
    };
    Ok([one("fade_in")?, one("fade_out")?])
}

fn motion_change(a: &Args) -> Result<MotionChange, Error> {
    Ok(MotionChange {
        group: a.maybe("to_group")?.map(str::to_owned),
        sound: a.maybe("sound")?.map(str::to_owned),
        sync: a.maybe("motion_sync")?.map(str::to_owned),
        fades: fades(a)?,
    })
}

fn index(a: &Args) -> Result<usize, Error> {
    let i = a.integer("index")?.unwrap_or(0);
    usize::try_from(i).map_err(|_| Error("numbers of motions begin at 0".into()))
}

pub const OPERATIONS: &[Operation<Folder>] = &[
    Operation {
        name: "set_expression",
        about: "Make an expression or change one. Answers its file.",
        arguments: &[
            ("name", "string", ""),
            (
                "parameters",
                "object?",
                "What parameters shall reach, like {\"ParamMouthForm\": 1}; null takes one out",
            ),
            (
                "blend",
                "string?",
                "Add (default), Multiply or Overwrite: how it joins what a motion does",
            ),
            FADE_IN,
            FADE_OUT,
        ],
        run: |f, a| {
            let mut parameters = Vec::new();
            match a.0.get("parameters") {
                None | Some(Value::Null) => {}
                Some(Value::Object(all)) => {
                    for (id, v) in all {
                        let v = match v {
                            Value::Null => None,
                            v => {
                                let v = v
                                    .as_f64()
                                    .ok_or_else(|| Error(format!("{id} needs a number")))?;
                                Some(v as f32)
                            }
                        };
                        parameters.push((id.clone(), v));
                    }
                }
                Some(_) => return fail("parameters is an object with a number per parameter"),
            }
            let file =
                f.set_expression(a.text("name")?, &parameters, a.maybe("blend")?, fades(a)?)?;
            Ok(json!({ "file": file }))
        },
    },
    Operation {
        name: "expression_from_motion",
        about: "An expression from the first values of a motion. Answers its name.",
        arguments: &[
            ("motion", "string", "Path of a .motion3.json"),
            ("name", "string?", "Default: the name of the file"),
        ],
        run: |f, a| {
            let name = f.expression_from_motion(a.text("motion")?, a.maybe("name")?)?;
            Ok(json!({ "name": name }))
        },
    },
    Operation {
        name: "delete_expression",
        about: "Take an expression off the list; its file stays.",
        arguments: &[("name", "string", "")],
        run: |f, a| f.delete_expression(a.text("name")?).map(|()| json!({})),
    },
    Operation {
        name: "add_motion",
        about: "Put a motion file on the list. Files from elsewhere are copied to motions/. Answers \
                its number in the group.",
        arguments: &[
            ("file", "string", "Path of a .motion3.json"),
            (
                "group",
                "string?",
                "Such as Idle, which players play by themselves (default \"\")",
            ),
            SOUND,
            SYNC,
            FADE_IN,
            FADE_OUT,
        ],
        run: |f, a| {
            let group = a.maybe("group")?.unwrap_or_default();
            let i = f.add_motion(a.text("file")?, group, &motion_change(a)?)?;
            Ok(json!({ "group": group, "index": i }))
        },
    },
    Operation {
        name: "change_motion",
        about: "Change how a motion is played, or move it to the end of another group.",
        arguments: &[
            GROUP,
            INDEX,
            ("to_group", "string?", "Another group"),
            SOUND,
            SYNC,
            FADE_IN,
            FADE_OUT,
        ],
        run: |f, a| {
            f.change_motion(a.text("group")?, index(a)?, &motion_change(a)?)?;
            Ok(json!({}))
        },
    },
    Operation {
        name: "delete_motion",
        about: "Take a motion off the list; its file stays.",
        arguments: &[GROUP, INDEX],
        run: |f, a| {
            f.delete_motion(a.text("group")?, index(a)?)
                .map(|()| json!({}))
        },
    },
    Operation {
        name: "rename_group",
        about: "Another name for a group of motions; one that exists takes them in.",
        arguments: &[GROUP, ("name", "string", "The new name")],
        run: |f, a| {
            f.rename_motion_group(a.text("group")?, a.text("name")?)?;
            Ok(json!({}))
        },
    },
    Operation {
        name: "set_fades",
        about: "Fade times of all motions or all expressions. Answers how many have changed.",
        arguments: &[
            ("of", "string", "motions or expressions"),
            FADE_IN,
            FADE_OUT,
            (
                "only",
                "number?",
                "Only times that are this now; null for those without one",
            ),
        ],
        run: |f, a| {
            let expressions = match a.text("of")? {
                "motions" => false,
                "expressions" => true,
                other => return fail(format!("of is motions or expressions, not {other}")),
            };
            let only = match a.0.get("only") {
                None => None,
                Some(Value::Null) => Some(None),
                _ => a.number("only")?.map(Some),
            };
            let count = f.set_all_fades(expressions, fades(a)?, only)?;
            Ok(json!({ "changed": count }))
        },
    },
    Operation {
        name: "set_pose",
        about: "Parts that take turns: of each group only one is shown, the first one at the start.",
        arguments: &[
            ("groups", "lists", "[[\"PartArmA\", \"PartArmB\"], ...]"),
            (
                "links",
                "object?",
                "Parts that follow another one: {\"PartArmA\": [\"PartSleeveA\"]}",
            ),
            (
                "fade",
                "number?",
                "Seconds from one part to the other (default 0.5)",
            ),
        ],
        run: |f, a| {
            let bad = || Error("groups is a list of lists of parts".into());
            let list = |v: &Value| -> Option<Vec<String>> {
                v.as_array()?
                    .iter()
                    .map(|v| v.as_str().map(str::to_owned))
                    .collect()
            };
            let groups =
                a.0.get("groups")
                    .and_then(Value::as_array)
                    .ok_or_else(bad)?;
            let groups: Option<Vec<_>> = groups.iter().map(list).collect();
            let mut links = BTreeMap::new();
            if let Some(all) = a.0.get("links").and_then(Value::as_object) {
                for (id, v) in all {
                    let v = list(v).ok_or_else(|| Error("links has lists of parts".into()))?;
                    links.insert(id.clone(), v);
                }
            }
            let file = f.set_pose(&groups.ok_or_else(bad)?, &links, a.number("fade")?)?;
            Ok(json!({ "file": file }))
        },
    },
    Operation {
        name: "delete_pose",
        about: "Take the pose out of the settings; its file stays.",
        arguments: &[],
        run: |f, _| {
            f.delete_pose();
            Ok(json!({}))
        },
    },
    Operation {
        name: "set_hit_areas",
        about: "List the hit areas of the model, which are its meshes with ids like HitArea2, and \
                name them. Answers the list.",
        arguments: &[(
            "names",
            "object?",
            "{\"HitArea\": \"Head\"}; others keep theirs",
        )],
        run: |f, a| {
            let mut names = BTreeMap::new();
            if let Some(all) = a.0.get("names").and_then(Value::as_object) {
                for (id, v) in all {
                    let v = v
                        .as_str()
                        .ok_or_else(|| Error(format!("the name of {id} is no text")))?;
                    names.insert(id.clone(), v.to_owned());
                }
            }
            f.set_hit_areas(&names)
        },
    },
    Operation {
        name: "add_files",
        about: "Take files in by their endings: motion3, exp3, pose3, userdata3, physics3, cdi3, \
                motionsync3, and mtn of Cubism 2.",
        arguments: &[
            ("files", "strings", "Paths"),
            ("group", "string?", "For motions (default \"\")"),
        ],
        run: |f, a| {
            let files = a.texts("files")?.unwrap_or_default();
            let done = f.add_files(&files, a.maybe("group")?.unwrap_or_default())?;
            Ok(done.into())
        },
    },
    Operation {
        name: "update_from",
        about: "Take the model, textures, physics and names of a new export; expressions, motions \
                and the pose stay.",
        arguments: &[(
            "model",
            "string",
            "Path of the .model3.json of the new export",
        )],
        run: |f, a| f.update_from(a.text("model")?).map(|()| json!({})),
    },
    Operation {
        name: "show",
        about: "The settings as they are now.",
        arguments: &[],
        run: |f, _| Ok(f.settings.clone()),
    },
];

/// Run a script. Nothing is written yet.
pub fn run(folder: &mut Folder, script: &Value) -> Result<Vec<Value>, Error> {
    crate::ops::run_all(folder, OPERATIONS, script)
}
