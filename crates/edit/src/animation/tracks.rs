//! Tracks: their settings, models that change, and motions from files.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use l2d_play::old;
use l2d_project::animation::{Curve, Handle, Key};
use l2d_xml::Node;
use serde_json::Value;

use super::create::{Model, milliseconds};
use super::curves::{Change, Data};
use super::sequence::{Sequence, fit};
use super::{Animator, Chosen, SceneChange};
use crate::{Error, fail};

/// What can be set on a track; the rest stays.
#[derive(Debug, Clone, Default)]
pub struct TrackChange {
    pub name: Option<String>,
    pub visible: Option<bool>,
    pub mute: Option<bool>,
    pub locked: Option<bool>,
    /// Only tracks with this are shown, as soon as one has it.
    pub solo: Option<bool>,
    /// First frame and number of frames; keys stay where they are.
    pub start: Option<i32>,
    pub frames: Option<i32>,
    /// The group to put it in, an empty name for none.
    pub group: Option<String>,
    /// Place in its group; 0 is drawn on top of the others.
    pub index: Option<usize>,
}

/// What a motion brought.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Read {
    pub curves: usize,
    /// Curves that the model does not have.
    pub unknown: Vec<String>,
    pub notes: Vec<String>,
}

impl Animator {
    pub(super) fn is_sound(&self, track: Node) -> bool {
        &*self.e.o[track].tag == "CMvTrack_JavaSoundTrack_Source"
    }

    pub(super) fn is_group(&self, track: Node) -> bool {
        &*self.e.o[track].tag == "CMvTrack_Group_Source"
    }

    /// The group of a track in its scene.
    fn group_of(&self, scene: Node, track: Node) -> Result<Node, Error> {
        let guid = self.e.guid(track, "guid");
        let mut all = self.tracks(scene);
        all.push(self.e.need(scene, "rootTrack")?);
        let holds = |t: &Node| {
            let mut c = self.e.items(*t, "_childTrackGuids").into_iter();
            c.any(|c| self.e.uuid(c) == guid)
        };
        let mut all = all.into_iter();
        all.find(holds)
            .ok_or_else(|| Error("a track that is in no group".into()))
    }

    /// Tracks inside of a group, at any depth, with the group itself.
    fn with_children(&self, scene: Node, track: Node) -> Vec<Node> {
        let all = self.tracks(scene);
        let mut found = vec![track];
        let mut at = 0;
        while at < found.len() {
            let children = self.e.items(found[at], "_childTrackGuids");
            let uuids: Vec<&str> = children.iter().map(|c| self.e.uuid(*c)).collect();
            let inside = all
                .iter()
                .filter(|t| uuids.contains(&self.e.guid(**t, "guid")));
            let inside: Vec<Node> = inside.filter(|t| !found.contains(t)).copied().collect();
            found.extend(inside);
            at += 1;
        }
        found
    }

    pub fn change_track(&mut self, scene: Node, track: Node, c: &TrackChange) -> Result<(), Error> {
        if let Some(name) = &c.name {
            let others = self.tracks(scene).into_iter().filter(|t| *t != track);
            if others
                .map(|t| self.e.text(t, "name"))
                .any(|n| n == Some(name))
            {
                return fail(format!("there is a track {name} already"));
            }
            self.e.set_text(track, "name", "s", name);
            self.e.set_flag(track, "isUserRenamed", true);
        }
        let flags = [
            ("visible", c.visible),
            ("mute", c.mute),
            ("editable", c.locked.map(|v| !v)),
            ("soloSwitch", c.solo),
        ];
        for (field, value) in flags {
            if let Some(v) = value {
                self.e.set_flag(track, field, v);
            }
        }
        if let Some(v) = c.start {
            self.e.set_i32(track, "start", v);
        }
        if let Some(v) = c.frames {
            if v < 1 {
                return fail("a track has at least one frame");
            }
            self.e.set_i32(track, "duration", v);
        }
        if c.group.is_none() && c.index.is_none() {
            return Ok(());
        }
        let old = self.group_of(scene, track)?;
        let new = match c.group.as_deref() {
            None => old,
            Some("") => self.e.need(scene, "rootTrack")?,
            Some(name) => self.track(scene, Some(name))?,
        };
        if !self.is_group(new) {
            return fail("only a group can hold other tracks");
        }
        if self.with_children(scene, track).contains(&new) {
            return fail("a group cannot be inside of itself");
        }
        let guid = self.e.guid(track, "guid").to_owned();
        self.e
            .retain(old, "_childTrackGuids", |e, c| e.uuid(c) != guid);
        self.put_into(track, new, c.index.unwrap_or(0))
    }

    /// Move a track in time, with everything in it.
    pub fn move_track(&mut self, scene: Node, track: Node, by: i32) -> Result<(), Error> {
        for t in self.with_children(scene, track) {
            let start: i32 = self.e.number(t, "start")?;
            self.e.set_i32(t, "start", start + by);
            if self.e.has(t, "startFrame") {
                let start: i32 = self.e.number(t, "startFrame")?;
                self.e.set_i32(t, "startFrame", start + by);
            }
            let texts = self.texts(t, "userData")?;
            if !texts.is_empty() {
                let texts = texts.into_iter().map(|(f, text)| (f + by, text));
                self.set_texts(t, "userData", texts.collect())?;
            }
            self.change_keys(scene, t, None, None, &Change::Move { by, raise: 0.0 })?;
            self.move_forms(t, &Chosen::default(), by, false)?;
        }
        Ok(())
    }

    pub fn delete_track(&mut self, scene: Node, track: Node) -> Result<(), Error> {
        let group = self.group_of(scene, track)?;
        let guid = self.e.guid(track, "guid").to_owned();
        let gone = self.with_children(scene, track);
        self.e
            .retain(group, "_childTrackGuids", |e, c| e.uuid(c) != guid);
        let set = self.e.need(scene, "trackSourceSet")?;
        self.e.retain(set, "_sources", |_, t| !gone.contains(&t));
        self.settle_controllers(scene)?;
        self.drop_unused_files()
    }

    /// A text for the player at a frame; an empty one takes it away.
    pub fn set_event(&mut self, track: Node, frame: i32, text: &str) -> Result<(), Error> {
        self.set_text_at(track, "userData", frame, text)
    }

    /// A note on the timeline.
    pub fn set_marker(&mut self, scene: Node, frame: i32, text: &str) -> Result<(), Error> {
        self.set_text_at(scene, "marker", frame, text)
    }

    // --- Copies ----------------------------------------------------------------------

    /// Everything that belongs to an object. Guids and the animation itself
    /// are only mentioned.
    fn owned(&self, start: Node, renewed: impl Fn(&str) -> bool) -> Vec<Node> {
        let mut found = vec![start];
        let mut seen = HashSet::from([start]);
        let mut at = 0;
        while at < found.len() {
            for (_, c) in &self.e.o[found[at]].children {
                let (tag, uuid) = (&*self.e.o[*c].tag, self.e.o[*c].attr("uuid"));
                let mentioned = uuid.is_some() && !renewed(tag) || tag == "CAnimation";
                if !mentioned && seen.insert(*c) {
                    found.push(*c);
                }
            }
            at += 1;
        }
        found
    }

    /// A copy of an object with everything in it, also of circles, and new
    /// guids of some classes.
    pub(super) fn copy_graph(&mut self, start: Node, renewed: impl Fn(&str) -> bool) -> Node {
        let old = self.owned(start, &renewed);
        let mut new = HashMap::new();
        for n in &old {
            let mut o = self.e.o[*n].clone().without_number();
            if renewed(&o.tag) {
                o.set_attr("uuid", crate::random_uuid());
            }
            new.insert(*n, self.e.o.add(o));
        }
        for n in new.values() {
            for (_, c) in &mut self.e.o[*n].children {
                if let Some(copy) = new.get(c) {
                    *c = *copy;
                }
            }
        }
        new[&start]
    }

    pub(super) fn replace_everywhere(&mut self, inside: Node, old: Node, new: Node) {
        for n in self.owned(inside, |_| false) {
            for (_, c) in &mut self.e.o[n].children {
                if *c == old {
                    *c = new;
                }
            }
        }
    }

    /// Bring scenes of another project here, by their names or all of them.
    /// Gives back their names.
    pub fn import_scenes(
        &mut self,
        file: &Path,
        names: Option<&[String]>,
    ) -> Result<Vec<String>, Error> {
        let data = std::fs::read(file).map_err(|e| Error(format!("{}: {e}", file.display())))?;
        let other = Animator::open(&data, Some(file))?;
        let scenes = match names {
            Some(names) => {
                let found = names.iter().map(|n| other.scene(Some(n)));
                found.collect::<Result<Vec<_>, _>>()?
            }
            None => other.scenes(),
        };
        // With the scenes that are shown in them.
        let scenes = other.with_shown(&scenes);
        let manager = "resourceManager";
        let managers = (
            other.e.get(other.e.model, manager),
            self.e.get(self.e.model, manager),
        );
        let mut guids = HashMap::new();
        for scene in &scenes {
            let uuid = other.e.guid(*scene, "guid").to_owned();
            guids.insert(uuid, self.e.new_guid("CSceneGuid"));
            // The same files have one entry here, whatever its guid is there.
            for track in other.tracks(*scene) {
                let Some(guid) = other.e.get(track, "_resourceGuid") else {
                    continue;
                };
                let uuid = other.e.uuid(guid).to_owned();
                let mut files = other.files().into_iter();
                if let Some(f) = files.find(|f| other.e.guid(*f, "guid") == uuid)
                    && !guids.contains_key(&uuid)
                {
                    let path = other.e.text(f, "srcFile").unwrap_or_default().to_owned();
                    let class = other.e.o[f].tag.clone();
                    guids.insert(uuid, self.resource(Path::new(&path), &class)?);
                }
            }
        }
        // Everything else that is only mentioned stays the same, and so does
        // the root of the tracks.
        let mut root = HashSet::new();
        for s in &scenes {
            let track = other.e.need(*s, "rootTrack")?;
            root.insert(other.e.guid(track, "guid").to_owned());
        }
        for n in other.e.o.reachable() {
            let o = &other.e.o[n];
            let own = matches!(&*o.tag, "CSceneGuid" | "CTrackGuid");
            if let Some(uuid) = o.attr("uuid").filter(|_| o.tag.ends_with("Guid"))
                && (!own || root.contains(uuid))
                && !guids.contains_key(uuid)
            {
                let same = self.e.o.add(o.clone().without_number());
                guids.insert(uuid.to_owned(), same);
            }
        }
        let mut brought = Vec::new();
        for scene in scenes {
            let mut known = HashMap::from([(other.e.model, self.e.model)]);
            if let (Some(there), Some(here)) = managers {
                known.insert(there, here);
            }
            let mut map = known.clone();
            let e = &mut self.e;
            e.transplant(&other.e, &[scene], known, guids.clone(), &mut map)?;
            let copy = map[&scene];
            e.append(e.model, "_scenes", copy)?;
            if e.get(e.model, "currentScene")
                .is_none_or(|s| &*e.o[s].tag == "null")
            {
                e.o.set_field(e.model, "currentScene", copy);
            }
            brought.push(self.scene_name(copy).to_owned());
        }
        Ok(brought)
    }

    // --- Other models ------------------------------------------------------------------

    /// Show another model in a track, or the same one as it is now. Curves
    /// stay with the parameters of the same id. Gives back the names of curves
    /// with keys that the new model has no use for.
    pub fn replace_model(
        &mut self,
        scene: Node,
        track: Node,
        file: &Path,
    ) -> Result<Vec<String>, Error> {
        if !self.is_model(track) {
            return fail("the track shows no model");
        }
        let model = Model::open(file)?;
        let old = self.attributes(track);
        let resource = self.resource(&model.file, "CResource_Linked_Model")?;
        self.e.o.set_field(track, "_resourceGuid", resource);
        let kept = self.renew_model(scene, track, &model)?;
        let mut lost = Vec::new();
        for a in old {
            let id = self.e.id(a);
            let guid = self.e.guid(a, "guid");
            let used = kept
                .iter()
                .any(|(i, g)| i == id || !guid.is_empty() && g == guid);
            let has_keys = match self.data(a)? {
                Data::Curve(s) => !s.keys.is_empty(),
                Data::Plain(p) => !p.is_empty(),
                Data::Fixed => false,
            };
            if !used && has_keys {
                lost.push(self.curve_name(a).to_owned());
            }
        }
        if !self.e.flag(track, "isUserRenamed") {
            let stem = model.file.file_stem().unwrap_or_default().to_string_lossy();
            let others = self.tracks(scene).into_iter().filter(|t| *t != track);
            if !others
                .map(|t| self.e.text(t, "name"))
                .any(|n| n == Some(&stem))
            {
                self.e.set_text(track, "name", "s", &*stem);
            }
        }
        self.drop_unused_files()?;
        let forms = self.settle_forms(track, &model.file)?;
        lost.extend(forms.into_iter().map(|id| format!("forms of {id}")));
        Ok(lost)
    }

    // --- Motions from files --------------------------------------------------------------

    /// Read a `motion3.json` into a model track. Its curves replace those with
    /// the same names. The scene takes the rate and the length of the motion,
    /// or with `keep_rate` the times are brought to the rate of the scene.
    pub fn import_motion(
        &mut self,
        scene: Node,
        track: Node,
        file: &Path,
        keep_rate: bool,
    ) -> Result<Read, Error> {
        let bad = |what: &str| Error(format!("{}: {what}", file.display()));
        let data = std::fs::read(file).map_err(|e| bad(&e.to_string()))?;
        let json: Value = if old::is_old(&data) {
            old::motion3(&data, 0.001).map_err(|e| bad(&e.to_string()))?
        } else {
            serde_json::from_slice(&data).map_err(|e| bad(&e.to_string()))?
        };
        if json["Version"].as_i64() != Some(3) {
            return Err(bad("not a motion of version 3"));
        }
        let meta = &json["Meta"];
        let own = meta["Fps"].as_f64().filter(|v| *v > 0.0);
        let own = own.ok_or_else(|| bad("no rate"))?;
        let duration = meta["Duration"]
            .as_f64()
            .ok_or_else(|| bad("no duration"))?;
        let fps = if keep_rate { self.fps(scene)? } else { own };
        let mut read = Read::default();
        let last = (duration * fps).round() as i32;
        if keep_rate {
            if last > self.last_frame(scene)? {
                self.change_length(scene, last)?;
            }
        } else {
            let change = SceneChange {
                fps: Some(own),
                frames: Some(last + 1),
                ..SceneChange::default()
            };
            self.change_scene(scene, &change)?;
        }
        let fade = |v: &Value| v.as_f64().filter(|v| *v >= 0.0);
        let fades = [fade(&meta["FadeInTime"]), fade(&meta["FadeOutTime"])];
        if fades.iter().any(Option::is_some) {
            let change = SceneChange {
                fade_in: Some(fades[0].unwrap_or(-1.0)),
                fade_out: Some(fades[1].unwrap_or(-1.0)),
                ..SceneChange::default()
            };
            self.change_scene(scene, &change)?;
        }

        let empty = Vec::new();
        let mut texts = self.texts(track, "userData")?;
        for d in json["UserData"].as_array().unwrap_or(&empty) {
            if let (Some(t), Some(text)) = (d["Time"].as_f64(), d["Value"].as_str()) {
                let frame = (t * fps).round() as i32;
                texts.retain(|(f, _)| *f != frame);
                texts.push((frame, text.to_owned()));
            }
        }
        if !texts.is_empty() {
            self.set_texts(track, "userData", texts)?;
        }

        let all = self.attributes(track);
        for c in json["Curves"].as_array().unwrap_or(&empty) {
            let (target, id) = (c["Target"].as_str(), c["Id"].as_str());
            let (Some(target), Some(id)) = (target, id) else {
                return Err(bad("a curve without a name"));
            };
            let fits = |a: &Node| {
                let own = self.e.id(*a);
                match (target, id) {
                    ("Model", "Opacity") => own == "opacity",
                    ("Model", "LipSync") => own == "soundLevel",
                    ("Model", "EyeBlink") => own == "eyeOpen",
                    ("Parameter", _) => own.starts_with("live2dParam") && self.curve_name(*a) == id,
                    ("PartOpacity", _) => {
                        own.starts_with("live2DParts") && self.curve_name(*a) == id
                    }
                    _ => false,
                }
            };
            let Some(a) = all.iter().copied().find(fits) else {
                read.unknown.push(id.to_owned());
                continue;
            };
            let rules = self.rules(scene, a)?;
            let keys = segments(&c["Segments"], fps).ok_or_else(|| bad("a broken curve"))?;
            let mut s = Sequence { keys };
            // Free handles in a scene that cannot have them: another curve
            // with the same shape.
            let third = |a: &Key, b: &Key| {
                let way = (b.frame - a.frame) as f32 / 3.0;
                let off = |x: f32, y: f32| (x - y).abs() > (0.02 * way).max(0.05);
                a.curve == Curve::Bezier
                    && (off(a.after.frame, a.frame as f32 + way)
                        || off(b.before.frame, b.frame as f32 - way))
            };
            if rules.thirds && s.keys.windows(2).any(|k| third(&k[0], &k[1])) {
                let (first, last) = (s.keys[0].frame, s.keys[s.keys.len() - 1].frame);
                let count = (last - first) * 3;
                let samples = (0..=count).map(|i| s.value(f64::from(first) + f64::from(i) / 3.0));
                let samples: Vec<f64> = samples.collect();
                let wide = samples
                    .iter()
                    .fold([f64::MAX, f64::MIN], |[a, b], v| [a.min(*v), b.max(*v)]);
                let tolerance = ((wide[1] - wide[0]) * 0.002).max(0.0005);
                s.keys = fit(&samples, first, tolerance);
                read.notes.push(format!(
                    "{id}: fitted anew, because this scene keeps handles at a third"
                ));
            }
            s.update(&rules, &[]);
            self.finish(scene, a, Data::Curve(s))?;
            read.curves += 1;
            let options = self.e.need(a, "optionParam")?;
            for (field, name) in [
                ("KEY_ATTR_FADE_IN", "FadeInTime"),
                ("KEY_ATTR_FADE_OUT", "FadeOutTime"),
            ] {
                if let Some(s) = fade(&c[name]) {
                    let v = self.e.o.value("i", milliseconds(s).to_string());
                    self.e.o.set_field(options, field, v);
                }
            }
        }
        Ok(read)
    }
}

/// The keys of a curve in a motion file.
fn segments(v: &Value, fps: f64) -> Option<Vec<Key>> {
    let list: Option<Vec<f64>> = v.as_array()?.iter().map(Value::as_f64).collect();
    let list = list?;
    let mut rest = list.into_iter();
    let frame = |t: f64| (t * fps).round() as i32;
    let handle = |t: f64, value: f64| Handle {
        frame: (t * fps) as f32,
        value,
    };
    let mut keys = vec![Key::flat(frame(rest.next()?), rest.next()?, Curve::Smooth)];
    while let Some(kind) = rest.next() {
        let curve = match kind as i32 {
            0 => Curve::Linear,
            1 => Curve::Bezier,
            2 => Curve::Step,
            3 => Curve::InverseStep,
            _ => return None,
        };
        let mut before = None;
        let last = keys.last_mut()?;
        last.curve = curve;
        if curve == Curve::Bezier {
            last.after = handle(rest.next()?, rest.next()?);
            before = Some(handle(rest.next()?, rest.next()?));
        }
        let mut key = Key::flat(frame(rest.next()?), rest.next()?, Curve::Smooth);
        key.before = before.unwrap_or(key.before);
        // Two points on one frame: the later one counts.
        if key.frame <= last.frame {
            let old = keys.pop()?;
            if !keys.is_empty() {
                key.before = old.before;
            }
            key.frame = old.frame;
        }
        keys.push(key);
    }
    Some(keys)
}
