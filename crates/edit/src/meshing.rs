//! New meshes for objects, made from what can be seen of their pictures.

use std::collections::HashSet;

use l2d_mesh::{Settings, generate, triangles};
use l2d_project::affine::Affine;
use l2d_project::texture::Picture;
use l2d_xml::Node;

use crate::{Editor, Error, fail};

/// A place inside of a triangle, or beside it.
pub(crate) struct Within {
    pub corners: [usize; 3],
    pub weights: [f64; 3],
}

/// Points and edges of a mesh at rest.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct MeshData {
    pub points: Vec<[f32; 2]>,
    /// With their kinds: 30 is normal, 10 only completes triangles.
    pub edges: Vec<([usize; 2], i64)>,
    /// Lasting numbers of the points; without them they begin again.
    pub uids: Option<Vec<i64>>,
}

/// Where new points lie in an old mesh.
pub(crate) fn locate(points: &[[f32; 2]], indices: &[usize], p: [f32; 2]) -> Option<Within> {
    let mut best: Option<(f64, Within)> = None;
    for t in indices.as_chunks::<3>().0 {
        let corner = |i: usize| points.get(t[i]).map(|p| p.map(f64::from));
        let (a, b, c) = (corner(0)?, corner(1)?, corner(2)?);
        let area = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
        if area == 0.0 {
            continue;
        }
        let p = p.map(f64::from);
        let side = |a: [f64; 2], b: [f64; 2]| {
            ((a[0] - p[0]) * (b[1] - p[1]) - (a[1] - p[1]) * (b[0] - p[0])) / area
        };
        let weights = [side(b, c), side(c, a), side(a, b)];
        let found = Within {
            corners: *t,
            weights,
        };
        if weights.iter().all(|w| *w >= 0.0) {
            return Some(found);
        }
        let size: f64 = weights.iter().map(|w| w.abs()).sum();
        if best.as_ref().is_none_or(|(s, _)| size < *s) {
            best = Some((size, found));
        }
    }
    best.map(|(_, w)| w)
}

impl Editor {
    pub(crate) fn extension(&self, n: Node, class: &str) -> Option<Node> {
        let mut all = self.items(n, "_extensions").into_iter();
        all.find(|e| self.tag(*e) == class)
    }

    pub(crate) fn affine(&self, n: Node, name: &str) -> Result<Affine, Error> {
        let Some(a) = self.get(n, name) else {
            return Ok(Affine::IDENTITY);
        };
        let v = |k: &str| self.number::<f32>(a, k).map(f64::from);
        Ok(Affine {
            m00: v("m00")?,
            m01: v("m01")?,
            m02: v("m02")?,
            m10: v("m10")?,
            m11: v("m11")?,
            m12: v("m12")?,
        })
    }

    /// The input of a mesh that takes the picture of a layer.
    pub(crate) fn image_input(&self, mesh: Node) -> Option<Node> {
        let inputs = self.extension(mesh, "CTextureInputExtension")?;
        let mut all = self.items(inputs, "_textureInputs").into_iter();
        all.find(|i| self.tag(*i) == "CTextureInput_ModelImage")
    }

    pub(crate) fn model_images(&self) -> Vec<Node> {
        let groups = self
            .table("textureManager", "_modelImageGroups")
            .into_iter();
        groups.flat_map(|g| self.items(g, "_modelImages")).collect()
    }

    /// The picture behind a `CImageResource`.
    pub(crate) fn picture(&self, resource: Node) -> Result<Picture, Error> {
        let file = self.need(resource, "imageFileBuf")?;
        let name = self.o[file].attr("path").unwrap_or_default();
        let entry = self.archive.get(name);
        let entry = entry.ok_or_else(|| Error(format!("the picture {name} is missing")))?;
        Picture::read_png(&entry.data).map_err(|e| Error(e.to_string()))
    }

    /// Replace the mesh of objects by one that follows their pictures. The
    /// forms at all keys are carried over. Answers the number of points.
    pub fn generate_mesh(&mut self, ids: &[String], s: &Settings) -> Result<Vec<usize>, Error> {
        ids.iter()
            .map(|id| {
                let n = self.thing(id)?;
                if self.tag(n) != "CArtMeshSource" {
                    return fail(format!("{id} is no mesh"));
                }
                self.generate_one(n, s)
            })
            .collect()
    }

    /// The input and the image of the layer that a mesh shows, and the way
    /// from the picture to the canvas.
    pub(crate) fn image_of(&self, n: Node) -> Result<(Node, Node, Affine), Error> {
        let input = self.image_input(n);
        let image = input.and_then(|i| {
            let guid = self.guid(i, "_modelImageGuid");
            let mut all = self.model_images().into_iter();
            all.find(|m| self.guid(*m, "guid") == guid)
        });
        let (Some(input), Some(image)) = (input, image) else {
            return fail(format!("{} has no picture of a layer", self.id(n)));
        };
        let place = self.affine(image, "_materialLocalToCanvasTransform")?;
        let place = self
            .affine(input, "optionalTransformOnCanvas")?
            .after(&place);
        Ok((input, image, place))
    }

    /// Pixels of the canvas where a mesh shows something, as it is at rest.
    pub(crate) fn seen_pixels(&self, n: Node) -> Result<HashSet<[i32; 2]>, Error> {
        let (_, image, place) = self.image_of(n)?;
        let picture = self.picture(self.need(image, "_filteredImage")?)?;
        let mut seen = HashSet::new();
        for (i, p) in picture.pixels.iter().enumerate() {
            if p[3] > 5 {
                let at = [i % picture.width, i / picture.width].map(|v| v as f64 + 0.5);
                seen.insert(place.apply_f64(at).map(|v| v.floor() as i32));
            }
        }
        Ok(seen)
    }

    fn generate_one(&mut self, n: Node, s: &Settings) -> Result<usize, Error> {
        self.not_glued(n)?;
        let (_, image, place) = self.image_of(n)?;
        let picture = self.picture(self.need(image, "_filteredImage")?)?;
        let alpha: Vec<u8> = picture.pixels.iter().map(|p| p[3]).collect();
        let Some(mesh) = generate(&alpha, picture.width, picture.height, s) else {
            return fail(format!("nothing can be seen of {}", self.id(n)));
        };
        let points: Vec<[f32; 2]> = mesh
            .points
            .iter()
            .map(|p| place.apply_f64(*p).map(|v| v as f32))
            .collect();
        let count = points.len();
        let mesh = MeshData {
            points,
            edges: mesh.edges.iter().map(|e| (*e, 30)).collect(),
            uids: None,
        };
        self.set_mesh(n, &mesh)?;
        if let Some(x) = self.extension(n, "CMeshGeneratorExtension")
            && let Some(setting) = self.get(x, "meshGenerateSetting")
        {
            for (name, v) in [
                ("polygonOuterDensity", s.outer),
                ("polygonInnerDensity", s.inner),
                ("polygonMargin", s.margin),
                ("polygonInnerMargin", s.inner_margin),
                ("polygonMinMargin", s.min_margin),
                ("polygonMinBoundsPt", s.min_points),
                ("thresholdAlpha", s.threshold),
            ] {
                self.set_i32(setting, name, v);
            }
        }
        Ok(count)
    }

    /// Give an object other points and edges. Forms, the picture, deform paths
    /// and glues follow.
    pub(crate) fn set_mesh(&mut self, n: Node, mesh: &MeshData) -> Result<(), Error> {
        let points = &mesh.points;
        let edges: Vec<[usize; 2]> = mesh.edges.iter().map(|(e, _)| *e).collect();
        let id = self.id(n).to_owned();
        if points.len() > i16::MAX as usize {
            return fail(format!("the mesh of {id} would have too many points"));
        }
        let indices = triangles(points, &edges);
        if indices.is_empty() {
            return fail(format!("the edges of {id} enclose nothing"));
        }
        let extension = self.extension(n, "CEditableMeshExtension");
        let extension = extension.ok_or_else(|| Error(format!("{id} has no mesh to edit")))?;
        let edit = self.need(extension, "editableMesh")?;

        let paths = self.paths_on(n)?;

        // Everything that belongs to a point moves to the new ones.
        let pairs = |v: Vec<f32>| v.as_chunks::<2>().0.to_vec();
        let old = pairs(self.floats(self.need(edit, "point")?));
        let old_indices: Vec<usize> = {
            let list = self.need(n, "indices")?;
            let words = self.o[list].text.split_ascii_whitespace();
            words.filter_map(|w| w.parse().ok()).collect()
        };
        let places: Option<Vec<Within>> = points
            .iter()
            .map(|p| locate(&old, &old_indices, *p))
            .collect();
        let places = places.ok_or_else(|| Error(format!("the old mesh of {id} has no area")))?;
        let carry = |v: Vec<f32>| -> Result<Vec<f32>, Error> {
            let v = pairs(v);
            let one = |w: &Within| {
                let mut p = [0.0; 2];
                for (i, k) in w.corners.iter().zip(w.weights) {
                    let q = v.get(*i)?;
                    p[0] += f64::from(q[0]) * k;
                    p[1] += f64::from(q[1]) * k;
                }
                Some(p.map(|v| v as f32))
            };
            let all: Option<Vec<[f32; 2]>> = places.iter().map(one).collect();
            all.map(|v| v.concat())
                .ok_or_else(|| Error(format!("a form of {id} has other points than its mesh")))
        };
        let mut arrays = vec![(n, "uvs", carry(self.floats(self.need(n, "uvs")?))?)];
        for f in self.items(n, "keyforms") {
            let p = self.need(f, "positions")?;
            arrays.push((f, "positions", carry(self.floats(p))?));
        }
        for (holder, name, v) in arrays {
            let v = self.new_floats(&v);
            self.o.set_field(holder, name, v);
        }

        self.store_mesh(n, edit, mesh, &indices)?;
        if mesh.uids.is_some() {
            self.clean_glues(n)?;
        }
        self.restore_paths(n, &paths)
    }

    /// Points, edges and triangles, without anything that depends on them.
    fn store_mesh(
        &mut self,
        n: Node,
        edit: Node,
        mesh: &MeshData,
        indices: &[[usize; 3]],
    ) -> Result<(), Error> {
        let points = &mesh.points;
        let flat = points.concat();
        let mut all: Vec<[usize; 2]> = mesh.edges.iter().map(|(e, _)| *e).collect();
        let mut known: HashSet<[usize; 2]> = all.iter().copied().collect();
        for t in indices {
            for e in [[t[0], t[1]], [t[1], t[2]], [t[2], t[0]]] {
                let e = [e[0].min(e[1]), e[0].max(e[1])];
                if known.insert(e) {
                    all.push(e);
                }
            }
        }
        let kinds = (0..all.len()).map(|i| mesh.edges.get(i).map_or(10, |(_, k)| *k as usize));
        let words = |v: &mut dyn Iterator<Item = usize>| -> (usize, String) {
            let v: Vec<String> = v.map(|v| v.to_string()).collect();
            (v.len(), v.join(" "))
        };
        let count = points.len();
        let lists = [
            (
                n,
                "indices",
                "int-array",
                words(&mut indices.iter().flatten().copied()),
            ),
            (
                edit,
                "pointPriority",
                "byte-array",
                words(&mut (0..count).map(|_| 10)),
            ),
            (
                edit,
                "edge",
                "short-array",
                words(&mut all.iter().flatten().copied()),
            ),
            (
                edit,
                "edgePriority",
                "byte-array",
                words(&mut kinds.into_iter()),
            ),
            (edit, "pointUid", "int-array", {
                let fresh = || (0..count).map(|i| i as i64).collect();
                let uids: Vec<i64> = mesh.uids.clone().unwrap_or_else(fresh);
                words(&mut uids.into_iter().map(|u| u as usize))
            }),
        ];
        for (holder, name, tag, (length, text)) in lists {
            let v = self.o.value(tag, text);
            self.o[v].set_attr("count", length.to_string());
            self.o.set_field(holder, name, v);
        }
        for (holder, name) in [(n, "positions"), (edit, "point")] {
            let v = self.new_floats(&flat);
            self.o.set_field(holder, name, v);
        }
        let next = match &mesh.uids {
            None => count as i64,
            Some(uids) => {
                let old = self.number::<i64>(edit, "nextPointUid").unwrap_or(0);
                old.max(uids.iter().max().map_or(0, |m| m + 1))
            }
        };
        self.set_text(edit, "nextPointUid", "i", next.to_string());
        self.set_text(edit, "useDelaunayTriangulation", "b", "true");
        if self.has(edit, "meshGuid") {
            let guid = self.new_guid("GEditableMeshGuid");
            self.o.set_field(edit, "meshGuid", guid);
        }
        Ok(())
    }

    /// The first real mesh of a new object: points on the canvas and triangles.
    /// Forms and texture coordinates are not touched.
    pub(crate) fn put_mesh(
        &mut self,
        n: Node,
        points: &[[f32; 2]],
        triangles: &[[usize; 3]],
    ) -> Result<(), Error> {
        let extension = self.extension(n, "CEditableMeshExtension");
        let extension = extension.ok_or_else(|| Error(format!("{} has no mesh", self.id(n))))?;
        let edit = self.need(extension, "editableMesh")?;
        let mut edges = std::collections::BTreeSet::new();
        for t in triangles {
            for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                edges.insert([a.min(b), a.max(b)]);
            }
        }
        let mesh = MeshData {
            points: points.to_vec(),
            edges: edges.into_iter().map(|e| (e, 30)).collect(),
            uids: None,
        };
        self.store_mesh(n, edit, &mesh, triangles)
    }
}
