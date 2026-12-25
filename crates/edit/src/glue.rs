//! Glue holds the edges of two meshes together, vertex by vertex. Rules:
//! `docs/reverse-engineering/17-glue-paths-physics.md`, part 1.

use std::collections::HashSet;

use l2d_xml::{Node, Object, java_f32};

use crate::meshing::locate;
use crate::templates::{base, form_base};
use crate::{Editor, Error, fail};

/// Two vertices that are held together.
#[derive(Debug, Clone, PartialEq)]
pub struct Pair {
    /// Numbers of the vertices in the two meshes.
    pub vertices: [usize; 2],
    /// Where they are on the canvas without the glue.
    pub places: [[f32; 2]; 2],
    /// How far each goes to the other one, 0 to 1.
    pub weights: [f32; 2],
}

/// How strong the first mesh is: 1 keeps it in place and the second one comes
/// all the way, 0 is the opposite.
#[derive(Debug, Clone, PartialEq)]
pub enum Hold {
    All(f32),
    /// One number for each pair.
    Each(Vec<f32>),
    /// From one place on the canvas to another.
    Ramp([([f32; 2], f32); 2]),
}

const ENDS: [&str; 2] = ["targetArtMeshA_guid", "targetArtMeshB_guid"];

impl Editor {
    pub(crate) fn editable_mesh(&self, mesh: Node) -> Result<Node, Error> {
        let x = self.extension(mesh, "CEditableMeshExtension");
        let x = x.ok_or_else(|| Error(format!("{} has no mesh to edit", self.id(mesh))))?;
        self.need(x, "editableMesh")
    }

    pub(crate) fn art_mesh(&self, id: &str) -> Result<Node, Error> {
        let n = self.thing(id)?;
        match self.tag(n) {
            "CArtMeshSource" => Ok(n),
            _ => fail(format!("{id} is no mesh")),
        }
    }

    pub(crate) fn integers(&self, n: Node, name: &str) -> Result<Vec<i64>, Error> {
        let list = self.need(n, name)?;
        let words = self.o[list].text.split_ascii_whitespace();
        let all: Result<Vec<i64>, _> = words.map(str::parse).collect();
        all.map_err(|_| Error(format!("{name} has something that is no number")))
    }

    pub(crate) fn set_integers(&mut self, n: Node, name: &str, tag: &str, v: &[i64]) {
        let words: Vec<String> = v.iter().map(i64::to_string).collect();
        let list = self.o.value(tag, words.join(" "));
        self.o[list].set_attr("count", v.len().to_string());
        self.o.set_field(n, name, list);
    }

    pub(crate) fn triangles_of(&self, mesh: Node) -> Result<Vec<usize>, Error> {
        let all = self.integers(mesh, "indices")?;
        Ok(all.into_iter().map(|i| i as usize).collect())
    }

    /// Lasting numbers of the vertices, which glues name.
    pub(crate) fn point_ids(&self, mesh: Node) -> Result<Vec<i64>, Error> {
        self.integers(self.editable_mesh(mesh)?, "pointUid")
    }

    pub(crate) fn places(&self, n: Node) -> Result<Vec<[f32; 2]>, Error> {
        Ok(self.outline(n, &self.defaults()?)?.as_chunks().0.to_vec())
    }

    fn glue_node(&self, id: &str) -> Result<Node, Error> {
        let n = self.thing(id)?;
        match self.tag(n) {
            "CGlueSource" => Ok(n),
            _ => fail(format!("{id} is no glue")),
        }
    }

    pub(crate) fn glued(&self, glue: Node) -> Result<[Node; 2], Error> {
        let meshes = self.table("drawableSourceSet", "_sources");
        let find = |field: &str| {
            let guid = self.guid(glue, field);
            let mesh = meshes.iter().find(|m| self.guid(**m, "guid") == guid);
            mesh.copied()
                .ok_or_else(|| Error(format!("{} has lost a mesh", self.id(glue))))
        };
        Ok([find(ENDS[0])?, find(ENDS[1])?])
    }

    /// The glue between two meshes; true when it has them the other way round.
    fn glue_between(&self, a: Node, b: Node) -> Option<(Node, bool)> {
        let (a, b) = (self.guid(a, "guid"), self.guid(b, "guid"));
        let all = self.table("affecterSourceSet", "_sources").into_iter();
        let mut all = all.filter(|g| self.tag(*g) == "CGlueSource");
        all.find_map(|g| match ENDS.map(|e| self.guid(g, e)) {
            [x, y] if x == a && y == b => Some((g, false)),
            [x, y] if x == b && y == a => Some((g, true)),
            _ => None,
        })
    }

    /// A glue without pairs, directly in front of the first mesh.
    pub(crate) fn create_glue(
        &mut self,
        [a, b]: [Node; 2],
        id: &str,
        name: &str,
        middle: [f32; 2],
    ) -> Result<Node, Error> {
        let canvas = self.need(self.model, "canvas")?;
        let width: f32 = self.number(canvas, "pixelWidth")?;
        let x = if middle[0] <= width / 2.0 {
            -100.0
        } else {
            width
        };
        let (form, guid) = (self.new_guid("CFormGuid"), self.new_guid("CAffecterGuid"));
        let owner = self.o.add(Object::new("CGlueSource"));
        let old = self.first_of("affecterSourceSet", "CGlueSource");
        let text = format!(
            r#"<CGlueSource><ACAffecterSource xs.n="super">{}
<CAffecterGuid xs.n="guid" xs.ref="guid" /><CAffecterId xs.n="id" idstr="{id}" />
<null xs.n="targetDeformerGuid" /><i xs.n="editVersion">1</i></ACAffecterSource>
<float-array xs.n="weights" count="0" />
<carray_list xs.n="keyforms" count="1"><CGlueForm><ACAffecterForm xs.n="super">{}</ACAffecterForm>
<f xs.n="intensity">1.0</f></CGlueForm></carray_list>
<null xs.n="targetArtMeshA_guid" /><null xs.n="targetArtMeshB_guid" /><long-array xs.n="bindVertexUids" count="0" />
<GVector2 xs.n="tabPosOnCanvas"><f xs.n="x">{}</f><f xs.n="y">{}</f></GVector2></CGlueSource>"#,
            base(name),
            form_base("CGlueSource"),
            java_f32(x),
            java_f32(middle[1]),
        );
        let n = self.settle(owner, &text, form, guid, old)?;
        for (field, mesh) in ENDS.into_iter().zip([a, b]) {
            let guid = self.need(mesh, "guid")?;
            self.o.set_field(n, field, guid);
        }
        self.add_source("affecterSourceSet", n)?;
        self.set_target(n, None)?;
        let (part, index) = self.place_of(a)?;
        self.put_in_part(n, part, index)?;
        Ok(n)
    }

    pub(crate) fn set_pairs(&mut self, glue: Node, ids: &[i64], weights: &[f32]) {
        self.set_integers(glue, "bindVertexUids", "long-array", ids);
        let weights = self.new_floats(weights);
        self.o.set_field(glue, "weights", weights);
    }

    pub(crate) fn pairs_of(&self, glue: Node) -> Result<(Vec<i64>, Vec<f32>), Error> {
        let mut ids = self.integers(glue, "bindVertexUids")?;
        let mut weights = self.floats(self.need(glue, "weights")?);
        let count = ids.len().min(weights.len()) / 2 * 2;
        ids.truncate(count);
        weights.truncate(count);
        Ok((ids, weights))
    }

    /// Glue vertices of two meshes: the nearest ones together, none twice,
    /// none farther away than `distance` pixels. Without a list all vertices
    /// of a mesh can be chosen. With `join` both vertices move to the middle,
    /// which keeps pictures straight that do not meet yet. Returns the glue and
    /// the number of new pairs.
    pub fn bind_glue(
        &mut self,
        meshes: [&str; 2],
        vertices: [Option<&[usize]>; 2],
        distance: f32,
        join: bool,
    ) -> Result<(String, usize), Error> {
        let [a, b] = [self.art_mesh(meshes[0])?, self.art_mesh(meshes[1])?];
        if a == b {
            return fail("glue needs two different meshes");
        }
        let places = [self.places(a)?, self.places(b)?];
        let uids = [self.point_ids(a)?, self.point_ids(b)?];
        for i in 0..2 {
            let count = places[i].len();
            if uids[i].len() != count {
                return fail(format!("{} has points without a number", meshes[i]));
            }
            if let Some(v) = vertices[i].and_then(|v| v.iter().find(|v| **v >= count)) {
                return fail(format!("{} has {count} vertices and no {v}", meshes[i]));
            }
        }
        let found = self.glue_between(a, b);
        let mut taken = [HashSet::new(), HashSet::new()];
        if let Some((g, turned)) = found {
            for p in self.pairs_of(g)?.0.as_chunks::<2>().0 {
                taken[0].insert(p[usize::from(turned)]);
                taken[1].insert(p[usize::from(!turned)]);
            }
        }
        let choice = |i: usize| -> Vec<usize> {
            let all = match vertices[i] {
                Some(v) => v.to_vec(),
                None => (0..places[i].len()).collect(),
            };
            let free = |v: &usize| !taken[i].contains(&uids[i][*v]);
            all.into_iter().filter(free).collect()
        };
        let choice = [choice(0), choice(1)];
        let named = vertices.iter().all(|v| v.is_some_and(|v| v.len() == 1));
        let limit = if named {
            f32::INFINITY
        } else {
            distance * distance
        };
        let mut near: Vec<(f32, [usize; 2])> = Vec::new();
        for p in &choice[0] {
            for q in &choice[1] {
                let (p0, q0) = (places[0][*p], places[1][*q]);
                let d = (p0[0] - q0[0]).powi(2) + (p0[1] - q0[1]).powi(2);
                if d < limit {
                    near.push((d, [*p, *q]));
                }
            }
        }
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut used = [HashSet::new(), HashSet::new()];
        let mut chosen = Vec::new();
        for (_, [p, q]) in near {
            if !used[0].contains(&p) && !used[1].contains(&q) {
                used[0].insert(p);
                used[1].insert(q);
                chosen.push([p, q]);
            }
        }
        let Some([p, q]) = chosen.first().copied() else {
            return fail(format!(
                "{} and {} have no free vertices within {distance} pixels",
                meshes[0], meshes[1]
            ));
        };
        let middle = |[p, q]: [usize; 2]| {
            let (p, q) = (places[0][p], places[1][q]);
            [(p[0] + q[0]) * 0.5, (p[1] + q[1]) * 0.5]
        };
        let (glue, turned) = match found {
            Some(g) => g,
            None => {
                let cut = |s: &str| s.chars().take(20).collect::<String>();
                let id = format!("Glue__{}__{}", cut(meshes[0]), cut(meshes[1]));
                let id = self.free_id(&id);
                let name = |n: Node| {
                    let name = self.text(n, "localName").filter(|n| !n.is_empty());
                    name.unwrap_or(self.id(n)).to_owned()
                };
                let name = format!("Glue__{}__{}", name(a), name(b));
                (self.create_glue([a, b], &id, &name, middle([p, q]))?, false)
            }
        };
        let (mut ids, mut weights) = self.pairs_of(glue)?;
        for [p, q] in &chosen {
            let mut pair = [uids[0][*p], uids[1][*q]];
            if turned {
                pair.reverse();
            }
            ids.extend(pair);
            weights.extend([0.5, 0.5]);
        }
        self.set_pairs(glue, &ids, &weights);
        if join {
            for (i, mesh) in [a, b].into_iter().enumerate() {
                let moves: Vec<(usize, [f32; 2])> =
                    chosen.iter().map(|c| (c[i], middle(*c))).collect();
                self.shift_vertices(mesh, &moves)?;
            }
        }
        Ok((self.id(glue).to_owned(), chosen.len()))
    }

    /// Pairs of a glue, in their order.
    pub fn glue_pairs(&self, id: &str) -> Result<([String; 2], Vec<Pair>), Error> {
        let glue = self.glue_node(id)?;
        let meshes = self.glued(glue)?;
        let mut sides = Vec::new();
        for m in meshes {
            sides.push((self.point_ids(m)?, self.places(m)?));
        }
        let (ids, weights) = self.pairs_of(glue)?;
        let mut out = Vec::new();
        for (p, w) in ids
            .as_chunks::<2>()
            .0
            .iter()
            .zip(weights.as_chunks::<2>().0)
        {
            let at = |i: usize| sides[i].0.iter().position(|u| *u == p[i]);
            if let (Some(a), Some(b)) = (at(0), at(1)) {
                out.push(Pair {
                    vertices: [a, b],
                    places: [sides[0].1[a], sides[1].1[b]],
                    weights: *w,
                });
            }
        }
        Ok((meshes.map(|m| self.id(m).to_owned()), out))
    }

    /// Set the weights of a glue so that no gap is left.
    pub fn hold_glue(&mut self, id: &str, hold: &Hold) -> Result<usize, Error> {
        let (_, pairs) = self.glue_pairs(id)?;
        let glue = self.glue_node(id)?;
        let (ids, _) = self.pairs_of(glue)?;
        if ids.len() != pairs.len() * 2 {
            return fail(format!("{id} has pairs without a vertex"));
        }
        let strength: Vec<f32> = match hold {
            Hold::All(v) => vec![*v; pairs.len()],
            Hold::Each(v) if v.len() == pairs.len() => v.clone(),
            Hold::Each(v) => {
                return fail(format!("{id} has {} pairs, not {}", pairs.len(), v.len()));
            }
            Hold::Ramp([(p, v), (q, w)]) => {
                let d = [q[0] - p[0], q[1] - p[1]];
                let long = d[0] * d[0] + d[1] * d[1];
                if long == 0.0 {
                    return fail("a ramp needs two different places");
                }
                let one = |x: &Pair| {
                    let [a, b] = x.places;
                    let m = [(a[0] + b[0]) * 0.5 - p[0], (a[1] + b[1]) * 0.5 - p[1]];
                    let t = ((m[0] * d[0] + m[1] * d[1]) / long).clamp(0.0, 1.0);
                    v + (w - v) * t
                };
                pairs.iter().map(one).collect()
            }
        };
        if strength.iter().any(|v| !(0.0..=1.0).contains(v)) {
            return fail("the strength lies between 0 and 1");
        }
        let weights: Vec<f32> = strength.iter().flat_map(|v| [1.0 - v, *v]).collect();
        self.set_pairs(glue, &ids, &weights);
        Ok(pairs.len())
    }

    /// Loosen pairs with these vertices of a mesh. A glue without pairs is
    /// deleted. Returns how many pairs are left.
    pub fn unbind_glue(
        &mut self,
        id: &str,
        mesh: &str,
        vertices: &[usize],
    ) -> Result<usize, Error> {
        let glue = self.glue_node(id)?;
        let mesh_node = self.art_mesh(mesh)?;
        let Some(side) = self.glued(glue)?.iter().position(|m| *m == mesh_node) else {
            return fail(format!("{id} does not hold {mesh}"));
        };
        let uids = self.point_ids(mesh_node)?;
        let mut gone = HashSet::new();
        for v in vertices {
            let uid = uids.get(*v);
            gone.insert(*uid.ok_or_else(|| Error(format!("{mesh} has no vertex {v}")))?);
        }
        let (ids, weights) = self.pairs_of(glue)?;
        let (mut left, mut left_weights) = (Vec::new(), Vec::new());
        for (p, w) in ids
            .as_chunks::<2>()
            .0
            .iter()
            .zip(weights.as_chunks::<2>().0)
        {
            if !gone.contains(&p[side]) {
                left.extend(p);
                left_weights.extend(w);
            }
        }
        if left.len() == ids.len() {
            return fail(format!("none of these vertices is held by {id}"));
        }
        self.set_pairs(glue, &left, &left_weights);
        if left.is_empty() {
            self.delete_objects(&[id.to_owned()], crate::Removal::default())?;
        }
        Ok(left.len() / 2)
    }

    /// Move points of a mesh on the canvas; the picture under them stays where
    /// it is, in all forms.
    pub(crate) fn shift_vertices(
        &mut self,
        mesh: Node,
        moves: &[(usize, [f32; 2])],
    ) -> Result<(), Error> {
        let places = self.places(mesh)?;
        let triangles = self.triangles_of(mesh)?;
        let mut within = Vec::new();
        for (i, p) in moves {
            let w = locate(&places, &triangles, *p);
            let w = w.ok_or_else(|| Error(format!("the mesh of {} has no area", self.id(mesh))))?;
            within.push((*i, w));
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
            if old.len() != places.len() * 2 {
                return fail(format!("{} has a form with other points", self.id(mesh)));
            }
            let mut new = old.clone();
            for (i, w) in &within {
                for axis in 0..2 {
                    let corners = w.corners.iter().zip(w.weights);
                    let v: f64 = corners.map(|(c, k)| f64::from(old[c * 2 + axis]) * k).sum();
                    new[i * 2 + axis] = v as f32;
                }
            }
            let new = self.new_floats(&new);
            self.o.set_field(holder, name, new);
        }
        Ok(())
    }
}
