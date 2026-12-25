//! Deform paths that a project stores: lines with control points on a mesh.
//! They are tools for people; `bend` and `create_chain` can use them, too.
//! Rules: `docs/reverse-engineering/17-glue-paths-physics.md`, part 3.

use std::collections::HashMap;

use l2d_project::path::Path;
use l2d_xml::{Node, Object, java_f32};

use crate::meshing::locate;
use crate::{Editor, Error, fail};

type Point = [f32; 2];

/// A line on a mesh, in canvas pixels at the default values.
#[derive(Debug, Clone, PartialEq)]
pub struct DeformPath {
    /// The level of the editor that shows it: 2 or 3, or 0 for all.
    pub level: i32,
    pub points: Vec<Point>,
    /// Numbers of the points where the line has a corner.
    pub corners: Vec<usize>,
    pub closed: bool,
    pub width: f32,
    /// 0 to 1.
    pub hardness: f32,
}

/// What a vertex follows.
#[derive(Clone, Copy)]
enum Guide {
    Curve(usize, f32),
    Free(usize),
}

/// Rules of the binding: a guide behind a nearer one counts less.
fn shares(v: Point, near: &[(f32, Point)]) -> Vec<f32> {
    if near.first().is_some_and(|(d, _)| *d < 1e-6) {
        let mut out = vec![0.0; near.len()];
        out[0] = 1.0;
        return out;
    }
    let sum: f32 = near.iter().map(|(d, _)| 1.0 / d).sum();
    let mut out: Vec<f32> = near.iter().map(|(d, _)| 1.0 / d / sum).collect();
    if out[0] < 1.0 - 1e-6 {
        let away = |p: Point| [f64::from(p[0] - v[0]), f64::from(p[1] - v[1])];
        for i in 1..near.len() {
            let a = away(near[i].1);
            for (_, other) in &near[..i] {
                let b = away(*other);
                let size = a[0].hypot(a[1]) * b[0].hypot(b[1]);
                let cos = ((a[0] * b[0] + a[1] * b[1]) / size).clamp(-1.0, 1.0);
                out[i] *= (cos.acos().to_degrees() / 90.0).clamp(0.0, 1.0) as f32;
            }
        }
        let sum: f32 = out.iter().sum();
        out.iter_mut().for_each(|w| *w /= sum);
    }
    out.iter_mut()
        .filter(|w| **w < 0.001)
        .for_each(|w| *w = 0.0);
    out
}

impl Editor {
    pub(crate) fn path_nodes(&self, mesh: Node) -> Vec<Node> {
        let mut all = self.items(mesh, "_extensions");
        all.retain(|x| self.tag(*x) == "CControllerExtension");
        all
    }

    /// Where a control point is, by the triangle it lies in.
    pub(crate) fn control_place(&self, point: Node, places: &[Point]) -> Result<Point, Error> {
        let t = self.need(point, "pointInTriangle")?;
        let mut at = [0.0f32; 2];
        for k in 1..=3 {
            let i: usize = self.number(t, &format!("ptIndex{k}"))?;
            let w: f32 = self.number(t, &format!("weight{k}"))?;
            let q = places.get(i);
            let q = q.ok_or_else(|| Error("a deform path has lost a point".into()))?;
            at = [at[0] + w * q[0], at[1] + w * q[1]];
        }
        Ok(at)
    }

    /// The first line of each deform path of a mesh.
    pub fn paths(&self, mesh: &str) -> Result<Vec<DeformPath>, Error> {
        let m = self.art_mesh(mesh)?;
        let places = self.places(m)?;
        let mut out = Vec::new();
        for x in self.path_nodes(m) {
            let Some(curve) = self.items(x, "controlCurves").first().copied() else {
                continue;
            };
            let points = self.items(curve, "_curvePoints");
            let corner = |i: &usize| self.flag(points[*i], "isCorner");
            let hardness: f32 = self.number(curve, "lineHardnessPercent")?;
            out.push(DeformPath {
                level: self.number(x, "editLevel")?,
                corners: (0..points.len()).filter(corner).collect(),
                points: points
                    .iter()
                    .map(|p| self.control_place(*p, &places))
                    .collect::<Result<_, _>>()?,
                closed: !self.flag(curve, "isOpen"),
                width: self.number(curve, "lineWidth")?,
                hardness: hardness / 100.0,
            });
        }
        Ok(out)
    }

    /// Draw a deform path on a mesh. It takes the place of the one that the
    /// same level has.
    pub fn set_path(&mut self, mesh: &str, p: &DeformPath) -> Result<(), Error> {
        let m = self.art_mesh(mesh)?;
        if p.points.len() < 2 || (p.closed && p.points.len() < 3) {
            return fail("a deform path needs 2 points, a closed one 3");
        }
        if ![0, 2, 3].contains(&p.level) {
            return fail("a deform path belongs to level 2 or 3, or to all (0)");
        }
        if !(1.0..=10000.0).contains(&p.width) || !(0.0..=1.0).contains(&p.hardness) {
            return fail("the width lies between 1 and 10000, the hardness between 0 and 1");
        }
        if let Some(i) = p.corners.iter().find(|i| **i >= p.points.len()) {
            return fail(format!("there is no point {i} for a corner"));
        }
        let places = self.places(m)?;
        let triangles = self.triangles_of(m)?;
        let mut within = Vec::new();
        for q in &p.points {
            let w = locate(&places, &triangles, *q);
            within.push(w.ok_or_else(|| Error(format!("the mesh of {mesh} has no area")))?);
        }
        for old in self.path_nodes(m) {
            if self.number(old, "editLevel") == Ok(p.level) {
                self.remove_path(m, old);
            }
        }

        let x = self.o.add(Object::new("CControllerExtension"));
        let curve = self.o.add(Object::new("CControllerCurve"));
        let coord = self.need(self.base_form(m)?, "coordType")?;
        let mut points = Vec::new();
        for (i, (q, w)) in p.points.iter().zip(&within).enumerate() {
            let id = self.new_guid("CControllerPointGuid");
            let mut corners = String::new();
            for (k, (c, w)) in w.corners.iter().zip(w.weights).enumerate() {
                corners += &format!(
                    r#"<i xs.n="ptIndex{0}">{c}</i><f xs.n="weight{0}">{1}</f>"#,
                    k + 1,
                    java_f32(w as f32)
                );
            }
            let at = |name: &str| {
                let [x, y] = q.map(java_f32);
                format!(
                    r#"<GVector2 xs.n="{name}"><f xs.n="x">{x}</f><f xs.n="y">{y}</f></GVector2>"#
                )
            };
            let text = format!(
                r#"<CControllerPoint><CControllerCurve xs.n="assignedCurve" xs.ref="curve" /><b xs.n="isCorner">{}</b>
<CoordType xs.n="coordType" xs.ref="coord" /><PointInTriangle xs.n="pointInTriangle">{corners}</PointInTriangle>{}
<f xs.n="totalEffectToPointInTriangle">-1.0</f><CControllerExtension xs.n="_owner" xs.ref="path" />
<CControllerPointGuid xs.n="ctrlPtId" xs.ref="id" />{}</CControllerPoint>"#,
                p.corners.contains(&i),
                at("pointOnCanvasForRecovery"),
                at("posOnLocalOfDefaultKeyform"),
            );
            let names = [("curve", curve), ("coord", coord), ("path", x), ("id", id)];
            points.push(self.build(&text, &names)?);
        }
        let id = self.new_guid("CControllerCurveGuid");
        let text = format!(
            r#"<CControllerCurve><f xs.n="lineWidth">{}</f><f xs.n="lineHardnessPercent">{}</f><b xs.n="isOpen">{}</b>
<carray_list xs.n="_curvePoints" count="0" /><CControllerCurveGuid xs.n="curveId" xs.ref="id" /></CControllerCurve>"#,
            java_f32(p.width),
            java_f32(p.hardness * 100.0),
            !p.closed
        );
        let made = self.build(&text, &[("id", id)])?;
        self.o[curve] = self.o[made].clone();
        self.set_list(curve, "_curvePoints", points.clone())?;
        let id = self.new_guid("CExtensionGuid");
        let text = format!(
            r#"<CControllerExtension><ACExtension xs.n="super"><CExtensionGuid xs.n="guid" xs.ref="id" />
<CArtMeshSource xs.n="_owner" xs.ref="mesh" /></ACExtension><i xs.n="editLevel">{}</i><i xs.n="maxBindCount">3</i>
<BindMethod xs.n="bindMethod" v="LINE_AND_DIRECTION" /><carray_list xs.n="controlPoints" count="0" />
<carray_list xs.n="controlCurves" count="0" /><carray_list xs.n="targetPoints" count="0" />
<array_list xs.n="subArtMeshGuids" count="0" /></CControllerExtension>"#,
            p.level
        );
        let made = self.build(&text, &[("id", id), ("mesh", m)])?;
        self.o[x] = self.o[made].clone();
        self.set_list(x, "controlPoints", points)?;
        self.set_list(x, "controlCurves", vec![curve])?;

        let observer = match self.extension(m, "CTopologyObserverExtension") {
            Some(o) => o,
            None => {
                let id = self.new_guid("CExtensionGuid");
                let o = self.build(
                    r#"<CTopologyObserverExtension><ACExtension xs.n="super"><CExtensionGuid xs.n="guid" xs.ref="id" />
<CArtMeshSource xs.n="_owner" xs.ref="mesh" /></ACExtension><carray_list xs.n="observers" count="0" /></CTopologyObserverExtension>"#,
                    &[("id", id), ("mesh", m)],
                )?;
                self.append(m, "_extensions", o)?;
                o
            }
        };
        self.append(observer, "observers", x)?;
        self.append(m, "_extensions", x)?;
        self.bind_path(x)
    }

    /// Meshes that a path moves, its own one first.
    fn followers(&self, x: Node) -> Result<Vec<Node>, Error> {
        let mut out = vec![self.need(x, "_owner")?];
        let guids = self.items(x, "subArtMeshGuids").into_iter();
        let guids: Vec<&str> = guids.map(|g| self.uuid(g)).collect();
        let all = self.table("drawableSourceSet", "_sources").into_iter();
        let meshes = all.filter(|m| self.tag(*m) == "CArtMeshSource");
        out.extend(meshes.filter(|m| guids.contains(&self.guid(*m, "guid"))));
        Ok(out)
    }

    fn remove_path(&mut self, mesh: Node, x: Node) {
        let mut meshes = self.followers(x).unwrap_or_default();
        meshes.push(mesh);
        for m in meshes {
            if let Some(o) = self.extension(m, "CTopologyObserverExtension") {
                self.retain(o, "observers", |_, w| w != x);
            }
            self.retain(m, "_extensions", |e, w| {
                let idle = e.tag(w) == "CTopologyObserverExtension";
                w != x && !(idle && e.items(w, "observers").is_empty())
            });
        }
    }

    /// Delete the path of a level, or all of them. Returns how many went.
    pub fn delete_path(&mut self, mesh: &str, level: Option<i32>) -> Result<usize, Error> {
        let m = self.art_mesh(mesh)?;
        let mut gone = 0;
        for x in self.path_nodes(m) {
            if level.is_none_or(|l| self.number(x, "editLevel") == Ok(l)) {
                self.remove_path(m, x);
                gone += 1;
            }
        }
        match gone {
            0 => fail(format!("{mesh} has no such deform path")),
            n => Ok(n),
        }
    }

    /// Say again which vertices follow which places of the lines.
    pub(crate) fn bind_path(&mut self, x: Node) -> Result<(), Error> {
        let meshes = self.followers(x)?;
        let places = self.places(meshes[0])?;
        let controls = self.items(x, "controlPoints");
        let mut spots = Vec::new();
        for p in &controls {
            let at = self.control_place(*p, &places)?;
            for name in ["pointOnCanvasForRecovery", "posOnLocalOfDefaultKeyform"] {
                if let Some(v) = self.get(*p, name) {
                    self.set_f32(v, "x", at[0]);
                    self.set_f32(v, "y", at[1]);
                }
            }
            spots.push(at);
        }
        // Lines with the numbers of their control points.
        let mut lines = Vec::new();
        let mut free: Vec<usize> = (0..controls.len()).collect();
        for c in self.items(x, "controlCurves") {
            let points = self.items(c, "_curvePoints").into_iter();
            let number = |p: Node| controls.iter().position(|q| *q == p);
            let on: Vec<usize> = points.filter_map(number).collect();
            free.retain(|i| !on.contains(i));
            let at: Vec<Point> = on.iter().map(|i| spots[*i]).collect();
            let corner = |i: &usize| self.flag(controls[*i], "isCorner");
            let corners: Vec<bool> = on.iter().map(corner).collect();
            if let Some(path) = Path::new(&at, &corners, !self.flag(c, "isOpen")) {
                lines.push((self.need(c, "curveId")?, on, path));
            }
        }
        let most = self.number::<usize>(x, "maxBindCount")?.max(1);
        let mut targets = Vec::new();
        let mut effects_on_owner: Vec<Vec<(Guide, f32)>> = Vec::new();
        for (k, m) in meshes.iter().enumerate() {
            let form = self.base_form(*m)?;
            let names = [
                ("coord", self.need(form, "coordType")?),
                ("form", form),
                ("positions", self.need(form, "positions")?),
                ("mesh", *m),
                ("guid", self.need(*m, "guid")?),
            ];
            let uids = self.point_ids(*m)?;
            for (i, v) in self.places(*m)?.into_iter().enumerate() {
                let far = |p: Point| (p[0] - v[0]).hypot(p[1] - v[1]);
                let mut near: Vec<(f32, Point, Guide)> = Vec::new();
                for f in &free {
                    near.push((far(spots[*f]), spots[*f], Guide::Free(*f)));
                }
                for (n, (.., path)) in lines.iter().enumerate() {
                    let (t, d) = path.nearest(v);
                    near.push((d, path.at(t), Guide::Curve(n, t)));
                }
                near.sort_by(|a, b| a.0.total_cmp(&b.0));
                near.truncate(2 * most);
                let guides: Vec<(f32, Point)> = near.iter().map(|(d, p, _)| (*d, *p)).collect();
                let weights = shares(v, &guides);
                let mut effects = String::new();
                let mut known = names.to_vec();
                let labels: Vec<String> = (0..near.len()).map(|n| format!("e{n}")).collect();
                let mut own = Vec::new();
                for ((label, (d, p, guide)), w) in labels.iter().zip(&near).zip(weights) {
                    if w == 0.0 {
                        continue;
                    }
                    own.push((*guide, w));
                    let effector = match guide {
                        Guide::Free(f) => {
                            known.push((label, controls[*f]));
                            format!(r#"<CControllerPoint xs.n="effectorPt" xs.ref="{label}" />"#)
                        }
                        Guide::Curve(n, t) => {
                            known.push((label, lines[*n].0));
                            let [t, d, x, y] = [*t, *d, p[0], p[1]].map(java_f32);
                            format!(
                                r#"<PointOnCurve xs.n="effectorPt"><CControllerCurveGuid xs.n="curveId" xs.ref="{label}" />
<f xs.n="totalT">{t}</f><f xs.n="distance">{d}</f><GVector2 xs.n="_posOnLocal"><f xs.n="x">{x}</f><f xs.n="y">{y}</f></GVector2></PointOnCurve>"#
                            )
                        }
                    };
                    let w = java_f32(w);
                    effects += &format!(r#"<Effect>{effector}<f xs.n="weight">{w}</f></Effect>"#);
                }
                let text = format!(
                    r#"<TargetPoint><MeshPointRef xs.n="_point"><l xs.n="pointUid">{}</l><CoordType xs.n="coordType" xs.ref="coord" />
<CArtMeshForm xs.n="keyForm" xs.ref="form" /><float-array xs.n="positions" xs.ref="positions" /><i xs.n="step">0</i>
<CArtMeshSource xs.n="_artMeshSource" xs.ref="mesh" /><i xs.n="_index">{i}</i><CDrawableGuid xs.n="artMeshGuid" xs.ref="guid" /></MeshPointRef>
<carray_list xs.n="effects" count="{}">{effects}</carray_list></TargetPoint>"#,
                    uids.get(i).copied().unwrap_or(i as i64),
                    own.len()
                );
                targets.push(self.build(&text, &known)?);
                if k == 0 {
                    effects_on_owner.push(own);
                }
            }
        }
        self.set_list(x, "targetPoints", targets)?;

        // How far each control point moves the triangle it lies in.
        for (i, p) in controls.iter().enumerate() {
            let t = self.need(*p, "pointInTriangle")?;
            let mut total = 0.0f32;
            for k in 1..=3 {
                let corner: usize = self.number(t, &format!("ptIndex{k}"))?;
                for (guide, w) in effects_on_owner.get(corner).into_iter().flatten() {
                    total += w * match guide {
                        Guide::Free(f) => f32::from(u8::from(*f == i)),
                        Guide::Curve(n, t) => {
                            let on = &lines[*n].1;
                            // The reference does not see that a closed line
                            // goes on at its first point.
                            let (k, rest) = (t.floor() as usize, t.fract());
                            let rest = if k + 1 < on.len() { rest } else { 0.0 };
                            let share = |k: usize, w: f32| {
                                if on.get(k) == Some(&i) { w } else { 0.0 }
                            };
                            share(k, 1.0 - rest) + share(k + 1, rest)
                        }
                    };
                }
            }
            self.set_f32(*p, "totalEffectToPointInTriangle", total);
        }
        Ok(())
    }

    /// Paths that a change of this mesh concerns, with the places of their
    /// control points on the mesh at rest when it carries them.
    pub(crate) fn paths_on(&self, mesh: Node) -> Result<Vec<(Node, Vec<Point>)>, Error> {
        let Some(o) = self.extension(mesh, "CTopologyObserverExtension") else {
            return Ok(Vec::new());
        };
        let rest = self.floats(self.need(mesh, "positions")?);
        let mut out = Vec::new();
        for x in self.items(o, "observers") {
            let mut spots = Vec::new();
            if self.need(x, "_owner")? == mesh {
                for p in self.items(x, "controlPoints") {
                    spots.push(self.control_place(p, rest.as_chunks::<2>().0)?);
                }
            }
            out.push((x, spots));
        }
        Ok(out)
    }

    /// Put the control points back after the mesh got other points.
    pub(crate) fn restore_paths(
        &mut self,
        mesh: Node,
        paths: &[(Node, Vec<Point>)],
    ) -> Result<(), Error> {
        let rest = self.floats(self.need(mesh, "positions")?);
        let triangles = self.triangles_of(mesh)?;
        for (x, spots) in paths {
            for (p, at) in self.items(*x, "controlPoints").into_iter().zip(spots) {
                let w = locate(rest.as_chunks::<2>().0, &triangles, *at);
                let w = w.ok_or_else(|| Error("a mesh has no area".into()))?;
                let t = self.need(p, "pointInTriangle")?;
                for (k, (c, w)) in w.corners.iter().zip(w.weights).enumerate() {
                    self.set_i32(t, &format!("ptIndex{}", k + 1), *c as i32);
                    self.set_f32(t, &format!("weight{}", k + 1), w as f32);
                }
            }
            self.bind_path(*x)?;
        }
        Ok(())
    }

    /// Paths mention the points of the form at the defaults. After an edit of
    /// this form it has another list, which they have to mention instead.
    pub(crate) fn refresh_paths(&mut self) -> Result<(), Error> {
        let mut lists: HashMap<Node, Node> = HashMap::new();
        for m in self.table("drawableSourceSet", "_sources") {
            for x in self.path_nodes(m) {
                for t in self.items(x, "targetPoints") {
                    let p = self.need(t, "_point")?;
                    let form = self.need(p, "keyForm")?;
                    let now = match lists.get(&form) {
                        Some(n) => *n,
                        None => {
                            let n = self.need(form, "positions")?;
                            lists.insert(form, n);
                            n
                        }
                    };
                    if self.get(p, "positions") != Some(now) {
                        self.o.set_field(p, "positions", now);
                    }
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Bindings that the reference stored are found again. It bound at the pose
    /// of that moment, so only vertices that are still there can be compared.
    #[test]
    fn bindings_are_those_of_the_reference() {
        let samples = concat!(env!("CARGO_MANIFEST_DIR"), "/../../re-cache/samples/proj/");
        let Ok(data) = std::fs::read(format!("{samples}ren_en/ren_t01.cmo3")) else {
            eprintln!("no sample, skipped");
            return;
        };
        let mut e = Editor::open(&data).unwrap();
        let read = |e: &Editor, x: Node| -> Vec<(i64, f32, f32, Point)> {
            let mut out = Vec::new();
            for t in e.items(x, "targetPoints") {
                let uid = e.number(e.need(t, "_point").unwrap(), "pointUid").unwrap();
                let effects = e.items(t, "effects");
                assert_eq!(effects.len(), 1);
                let p = e.need(effects[0], "effectorPt").unwrap();
                let at = e.need(p, "_posOnLocal").unwrap();
                let number = |n, f| e.number::<f32>(n, f).unwrap();
                let place = [number(at, "x"), number(at, "y")];
                out.push((uid, number(p, "totalT"), number(p, "distance"), place));
            }
            out
        };
        let (mut same, mut all, mut paths) = (0, 0, 0);
        for m in e.table("drawableSourceSet", "_sources") {
            for x in e.path_nodes(m) {
                // Some are stored without bindings.
                let targets = e.items(x, "targetPoints");
                if targets.iter().any(|t| e.items(*t, "effects").is_empty()) {
                    continue;
                }
                let old = read(&e, x);
                let effect = |e: &Editor| -> Vec<f32> {
                    let points = e.items(x, "controlPoints").into_iter();
                    let one = |p| e.number(p, "totalEffectToPointInTriangle").unwrap();
                    points.map(one).collect()
                };
                let old_effect = effect(&e);
                e.bind_path(x).unwrap();
                let new = read(&e, x);
                assert_eq!(old.len(), new.len());
                paths += 1;
                let mut equal = 0;
                for (a, b) in old.iter().zip(&new) {
                    assert_eq!(a.0, b.0);
                    all += 1;
                    let near = (a.3[0] - b.3[0]).hypot(a.3[1] - b.3[1]) < 0.02;
                    if near && (a.1 - b.1).abs() < 1e-3 && (a.2 - b.2).abs() < 0.02 {
                        equal += 1;
                    }
                }
                same += equal;
                if equal == old.len() {
                    for (a, b) in old_effect.iter().zip(effect(&e)) {
                        assert!((a - b).abs() < 0.01 || *a == -1.0, "{a} {b}");
                    }
                }
            }
        }
        assert!(paths > 30 && same > 900, "{same} of {all} in {paths} paths");
    }
}
