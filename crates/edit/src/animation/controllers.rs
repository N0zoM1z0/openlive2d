//! Animation targets: controllers that follow something, their keys, and
//! points of a model brought to a place.

use std::collections::{BTreeMap, HashMap};

use l2d_eval::{Model, Pose};
use l2d_moc3::Sec;
use l2d_project::animation::{Curve, Key, PointCurve, Scene, Track, TrackKind};
use l2d_project::controllers::{
    self, BLEND, ControlPoint, Controller, Controllers, Following, Limb, Spot, Target, Turn,
    corners, grouped, mesh_hash, on_canvas, to_scene, triangles,
};
use l2d_project::forms::Fitted;
use l2d_project::reach::Goal;
use l2d_project::{Guid, Project, export};
use l2d_xml::{Node, java_f32, java_f64};

use super::Animator;
use super::create::New;
use super::generate::CLOSE;
use crate::templates::escape;
use crate::{Error, compile, fail, random_uuid};

const EFFECT: (&str, &str) = ("CMvEffect_ParamCtrlGroups", "Effects:ParamCtrlGroups");
const MODEL: &str = "CMvTrack_Live2DModel_Source";
/// Stands where older files had the first controller of a group.
const NOBODY: &str = "00000000-0000-0000-0000-000000000000";

/// What to change of a controller; a new one needs a mesh and a place.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ControllerChange {
    pub mesh: Option<String>,
    /// Pixels of the canvas of the model while its parameters have their
    /// defaults.
    pub at: Option<[f32; 2]>,
    /// The other end of a line.
    pub to: Option<[f32; 2]>,
    /// The mesh of the other end, when it is another one.
    pub to_mesh: Option<String>,
    /// Name of another controller; empty for none.
    pub follows: Option<String>,
    /// Name of the track that has it; without one the own track.
    pub follows_track: Option<String>,
    pub parameters: Option<Vec<String>>,
    pub alone: Option<bool>,
    /// Lines go on before their start and behind their end.
    pub before: Option<bool>,
    pub after: Option<bool>,
    pub enabled: Option<bool>,
}

/// Places for a point of a model.
#[derive(Debug, Clone, PartialEq)]
pub struct Reach {
    pub mesh: String,
    /// See [`ControllerChange::at`].
    pub at: [f32; 2],
    pub parameters: Vec<String>,
    /// Pixels of the scene, by frame.
    pub goals: BTreeMap<i32, [f64; 2]>,
    /// The point goes on a smooth line through the places.
    pub path: bool,
    pub curve: Option<Curve>,
}

/// A model that is open for computing.
pub(super) struct Opened {
    pub model: Model,
    /// The objects in the order of the finished model.
    objects: l2d_project::Model,
    /// Guids of meshes by their ids.
    meshes: HashMap<String, Guid>,
}

impl Opened {
    /// The pose of a track, with the forms that it has at frames.
    pub fn pose(&self, t: &Track, frame: f64) -> Pose {
        let mut pose = t.pose(&self.model, frame);
        if let TrackKind::Model(m) = &t.kind
            && !m.forms.all.is_empty()
        {
            let unit = self.model.moc().canvas.pixels_per_unit;
            let held = t.placement.as_ref().map_or(frame, |p| p.frame(frame));
            pose.changes = Fitted::new(&m.forms, &self.objects, unit).at(held);
        }
        pose
    }

    fn parameter_ids(&self, few: &[usize]) -> Vec<String> {
        let ids = self.model.moc().ids(Sec::ParameterId);
        few.iter().map(|i| ids[*i].clone()).collect()
    }

    fn mesh(&self, id: &str) -> Result<usize, Error> {
        let ids = self.model.moc().ids(Sec::MeshId);
        ids.iter().position(|i| i == id).ok_or_else(|| {
            Error(format!(
                "the finished model has no mesh {id}; `l2d list` shows them"
            ))
        })
    }

    /// Parameters that move a mesh.
    fn movers(&self, meshes: &[usize]) -> Vec<String> {
        self.parameter_ids(&self.model.few(meshes).parameters)
    }

    fn check(&self, wanted: &[String], meshes: &[usize], names: &str) -> Result<(), Error> {
        let movers = self.movers(meshes);
        if wanted.is_empty() {
            let movers = movers.join(", ");
            return fail(format!(
                "say which parameters may move; {names} is moved by {movers}"
            ));
        }
        match wanted.iter().find(|p| !movers.contains(p)) {
            Some(p) => fail(format!(
                "{p} does not move {names}; these do: {}",
                movers.join(", ")
            )),
            None => Ok(()),
        }
    }

    fn point(&self, id: &str, at: [f32; 2], name: &str) -> Result<ControlPoint, Error> {
        let mesh = self.mesh(id)?;
        let few = self.model.few(&[mesh]);
        let shape = self.model.positions(&self.model.default_pose(), &few);
        let shape = on_canvas(&self.model, &shape[mesh]);
        let indices = triangles(&self.model, mesh);
        let corners = corners(&shape, &indices, at);
        let corners = corners.ok_or_else(|| Error(format!("{id} has no triangles")))?;
        // Far away from the mesh a point would swing around wildly.
        let far: f64 = corners.iter().map(|c| c.1.abs()).sum();
        if far > 3.0 {
            let low = [0, 1].map(|k| shape.iter().map(|p| p[k]).fold(f32::MAX, f32::min));
            let high = [0, 1].map(|k| shape.iter().map(|p| p[k]).fold(f32::MIN, f32::max));
            return fail(format!(
                "{at:?} is not on {id}, which lies between {low:?} and {high:?}"
            ));
        }
        Ok(ControlPoint {
            guid: random_uuid().into(),
            name: name.to_owned(),
            mesh: id.to_owned(),
            mesh_guid: self.meshes.get(id).cloned(),
            corners,
            hash: Some(mesh_hash(indices)),
            home: at,
        })
    }
}

fn controllers_of(t: &Track) -> Option<&Controllers> {
    match &t.kind {
        TrackKind::Model(m) => Some(&m.controllers),
        _ => None,
    }
}

fn find<'a>(all: &'a Controllers, name: &str) -> Result<&'a Controller, Error> {
    let mut found = all.all.iter().filter(|c| c.name == name);
    found.next().ok_or_else(|| {
        let names: Vec<&str> = all.all.iter().map(|c| &*c.name).collect();
        Error(match names.is_empty() {
            true => format!("no controller {name}: the track has none"),
            false => format!("no controller {name}; there are {}", names.join(", ")),
        })
    })
}

fn sorted(all: &[Guid]) -> Vec<Guid> {
    let mut all = all.to_vec();
    all.sort();
    all
}

impl Animator {
    pub(super) fn open_model(&self, track: Node) -> Result<Opened, Error> {
        let file = self.file_of(track)?;
        let bad = |e: &dyn std::fmt::Display| Error(format!("{file}: {e}"));
        let data = std::fs::read(&file).map_err(|e| bad(&e))?;
        let project = Project::read(&data).map_err(|e| bad(&e))?;
        let (project, model, _) = compile::ready(project, false)?;
        let settings = export::Settings {
            version: l2d_moc3::LATEST_VERSION,
            ..export::Settings::of(&model)
        };
        let (made, _) = compile::compile(&project, &model, &settings)?;
        let meshes = model.meshes.iter();
        Ok(Opened {
            model: Model::new(made.moc),
            objects: made.model,
            meshes: meshes.map(|m| (m.id.clone(), m.guid.clone())).collect(),
        })
    }

    /// The models of some tracks.
    pub(super) fn open_all(
        &self,
        scene: Node,
        tracks: &[Guid],
    ) -> Result<HashMap<Guid, Opened>, Error> {
        let mut models = HashMap::new();
        for guid in tracks {
            if let Some(node) = self.track_node(scene, guid)
                && self.is_model(node)
            {
                models.insert(guid.clone(), self.open_model(node)?);
            }
        }
        Ok(models)
    }

    /// A scene with all its tracks typed.
    pub(super) fn whole(&self, scene: Node) -> Result<Scene, Error> {
        let guid = self.e.guid(scene, "guid");
        let mut scenes = self.view()?.scenes.into_iter();
        let found = scenes.find(|s| *s.guid == *guid);
        found.ok_or_else(|| Error("a scene without identity".into()))
    }

    pub(super) fn whole_track<'a>(
        &self,
        scene: &'a Scene,
        track: Node,
    ) -> Result<&'a Track, Error> {
        let guid = self.e.guid(track, "guid");
        let found = scene.tracks.iter().find(|t| *t.guid == *guid);
        found.ok_or_else(|| Error("a track without identity".into()))
    }

    fn track_node(&self, scene: Node, guid: &str) -> Option<Node> {
        let mut all = self.tracks(scene).into_iter();
        all.find(|t| self.e.guid(*t, "guid") == guid)
    }

    // --- Commands ----------------------------------------------------------------

    /// Make or change a controller. Gives back the name of the curve that says
    /// how much of it counts.
    pub fn set_controller(
        &mut self,
        scene: Node,
        track: Node,
        name: &str,
        c: &ControllerChange,
    ) -> Result<String, Error> {
        if !self.is_model(track) {
            return fail("only models have controllers");
        }
        let view = self.whole(scene)?;
        let typed = self.whole_track(&view, track)?;
        let Some(old) = controllers_of(typed) else {
            return fail("only models have controllers");
        };
        let mut all = old.clone();
        let opened = self.open_model(track)?;
        let place = all.all.iter().position(|c| c.name == name);
        let mut new = match place {
            Some(i) => all.all[i].clone(),
            None => Controller {
                guid: random_uuid().into(),
                name: name.to_owned(),
                points: Vec::new(),
                target: None,
                alone: false,
                locked: false,
                color: [1.0, 0.0, 0.0, 1.0],
                parameters: Vec::new(),
            },
        };

        // Where it is.
        if c.at.is_some() || c.to.is_some() || c.mesh.is_some() || place.is_none() {
            let known = new.points.first().and_then(|p| all.point(p)).cloned();
            let mesh = c.mesh.clone().or(known.as_ref().map(|p| p.mesh.clone()));
            let mesh = mesh.ok_or_else(|| Error("a new controller needs a mesh".into()))?;
            let at = c.at.or(known.map(|p| p.home));
            let at = at.ok_or_else(|| Error("a new controller needs a place: at".into()))?;
            let mut points = vec![opened.point(&mesh, at, name)?];
            if let Some(to) = c.to {
                let mesh = c.to_mesh.as_ref().unwrap_or(&mesh);
                points.push(opened.point(mesh, to, &format!("{name} end"))?);
            }
            new.points = points.iter().map(|p| p.guid.clone()).collect();
            all.points.extend(points);
        }

        // What it follows.
        if let Some(wanted) = c.follows.as_deref() {
            new.target = match wanted {
                "" => None,
                other => {
                    let far = match &c.follows_track {
                        Some(t) => self.whole_track(&view, self.track(scene, Some(t))?)?,
                        None => typed,
                    };
                    let there = controllers_of(far);
                    let there = there.ok_or_else(|| Error(format!("{} is no model", far.name)))?;
                    let target = find(there, other)?;
                    if target.guid == new.guid {
                        return fail("a controller cannot follow itself");
                    }
                    Some(Target {
                        track: far.guid.clone(),
                        controller: target.guid.clone(),
                        before: true,
                        after: true,
                    })
                }
            };
        }
        if let Some(t) = &mut new.target {
            t.before = c.before.unwrap_or(t.before);
            t.after = c.after.unwrap_or(t.after);
        }
        if let Some(p) = &c.parameters {
            new.parameters.clone_from(p);
        }
        new.alone = c.alone.unwrap_or(new.alone);
        if new.target.is_some() || !new.parameters.is_empty() {
            let own = new.points.iter().filter_map(|p| all.point(p));
            let own = own.map(|p| opened.mesh(&p.mesh));
            let own = own.collect::<Result<Vec<_>, _>>()?;
            opened.check(&new.parameters, &own, name)?;
        }

        let guid = new.guid.clone();
        match place {
            Some(i) => all.all[i] = new,
            None => all.all.push(new),
        }
        self.put_controllers(scene, track, all, Some(&opened))?;
        if let Some(on) = c.enabled.or(c.follows.is_some().then_some(true)) {
            self.enable(scene, std::slice::from_ref(&guid), on)?;
        }
        Ok(format!("{BLEND}{guid}"))
    }

    pub fn delete_controller(&mut self, scene: Node, track: Node, name: &str) -> Result<(), Error> {
        let view = self.whole(scene)?;
        let typed = self.whole_track(&view, track)?;
        let old = controllers_of(typed).cloned().unwrap_or_default();
        let gone = find(&old, name)?.guid.clone();
        let mut all = old;
        all.all.retain(|c| c.guid != gone);
        let opened = self.open_model(track)?;
        self.put_controllers(scene, track, all, Some(&opened))?;
        self.settle_controllers(scene)
    }

    /// Make keys of everything that controllers do, and turn them off. Gives
    /// back the changed parameters by the names of their tracks.
    pub fn bake_controllers(
        &mut self,
        scene: Node,
        every_frame: bool,
    ) -> Result<BTreeMap<String, Vec<String>>, Error> {
        let view = self.whole(scene)?;
        let involved = controllers::involved(&view);
        if involved.is_empty() {
            return fail("no controller of the scene follows anything");
        }
        let models = self.open_all(scene, &involved)?;
        let borrowed = models.iter().map(|(g, o)| (g.clone(), &o.model)).collect();
        let mut following = Following::new(&view, borrowed);
        if following.is_empty() {
            return fail(following.notes.join("; "));
        }
        let last = self.last_frame(scene)?;
        let mut lists: BTreeMap<(Guid, usize), Vec<Key>> = BTreeMap::new();
        for f in 0..=last {
            let start = |t: &Track, frame: f64| models[&t.guid].pose(t, frame);
            for (guid, moved) in following.at(f64::from(f), &start) {
                let track = view.tracks.iter().find(|t| t.guid == guid);
                if track.is_none_or(|t| !t.covers(f64::from(f))) {
                    continue;
                }
                for (i, v) in moved {
                    let key = Key::flat(f, f64::from(v), Curve::Smooth);
                    lists.entry((guid.clone(), i)).or_default().push(key);
                }
            }
        }
        let mut done: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for ((guid, i), keys) in lists {
            let track = self.track_node(scene, &guid);
            let track = track.ok_or_else(|| Error("a track without identity".into()))?;
            let id = models[&guid].model.moc().ids(Sec::ParameterId)[i].clone();
            self.put_values(scene, track, &id, keys, every_frame)?;
            let name = self.e.text(track, "name").unwrap_or_default().to_owned();
            done.entry(name).or_default().push(id);
        }
        let all: Vec<Guid> = view
            .turns
            .iter()
            .flat_map(|t| t.controllers.clone())
            .collect();
        self.enable(scene, &all, false)?;
        Ok(done)
    }

    /// A key on every frame, or as few as show the same.
    pub(super) fn put_values(
        &mut self,
        scene: Node,
        track: Node,
        id: &str,
        keys: Vec<Key>,
        every_frame: bool,
    ) -> Result<usize, Error> {
        let node = self.attribute(track, id)?;
        let rules = self.rules(scene, node)?;
        let wide = rules.range[1] - rules.range[0];
        let wide = if wide < 1e300 { wide } else { 100.0 };
        let frames = [keys[0].frame, keys[keys.len() - 1].frame];
        let tolerance = (!every_frame).then_some(wide * CLOSE);
        self.replace_part(scene, node, frames, keys, tolerance)
    }

    /// Set keys so that a point of a model is at given places. Gives back the
    /// distances that are left, in pixels of the scene, by frame.
    pub fn reach(
        &mut self,
        scene: Node,
        track: Node,
        r: &Reach,
    ) -> Result<BTreeMap<i32, f64>, Error> {
        let view = self.whole(scene)?;
        let typed = self.whole_track(&view, track)?;
        let opened = self.open_model(track)?;
        let model = &opened.model;
        let mesh = opened.mesh(&r.mesh)?;
        opened.check(&r.parameters, &[mesh], &r.mesh)?;
        let point = opened.point(&r.mesh, r.at, "")?;
        let spot = Spot::of(model, &point);
        let spot = spot.ok_or_else(|| Error(format!("{} has no triangles", r.mesh)))?;
        let limb = Limb::new(model, &[spot], &r.parameters);
        let last = self.last_frame(scene)?;
        let (Some(first), Some(end)) = (r.goals.keys().next(), r.goals.keys().last()) else {
            return fail("say where the point should be: goals");
        };
        if *first < 0 || *end > last {
            return fail(format!("the frames of the scene are 0 to {last}"));
        }
        let line = PointCurve {
            keys: r.goals.iter().map(|(f, p)| (*f, *p)).collect(),
            ..PointCurve::default()
        };
        let frames: Vec<i32> = match r.path {
            true => (*first..=*end).collect(),
            false => r.goals.keys().copied().collect(),
        };
        let mut left = BTreeMap::new();
        let mut lists: Vec<Vec<Key>> = vec![Vec::new(); limb.moves.len()];
        for f in &frames {
            let at = f64::from(*f);
            let want = line.value(at);
            let way = to_scene(&view, typed, at);
            let home = controllers::back(&way);
            let home = home.ok_or_else(|| Error(format!("the model has no size at frame {f}")))?;
            let target = controllers::go(&home, want.map(|v| v as f32));
            let mut pose = opened.pose(typed, at);
            // It stops when its steps get small; a second start goes on.
            for _ in 0..3 {
                let left = limb.reach(&mut pose, |shape| {
                    vec![Goal {
                        is: spot.place(model, shape),
                        want: target,
                    }]
                });
                if left < 0.1 {
                    break;
                }
            }
            let shape = model.positions(&pose, &limb.few);
            let is = controllers::go(&way, spot.place(model, &shape)).map(f64::from);
            left.insert(*f, (is[0] - want[0]).hypot(is[1] - want[1]));
            for (list, i) in lists.iter_mut().zip(&limb.moves) {
                let v = f64::from(pose.parameters[*i]);
                list.push(Key::flat(*f, v, r.curve.unwrap_or(Curve::Smooth)));
            }
        }
        let ids = opened.parameter_ids(&limb.moves);
        for (id, keys) in ids.iter().zip(lists) {
            if r.path {
                self.put_values(scene, track, id, keys, false)?;
                continue;
            }
            let keys = keys.iter().map(|k| super::KeyFrame {
                frame: k.frame,
                value: vec![(k.value * 1000.0).round() / 1000.0],
                curve: r.curve,
                ..super::KeyFrame::default()
            });
            self.set_keys(scene, track, id, &keys.collect::<Vec<_>>(), false)?;
        }
        Ok(left)
    }

    // --- Writing -----------------------------------------------------------------

    /// Turn all groups with one of some controllers on or off.
    fn enable(&mut self, scene: Node, all: &[Guid], on: bool) -> Result<(), Error> {
        let mut turns = self.whole(scene)?.turns;
        for t in &mut turns {
            if t.controllers.iter().any(|c| all.contains(c)) {
                t.enabled = on;
            }
        }
        self.put_turns(scene, &turns)
    }

    /// Forget targets and turns whose tracks or controllers are gone.
    pub(super) fn settle_controllers(&mut self, scene: Node) -> Result<(), Error> {
        let view = self.whole(scene)?;
        let known: Vec<(&Guid, &Guid)> = view
            .tracks
            .iter()
            .filter_map(|t| Some((t, controllers_of(t)?)))
            .flat_map(|(t, all)| all.all.iter().map(|c| (&t.guid, &c.guid)))
            .collect();
        for t in &view.tracks {
            let Some(old) = controllers_of(t) else {
                continue;
            };
            let mut new = old.clone();
            for c in &mut new.all {
                c.target = c
                    .target
                    .take()
                    .filter(|t| known.contains(&(&t.track, &t.controller)));
            }
            if new != *old
                && let Some(node) = self.track_node(scene, &t.guid)
            {
                self.put_controllers(scene, node, new, None)?;
            }
        }
        let here = |t: &&Turn| t.controllers.iter().all(|c| known.contains(&(&t.track, c)));
        let turns: Vec<Turn> = view.turns.iter().filter(here).cloned().collect();
        match turns.len() == view.turns.len() {
            true => Ok(()),
            false => self.put_turns(scene, &turns),
        }
    }

    fn drop_field(&mut self, n: Node, name: &str) {
        let all = &mut self.e.o[n].children;
        all.retain(|(k, _)| k.as_deref() != Some(name));
    }

    /// Write the controllers of a track, with their curves and groups. Without
    /// a model the groups stay as they are.
    fn put_controllers(
        &mut self,
        scene: Node,
        track: Node,
        mut all: Controllers,
        opened: Option<&Opened>,
    ) -> Result<(), Error> {
        let used = |p: &ControlPoint| all.all.iter().any(|c| c.points.contains(&p.guid));
        let used: Vec<bool> = all.points.iter().map(used).collect();
        let mut used = used.into_iter();
        all.points.retain(|_| used.next().unwrap_or(false));
        let track_guid: Guid = self.e.guid(track, "guid").into();
        let mut turns = self.whole(scene)?.turns;
        let groups: Vec<Vec<Guid>> = match opened {
            Some(o) => grouped(&all.all, |c| {
                let own = c.points.iter().filter_map(|p| all.point(p));
                let own: Option<Vec<usize>> = own.map(|p| o.mesh(&p.mesh).ok()).collect();
                own.map(|m| o.movers(&m)).unwrap_or_default()
            }),
            None => {
                let own = turns.iter().filter(|t| t.track == track_guid);
                own.map(|t| t.controllers.clone()).collect()
            }
        };

        let manager = self.e.need(track, "effectManager")?;
        let old = self.e.get(track, "paramCtrlGroupEffect");
        if all.all.is_empty() {
            if let Some(old) = old {
                self.e.retain(manager, "effectList", |_, x| x != old);
            }
            self.drop_field(track, "paramCtrlGroupEffect");
            self.drop_field(track, "paramCtrlGroupSet");
        } else {
            self.put_blends(track, &all, &groups, old)?;
            self.put_set(scene, track, &all, &groups)?;
        }

        // The order of the scene keeps what it knows.
        let same = |t: &Turn, g: &Vec<Guid>| sorted(&t.controllers) == sorted(g);
        turns.retain(|t| t.track != track_guid || groups.iter().any(|g| same(t, g)));
        for g in &groups {
            if !turns.iter().any(|t| t.track == track_guid && same(t, g)) {
                turns.push(Turn {
                    track: track_guid.clone(),
                    controllers: g.clone(),
                    enabled: true,
                });
            }
        }
        self.put_turns(scene, &turns)
    }

    /// The list of a group, as several objects have it.
    fn composite(g: &[Guid]) -> String {
        let all = g.iter();
        let all = all.map(|g| format!(r#"<ParamCtrlMarkerGuid xs.ref="{g}" />"#));
        format!(
            r#"<ParamCtrlCompositeGuid xs.n="paramCtrlCompositeGuid"><b xs.n="isRecovered">true</b>
<array_list xs.n="markerGuidList" count="{}">{}</array_list></ParamCtrlCompositeGuid>"#,
            g.len(),
            all.collect::<String>()
        )
    }

    /// The guids of all controllers, for the text of new objects.
    fn guid_nodes<'a>(&mut self, all: impl Iterator<Item = &'a Guid>) -> Vec<(&'a str, Node)> {
        let all = all.chain([]);
        let mut out: Vec<(&str, Node)> = Vec::new();
        for g in all {
            if !out.iter().any(|(k, _)| **k == **g) {
                out.push((g, self.known_guid("ParamCtrlMarkerGuid", g)));
            }
        }
        out.push((NOBODY, self.known_guid("ParamCtrlMarkerGuid", NOBODY)));
        out
    }

    fn put_blends(
        &mut self,
        track: Node,
        all: &Controllers,
        groups: &[Vec<Guid>],
        old: Option<Node>,
    ) -> Result<(), Error> {
        let s = self.shared(track)?;
        let known = old.map(|o| self.e.items(o, "attrList")).unwrap_or_default();
        let mut list = Vec::new();
        for c in &all.all {
            let id = format!("{BLEND}{}", c.guid);
            if let Some(a) = known.iter().find(|a| self.e.id(**a) == id) {
                list.push(*a);
                continue;
            }
            let guid = self.known_guid("ParamCtrlMarkerGuid", &c.guid);
            let new = New {
                id,
                name: "Weight",
                guid: Some(guid),
                options: r#"<hash_map xs.n="optionParam" count="1" keyType="string"><s xs.n="ParamCtrlGroupAttrType">ParamCtrlGroupBlend</s></hash_map>"#.into(),
                base: 1.0,
                range: [0.0, 1.0],
                ..New::default()
            };
            list.push(self.curve(s, MODEL, &new)?);
        }
        let one = |g: &Vec<Guid>| {
            format!(
                r#"<CMv_ParamCtrlGroup><ParamCtrlMarkerGuid xs.n="headParamCtrlGuid" xs.ref="{NOBODY}" />{}</CMv_ParamCtrlGroup>"#,
                Self::composite(g)
            )
        };
        let text = format!(
            r#"<carray_list xs.n="paramCtrlGroupList" count="{}">{}</carray_list>"#,
            groups.len(),
            groups.iter().map(one).collect::<String>()
        );
        let names = self.guid_nodes(all.all.iter().map(|c| &c.guid));
        if let Some(effect) = old {
            self.set_attributes(effect, list)?;
            let groups = self.e.build(&text, &names)?;
            self.e.o.set_field(effect, "paramCtrlGroupList", groups);
            return Ok(());
        }
        let effect = self.effect(s, MODEL, EFFECT, false, list, &text, &names)?;
        let manager = self.e.need(track, "effectManager")?;
        let mut effects = self.e.items(manager, "effectList");
        effects.insert(0, effect);
        self.e.set_list(manager, "effectList", effects)?;
        self.e.o.set_field(track, "paramCtrlGroupEffect", effect);
        Ok(())
    }

    fn put_set(
        &mut self,
        scene: Node,
        track: Node,
        all: &Controllers,
        groups: &[Vec<Guid>],
    ) -> Result<(), Error> {
        let group = |g: &Vec<Guid>| {
            let list = g.iter();
            let list = list.map(|g| format!(r#"<ParamCtrlMarkerGuid xs.ref="{g}" />"#));
            format!(
                r#"<ParamCtrlGroup><carray_list xs.n="paramCtrlGuidList" count="{}">{}</carray_list></ParamCtrlGroup>"#,
                g.len(),
                list.collect::<String>()
            )
        };
        let point = |p: &ControlPoint| {
            let corner = |(i, (at, share)): (usize, &(i32, f64))| {
                let n = i + 1;
                let share = java_f64(*share);
                format!(r#"<i xs.n="ptIndex{n}">{at}</i><d xs.n="weight{n}">{share}</d>"#)
            };
            let corners: String = p.corners.iter().enumerate().map(corner).collect();
            let hash = match p.hash {
                Some(h) => format!(r#"<i xs.n="meshIndicesHash">{h}</i>"#),
                None => r#"<null xs.n="meshIndicesHash" />"#.into(),
            };
            let mesh = match &p.mesh_guid {
                Some(g) => format!(
                    r#"<CDrawableGuid xs.n="recoveryArtMeshGuid" uuid="{g}" note="(no debug info)" />"#
                ),
                None => r#"<null xs.n="recoveryArtMeshGuid" />"#.into(),
            };
            format!(
                r#"<ArtMeshParamCtrlPoint><AObjectParamCtrlPoint xs.n="super"><CParamCtrlPointGuid xs.n="guid" xs.ref="{}" />
<s xs.n="name">{}</s><CDrawableId xs.n="ownerObjectId" idstr="{}" /></AObjectParamCtrlPoint>
<PointInTriangleD xs.n="triangle">{corners}</PointInTriangleD>{hash}
<GVector2 xs.n="recoveryPoint"><f xs.n="x">{}</f><f xs.n="y">{}</f></GVector2>{mesh}</ArtMeshParamCtrlPoint>"#,
                p.guid,
                escape(&p.name),
                p.mesh,
                java_f32(p.home[0]),
                java_f32(p.home[1])
            )
        };
        let guid = self.e.need(track, "guid")?;
        let mut names = self.guid_nodes(
            all.all
                .iter()
                .flat_map(|c| [Some(&c.guid), c.target.as_ref().map(|t| &t.controller)])
                .flatten(),
        );
        names.push(("track", guid));
        for p in &all.points {
            names.push((&p.guid, self.known_guid("CParamCtrlPointGuid", &p.guid)));
        }
        // Tracks have to be the same objects: copies of scenes get new guids.
        for t in all.all.iter().filter_map(|c| c.target.as_ref()) {
            if let Some(node) = self.track_node(scene, &t.track) {
                names.push((&t.track, self.e.need(node, "guid")?));
            }
        }
        let is_line = |g: &Guid| -> Option<bool> {
            let of = |t: &Controllers| t.get(g).map(|c| c.points.len() == 2);
            of(all).or_else(|| {
                let view = self.whole(scene).ok()?;
                view.tracks.iter().filter_map(controllers_of).find_map(of)
            })
        };
        let mut markers = String::new();
        for c in &all.all {
            let line = c.points.len() == 2;
            let target = c
                .target
                .as_ref()
                .and_then(|t| Some((t, is_line(&t.controller)?)));
            let target = match target {
                None => r#"<null xs.n="paramCtrlTargetAssessor" />"#.to_owned(),
                Some((t, to_line)) => {
                    let class = match (line, to_line) {
                        (false, false) => "SinglePointPosition",
                        (false, true) => "AreaPosition",
                        (true, false) => "Aim",
                        (true, true) => "Direction",
                    };
                    let class = format!("{class}ParamCtrlTargetAssessor");
                    let ends = match line == to_line {
                        true => String::new(),
                        false => format!(
                            r#"<b xs.n="enablePreStartContact">{}</b><b xs.n="enablePostEndContact">{}</b>"#,
                            t.before, t.after
                        ),
                    };
                    format!(
                        r#"<{class} xs.n="paramCtrlTargetAssessor"><AParamCtrlTargetAssessor xs.n="super"><CTrackGuid xs.n="trackGuid" xs.ref="track" />
<ParamCtrlMarkerGuid xs.n="ownerParamCtrlMarkerGuid" xs.ref="{}" /><ParamCtrlMarkerGuid xs.n="targetParamCtrlMarkerGuid" xs.ref="{}" />
<CTrackGuid xs.n="targetTrackGuid" xs.ref="{}" /></AParamCtrlTargetAssessor>{ends}</{class}>"#,
                        c.guid, t.controller, t.track
                    )
                }
            };
            let parameters = c.parameters.iter();
            let parameters = parameters.map(|p| format!(r#"<CParameterId idstr="{p}" />"#));
            let [r, g, b, a] = c.color.map(java_f32);
            let (class, ends) = match (line, &c.points[..]) {
                (true, [a, b]) => (
                    "LineParamCtrlMarkerSource",
                    format!(
                        r#"<CParamCtrlPointGuid xs.n="startPointGuid" xs.ref="{a}" /><CParamCtrlPointGuid xs.n="endPointGuid" xs.ref="{b}" />"#
                    ),
                ),
                (_, [a, ..]) => (
                    "SinglePointParamCtrlMarkerSource",
                    format!(r#"<CParamCtrlPointGuid xs.n="pointGuid" xs.ref="{a}" />"#),
                ),
                _ => return fail(format!("the controller {} has no point", c.name)),
            };
            markers += &format!(
                r#"<{class}><AParamCtrlMarkerSource xs.n="super"><CTrackGuid xs.n="trackGuid" xs.ref="track" /><s xs.n="name">{}</s>
<ParamCtrlMarkerGuid xs.n="guid" xs.ref="{}" /><CFloatColor xs.n="pointColor" red="{r}" green="{g}" blue="{b}" alpha="{a}" />{target}
<b xs.n="isStandAlone">{}</b><b xs.n="isSelectLock">{}</b>
<carray_list xs.n="controlParamIds" count="{}">{}</carray_list></AParamCtrlMarkerSource>{ends}</{class}>"#,
                escape(&c.name),
                c.guid,
                c.alone,
                c.locked,
                c.parameters.len(),
                parameters.collect::<String>()
            );
        }
        let text = format!(
            r#"<ParamCtrlGroupSet><carray_list xs.n="paramCtrlGroup" count="{}">{}</carray_list>
<carray_list xs.n="paramCtrlPointList" count="{}">{}</carray_list>
<carray_list xs.n="paramCtrlMarkerList" count="{}">{markers}</carray_list><i xs.n="paramCtrlVersion">1</i></ParamCtrlGroupSet>"#,
            groups.len(),
            groups.iter().map(group).collect::<String>(),
            all.points.len(),
            all.points.iter().map(point).collect::<String>(),
            all.all.len()
        );
        let set = self.e.build(&text, &names)?;
        self.e.o.set_field(track, "paramCtrlGroupSet", set);
        Ok(())
    }

    fn put_turns(&mut self, scene: Node, turns: &[Turn]) -> Result<(), Error> {
        if turns.is_empty() {
            self.drop_field(scene, "paramCtrlCalculationOrderSet");
            return Ok(());
        }
        let mut names = self.guid_nodes(turns.iter().flat_map(|t| &t.controllers));
        for t in turns {
            if let Some(node) = self.track_node(scene, &t.track) {
                names.push((&t.track, self.e.need(node, "guid")?));
            }
        }
        let one = |t: &Turn| {
            format!(
                r#"<CalcGroupInfo><CTrackGuid xs.n="trackGuid" xs.ref="{}" /><ParamCtrlMarkerGuid xs.n="headMarkerGuid" xs.ref="{NOBODY}" />{}<b xs.n="enable">{}</b></CalcGroupInfo>"#,
                t.track,
                Self::composite(&t.controllers),
                t.enabled
            )
        };
        let text = format!(
            r#"<ParamCtrlCalculationOrderSet><carray_list xs.n="calcGroupInfoList" count="{}">{}</carray_list></ParamCtrlCalculationOrderSet>"#,
            turns.len(),
            turns.iter().map(one).collect::<String>()
        );
        let set = self.e.build(&text, &names)?;
        self.e
            .o
            .set_field(scene, "paramCtrlCalculationOrderSet", set);
        Ok(())
    }
}
