//! Changing the points and edges of finished meshes. Forms at all keys and the
//! place of the picture follow. Rules:
//! `docs/reverse-engineering/18-mesh-editing-and-rotation.md`, part 1.

use std::collections::{HashMap, HashSet};

use l2d_project::path::Path;
use l2d_xml::Node;

use crate::meshing::{MeshData, locate};
use crate::{Editor, Error, fail};

type Point = [f32; 2];
type Edge = [usize; 2];

/// Changes of a mesh. Places are on the canvas at the default values. Numbers
/// are those from before the edit; new points go on counting from there.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MeshEdit {
    pub delete: Vec<usize>,
    pub moves: Vec<(usize, Point)>,
    pub add: Vec<Point>,
    pub disconnect: Vec<Edge>,
    pub connect: Vec<Edge>,
    /// Forget all inner edges and connect the points anew.
    pub rebuild: bool,
}

/// A mesh as it is on the canvas at the default values.
#[derive(Debug, Clone, PartialEq)]
pub struct MeshView {
    pub points: Vec<Point>,
    /// The border comes first.
    pub border: Vec<Edge>,
    /// Edges that were set, not those that only complete the triangles.
    pub inner: Vec<Edge>,
    pub triangles: Vec<[usize; 3]>,
}

/// How points lie along a line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Strip {
    /// Points on both sides in turns.
    #[default]
    Two,
    /// Points on the line and on both sides.
    Three,
}

fn pair(a: usize, b: usize) -> Edge {
    [a.min(b), a.max(b)]
}

/// Edges that only one triangle has.
fn border(triangles: &[[usize; 3]]) -> Vec<Edge> {
    let mut count: HashMap<Edge, usize> = HashMap::new();
    let sides = |t: &[usize; 3]| [pair(t[0], t[1]), pair(t[1], t[2]), pair(t[2], t[0])];
    for e in triangles.iter().flat_map(sides) {
        *count.entry(e).or_default() += 1;
    }
    let mut seen = HashSet::new();
    let all = triangles.iter().flat_map(sides);
    all.filter(|e| count[e] == 1 && seen.insert(*e)).collect()
}

fn crosses([a, b]: [Point; 2], [c, d]: [Point; 2]) -> bool {
    let side = |a: Point, b: Point, p: Point| {
        let v = |q: Point| [f64::from(q[0] - a[0]), f64::from(q[1] - a[1])];
        let (u, w) = (v(b), v(p));
        u[0] * w[1] - u[1] * w[0]
    };
    side(a, b, c) * side(a, b, d) < 0.0 && side(c, d, a) * side(c, d, b) < 0.0
}

/// How far a point is from a line between two others.
fn away(p: Point, a: Point, b: Point) -> f32 {
    let d = [b[0] - a[0], b[1] - a[1]];
    let long = d[0] * d[0] + d[1] * d[1];
    let t = match long {
        0.0 => 0.0,
        l => (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / l).clamp(0.0, 1.0),
    };
    (a[0] + d[0] * t - p[0]).hypot(a[1] + d[1] * t - p[1])
}

fn inside(p: Point, points: &[Point], triangles: &[[usize; 3]]) -> bool {
    let turn = |a: Point, b: Point| (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]);
    triangles.iter().any(|t| {
        let [a, b, c] = t.map(|i| points[i]);
        let s = [turn(a, b), turn(b, c), turn(c, a)];
        s.iter().all(|v| *v >= 0.0) || s.iter().all(|v| *v <= 0.0)
    })
}

impl Editor {
    fn mesh_data(&self, n: Node) -> Result<MeshData, Error> {
        let edit = self.editable_mesh(n)?;
        let points = self.floats(self.need(edit, "point")?);
        let edges = self.integers(edit, "edge")?;
        let kinds = self.integers(edit, "edgePriority")?;
        let edges = edges
            .as_chunks::<2>()
            .0
            .iter()
            .map(|e| e.map(|i| i as usize));
        Ok(MeshData {
            points: points.as_chunks::<2>().0.to_vec(),
            // What a triangulation added is made again.
            edges: edges.zip(kinds).filter(|(_, k)| *k > 10).collect(),
            uids: Some(self.point_ids(n)?),
        })
    }

    fn triples(&self, n: Node) -> Result<Vec<[usize; 3]>, Error> {
        Ok(self.triangles_of(n)?.as_chunks::<3>().0.to_vec())
    }

    /// From the mesh at rest to the canvas at the default values.
    pub(crate) fn to_shown(&self, n: Node, at: &[Point]) -> Result<Vec<Point>, Error> {
        let shown = self.places(n)?;
        let rest = self.floats(self.need(n, "positions")?);
        let rest = rest.as_chunks::<2>().0;
        let triangles = self.triangles_of(n)?;
        let one = |p: &Point| {
            let w = locate(rest, &triangles, *p)?;
            let along = |axis: usize| {
                let all = w.corners.iter().zip(w.weights);
                all.map(|(c, k)| f64::from(shown[*c][axis]) * k)
                    .sum::<f64>() as f32
            };
            Some([along(0), along(1)])
        };
        let all: Option<Vec<Point>> = at.iter().map(one).collect();
        all.ok_or_else(|| Error(format!("the mesh of {} has no area", self.id(n))))
    }

    /// From the canvas at the default values to the mesh at rest.
    fn to_rest(&self, n: Node, at: &[Point]) -> Result<Vec<Point>, Error> {
        let shown = self.places(n)?;
        let rest = self.floats(self.need(n, "positions")?);
        let rest = rest.as_chunks::<2>().0;
        if rest == shown {
            return Ok(at.to_vec());
        }
        let triangles = self.triangles_of(n)?;
        at.iter()
            .map(|p| {
                let w = locate(&shown, &triangles, *p);
                let w =
                    w.ok_or_else(|| Error(format!("the mesh of {} has no area", self.id(n))))?;
                let along = |axis: usize| {
                    let all = w.corners.iter().zip(w.weights);
                    all.map(|(c, k)| f64::from(rest[*c][axis]) * k).sum::<f64>() as f32
                };
                Ok([along(0), along(1)])
            })
            .collect()
    }

    pub fn mesh_view(&self, id: &str) -> Result<MeshView, Error> {
        let n = self.art_mesh(id)?;
        let triangles = self.triples(n)?;
        let border = border(&triangles);
        let set = self.mesh_data(n)?.edges.into_iter().map(|(e, _)| e);
        Ok(MeshView {
            points: self.places(n)?,
            inner: set.filter(|e| !border.contains(e)).collect(),
            border,
            triangles,
        })
    }

    fn unlocked(&self, n: Node) -> Result<(), Error> {
        let x = self.extension(n, "CEditableMeshExtension");
        match x.is_some_and(|x| self.flag(x, "isLocked")) {
            true => fail(format!(
                "the mesh of {} is locked, because it is a piece of another one",
                self.id(n)
            )),
            false => Ok(()),
        }
    }

    /// Change points and edges. The border closes over points that go, and
    /// new points outside become a part of it. Returns the number of points.
    pub fn edit_mesh(&mut self, id: &str, e: &MeshEdit) -> Result<usize, Error> {
        let n = self.art_mesh(id)?;
        self.unlocked(n)?;
        let triangles = self.triples(n)?;
        let MeshData {
            mut points,
            edges,
            uids,
        } = self.mesh_data(n)?;
        let count = points.len();
        let mut uids = uids.unwrap_or_default();
        let all = count + e.add.len();
        let known = |i: &usize| match *i < all {
            true => Ok(()),
            false => fail(format!("{id} has {count} points and no {i}")),
        };
        let gone: HashSet<usize> = e.delete.iter().copied().collect();
        e.delete.iter().try_for_each(known)?;
        for pair in e.connect.iter().chain(&e.disconnect) {
            pair.iter().try_for_each(known)?;
        }
        if e.connect.iter().any(|[a, b]| a == b) {
            return fail("an edge needs two points");
        }

        let places: Vec<Point> = e.moves.iter().map(|m| m.1).chain(e.add.clone()).collect();
        let places = self.to_rest(n, &places)?;
        let (moved, added) = places.split_at(e.moves.len());
        for ((i, _), p) in e.moves.iter().zip(moved) {
            known(i)?;
            *points
                .get_mut(*i)
                .ok_or_else(|| Error(format!("{id} has {count} points and no {i}")))? = *p;
        }

        // Points that go leave the line between their neighbours.
        let mut outline = border(&triangles);
        for i in &gone {
            let near: Vec<usize> = outline
                .iter()
                .filter(|[a, b]| a == i || b == i)
                .map(|[a, b]| a + b - i)
                .collect();
            outline.retain(|edge| !edge.contains(i));
            match near.as_slice() {
                [] => {}
                [a, b] if a != b => {
                    let edge = pair(*a, *b);
                    if !outline.contains(&edge) {
                        outline.push(edge);
                    }
                }
                [_, _] => {}
                _ => {
                    return fail(format!(
                        "parts of {id} hang together at point {i}; delete one of them first"
                    ));
                }
            }
        }
        for p in added {
            let next = points.len();
            if !inside(*p, &points, &triangles) {
                let far = |[a, b]: &Edge| away(*p, points[*a], points[*b]);
                let near = (0..outline.len())
                    .min_by(|x, y| far(&outline[*x]).total_cmp(&far(&outline[*y])));
                if let Some(k) = near {
                    let [a, b] = outline.swap_remove(k);
                    outline.extend([pair(a, next), pair(b, next)]);
                }
            }
            points.push(*p);
        }

        let mut kinds: HashMap<Edge, i64> = HashMap::new();
        let mut order: Vec<Edge> = Vec::new();
        let mut put = |edge: Edge, kind: i64| {
            let old = kinds.entry(edge).or_insert_with(|| {
                order.push(edge);
                0
            });
            *old = kind.max(*old);
        };
        for edge in &outline {
            put(*edge, 30);
        }
        let shifted: HashSet<usize> = e.moves.iter().map(|(i, _)| *i).collect();
        for (edge, kind) in &edges {
            let lost = edge.iter().any(|i| gone.contains(i) || shifted.contains(i));
            if !lost && !e.rebuild {
                put(*edge, *kind);
            }
        }
        for edge in &e.connect {
            if edge.iter().any(|i| gone.contains(i)) {
                return fail("an edge cannot end at a point that goes");
            }
            put(pair(edge[0], edge[1]), 30);
        }
        let cut: HashSet<Edge> = e.disconnect.iter().map(|[a, b]| pair(*a, *b)).collect();
        order.retain(|edge| !cut.contains(edge));
        // Edges that were asked for win over old ones.
        let wanted: Vec<Edge> = e.connect.iter().map(|[a, b]| pair(*a, *b)).collect();
        let ends = |edge: &Edge| edge.map(|i| points[i]);
        let safe: HashSet<Edge> = outline.iter().chain(&wanted).copied().collect();
        let firm: Vec<Edge> = order
            .iter()
            .filter(|x| safe.contains(*x))
            .copied()
            .collect();
        order.retain(|edge| {
            safe.contains(edge) || !firm.iter().any(|f| crosses(ends(f), ends(edge)))
        });

        // New numbers without the points that go.
        let next = self.number::<i64>(self.editable_mesh(n)?, "nextPointUid");
        let next = next.unwrap_or_else(|_| uids.iter().max().map_or(0, |m| m + 1));
        uids.extend((0..e.add.len() as i64).map(|i| next + i));
        let left: Vec<usize> = (0..points.len()).filter(|i| !gone.contains(i)).collect();
        let mut numbers = HashMap::new();
        for (new, old) in left.iter().enumerate() {
            numbers.insert(*old, new);
        }
        let mesh = MeshData {
            points: left.iter().map(|i| points[*i]).collect(),
            edges: order
                .iter()
                .filter_map(|x| {
                    let ends = [*numbers.get(&x[0])?, *numbers.get(&x[1])?];
                    Some((ends, kinds[x]))
                })
                .collect(),
            uids: Some(left.iter().map(|i| uids[*i]).collect()),
        };
        self.set_mesh(n, &mesh)?;
        Ok(left.len())
    }

    /// Four triangles for each one. Returns the number of points.
    pub fn refine_mesh(&mut self, id: &str) -> Result<usize, Error> {
        let n = self.art_mesh(id)?;
        self.unlocked(n)?;
        let triangles = self.triples(n)?;
        let old = self.mesh_data(n)?;
        let mut points = old.points;
        let mut uids = old.uids.unwrap_or_default();
        let mut next = uids.iter().max().map_or(0, |m| m + 1);
        let stored = self.number::<i64>(self.editable_mesh(n)?, "nextPointUid");
        next = next.max(stored.unwrap_or(0));
        let mut middle: HashMap<Edge, usize> = HashMap::new();
        let mut edges = Vec::new();
        for t in &triangles {
            let mut inner = Vec::new();
            for [a, b] in [[t[0], t[1]], [t[1], t[2]], [t[2], t[0]]] {
                let m = *middle.entry(pair(a, b)).or_insert_with(|| {
                    let (p, q) = (points[a], points[b]);
                    points.push([0, 1].map(|k| (p[k] + q[k]) * 0.5));
                    uids.push(next);
                    next += 1;
                    let m = points.len() - 1;
                    edges.extend([(pair(a, m), 30), (pair(b, m), 30)]);
                    m
                });
                inner.push(m);
            }
            for [a, b] in [[0, 1], [1, 2], [2, 0]] {
                edges.push((pair(inner[a], inner[b]), 30));
            }
        }
        let count = points.len();
        self.set_mesh(
            n,
            &MeshData {
                points,
                edges,
                uids: Some(uids),
            },
        )?;
        Ok(count)
    }

    /// A mesh from an outline with some points in it, or from points and edges
    /// that enclose something.
    pub fn draw_mesh(&mut self, id: &str, points: &[Point], edges: &[Edge]) -> Result<(), Error> {
        let n = self.art_mesh(id)?;
        self.unlocked(n)?;
        self.not_glued(n)?;
        if let Some(i) = edges.iter().flatten().find(|i| **i >= points.len()) {
            return fail(format!("there is no point {i}"));
        }
        if edges.iter().any(|[a, b]| a == b) {
            return fail("an edge needs two points");
        }
        for (i, p) in points.iter().enumerate() {
            if points[..i].contains(p) {
                return fail(format!("two points are at {p:?}"));
            }
        }
        let mut seen = HashSet::new();
        let edges = edges.iter().map(|[a, b]| pair(*a, *b));
        let mesh = MeshData {
            points: self.to_rest(n, points)?,
            edges: edges.filter(|e| seen.insert(*e)).map(|e| (e, 30)).collect(),
            uids: None,
        };
        self.set_mesh(n, &mesh)
    }

    /// A band of triangles along a line, for lashes, brows, strands and
    /// strings. `width` goes to each side. Returns the number of points.
    pub fn stroke_mesh(
        &mut self,
        id: &str,
        line: &[Point],
        width: f32,
        step: f32,
        kind: Strip,
    ) -> Result<usize, Error> {
        if width.is_nan() || width <= 0.0 || step.is_nan() || step < 1.0 {
            return fail("a band needs a width and a step of at least one pixel");
        }
        let Some(path) = Path::new(line, &[], false) else {
            return fail("a band needs a line of at least two points");
        };
        // Even steps along the line.
        let fine = path.segments() * 64;
        let dense: Vec<Point> = (0..=fine).map(|i| path.at(i as f32 / 64.0)).collect();
        let mut lengths = vec![0.0f32];
        for w in dense.windows(2) {
            let last = lengths[lengths.len() - 1];
            lengths.push(last + (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]));
        }
        let total = lengths[lengths.len() - 1];
        // An odd number of points, like the reference has it.
        let mut n = ((total / step) as usize).max(2);
        n += usize::from(n.is_multiple_of(2));
        let at = |k: usize| -> Point {
            let want = total * k as f32 / (n - 1) as f32;
            let i = lengths.partition_point(|l| *l < want).clamp(1, fine);
            let (a, b) = (lengths[i - 1], lengths[i]);
            let t = if b > a { (want - a) / (b - a) } else { 0.0 };
            [0, 1].map(|x| dense[i - 1][x] + (dense[i][x] - dense[i - 1][x]) * t)
        };
        let centre: Vec<Point> = (0..n).map(at).collect();
        let normal = |a: Point, b: Point| {
            let d = [b[0] - a[0], b[1] - a[1]];
            let long = d[0].hypot(d[1]);
            [d[1] / long, -d[0] / long]
        };
        let side = |k: usize, s: f32| -> Point {
            let before = (k > 0).then(|| normal(centre[k - 1], centre[k]));
            let after = (k + 1 < n).then(|| normal(centre[k], centre[k + 1]));
            let v = match (before, after) {
                (Some(a), Some(b)) => {
                    let sum = [a[0] + b[0], a[1] + b[1]];
                    let long = sum[0].hypot(sum[1]);
                    if long < 1e-6 {
                        a
                    } else {
                        [sum[0] / long, sum[1] / long]
                    }
                }
                (a, b) => a.or(b).unwrap_or([0.0; 2]),
            };
            [
                centre[k][0] + v[0] * width * s,
                centre[k][1] + v[1] * width * s,
            ]
        };
        let on = |a: Point, b: Point| [2.0 * a[0] - b[0], 2.0 * a[1] - b[1]];
        let row = |s: f32| -> Vec<Point> {
            let mid: Vec<Point> = (0..n).map(|k| side(k, s)).collect();
            let mut out = vec![on(mid[0], mid[1])];
            out.extend(&mid);
            out.push(on(mid[n - 1], mid[n - 2]));
            out
        };
        let mut points = Vec::new();
        let mut triangles: Vec<[usize; 3]> = Vec::new();
        match kind {
            Strip::Two => {
                let (left, right) = (row(-1.0), row(1.0));
                points = (0..n + 2)
                    .map(|k| if k % 2 == 1 { right[k] } else { left[k] })
                    .collect();
                triangles.extend((0..n).map(|k| [k, k + 1, k + 2]));
            }
            Strip::Three => {
                let ends = row(0.0);
                for k in (0..n).step_by(2) {
                    points.extend([ends[k], side(k, 1.0), side(k, -1.0)]);
                }
                points.push(ends[n + 1]);
                let last = n.div_ceil(2) - 1;
                for i in 0..=last {
                    let b = 3 * i;
                    if i < last {
                        triangles.extend([
                            [b, b + 1, b + 3],
                            [b, b + 2, b + 3],
                            [b + 1, b + 3, b + 4],
                            [b + 2, b + 3, b + 5],
                        ]);
                    } else {
                        triangles.extend([[b, b + 1, b + 3], [b, b + 2, b + 3]]);
                    }
                }
            }
        }
        let mut edges: Vec<Edge> = Vec::new();
        for t in &triangles {
            for e in [pair(t[0], t[1]), pair(t[1], t[2]), pair(t[2], t[0])] {
                if !edges.contains(&e) {
                    edges.push(e);
                }
            }
        }
        self.draw_mesh(id, &points, &edges)?;
        Ok(points.len())
    }

    pub(crate) fn not_glued(&self, n: Node) -> Result<(), Error> {
        let guid = self.guid(n, "guid");
        for g in self.table("affecterSourceSet", "_sources") {
            let ends = ["targetArtMeshA_guid", "targetArtMeshB_guid"];
            if ends.iter().any(|f| self.guid(g, f) == guid) {
                return fail(format!(
                    "{} is glued; the glue {} would not know the new points",
                    self.id(n),
                    self.id(g)
                ));
            }
        }
        Ok(())
    }

    /// Glue pairs whose point is gone go, too.
    pub(crate) fn clean_glues(&mut self, n: Node) -> Result<(), Error> {
        let uids: HashSet<i64> = self.point_ids(n)?.into_iter().collect();
        let guid = self.guid(n, "guid").to_owned();
        let mut empty = Vec::new();
        for g in self.table("affecterSourceSet", "_sources") {
            let ends = ["targetArtMeshA_guid", "targetArtMeshB_guid"];
            let Some(side) = ends.iter().position(|f| self.guid(g, f) == guid) else {
                continue;
            };
            let (ids, weights) = self.pairs_of(g)?;
            let (mut left, mut left_weights) = (Vec::new(), Vec::new());
            for (p, w) in ids
                .as_chunks::<2>()
                .0
                .iter()
                .zip(weights.as_chunks::<2>().0)
            {
                if uids.contains(&p[side]) {
                    left.extend(p);
                    left_weights.extend(w);
                }
            }
            if left.len() < ids.len() {
                self.set_pairs(g, &left, &left_weights);
                if left.is_empty() {
                    empty.push(self.id(g).to_owned());
                }
            }
        }
        if !empty.is_empty() {
            self.delete_objects(&empty, crate::Removal::default())?;
        }
        Ok(())
    }
}
