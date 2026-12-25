//! Soft bending of long things like hair and arms: a chain of rotation
//! deformers along a line, and a mesh cut into pieces that follow them, with
//! glue between neighbours. Rules:
//! `docs/reverse-engineering/17-glue-paths-physics.md`, part 2.

use std::collections::{HashMap, HashSet};

use l2d_project::path::{Bend, Path};
use l2d_xml::Node;

use crate::parameters::{Change, Place};
use crate::{Editor, Error, fail, next_free};

/// A new chain, from the root to the tip.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Chain {
    pub part: String,
    pub deformers: Vec<String>,
    pub group: Option<String>,
    pub parameters: Vec<String>,
}

/// A mesh cut along a chain.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Skinned {
    pub part: String,
    pub meshes: Vec<String>,
    pub glues: Vec<String>,
    /// Edges between two pieces that are not glued at both ends.
    pub gaps: usize,
}

/// Bending of points along a line on the canvas.
#[derive(Debug, Clone, PartialEq)]
pub struct Bending {
    /// Without it the deform path of the mesh.
    pub path: Option<Vec<[f32; 2]>>,
    pub to: Bent,
    /// Beyond this many pixels points are only moved, not turned.
    pub width: f32,
    /// Share of the width that turns fully, 0 to 1.
    pub hardness: f32,
}

/// What becomes of a line.
#[derive(Debug, Clone, PartialEq)]
pub enum Bent {
    /// New places of its points.
    To(Vec<[f32; 2]>),
    /// Its end turns by this many degrees, clockwise on the screen, and what is
    /// before it less and less. A share of its length at the start stays.
    By { degrees: f32, from: f32 },
}

impl Bent {
    fn line(&self, line: &[Point]) -> Vec<Point> {
        let (degrees, from) = match self {
            Bent::To(to) => return to.clone(),
            Bent::By { degrees, from } => (*degrees, *from),
        };
        let steps: Vec<Point> = line
            .windows(2)
            .map(|p| [p[1][0] - p[0][0], p[1][1] - p[0][1]])
            .collect();
        let middles: Vec<f32> = steps
            .iter()
            .scan(0.0, |far, d| {
                let long = d[0].hypot(d[1]);
                *far += long;
                Some(*far - long / 2.0)
            })
            .collect();
        let first = middles.first().copied().unwrap_or_default();
        let whole = middles.last().copied().unwrap_or_default() - first;
        let mut out: Vec<Point> = line.first().copied().into_iter().collect();
        for (d, middle) in steps.iter().zip(&middles) {
            let share = if whole > 0.0 {
                (middle - first) / whole
            } else {
                1.0
            };
            let share = ((share - from) / (1.0 - from)).max(0.0);
            let (sin, cos) = (degrees * share).to_radians().sin_cos();
            let [x, y] = out[out.len() - 1];
            out.push([x + d[0] * cos - d[1] * sin, y + d[0] * sin + d[1] * cos]);
        }
        out
    }
}

type Point = [f32; 2];

/// Degrees from up, clockwise on the screen.
fn heading(from: Point, to: Point) -> f32 {
    let d = [f64::from(to[0] - from[0]), f64::from(to[1] - from[1])];
    let turn = (d[1].atan2(d[0]) - (-1f64).atan2(0.0)).to_degrees();
    (if turn > 180.0 { turn - 360.0 } else { turn }) as f32
}

fn far(a: Point, b: Point) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// At most these many letters, for ids that are put together.
fn short(id: &str) -> String {
    id.chars().take(24).collect()
}

impl Editor {
    fn name_of(&self, n: Node) -> String {
        let name = self.text(n, "localName").filter(|n| !n.is_empty());
        name.unwrap_or(self.id(n)).to_owned()
    }

    /// Control points of the deform path of a mesh, on the canvas, with corner
    /// marks, and whether it is closed. The level of the path is the first one
    /// that has a curve.
    pub(crate) fn stored_path(
        &self,
        mesh: Node,
        places: &[Point],
    ) -> Result<(Vec<Point>, Vec<bool>, bool), Error> {
        let mut paths = self.path_nodes(mesh).into_iter();
        let curve = paths.find_map(|x| self.items(x, "controlCurves").first().copied());
        let lost = || Error(format!("{} has no deform path", self.id(mesh)));
        let curve = curve.ok_or_else(lost)?;
        let mut points = Vec::new();
        let mut corners = Vec::new();
        for p in self.items(curve, "_curvePoints") {
            points.push(self.control_place(p, places)?);
            corners.push(self.flag(p, "isCorner"));
        }
        Ok((points, corners, !self.flag(curve, "isOpen")))
    }

    /// Rotation deformers along a line, one at each point and one half way
    /// between two, each below the one before. The line runs from the root to
    /// the tip; without it, it is the deform path of the mesh, which runs the
    /// other way. With `angle` each gets a parameter that turns it this far.
    pub fn create_chain(
        &mut self,
        mesh: &str,
        line: Option<&[Point]>,
        angle: Option<f32>,
    ) -> Result<Chain, Error> {
        let m = self.art_mesh(mesh)?;
        let (points, corners) = match line {
            Some(p) => (p.to_vec(), Vec::new()),
            None => {
                let (mut p, mut c, _) = self.stored_path(m, &self.places(m)?)?;
                p.reverse();
                c.reverse();
                (p, c)
            }
        };
        let Some(path) = Path::new(&points, &corners, false) else {
            return fail("a chain needs at least two points");
        };
        if points.windows(2).any(|w| far(w[0], w[1]) < 0.01) {
            return fail("two points of the chain are at the same place");
        }
        let count = path.segments() * 2 + 1;
        let end = path.segments() as f32;
        let origins: Vec<Point> = (0..count).map(|i| path.at(i as f32 * 0.5)).collect();
        let parent = self.parent_deformer(m);
        let (outer, index) = self.place_of(m)?;
        let (outer_id, name) = (self.id(outer).to_owned(), self.name_of(m));
        let part = self.create_part(&format!("{name}(Rotation)"), None, Some(&outer_id), &[])?;
        let place = |i| Some((i, Some(outer_id.as_str())));
        if let Some((i, outer)) = place(index + 1) {
            self.move_object(&part, outer, i)?;
        }
        let part_node = self.thing(&part)?;

        let mut nodes = Vec::new();
        for i in 0..count {
            let (from, to) = match i + 1 < count {
                true => (origins[i], origins[i + 1]),
                false => (path.at(end - 0.01), path.at(end)),
            };
            let handle = match i + 1 < count {
                true => far(from, to),
                false => far(origins[i - 1], origins[i]),
            };
            let id = self.free_id(&format!("Rotation_{}_{}", i + 1, short(mesh)));
            let label = format!("Rotation{i}_{name}");
            let n = self.rotation(
                &id,
                &label,
                origins[i],
                heading(from, to),
                handle,
                handle / 2.0,
            )?;
            self.add_source("deformerSourceSet", n)?;
            self.put_in_part(n, part_node, i)?;
            self.set_target(n, None)?;
            nodes.push(n);
        }
        for i in (1..count).rev() {
            self.reparent(nodes[i], Some(nodes[i - 1]), false)?;
        }
        self.reparent(nodes[0], parent, false)?;
        for n in &nodes {
            for f in self.items(*n, "keyforms") {
                let turn: f32 = self.number(f, "angle")?;
                self.set_f32(*n, "baseAngle", turn);
                self.set_f32(f, "angle", 0.0);
            }
        }
        self.note_chain(&nodes)?;

        let deformers: Vec<String> = nodes.iter().map(|n| self.id(*n).to_owned()).collect();
        let mut out = Chain {
            part,
            deformers,
            ..Chain::default()
        };
        if let Some(angle) = angle {
            let group = self.create_group(&name, None)?;
            for (k, id) in out.deformers.iter().enumerate() {
                let used = self.used_ids();
                let change = Change {
                    id: Some(next_free(&format!("Param_Angle_{id}"), &used)),
                    name: Some(format!("[{k}]{name}")),
                    description: Some("Automatically generated parameters".into()),
                    min: Some(-angle),
                    max: Some(angle),
                    default: Some(0.0),
                    ..Change::default()
                };
                let p = self.create_parameter(&change, &Place::In(group.clone()))?;
                self.add_keys(id, &p, &crate::Keys::At(vec![-angle, 0.0, angle]))?;
                for v in [-angle, angle] {
                    let turn = crate::FormChange {
                        angle: Some(-v),
                        ..Default::default()
                    };
                    self.change_forms(id, &[(p.clone(), v)], &turn, None)?;
                }
                out.parameters.push(p);
            }
            out.group = Some(group);
        }
        Ok(out)
    }

    /// The first deformer remembers the line it came from.
    fn note_chain(&mut self, nodes: &[Node]) -> Result<(), Error> {
        let mut text = format!(
            r#"<CCurveForRotationDeformerExtension><ACExtension xs.n="super">
<CExtensionGuid xs.n="guid" xs.ref="guid" /><CRotationDeformerSource xs.n="_owner" xs.ref="owner" /></ACExtension>
<array_list xs.n="curveElements" count="{}">"#,
            nodes.len()
        );
        let names: Vec<String> = (0..nodes.len()).map(|i| format!("d{i}")).collect();
        for (i, name) in names.iter().enumerate() {
            text += &format!(
                r#"<CurveElement><CDeformerGuid xs.n="deformerGuid" xs.ref="{name}" />
<f xs.n="t_onCurve">{:?}</f><b xs.n="isCtrlPt">{}</b></CurveElement>"#,
                i as f32 * 0.5,
                i % 2 == 0
            );
        }
        text += "</array_list></CCurveForRotationDeformerExtension>";
        let guid = self.new_guid("CExtensionGuid");
        let mut known = vec![("guid", guid), ("owner", nodes[0])];
        for (name, n) in names.iter().zip(nodes) {
            known.push((name.as_str(), self.need(*n, "guid")?));
        }
        let x = self.build(&text, &known)?;
        self.append(nodes[0], "_extensions", x)
    }

    /// How much each deformer of a chain moves each point.
    fn chain_weights(&self, chain: &[Node], points: &[Point]) -> Result<Vec<Vec<f32>>, Error> {
        let values = self.defaults()?;
        let mut line = Vec::new();
        for d in chain {
            line.extend(self.outline(*d, &values)?.as_chunks::<2>().0);
        }
        let last = chain[chain.len() - 1];
        let handle: f32 = self.number(last, "handleLengthOnCanvas")?;
        let origin = line[line.len() - 1];
        // The handle points up in the space of the deformer.
        let mut tip = [0.0, -1.0];
        self.space(last, &values)?.to_canvas(&mut tip);
        let long = far(tip, origin);
        if long == 0.0 || !long.is_finite() {
            return fail(format!("{} has no direction", self.id(last)));
        }
        line.push([0, 1].map(|k| origin[k] + (tip[k] - origin[k]) / long * handle));
        let path = Path::new(&line, &[], false);
        let path = path.ok_or_else(|| Error("a chain needs two deformers".into()))?;
        let n = chain.len();
        Ok(points
            .iter()
            .map(|p| {
                let (t, _) = path.nearest(*p);
                let i = t.floor() as usize;
                let f = t - i as f32;
                let mut w = vec![0.0; n];
                if i >= n {
                    w[n - 1] = 1.0;
                } else if f < 0.5 {
                    if i > 0 {
                        w[i - 1] = 0.5 - f;
                        w[i] = 0.5 + f;
                    } else {
                        w[0] = 1.0;
                    }
                } else if i == n - 1 {
                    w[n - 1] = 1.0;
                } else {
                    w[i] = 1.5 - f;
                    w[i + 1] = f - 0.5;
                }
                w
            })
            .collect())
    }

    /// Cut a mesh into one piece for each deformer of a chain and glue the
    /// pieces together. The mesh itself stays, hidden.
    pub fn skin(&mut self, mesh: &str, deformers: &[String]) -> Result<Skinned, Error> {
        let m = self.art_mesh(mesh)?;
        let mut chain = Vec::new();
        for d in deformers {
            let n = self.thing(d)?;
            if self.tag(n) != "CRotationDeformerSource" {
                return fail(format!("{d} is no rotation deformer"));
            }
            chain.push((self.deformers_above(n).len(), n));
        }
        chain.sort_by_key(|(depth, _)| *depth);
        chain.dedup();
        let chain: Vec<Node> = chain.into_iter().map(|(_, n)| n).collect();
        if chain.len() < 2 {
            return fail("skinning needs at least two rotation deformers");
        }
        let places = self.places(m)?;
        let uids = self.point_ids(m)?;
        if uids.len() != places.len() {
            return fail(format!("{mesh} has points without a number"));
        }
        let weights = self.chain_weights(&chain, &places)?;
        let triangles = self.triangles_of(m)?;

        // Triangles go to the deformer that moves them most.
        let mut owned: Vec<Vec<usize>> = vec![Vec::new(); chain.len()];
        for t in triangles.as_chunks::<3>().0 {
            let sum = |i: usize| t.iter().map(|p| weights[*p][i]).sum::<f32>();
            let mut best = 0;
            for i in 1..chain.len() {
                if sum(i) > sum(best) {
                    best = i;
                }
            }
            owned[best].extend(t);
        }

        let (outer, index) = self.place_of(m)?;
        let (outer_id, name) = (self.id(outer).to_owned(), self.name_of(m));
        let order: i32 = self.number(self.base_form(m)?, "drawOrder")?;
        let part_id = self.free_id(&format!("{}_Skinning", short(mesh)));
        let title = format!("{name}(Skinning)");
        let part = self.create_part(&title, Some(&part_id), Some(&outer_id), &[])?;
        self.move_object(&part, Some(&outer_id), index + 1)?;
        let part_node = self.thing(&part)?;
        for f in self.items(part_node, "keyforms") {
            self.set_i32(f, "drawOrder", order);
        }

        let mut out = Skinned {
            part: part.clone(),
            ..Skinned::default()
        };
        let mut nodes = Vec::new();
        for (i, d) in chain.iter().enumerate() {
            let made = self.duplicate(&[mesh.to_owned()], false, None)?;
            let Some((_, id)) = made.into_iter().next() else {
                return fail(format!("{mesh} cannot be copied"));
            };
            self.move_object(&id, Some(&part), i)?;
            let n = self.thing(&id)?;
            self.set_text(n, "localName", "s", format!("{name}[{i}]"));
            self.retain(n, "_extensions", |e, x| {
                !matches!(
                    e.tag(x),
                    "CControllerExtension" | "CTopologyObserverExtension"
                )
            });
            if let Some(x) = self.extension(n, "CEditableMeshExtension") {
                self.set_flag(x, "isLocked", true);
            }
            self.reparent(n, Some(*d), false)?;
            let used: HashSet<usize> = owned[i].iter().copied().collect();
            let keep: Vec<usize> = (0..places.len())
                .filter(|v| weights[*v][i] >= 1e-6 || used.contains(v))
                .collect();
            self.keep_points(n, &keep, &owned[i])?;
            out.meshes.push(id);
            nodes.push(n);
        }
        let mut glued = Vec::new();
        for i in 0..chain.len() - 1 {
            let (mut ids, mut pair_weights) = (Vec::new(), Vec::new());
            let mut held = HashSet::new();
            for (v, w) in weights.iter().enumerate() {
                let (a, b) = (w[i], w[i + 1]);
                if a + b > 0.5 && a > 0.001 && b > 0.001 {
                    ids.extend([uids[v], uids[v]]);
                    pair_weights.extend([b / (a + b), a / (a + b)]);
                    held.insert(v);
                }
            }
            glued.push(held);
            if ids.is_empty() {
                continue;
            }
            let values = self.defaults()?;
            let [p, q] = [
                self.outline(chain[i], &values)?,
                self.outline(chain[i + 1], &values)?,
            ];
            let middle = [(p[0] + q[0]) * 0.5, (p[1] + q[1]) * 0.5];
            let id = self.free_id(&format!("Glue_{i}_{}_", i + 1));
            let label = format!("Glue_{i}_{}", i + 1);
            let g = self.create_glue([nodes[i], nodes[i + 1]], &id, &label, middle)?;
            self.set_pairs(g, &ids, &pair_weights);
            self.move_object(&id, Some(&part), chain.len() + out.glues.len())?;
            out.glues.push(id);
        }

        // An edge of two pieces opens unless both its ends are glued.
        let mut edges: HashMap<[usize; 2], Vec<usize>> = HashMap::new();
        for (i, all) in owned.iter().enumerate() {
            for t in all.as_chunks::<3>().0 {
                for e in [[t[0], t[1]], [t[1], t[2]], [t[2], t[0]]] {
                    let key = [e[0].min(e[1]), e[0].max(e[1])];
                    edges.entry(key).or_default().push(i);
                }
            }
        }
        out.gaps = edges
            .iter()
            .filter(|(e, owners)| match owners.as_slice() {
                [a, b] if a != b => {
                    let (a, b) = (a.min(b), a.max(b));
                    a + 1 != *b || !e.iter().all(|v| glued[*a].contains(v))
                }
                _ => false,
            })
            .count();
        self.set_flag(m, "isVisible", false);
        Ok(out)
    }

    /// Only some points of a mesh, with these triangles between them.
    pub(crate) fn keep_points(
        &mut self,
        mesh: Node,
        keep: &[usize],
        triangles: &[usize],
    ) -> Result<(), Error> {
        let lost = || Error("a mesh has a list that does not fit to its points".into());
        let mut numbers = HashMap::new();
        for (new, old) in keep.iter().enumerate() {
            numbers.insert(*old, new as i64);
        }
        let edit = self.editable_mesh(mesh)?;
        let mut arrays = vec![(mesh, "uvs"), (mesh, "positions"), (edit, "point")];
        arrays.extend(
            self.items(mesh, "keyforms")
                .into_iter()
                .map(|f| (f, "positions")),
        );
        for (holder, name) in arrays {
            let old = self.floats(self.need(holder, name)?);
            let points = old.as_chunks::<2>().0;
            let new: Option<Vec<Point>> = keep.iter().map(|i| points.get(*i).copied()).collect();
            let new = self.new_floats(&new.ok_or_else(lost)?.concat());
            self.o.set_field(holder, name, new);
        }
        for (name, tag) in [("pointUid", "int-array"), ("pointPriority", "byte-array")] {
            if !self.has(edit, name) {
                continue;
            }
            let old = self.integers(edit, name)?;
            let new: Option<Vec<i64>> = keep.iter().map(|i| old.get(*i).copied()).collect();
            self.set_integers(edit, name, tag, &new.ok_or_else(lost)?);
        }
        let edges = self.integers(edit, "edge")?;
        let kinds = self.integers(edit, "edgePriority")?;
        let (mut new_edges, mut new_kinds) = (Vec::new(), Vec::new());
        for (e, kind) in edges.as_chunks::<2>().0.iter().zip(kinds) {
            let ends = e.map(|p| numbers.get(&(p as usize)).copied());
            if let [Some(a), Some(b)] = ends {
                new_edges.extend([a, b]);
                new_kinds.push(kind);
            }
        }
        self.set_integers(edit, "edge", "short-array", &new_edges);
        self.set_integers(edit, "edgePriority", "byte-array", &new_kinds);
        let indices: Option<Vec<i64>> = triangles.iter().map(|i| numbers.get(i).copied()).collect();
        self.set_integers(mesh, "indices", "int-array", &indices.ok_or_else(lost)?);
        Ok(())
    }

    /// Bend objects along a line, in the forms at some keys. Everything near
    /// the line turns with it. Returns the number of forms.
    pub fn bend(&mut self, id: &str, at: &[(String, f32)], b: &Bending) -> Result<usize, Error> {
        let n = self.thing(id)?;
        if !(1.0..=10000.0).contains(&b.width) || !(0.0..=1.0).contains(&b.hardness) {
            return fail("the width lies between 1 and 10000, the hardness between 0 and 1");
        }
        if let Bent::By { degrees, from } = b.to
            && !(degrees.is_finite() && (0.0..1.0).contains(&from))
        {
            return fail("from is a share of the line: at least 0 and less than 1");
        }
        let forms = self.forms_at(n, at)?;
        let defaults = self.defaults()?;
        let parent = self.parent_deformer(n);
        for (keys, form) in &forms {
            let Some(array) = self.get(*form, "positions") else {
                return fail(format!("{id} has no points to bend"));
            };
            let mut values = defaults.clone();
            values.extend(keys.clone());
            let space = parent.map(|p| self.space(p, &values)).transpose()?;
            let mut points = self.floats(array);
            if let Some(s) = &space {
                s.to_canvas(&mut points);
            }
            let (points, _) = points.as_chunks_mut::<2>();
            let (from, corners, closed) = match &b.path {
                Some(p) => (p.clone(), Vec::new(), false),
                None => self.stored_path(n, points)?,
            };
            let to = b.to.line(&from);
            if from.len() != to.len() {
                return fail(format!(
                    "the line has {} points and {} new places",
                    from.len(),
                    to.len()
                ));
            }
            let lines = [&from, &to].map(|p| Path::new(p, &corners, closed));
            let [Some(from), Some(to)] = lines else {
                return fail("a line needs at least two points");
            };
            let bend = Bend::new(from, to, b.width, b.hardness);
            let bend = bend.ok_or_else(|| Error("both lines need the same points".into()))?;
            let mut points: Vec<f32> = points.iter().flat_map(|p| bend.apply(*p)).collect();
            if points.iter().any(|v| !v.is_finite()) {
                return fail(format!("{id} cannot be bent like this"));
            }
            if let Some(s) = &space {
                s.from_canvas(&mut points);
            }
            self.put_points(*form, &points);
        }
        Ok(forms.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(name: &str) -> Option<Editor> {
        let samples = concat!(env!("CARGO_MANIFEST_DIR"), "/../../re-cache/samples/proj/");
        let data = std::fs::read(format!("{samples}{name}")).ok();
        if data.is_none() {
            eprintln!("no sample, skipped");
        }
        let data = data?;
        Some(Editor::open(&data).unwrap())
    }

    /// Bindings of deform paths name points of the line; ours are the same.
    #[test]
    fn lines_are_those_of_the_reference() {
        let Some(e) = sample("ren_en/ren_t01.cmo3") else {
            return;
        };
        let (mut count, mut worst) = (0, 0.0f32);
        for m in e.table("drawableSourceSet", "_sources") {
            for x in e.items(m, "_extensions") {
                let mut lines = HashMap::new();
                for c in e.items(x, "controlCurves") {
                    let points: Vec<Point> = e
                        .items(c, "_curvePoints")
                        .into_iter()
                        .map(|p| {
                            let at = e.need(p, "posOnLocalOfDefaultKeyform").unwrap();
                            [e.number(at, "x").unwrap(), e.number(at, "y").unwrap()]
                        })
                        .collect();
                    if let Some(path) = Path::new(&points, &[], !e.flag(c, "isOpen")) {
                        lines.insert(e.guid(c, "curveId").to_owned(), path);
                    }
                }
                for t in e.items(x, "targetPoints") {
                    for effect in e.items(t, "effects") {
                        let p = e.need(effect, "effectorPt").unwrap();
                        let Some(path) = lines.get(e.guid(p, "curveId")) else {
                            continue;
                        };
                        let at = e.need(p, "_posOnLocal").unwrap();
                        let q = [e.number(at, "x").unwrap(), e.number(at, "y").unwrap()];
                        worst = worst.max(far(path.at(e.number(p, "totalT").unwrap()), q));
                        count += 1;
                    }
                }
            }
        }
        assert!(count > 2000, "{count}");
        assert!(worst < 1e-3, "{worst}");
    }

    /// The sample has meshes that the reference cut, next to the hidden ones
    /// they were made from.
    #[test]
    fn pieces_are_those_of_the_reference() {
        let Some(mut e) = sample("hiyori_en/hiyori_pro/hiyori_pro_t11.cmo3") else {
            return;
        };
        for (mesh, first) in [
            ("ArtMesh54", 124),
            ("ArtMesh55", 0),
            ("ArtMesh61", 0),
            ("ArtMesh62", 0),
        ] {
            let part = e.thing(&format!("{mesh}_Skinning")).unwrap();
            let things = e.things();
            let inside: Vec<Node> = e
                .items(part, "_childGuids")
                .into_iter()
                .filter_map(|c| {
                    things
                        .iter()
                        .find(|t| e.guid(**t, "guid") == e.uuid(c))
                        .copied()
                })
                .collect();
            let of = |class: &str| -> Vec<Node> {
                inside
                    .iter()
                    .copied()
                    .filter(|n| e.tag(*n) == class)
                    .collect()
            };
            let (old, old_glues) = (of("CArtMeshSource"), of("CGlueSource"));
            assert!(first == 0 || e.id(old[0]) == format!("ArtMesh{first}"));
            let chain: Vec<String> = (1..=7).map(|i| format!("Rotation_{i}_{mesh}")).collect();
            let made = e.skin(mesh, &chain).unwrap();
            assert_eq!((made.meshes.len(), made.glues.len(), made.gaps), (7, 6, 0));

            // The same points in the same triangles.
            for (a, b) in old.iter().zip(&made.meshes) {
                let b = e.thing(b).unwrap();
                let look = |n: Node| {
                    let ids = e.point_ids(n).unwrap();
                    let mut points = ids.clone();
                    points.sort();
                    let mut triangles: Vec<Vec<i64>> = Vec::new();
                    for t in e.triangles_of(n).unwrap().as_chunks::<3>().0 {
                        let mut t = t.map(|i| ids[i]).to_vec();
                        t.sort();
                        triangles.push(t);
                    }
                    triangles.sort();
                    (points, triangles)
                };
                assert_eq!(look(*a), look(b), "{mesh}");
                let places = e.places(b).unwrap();
                let ids = e.point_ids(*a).unwrap();
                for (id, p) in e.point_ids(b).unwrap().iter().zip(places) {
                    let i = ids.iter().position(|x| x == id).unwrap();
                    assert!(far(e.places(*a).unwrap()[i], p) < 0.05, "{mesh}");
                }
            }
            for (a, b) in old_glues.iter().zip(&made.glues) {
                let b = e.thing(b).unwrap();
                let look = |n: Node| {
                    let ids = e.integers(n, "bindVertexUids").unwrap();
                    let weights = e.floats(e.need(n, "weights").unwrap());
                    let pairs = ids.as_chunks::<2>().0.iter().copied();
                    let mut all: Vec<([i64; 2], [f32; 2])> = pairs
                        .zip(weights.as_chunks::<2>().0.iter().copied())
                        .collect();
                    all.sort_by_key(|(ids, _)| *ids);
                    all
                };
                let (a, b) = (look(*a), look(b));
                assert_eq!(a.len(), b.len(), "{mesh}");
                for (a, b) in a.iter().zip(&b) {
                    assert_eq!(a.0, b.0);
                    assert!((a.1[0] - b.1[0]).abs() < 1e-5, "{mesh}: {a:?} {b:?}");
                }
            }
        }
    }

    #[test]
    fn chains_are_those_of_the_reference() {
        let Some(mut e) = sample("hiyori_en/hiyori_pro/hiyori_pro_t11.cmo3") else {
            return;
        };
        for mesh in ["ArtMesh54", "ArtMesh55", "ArtMesh61", "ArtMesh62"] {
            let made = e.create_chain(mesh, None, Some(45.0)).unwrap();
            assert_eq!((made.deformers.len(), made.parameters.len()), (7, 7));
            let values = e.defaults().unwrap();
            for (i, id) in made.deformers.iter().enumerate() {
                let new = e.thing(id).unwrap();
                let old = e.thing(&format!("Rotation_{}_{mesh}", i + 1)).unwrap();
                let origin = |n| *e.outline(n, &values).unwrap().first_chunk::<2>().unwrap();
                // An older version drew slightly different lines.
                let d = far(origin(old), origin(new));
                assert!(d < 1.5, "{id}: {d}");
                let number = |n, f| e.number::<f32>(n, f).unwrap();
                let turn = number(old, "baseAngle") - number(new, "baseAngle");
                let turn = (turn + 180.0).rem_euclid(360.0) - 180.0;
                assert!(turn.abs() < 0.5, "{id}: {turn}");
                let forms = |n| -> Vec<f32> {
                    let all = e.cell_keys(n).unwrap().into_iter();
                    all.map(|(_, f)| number(f, "angle")).collect()
                };
                assert_eq!(forms(old), forms(new));
            }
        }
    }
}
