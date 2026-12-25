//! Animation targets: points and lines of models that follow something else in
//! the scene. Rules: `docs/reverse-engineering/24-animation-targets.md`.

use std::collections::{BTreeMap, HashMap};

use l2d_eval::{Few, Model, Pose};
use l2d_moc3::Sec;
use l2d_xml::Element;

use crate::animation::{Attribute, Scene, Track, TrackKind};
use crate::reach::{Goal, Joint, reach};
use crate::read::{Reader, missing};
use crate::{Error, Guid};

/// Ids of the curves that say how much of a controller counts.
pub const BLEND: &str = "ParamCtrlGroup_Blend_";

/// A place on a mesh: three vertices with their shares.
#[derive(Debug, Clone, PartialEq)]
pub struct ControlPoint {
    pub guid: Guid,
    pub name: String,
    /// Id of the mesh.
    pub mesh: String,
    pub mesh_guid: Option<Guid>,
    pub corners: [(i32, f64); 3],
    /// Tells whether the triangles are still the same, see [`mesh_hash`].
    pub hash: Option<i32>,
    /// Where it was on the canvas with all parameters at their defaults.
    pub home: [f32; 2],
}

#[derive(Debug, Clone, PartialEq)]
pub struct Target {
    pub track: Guid,
    pub controller: Guid,
    /// Lines go on before their start and behind their end.
    pub before: bool,
    pub after: bool,
}

/// A point or a line of a model.
#[derive(Debug, Clone, PartialEq)]
pub struct Controller {
    pub guid: Guid,
    pub name: String,
    /// One point, or the start and the end of a line.
    pub points: Vec<Guid>,
    pub target: Option<Target>,
    /// Never computed together with others.
    pub alone: bool,
    /// Cannot be chosen by hand.
    pub locked: bool,
    /// Red, green, blue and opacity in the editor.
    pub color: [f32; 4],
    /// Ids of the parameters that may move.
    pub parameters: Vec<String>,
}

/// What a model track has of them.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Controllers {
    pub points: Vec<ControlPoint>,
    pub all: Vec<Controller>,
    /// Curves with values from 0 to 1.
    pub blends: Vec<Attribute>,
}

/// Controllers of a track that are computed at once.
#[derive(Debug, Clone, PartialEq)]
pub struct Turn {
    pub track: Guid,
    pub controllers: Vec<Guid>,
    pub enabled: bool,
}

impl Controllers {
    pub fn get(&self, guid: &Guid) -> Option<&Controller> {
        self.all.iter().find(|c| c.guid == *guid)
    }

    pub fn point(&self, guid: &Guid) -> Option<&ControlPoint> {
        self.points.iter().find(|p| p.guid == *guid)
    }

    pub fn blend(&self, controller: &Guid) -> Option<&Attribute> {
        let of = |a: &&Attribute| a.id.strip_prefix(BLEND) == Some(controller);
        self.blends.iter().find(of)
    }
}

pub(crate) fn controllers<'a>(
    r: &Reader<'a>,
    track: &'a Element,
    blends: Vec<Attribute>,
) -> Result<Controllers, Error> {
    let Some(set) = r.object(track, "paramCtrlGroupSet") else {
        return Ok(Controllers::default());
    };
    let point = |e: &'a Element| {
        let t = r.need(e, "triangle")?;
        let home = r.object(e, "recoveryPoint");
        let home = |name| match home {
            Some(h) => Ok::<f32, Error>(r.value(h, name)?.unwrap_or(0.0)),
            None => Ok(0.0),
        };
        Ok(ControlPoint {
            guid: r.guid(e, "guid").ok_or_else(|| missing(e, "guid"))?,
            name: r.string(e, "name"),
            mesh: r.id(e, "ownerObjectId").unwrap_or_default(),
            mesh_guid: r.guid(e, "recoveryArtMeshGuid"),
            corners: [
                (r.number(t, "ptIndex1")?, r.number(t, "weight1")?),
                (r.number(t, "ptIndex2")?, r.number(t, "weight2")?),
                (r.number(t, "ptIndex3")?, r.number(t, "weight3")?),
            ],
            hash: match r.object(e, "meshIndicesHash") {
                Some(h) if &*h.tag == "null" => None,
                _ => r.value(e, "meshIndicesHash")?,
            },
            home: [home("x")?, home("y")?],
        })
    };
    let controller = |e: &'a Element| {
        let ends = ["pointGuid", "startPointGuid", "endPointGuid"];
        let target = r.object(e, "paramCtrlTargetAssessor");
        let target = target.filter(|t| &*t.tag != "null").and_then(|t| {
            Some(Target {
                track: r.guid(t, "targetTrackGuid")?,
                controller: r.guid(t, "targetParamCtrlMarkerGuid")?,
                before: r.text(t, "enablePreStartContact") != Some("false"),
                after: r.text(t, "enablePostEndContact") != Some("false"),
            })
        });
        let color = r.object(e, "pointColor");
        let color = |name| match color {
            Some(c) => Ok::<f32, Error>(r.value(c, name)?.unwrap_or(1.0)),
            None => Ok(1.0),
        };
        let parameters = r.list(e, "controlParamIds");
        Ok(Controller {
            guid: r.guid(e, "guid").ok_or_else(|| missing(e, "guid"))?,
            name: r.string(e, "name"),
            points: ends.iter().filter_map(|n| r.guid(e, n)).collect(),
            target,
            alone: r.flag(e, "isStandAlone"),
            locked: r.flag(e, "isSelectLock"),
            color: [
                color("red")?,
                color("green")?,
                color("blue")?,
                color("alpha")?,
            ],
            parameters: parameters
                .filter_map(|p| p.attr("idstr").map(str::to_owned))
                .collect(),
        })
    };
    Ok(Controllers {
        points: r
            .list(set, "paramCtrlPointList")
            .map(point)
            .collect::<Result<_, Error>>()?,
        all: r
            .list(set, "paramCtrlMarkerList")
            .map(controller)
            .collect::<Result<_, Error>>()?,
        blends: blends
            .into_iter()
            .filter(|a| a.id.starts_with(BLEND))
            .collect(),
    })
}

/// The order in which the controllers of a scene are computed.
pub(crate) fn turns<'a>(r: &Reader<'a>, scene: &'a Element) -> Vec<Turn> {
    let Some(order) = r.object(scene, "paramCtrlCalculationOrderSet") else {
        return Vec::new();
    };
    let one = |e: &'a Element| {
        let all = r.object(e, "paramCtrlCompositeGuid")?;
        Some(Turn {
            track: r.guid(e, "trackGuid")?,
            controllers: r.guids(all, "markerGuidList"),
            enabled: r.flag(e, "enable"),
        })
    };
    r.list(order, "calcGroupInfoList").filter_map(one).collect()
}

/// A number for the triangles of a mesh.
pub fn mesh_hash(indices: impl IntoIterator<Item = i32>) -> i32 {
    let add = |h: i32, i: i32| h.wrapping_mul(31).wrapping_add(i);
    indices.into_iter().fold(1, add)
}

/// Shares of three corners in a point; `None` without a triangle.
fn shares(t: [[f32; 2]; 3], p: [f32; 2]) -> Option<[f64; 3]> {
    let [a, b, c, p] = [t[0], t[1], t[2], p].map(|p| p.map(f64::from));
    let cross = |a: [f64; 2], b: [f64; 2], c: [f64; 2]| {
        (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
    };
    let area = cross(a, b, c);
    let all = [cross(p, b, c), cross(a, p, c), cross(a, b, p)].map(|v| v / area);
    all.iter().all(|v| v.is_finite()).then_some(all)
}

/// The corners for a point: of the triangle around it, or of the closest one.
pub fn corners(positions: &[[f32; 2]], indices: &[i32], p: [f32; 2]) -> Option<[(i32, f64); 3]> {
    let mut best: Option<(f64, [(i32, f64); 3])> = None;
    for t in indices.chunks_exact(3) {
        let at = |k: usize| positions.get(usize::try_from(t[k]).ok()?).copied();
        let (Some(a), Some(b), Some(c)) = (at(0), at(1), at(2)) else {
            continue;
        };
        let Some(s) = shares([a, b, c], p) else {
            continue;
        };
        // Exactly 1 inside of the triangle.
        let far: f64 = s.iter().map(|v| v.abs()).sum();
        let found = [0, 1, 2].map(|k| (t[k], s[k]));
        if s.iter().all(|v| *v >= 0.0) {
            return Some(found);
        }
        if best.as_ref().is_none_or(|b| far < b.0) {
            best = Some((far, found));
        }
    }
    best.map(|b| b.1)
}

/// The triangles of a mesh of a model.
pub fn triangles(model: &Model, mesh: usize) -> Vec<i32> {
    let m = model.moc();
    let first = m.i32(Sec::MeshIndexBegin)[mesh] as usize;
    let many = m.i32(Sec::MeshIndexLen)[mesh] as usize;
    let all = &m.i16(Sec::Index)[first..first + many];
    all.iter().map(|i| i32::from(*i as u16)).collect()
}

/// Vertices of a mesh in pixels of the canvas of the model, y down.
pub fn on_canvas(model: &Model, positions: &[f32]) -> Vec<[f32; 2]> {
    let c = &model.moc().canvas;
    let at = |p: &[f32]| {
        [
            p[0] * c.pixels_per_unit + c.origin_x,
            c.origin_y - p[1] * c.pixels_per_unit,
        ]
    };
    positions.chunks_exact(2).map(at).collect()
}

/// Which controllers of a track are computed at once: those that move the same
/// parameters. `depends` says what parameters move a controller at all.
pub fn grouped(all: &[Controller], depends: impl Fn(&Controller) -> Vec<String>) -> Vec<Vec<Guid>> {
    struct Group {
        guids: Vec<Guid>,
        moves: Vec<String>,
        depends: Vec<String>,
        alone: bool,
    }
    let one = |c: &Controller| {
        let depends = depends(c);
        let mut moves = c.parameters.clone();
        moves.retain(|p| depends.contains(p));
        Group {
            guids: vec![c.guid.clone()],
            alone: c.alone || depends.is_empty(),
            moves,
            depends,
        }
    };
    let joins = |a: &Group, b: &Group| {
        let inside = |a: &Group, b: &Group| a.moves.iter().all(|p| b.depends.contains(p));
        !a.alone && !b.alone && inside(a, b) && inside(b, a)
    };
    let mut open: Vec<Group> = all.iter().map(one).collect();
    let mut out: Vec<Group> = Vec::new();
    while let Some(g) = open.pop() {
        let Some(i) = out.iter().position(|o| joins(o, &g)) else {
            out.push(g);
            continue;
        };
        // The larger group may join more.
        let mut whole = out.remove(i);
        open.append(&mut out);
        whole.guids.extend(g.guids);
        for (to, from) in [(&mut whole.moves, g.moves), (&mut whole.depends, g.depends)] {
            for p in from {
                if !to.contains(&p) {
                    to.push(p);
                }
            }
        }
        out.push(whole);
    }
    out.into_iter().map(|g| g.guids).collect()
}

/// `x' = a x + c y + e`, `y' = b x + d y + f`.
pub type Matrix = [f64; 6];

/// First `b`, then `a`.
fn after(a: &Matrix, b: &Matrix) -> Matrix {
    let turn = |x: f64, y: f64| [a[0] * x + a[2] * y, a[1] * x + a[3] * y];
    let (x, y, o) = (turn(b[0], b[1]), turn(b[2], b[3]), turn(b[4], b[5]));
    [x[0], x[1], y[0], y[1], o[0] + a[4], o[1] + a[5]]
}

/// The way back, if there is one.
pub fn back(m: &Matrix) -> Option<Matrix> {
    let area = m[0] * m[3] - m[1] * m[2];
    if area.abs() < 1e-12 {
        return None;
    }
    let [a, b, c, d] = [m[3], -m[1], -m[2], m[0]].map(|v| v / area);
    Some([a, b, c, d, -(a * m[4] + c * m[5]), -(b * m[4] + d * m[5])])
}

pub fn go(m: &Matrix, p: [f32; 2]) -> [f32; 2] {
    let [x, y] = p.map(f64::from);
    [
        (m[0] * x + m[2] * y + m[4]) as f32,
        (m[1] * x + m[3] * y + m[5]) as f32,
    ]
}

/// From the canvas of a model in a track to the scene.
pub fn to_scene(scene: &Scene, track: &Track, frame: f64) -> Matrix {
    let mut out = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
    let mut at = Some(track);
    while let Some(t) = at {
        if let Some(p) = &t.placement {
            out = after(&p.matrix(frame), &out);
        }
        let parent = t.parent.as_ref();
        at = parent.and_then(|p| scene.tracks.iter().find(|t| t.guid == *p));
    }
    out
}

/// A place on a mesh of a model that is open.
#[derive(Debug, Clone, Copy)]
pub struct Spot {
    pub mesh: usize,
    pub corners: [(usize, f32); 3],
}

impl Spot {
    /// Of a stored point. Where the triangles are others than they were, the
    /// ones at its old place take over.
    pub fn of(model: &Model, p: &ControlPoint) -> Option<Self> {
        let ids = model.moc().ids(Sec::MeshId);
        let mesh = ids.iter().position(|id| *id == p.mesh)?;
        let indices = triangles(model, mesh);
        let stored = match p.hash == Some(mesh_hash(indices.iter().copied())) {
            true => p.corners,
            false => return Spot::at(model, mesh, p.home),
        };
        Spot::with(model, mesh, stored)
    }

    /// Where a pixel of the canvas is while all parameters have their defaults.
    pub fn at(model: &Model, mesh: usize, p: [f32; 2]) -> Option<Self> {
        let few = model.few(&[mesh]);
        let shape = model.positions(&model.default_pose(), &few);
        let shape = on_canvas(model, &shape[mesh]);
        Spot::with(model, mesh, corners(&shape, &triangles(model, mesh), p)?)
    }

    fn with(model: &Model, mesh: usize, corners: [(i32, f64); 3]) -> Option<Self> {
        let many = model.moc().i32(Sec::MeshVertexLen)[mesh];
        let known = corners.iter().all(|c| (0..many).contains(&c.0));
        known.then(|| Spot {
            mesh,
            corners: corners.map(|(i, s)| (i as usize, s as f32)),
        })
    }

    /// In pixels of the canvas of the model.
    pub fn place(&self, model: &Model, positions: &[Vec<f32>]) -> [f32; 2] {
        let c = &model.moc().canvas;
        let all = &positions[self.mesh];
        let sum = |k: usize| -> f32 {
            let one = |(i, s): &(usize, f32)| all[2 * i + k] * s;
            self.corners.iter().map(one).sum()
        };
        [
            sum(0) * c.pixels_per_unit + c.origin_x,
            c.origin_y - sum(1) * c.pixels_per_unit,
        ]
    }
}

/// Parameters of a model that bring spots to where they belong.
pub struct Limb<'a> {
    pub model: &'a Model,
    pub few: Few,
    /// Places of the parameters.
    pub moves: Vec<usize>,
}

impl<'a> Limb<'a> {
    /// `wanted` are ids of parameters; those that move nothing here are left out.
    pub fn new(model: &'a Model, spots: &[Spot], wanted: &[String]) -> Self {
        let mut meshes: Vec<usize> = spots.iter().map(|s| s.mesh).collect();
        meshes.sort_unstable();
        meshes.dedup();
        let few = model.few(&meshes);
        let ids = model.moc().ids(Sec::ParameterId);
        let moves = few.parameters.iter().copied();
        let moves = moves.filter(|i| wanted.contains(&ids[*i])).collect();
        Limb { model, few, moves }
    }

    /// Changes the pose. `goals` gets the places of all vertices and says where
    /// points are and where they belong, both in pixels of the canvas. Gives
    /// back how far the worst stays away, for a canvas of 1024 pixels.
    pub fn reach(&self, pose: &mut Pose, goals: impl Fn(&[Vec<f32>]) -> Vec<Goal>) -> f32 {
        let m = self.model.moc();
        let one = |i: &usize| Joint {
            value: pose.parameters[*i],
            range: [m.f32(Sec::ParameterMin)[*i], m.f32(Sec::ParameterMax)[*i]],
            wraps: m.i32(Sec::ParameterRepeat).get(*i).is_some_and(|r| *r != 0),
        };
        let mut joints: Vec<Joint> = self.moves.iter().map(one).collect();
        let size = [m.canvas.width, m.canvas.height].map(|v| 1024.0 / v.max(1.0));
        let scaled = |p: [f32; 2]| [p[0] * size[0], p[1] * size[1]];
        let mut trial = pose.clone();
        let left = reach(&mut joints, |values| {
            for (i, v) in self.moves.iter().zip(values) {
                trial.parameters[*i] = *v;
            }
            let all = goals(&self.model.positions(&trial, &self.few));
            let all = all.iter().map(|g| Goal {
                is: scaled(g.is),
                want: scaled(g.want),
            });
            all.collect()
        });
        for (i, j) in self.moves.iter().zip(&joints) {
            pose.parameters[*i] = j.value;
        }
        left
    }
}

/// A controller with what it follows.
struct Chase {
    own: Vec<Spot>,
    target: Vec<Spot>,
    target_track: Guid,
    target_few: Few,
    before: bool,
    after: bool,
}

fn sub(a: [f32; 2], b: [f32; 2]) -> [f32; 2] {
    [a[0] - b[0], a[1] - b[1]]
}

/// `at` and then so many pixels in the direction of `way`.
fn along(at: [f32; 2], way: [f32; 2], far: f32) -> [f32; 2] {
    let long = way[0].hypot(way[1]);
    match long > 0.0 && far != 0.0 {
        true => [at[0] + way[0] / long * far, at[1] + way[1] / long * far],
        false => at,
    }
}

impl Chase {
    /// `own` and `target` are places on the canvas of the own model.
    fn goal(&self, own: &[[f32; 2]], target: &[[f32; 2]]) -> Option<Goal> {
        Some(match (own, target) {
            ([is], [want]) => Goal {
                is: *is,
                want: *want,
            },
            // The closest point of the line.
            ([is], [a, b]) => {
                let (way, to) = (sub(*b, *a), sub(*is, *a));
                let long = way[0] * way[0] + way[1] * way[1];
                let mut t = match long > 0.0 {
                    true => (way[0] * to[0] + way[1] * to[1]) / long,
                    false => 0.0,
                };
                if !self.before {
                    t = t.max(0.0);
                }
                if !self.after {
                    t = t.min(1.0);
                }
                let want = [a[0] + way[0] * t, a[1] + way[1] * t];
                Goal { is: *is, want }
            }
            // The line points at it.
            ([a, b], [want]) => {
                let (way, to) = (sub(*b, *a), sub(*want, *a));
                let mut far = to[0].hypot(to[1]);
                if !self.after {
                    far = far.min(way[0].hypot(way[1]));
                }
                Goal {
                    is: along(*a, way, far),
                    want: *want,
                }
            }
            // The lines have the same direction.
            ([a, b], [c, d]) => {
                let is = sub(*b, *a);
                let want = along([0.0; 2], sub(*d, *c), is[0].hypot(is[1]));
                Goal { is, want }
            }
            _ => return None,
        })
    }
}

struct Group<'a> {
    track: &'a Track,
    limb: Limb<'a>,
    chases: Vec<Chase>,
    blend: Option<&'a Attribute>,
}

/// New values by the place of their parameter.
pub type Moved = BTreeMap<usize, f32>;

/// The controllers of a scene at work.
pub struct Following<'a> {
    scene: &'a Scene,
    models: HashMap<Guid, &'a Model>,
    groups: Vec<Group<'a>>,
    /// Whole frames that were computed last.
    known: Vec<(i64, HashMap<Guid, Moved>)>,
    /// What cannot be followed.
    pub notes: Vec<String>,
}

fn model_track(t: &Track) -> Option<&Controllers> {
    match &t.kind {
        TrackKind::Model(m) => Some(&m.controllers),
        _ => None,
    }
}

/// The tracks whose models are needed to follow what is to be followed.
pub fn involved(scene: &Scene) -> Vec<Guid> {
    let mut out = Vec::new();
    if scene.frozen {
        return out;
    }
    for turn in scene.turns.iter().filter(|t| t.enabled) {
        let own = scene.tracks.iter().find(|t| t.guid == turn.track);
        let Some(all) = own.and_then(model_track) else {
            continue;
        };
        for c in turn.controllers.iter().filter_map(|g| all.get(g)) {
            if let Some(target) = &c.target {
                out.extend([turn.track.clone(), target.track.clone()]);
            }
        }
    }
    out.sort();
    out.dedup();
    out
}

impl<'a> Following<'a> {
    /// `models` by the guids of their tracks.
    pub fn new(scene: &'a Scene, models: HashMap<Guid, &'a Model>) -> Self {
        let mut out = Following {
            scene,
            models,
            groups: Vec::new(),
            known: Vec::new(),
            notes: Vec::new(),
        };
        for t in scene.turns.iter().filter(|t| t.enabled && !scene.frozen) {
            if let Some(g) = out.group(t) {
                out.groups.push(g);
            }
        }
        out
    }

    pub fn is_empty(&self) -> bool {
        self.groups.is_empty()
    }

    fn track(&self, guid: &Guid) -> Option<&'a Track> {
        self.scene.tracks.iter().find(|t| t.guid == *guid)
    }

    fn spots(&self, track: &Guid, controller: &Guid) -> Option<Vec<Spot>> {
        let all = model_track(self.track(track)?)?;
        let model = self.models.get(track)?;
        let points = all.get(controller)?.points.iter();
        points.map(|p| Spot::of(model, all.point(p)?)).collect()
    }

    fn group(&mut self, turn: &Turn) -> Option<Group<'a>> {
        let track = self.track(&turn.track)?;
        let model = *self.models.get(&turn.track)?;
        let all = model_track(track)?;
        let (mut chases, mut wanted) = (Vec::new(), Vec::new());
        for c in turn.controllers.iter().filter_map(|g| all.get(g)) {
            let Some(target) = &c.target else { continue };
            let own = self.spots(&turn.track, &c.guid);
            let aim = self.spots(&target.track, &target.controller);
            let (Some(own), Some(aim)) = (own, aim) else {
                let what = "its points or those of its target are gone";
                self.notes
                    .push(format!("{}: {}: {what}", track.name, c.name));
                continue;
            };
            let meshes: Vec<usize> = aim.iter().map(|s| s.mesh).collect();
            chases.push(Chase {
                target_few: self.models[&target.track].few(&meshes),
                own,
                target: aim,
                target_track: target.track.clone(),
                before: target.before,
                after: target.after,
            });
            wanted.extend(c.parameters.iter().cloned());
        }
        let own: Vec<Spot> = chases.iter().flat_map(|c| c.own.iter().copied()).collect();
        let limb = Limb::new(model, &own, &wanted);
        let blend = turn.controllers.first().and_then(|g| all.blend(g));
        (!limb.moves.is_empty()).then_some(Group {
            track,
            limb,
            chases,
            blend,
        })
    }

    /// Everything that controllers change at a whole frame. `start` gives the
    /// pose of a track before.
    fn whole(&self, frame: f64, start: &dyn Fn(&Track, f64) -> Pose) -> HashMap<Guid, Moved> {
        let mut poses: HashMap<Guid, Pose> = HashMap::new();
        let mut out: HashMap<Guid, Moved> = HashMap::new();
        for g in &self.groups {
            let Some(home) = back(&to_scene(self.scene, g.track, frame)) else {
                continue;
            };
            let mut targets = Vec::new();
            for c in &g.chases {
                let model = self.models[&c.target_track];
                let track = self.track(&c.target_track).expect("it was found before");
                let pose = poses.entry(track.guid.clone());
                let pose = pose.or_insert_with(|| start(track, frame));
                let shape = model.positions(pose, &c.target_few);
                let way = after(&home, &to_scene(self.scene, track, frame));
                let place = |s: &Spot| go(&way, s.place(model, &shape));
                targets.push(c.target.iter().map(place).collect::<Vec<_>>());
            }
            let guid = &g.track.guid;
            let pose = poses.entry(guid.clone());
            let pose = pose.or_insert_with(|| start(g.track, frame));
            let mut solved = pose.clone();
            g.limb.reach(&mut solved, |shape| {
                let one = |(c, target): (&Chase, &Vec<[f32; 2]>)| {
                    let place = |s: &Spot| s.place(g.limb.model, shape);
                    let own: Vec<_> = c.own.iter().map(place).collect();
                    c.goal(&own, target)
                };
                g.chases.iter().zip(&targets).filter_map(one).collect()
            });
            let blend = g.blend.map_or(1.0, |b| b.value(frame)) as f32;
            let moved = out.entry(guid.clone()).or_default();
            for i in &g.limb.moves {
                let old = pose.parameters[*i];
                let new = old * (1.0 - blend) + solved.parameters[*i] * blend;
                pose.parameters[*i] = new;
                moved.insert(*i, new);
            }
        }
        out
    }

    /// Everything that controllers change at a frame, by track. Between two
    /// frames it is the way from one to the other.
    pub fn at(&mut self, frame: f64, start: &dyn Fn(&Track, f64) -> Pose) -> HashMap<Guid, Moved> {
        if self.is_empty() {
            return HashMap::new();
        }
        let low = frame.floor();
        let part = (frame - low) as f32;
        let mut out = self.known(low, start);
        if part > 0.0 {
            let next = self.known(low + 1.0, start);
            for (guid, moved) in &mut out {
                for (i, v) in moved {
                    let to = next.get(guid).and_then(|m| m.get(i)).unwrap_or(v);
                    *v += (to - *v) * part;
                }
            }
        }
        out
    }

    fn known(&mut self, frame: f64, start: &dyn Fn(&Track, f64) -> Pose) -> HashMap<Guid, Moved> {
        let key = frame as i64;
        if let Some((_, k)) = self.known.iter().find(|k| k.0 == key) {
            return k.clone();
        }
        let new = self.whole(frame, start);
        if self.known.len() == 2 {
            self.known.remove(0);
        }
        self.known.push((key, new.clone()));
        new
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_point_belongs_to_the_triangle_around_it() {
        let square = [[0.0, 0.0], [10.0, 0.0], [0.0, 10.0], [10.0, 10.0]];
        let indices = [0, 1, 2, 1, 3, 2];
        let inside = corners(&square, &indices, [8.0, 8.0]).unwrap();
        assert_eq!(inside.map(|c| c.0), [1, 3, 2]);
        assert!(inside.iter().all(|c| c.1 >= 0.0));
        for p in [[8.0, 8.0], [-3.0, 2.0], [20.0, 30.0]] {
            let c = corners(&square, &indices, p).unwrap();
            let at = [0, 1].map(|k| -> f64 {
                let one = |c: &(i32, f64)| f64::from(square[c.0 as usize][k]) * c.1;
                c.iter().map(one).sum()
            });
            assert!((at[0] - f64::from(p[0])).abs() < 1e-6);
            assert!((at[1] - f64::from(p[1])).abs() < 1e-6);
        }
    }

    #[test]
    fn controllers_with_the_same_parameters_go_together() {
        let one = |name: &str, parameters: &[&str], alone| Controller {
            guid: name.into(),
            name: name.into(),
            points: Vec::new(),
            target: None,
            alone,
            locked: false,
            color: [1.0; 4],
            parameters: parameters.iter().map(|p| (*p).to_owned()).collect(),
        };
        let all = [
            one("hand", &["Arm", "Wrist"], false),
            one("elbow", &["Arm"], false),
            one("eye", &["Eye"], false),
            one("other hand", &["Arm"], true),
        ];
        let depends = |c: &Controller| match &*c.name {
            "eye" => vec!["Eye".to_owned(), "Head".into()],
            _ => vec!["Arm".to_owned(), "Wrist".into()],
        };
        let mut groups = grouped(&all, depends);
        groups.iter_mut().for_each(|g| g.sort());
        groups.sort();
        let names: Vec<Vec<&str>> = groups
            .iter()
            .map(|g| g.iter().map(|g| &**g).collect())
            .collect();
        assert_eq!(
            names,
            [vec!["elbow", "hand"], vec!["eye"], vec!["other hand"]]
        );
    }

    #[test]
    fn lines_follow_in_their_own_ways() {
        let chase = |before, after| Chase {
            own: Vec::new(),
            target: Vec::new(),
            target_track: "".into(),
            target_few: Few::default(),
            before,
            after,
        };
        let line = [[0.0, 0.0], [10.0, 0.0]];
        // A point goes to the closest place on a line, also behind its end.
        let g = chase(true, true).goal(&[[15.0, 5.0]], &line).unwrap();
        assert_eq!(g.want, [15.0, 0.0]);
        let g = chase(true, false).goal(&[[15.0, 5.0]], &line).unwrap();
        assert_eq!(g.want, [10.0, 0.0]);
        // A line points at a point.
        let g = chase(true, true).goal(&line, &[[0.0, 20.0]]).unwrap();
        assert_eq!((g.is, g.want), ([20.0, 0.0], [0.0, 20.0]));
        let g = chase(true, false).goal(&line, &[[0.0, 20.0]]).unwrap();
        assert_eq!(g.is, [10.0, 0.0]);
        // Two lines become parallel.
        let g = chase(true, true).goal(&line, &[[5.0, 5.0], [5.0, 8.0]]);
        let g = g.unwrap();
        assert_eq!((g.is, g.want), ([10.0, 0.0], [0.0, 10.0]));
    }
}
