//! A finished model as a template: its deformers, keys and movements for the
//! meshes of another drawing. Rules, and what is done in another way here:
//! `docs/reverse-engineering/18-mesh-editing-and-rotation.md`, part 4.

use std::collections::{HashMap, HashSet};

use l2d_mesh::Settings as MeshSettings;
use l2d_xml::Node;

use crate::meshing::{Within, locate};
use crate::pose::Values;
use crate::{Editor, Error, Removal, fail};

type Point = [f32; 2];

/// Where meshes get their draw order from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OrderFrom {
    /// A number for each mesh, so that the drawing stays as it is.
    #[default]
    Drawing,
    Template,
    /// The numbers stay as they are.
    Kept,
}

/// How a template is used.
#[derive(Debug, Clone, PartialEq)]
pub struct Template {
    /// Mesh here, and mesh of the template, or nothing to leave it alone.
    pub pairs: HashMap<String, Option<String>>,
    /// Meshes with equal names belong together.
    pub names: bool,
    /// The rest is matched by place, shape and color.
    pub places: bool,
    pub order: OrderFrom,
    /// Give meshes that are only a rectangle a real mesh.
    pub meshes: bool,
    pub masks: bool,
    pub blending: bool,
    /// Size of the template on this canvas; without it as large as fits.
    pub scale: Option<f32>,
    /// Moves the template on this canvas, from the middle.
    pub shift: Point,
}

impl Default for Template {
    fn default() -> Self {
        Template {
            pairs: HashMap::new(),
            names: true,
            places: true,
            order: OrderFrom::Drawing,
            meshes: true,
            masks: true,
            blending: true,
            scale: None,
            shift: [0.0; 2],
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Pair {
    pub mesh: String,
    pub template: String,
    /// `given`, `name` or `place`.
    pub why: &'static str,
    /// Mean distance of the two shapes, in shares of the diagonal of the
    /// canvas. Above 0.05 somebody should look at the pair.
    pub apart: f32,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Applied {
    pub pairs: Vec<Pair>,
    /// Meshes without a partner.
    pub alone: Vec<String>,
    /// New deformers and parts.
    pub objects: Vec<String>,
    pub parameters: Vec<String>,
    pub pendulums: Vec<String>,
    pub notes: Vec<String>,
}

/// What pairs are made from.
struct Shape {
    id: String,
    name: String,
    points: Vec<Point>,
    middle: Point,
    size: Point,
    color: Option<[f32; 3]>,
    /// Place in the drawing, 0 in front to 1.
    rank: f32,
}

fn distance(a: Point, b: Point) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// Mean distance of the points of one shape to the nearest of the other.
fn apart(a: &[Point], b: &[Point]) -> f32 {
    let near = |p: &Point| b.iter().map(|q| distance(*p, *q)).fold(f32::MAX, f32::min);
    a.iter().map(near).sum::<f32>() / a.len().max(1) as f32
}

impl Shape {
    fn both(&self, other: &Shape) -> f32 {
        let (n, m) = (self.points.len() as f32, other.points.len() as f32);
        (apart(&self.points, &other.points) * n + apart(&other.points, &self.points) * m) / (n + m)
    }

    /// Rough unlikeness: place and size, less for equal colors and places in
    /// the drawing. No factor may hide the others by being 0.
    fn unlike(&self, other: &Shape, diagonal: f32) -> f32 {
        let color = match (self.color, other.color) {
            (Some(a), Some(b)) => {
                let d: f32 = a.iter().zip(b).map(|(a, b)| (a - b) * (a - b)).sum();
                match d.sqrt() {
                    0.0..20.0 => 0.1,
                    20.0..40.0 => 0.5,
                    _ => 1.0,
                }
            }
            _ => 1.0,
        };
        let order = if (self.rank - other.rank).abs() < 0.2 {
            0.5
        } else {
            1.0
        };
        let floor = |v: f32| v.max(1e-3 * diagonal);
        let place = floor(distance(self.middle, other.middle));
        let wide = floor((self.size[0] - other.size[0]).abs());
        let high = floor((self.size[1] - other.size[1]).abs());
        color * order * (place * place * wide * high).powf(0.25) / diagonal
    }
}

impl Editor {
    /// Use a finished model as the template for meshes of this one. They get
    /// its deformers, keys, masks and parts, and the forms that fit to their
    /// own shape; parameters and pendulums that are missing come along.
    /// Without `ids` all meshes take part that can be seen.
    pub fn apply_template(
        &mut self,
        mut from: Editor,
        ids: Option<&[String]>,
        how: &Template,
    ) -> Result<Applied, Error> {
        let mut out = Applied::default();
        let ids = match ids {
            Some(ids) => ids.to_vec(),
            None => self.visible_meshes(),
        };
        let sketches =
            |e: &Editor, n: Node| e.parts_above(n).iter().any(|p| e.flag(*p, "isSketch"));
        let mut targets = Vec::new();
        for id in &ids {
            let n = self.art_mesh(id)?;
            if !sketches(self, n) {
                targets.push(n);
            }
        }
        if let Some(other) = how.pairs.keys().find(|k| !ids.contains(k)) {
            return fail(format!("{other} takes no part"));
        }

        // The template on this canvas.
        let (here, there) = (self.canvas()?, from.canvas()?);
        let fit = |i: usize| here[i] as f32 / there[i] as f32;
        let scale = how.scale.unwrap_or(fit(0).min(fit(1)));
        let shift = [0, 1].map(|i| (here[i] as f32 - scale * there[i] as f32) / 2.0 + how.shift[i]);
        from.place_model(here, scale, shift)?;

        // Who belongs to whom.
        let meshes = from.table("drawableSourceSet", "_sources").into_iter();
        let meshes: Vec<Node> = meshes
            .filter(|n| from.tag(*n) == "CArtMeshSource" && !sketches(&from, *n))
            .collect();
        let known = from.shapes(&meshes)?;
        let own = self.shapes(&targets)?;
        let diagonal = (here[0] as f32).hypot(here[1] as f32);
        for s in &own {
            let by_id = |id: &str| known.iter().find(|k| k.id == *id);
            let found = match how.pairs.get(&s.id) {
                Some(None) => None,
                Some(Some(id)) => {
                    let k =
                        by_id(id).ok_or_else(|| Error(format!("the template has no mesh {id}")))?;
                    Some((k, "given"))
                }
                None => {
                    let same = known.iter().find(|k| how.names && k.name == s.name);
                    let near = || how.places.then(|| nearest(s, &known, diagonal)).flatten();
                    match same {
                        Some(k) => Some((k, "name")),
                        None => near().map(|k| (k, "place")),
                    }
                }
            };
            match found {
                Some((k, why)) => out.pairs.push(Pair {
                    mesh: s.id.clone(),
                    template: k.id.clone(),
                    why,
                    apart: s.both(k) / diagonal,
                }),
                None => out.alone.push(s.id.clone()),
            }
        }
        if out.pairs.is_empty() {
            return fail("no mesh has a partner in the template");
        }

        // The drawing as it is now, front first.
        let drawing = self.drawing()?;

        // Only what the pairs need comes along.
        let used: HashSet<&str> = out.pairs.iter().map(|p| p.template.as_str()).collect();
        from.keep_for(&used)?;
        let pendulums = from.pendulum_names();
        let pendulums: Vec<_> = pendulums
            .iter()
            .map(|n| Ok((n.clone(), from.read_pendulum(n)?)))
            .collect::<Result<_, Error>>()?;
        let effects = ["EYE_BLINK", "LIPSYNC"].map(|e| (e, from.effect_group(e)));
        let root = from.root_part()?;
        let top: Vec<String> = from
            .items(root, "_childGuids")
            .into_iter()
            .filter_map(|g| from.by_guid(from.uuid(g)))
            .map(|n| from.id(n).to_owned())
            .collect();
        let brought = self.bring(from, &top, false, None)?;
        out.parameters = brought.parameters;
        out.notes = brought.notes;
        let mut ids: HashMap<String, String> = brought.objects.into_iter().collect();

        // One of its meshes for each of ours.
        let mut partners: Vec<(Node, Node)> = Vec::new();
        let mut taken: HashSet<&str> = HashSet::new();
        let mut twice: Vec<String> = Vec::new();
        for p in &out.pairs {
            let there = ids[&p.template].clone();
            let id = if taken.insert(&p.template) {
                there
            } else {
                let copies = self.duplicate(std::slice::from_ref(&there), false, None)?;
                let copy = copies.into_iter().find(|(a, _)| *a == there);
                let (_, copy) = copy.ok_or_else(|| Error(format!("{there} was not copied")))?;
                twice.push(copy.clone());
                copy
            };
            partners.push((self.thing(&p.mesh)?, self.thing(&id)?));
        }
        let mut masks: HashMap<String, Vec<Node>> = HashMap::new();
        for (p, (mesh, _)) in out.pairs.iter().zip(&partners) {
            let first = self.thing(&ids[&p.template])?;
            let guid = self.need(*mesh, "guid")?;
            let list = masks
                .entry(self.guid(first, "guid").to_owned())
                .or_default();
            list.push(guid);
        }

        let values = self.defaults()?;
        for (mesh, model) in &partners {
            self.follow(*mesh, *model, &values, how, &masks, &mut out.notes)?;
        }

        // The meshes of the template have done their work.
        let gone: HashSet<Node> = partners.iter().map(|(_, m)| *m).collect();
        let guids: HashSet<String> = gone
            .iter()
            .map(|n| self.guid(*n, "guid").to_owned())
            .collect();
        let set = self.need(self.model, "drawableSourceSet")?;
        self.retain(set, "_sources", |_, n| !gone.contains(&n));
        for part in self.table("partSourceSet", "_sources") {
            self.retain(part, "_childGuids", |e, g| !guids.contains(e.uuid(g)));
            if self.has(part, "clipGuidList") {
                self.set_masks(part, &masks)?;
            }
        }
        ids.retain(|_, id| self.thing(id).is_ok());
        out.objects = ids.into_values().collect();
        out.objects.sort();

        if how.order == OrderFrom::Drawing {
            self.number_drawing(&drawing)?;
        }
        for (name, mut p) in pendulums {
            let ids: HashSet<String> = self
                .parameters()
                .into_iter()
                .map(|p| self.id(p).to_owned())
                .collect();
            let there = |id: &String| ids.contains(id);
            let inputs = p.inputs.get_or_insert_default();
            inputs.retain(|i| there(&i.parameter));
            let outputs = p.outputs.get_or_insert_default();
            outputs.retain(|o| there(&o.parameter));
            if inputs.is_empty() || outputs.is_empty() {
                continue;
            }
            if self.pendulum_names().contains(&name) {
                out.notes
                    .push(format!("there is a pendulum {name:?} already; it stays"));
                continue;
            }
            p.index = None;
            self.create_pendulum(&name, &p)?;
            out.pendulums.push(name);
        }
        for (effect, ids) in effects {
            if self.effect_group(effect)?.is_empty() {
                let ids: Vec<String> = ids?
                    .into_iter()
                    .filter(|p| self.parameter(p).is_ok())
                    .collect();
                self.set_effect(effect, &ids)?;
            }
        }
        Ok(out)
    }

    /// Give a mesh the keys, forms and place of a mesh of the template.
    fn follow(
        &mut self,
        mesh: Node,
        model: Node,
        values: &Values,
        how: &Template,
        masks: &HashMap<String, Vec<Node>>,
        notes: &mut Vec<String>,
    ) -> Result<(), Error> {
        let id = self.id(mesh).to_owned();
        // Its shape in the default pose is what it keeps.
        for p in self.keys_by_parameter(mesh) {
            self.remove_all_keys(&id, &p.0, None)?;
        }
        self.set_deformer(&id, None)?;
        if how.meshes && self.floats(self.need(mesh, "positions")?).len() == 8 {
            let settings = density(&self.outline(model, values)?);
            let made = self.generate_mesh(std::slice::from_ref(&id), &settings);
            if let Err(e) = made {
                notes.push(e.to_string());
            }
        }
        let own = self.need(mesh, "keyforms")?;
        let form = self.o.items(own).next();
        let form = form.ok_or_else(|| Error(format!("{id} has no form")))?;
        let shape = self.floats(self.need(form, "positions")?);

        // The mesh of the template is a map: how does a place move with it?
        let rest = self.outline(model, values)?;
        let local = self.posed(model, values)?.positions;
        let triangles = self.triangles_of(model)?;
        let places: Option<Vec<Within>> = shape
            .as_chunks::<2>()
            .0
            .iter()
            .map(|p| locate(rest.as_chunks::<2>().0, &triangles, *p).map(near))
            .collect();
        let name = self.id(model).to_owned();
        let places = places.ok_or_else(|| Error(format!("{name} of the template has no area")))?;
        let mut start = shape.clone();
        if let Some(d) = self.parent_deformer(model) {
            self.space(d, values)?.from_canvas(&mut start);
        }

        let mut order = 500;
        if let Ok(v) = self.number::<i32>(form, "drawOrder") {
            order = v;
        }
        for f in self.items(model, "keyforms") {
            let theirs = self.floats(self.need(f, "positions")?);
            if theirs.len() != local.len() {
                return fail(format!("a form of {name} has other points than its mesh"));
            }
            let mut points = start.clone();
            for (p, w) in points.as_chunks_mut::<2>().0.iter_mut().zip(&places) {
                for (c, k) in w.corners.iter().zip(w.weights) {
                    for axis in 0..2 {
                        let way = theirs[c * 2 + axis] - local[c * 2 + axis];
                        p[axis] += (f64::from(way) * k) as f32;
                    }
                }
            }
            self.put_points(f, &points);
            self.o.set_field(f, "_source", mesh);
            if how.order == OrderFrom::Kept {
                self.set_i32(f, "drawOrder", order);
            }
        }
        for field in [
            "keyforms",
            "keyformGridSource",
            "keyformMorphTargetSet",
            "targetDeformerGuid",
        ] {
            if let Some(v) = self.get(model, field) {
                self.o.set_field(mesh, field, v);
            }
        }
        if how.masks && self.has(model, "clipGuidList") {
            for field in ["clipGuidList", "invertClippingMask"] {
                if let Some(v) = self.get(model, field) {
                    self.o.set_field(mesh, field, v);
                }
            }
            self.set_masks(mesh, masks)?;
        }
        if how.blending {
            for field in ["colorComposition", "alphaComposition", "culling"] {
                if let (Some(v), true) = (self.get(model, field), self.has(mesh, field)) {
                    self.o.set_field(mesh, field, v);
                }
            }
        }
        const CURVES: &str = "CExtendedInterpolationExtension";
        self.retain(mesh, "_extensions", |e, x| e.tag(x) != CURVES);
        if let Some(x) = self.extension(model, CURVES) {
            if let Some(owner) = self.get(x, "super").or(Some(x)) {
                self.o.set_field(owner, "_owner", mesh);
            }
            self.append(mesh, "_extensions", x)?;
        }
        self.take_from_part(mesh);
        let (part, index) = self.place_of(model)?;
        self.put_in_part(mesh, part, index)
    }

    /// Masks of the template become the meshes that took their places.
    fn set_masks(&mut self, n: Node, masks: &HashMap<String, Vec<Node>>) -> Result<(), Error> {
        let own = self.guid(n, "guid").to_owned();
        let mut list: Vec<Node> = Vec::new();
        for g in self.items(n, "clipGuidList") {
            let new = masks.get(self.uuid(g)).cloned().unwrap_or(vec![g]);
            for g in new {
                if self.uuid(g) != own && !list.contains(&g) {
                    list.push(g);
                }
            }
        }
        self.set_list(n, "clipGuidList", list)
    }

    /// Delete everything that these meshes do not need.
    fn keep_for(&mut self, meshes: &HashSet<&str>) -> Result<(), Error> {
        let mut needed: HashSet<Node> = HashSet::new();
        needed.insert(self.root_part()?);
        for id in meshes {
            let n = self.thing(id)?;
            let mut all = self.deformers_above(n);
            all.push(n);
            for x in all {
                needed.extend(self.parts_above(x));
                needed.insert(x);
            }
        }
        let things = self.things().into_iter();
        let gone: Vec<Node> = things.filter(|n| !needed.contains(n)).collect();
        // Drawn things first: what is below a deformer would have to be moved.
        for deformers in [false, true] {
            let some = gone.iter().filter(|n| {
                let tag = self.tag(**n);
                tag.ends_with("DeformerSource") == deformers && !self.is_part(**n)
            });
            let ids: Vec<String> = some.map(|n| self.id(*n).to_owned()).collect();
            if !ids.is_empty() {
                self.delete_objects(&ids, Removal::WithChildren)?;
            }
        }
        let parts: Vec<String> = gone
            .iter()
            .filter(|n| self.is_part(**n))
            .map(|n| self.id(*n).to_owned())
            .collect();
        for id in parts {
            if self.thing(&id).is_ok() {
                self.delete_objects(&[id], Removal::WithChildren)?;
            }
        }
        // Their pictures are not needed, only their shapes.
        for n in self.table("drawableSourceSet", "_sources") {
            self.retain(n, "_extensions", |e, x| {
                e.tag(x) != "CTextureInputExtension"
            });
            let null = self.o.null();
            for field in ["texture", "icon16", "icon32"] {
                if self.has(n, field) {
                    self.o.set_field(n, field, null);
                }
            }
        }
        Ok(())
    }

    /// The parts around something, the innermost first, without the root.
    fn parts_above(&self, n: Node) -> Vec<Node> {
        let mut out = Vec::new();
        let mut at = self.place_of(n).ok();
        while let Some((p, _)) = at.filter(|(p, _)| Ok(*p) != self.root_part()) {
            if out.contains(&p) {
                break;
            }
            out.push(p);
            at = self.place_of(p).ok();
        }
        out
    }

    /// Everything drawn, front first, as far as parts that sort their own
    /// content do not matter.
    fn drawing(&self) -> Result<Vec<Node>, Error> {
        let mut stack = vec![self.root_part()?];
        let mut all: Vec<(i32, usize, Node)> = Vec::new();
        while let Some(n) = stack.pop() {
            if self.is_part(n) {
                let inside = self.items(n, "_childGuids").into_iter().rev();
                stack.extend(inside.filter_map(|g| self.by_guid(self.uuid(g))));
            } else if self.has(n, "clipGuidList") && !self.tag(n).ends_with("DeformerSource") {
                let form = self.base_form(n)?;
                let order = self.number::<i32>(form, "drawOrder")?;
                all.push((-order, all.len(), n));
            }
        }
        all.sort_unstable();
        Ok(all.into_iter().map(|(_, _, n)| n).collect())
    }

    /// Draw orders that keep a drawing as it is, whatever parts things are in.
    fn number_drawing(&mut self, drawing: &[Node]) -> Result<(), Error> {
        let n = drawing.len() as i32;
        let step = match n {
            0..80 => 10,
            80..160 => 5,
            160..400 => 2,
            400..800 => 1,
            _ => 0,
        };
        for (i, x) in drawing.iter().enumerate() {
            let order = 500 + (n / 2 - i as i32) * step;
            let mut forms = self.items(*x, "keyforms");
            forms.dedup();
            for f in forms {
                self.set_i32(f, "drawOrder", order);
            }
        }
        Ok(())
    }

    fn shapes(&self, meshes: &[Node]) -> Result<Vec<Shape>, Error> {
        let drawing = self.drawing()?;
        let values = self.defaults()?;
        let mut out = Vec::new();
        for n in meshes {
            let points = self.outline(*n, &values)?;
            let points = points.as_chunks::<2>().0.to_vec();
            if points.len() < 3 || self.triangles_of(*n)?.is_empty() {
                continue;
            }
            let count = points.len() as f32;
            let sum = |c: usize| points.iter().map(|p| p[c]).sum::<f32>() / count;
            let wide = |c: usize| {
                let all = points.iter().map(|p| p[c]);
                all.clone().fold(f32::MIN, f32::max) - all.fold(f32::MAX, f32::min)
            };
            let rank = drawing.iter().position(|x| x == n).unwrap_or(0);
            out.push(Shape {
                id: self.id(*n).to_owned(),
                name: self.text(*n, "localName").unwrap_or_default().to_owned(),
                middle: [sum(0), sum(1)],
                size: [wide(0), wide(1)],
                points,
                color: self.main_color(*n),
                rank: rank as f32 / drawing.len().max(1) as f32,
            });
        }
        Ok(out)
    }

    /// The color most of a picture has, if it can be seen at all.
    fn main_color(&self, mesh: Node) -> Option<[f32; 3]> {
        let (_, image, _) = self.image_of(mesh).ok()?;
        let picture = self
            .picture(self.need(image, "_filteredImage").ok()?)
            .ok()?;
        let mut bins: HashMap<[u8; 3], (u32, [f32; 3])> = HashMap::new();
        let every = (picture.pixels.len() / 4096).max(1);
        for [r, g, b, a] in picture.pixels.iter().step_by(every) {
            if *a > 127 {
                let c = [*r, *g, *b];
                let bin = bins.entry(c.map(|v| v / 40)).or_default();
                bin.0 += 1;
                bin.1
                    .iter_mut()
                    .zip(c)
                    .for_each(|(s, v)| *s += f32::from(v));
            }
        }
        let (count, sum) = bins.into_values().max_by_key(|b| b.0)?;
        Some(sum.map(|s| s / count as f32))
    }
}

/// Settings for a mesh with about as many points as another one has.
fn density(points: &[f32]) -> MeshSettings {
    let points = points.as_chunks::<2>().0;
    let wide = |c: usize| {
        let all = points.iter().map(|p| p[c]);
        all.clone().fold(f32::MIN, f32::max) - all.fold(f32::MAX, f32::min)
    };
    let step = 1.5 * (wide(0) * wide(1) / points.len().max(1) as f32).sqrt();
    let t = ((step - 25.0) / 53.0).clamp(0.0, 1.0);
    let mix = |a: f32, b: f32| (a + (b - a) * t) as i32;
    let step = step.clamp(8.0, 150.0) as i32;
    MeshSettings {
        outer: step,
        inner: step,
        margin: mix(3.0, 15.0),
        inner_margin: mix(0.0, 8.0),
        min_margin: mix(1.0, 5.0),
        min_points: mix(5.0, 14.0),
        threshold: 0,
    }
}

/// Places far outside of a mesh go with its nearest edge or corner; close to
/// it they go on like the triangle.
fn near(mut w: Within) -> Within {
    let size: f64 = w.weights.iter().map(|v| v.abs()).sum();
    if size > 2.0 {
        w.weights.iter_mut().for_each(|v| *v = v.max(0.0));
        let sum: f64 = w.weights.iter().sum();
        w.weights.iter_mut().for_each(|v| *v /= sum);
    }
    w
}

fn nearest<'a>(s: &Shape, known: &'a [Shape], diagonal: f32) -> Option<&'a Shape> {
    let mut all: Vec<(f32, &Shape)> = known.iter().map(|k| (s.unlike(k, diagonal), k)).collect();
    all.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (first, one) = all.first().copied()?;
    if first > 0.01 {
        // Nothing is alike; the closest shape then.
        let far = |k: &Shape| apart(&s.points, &k.points);
        return known.iter().min_by(|a, b| far(a).total_cmp(&far(b)));
    }
    let mut best = (first * s.both(one), one);
    for pair in all.windows(2).take(9) {
        if pair[1].0 >= 20.0 * pair[0].0 {
            break;
        }
        let cost = pair[1].0 * s.both(pair[1].1);
        if cost < best.0 {
            best = (cost, pair[1].1);
        }
    }
    Some(best.1)
}
