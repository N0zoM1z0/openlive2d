//! A project from a model of Cubism 2. Rules:
//! `docs/reverse-engineering/22-cubism2-files.md`, part 3.

use std::collections::{HashMap, HashSet};

use l2d_moc2::{Deformer, Keys, Kind, Mesh, Model};
use l2d_play::old::new_id;
use l2d_project::affine::Affine;
use l2d_project::texture::Picture;
use l2d_psd::{Content, Document, Layer};
use l2d_xml::Node;

use crate::{Editor, Error, Import, fail};

/// Color compositions by number; a `.moc` can hold those up to 11.
const COMPOSITIONS: [(u8, &str); 9] = [
    (0, "NORMAL"),
    (1, "ADD"),
    (2, "MULTIPLY"),
    (3, "ADD_R2_TSL"),
    (4, "ADD_R2"),
    (6, "DARKEN"),
    (8, "MULTIPLY_R2"),
    (9, "COLORBURN_TSL"),
    (11, "LINEARBURN_TSL"),
];

/// Parameters that programs move by themselves.
const EFFECTS: [(&str, &[&str]); 2] = [
    ("EYE_BLINK", &["PARAM_EYE_L_OPEN", "PARAM_EYE_R_OPEN"]),
    ("LIPSYNC", &["PARAM_MOUTH_OPEN_Y"]),
];

/// Pixels around the triangles of a mesh that belong to its picture, too.
const MARGIN: f32 = 2.0;

/// How to bring an old model over.
#[derive(Debug, Clone, Default)]
pub struct Old {
    pub name: String,
    /// Names and pictures, by the numbers that meshes use.
    pub textures: Vec<(String, Picture)>,
    /// Leave `PARAM_ANGLE_X` as it is and do not write `ParamAngleX`.
    pub keep_ids: bool,
    /// Old ids of hidden parts that have to be there nevertheless, because
    /// something shows them.
    pub needed: HashSet<String>,
    /// What only projects know, by old ids: names, descriptions of parameters,
    /// parts that are drafts, objects that are hidden or locked alone.
    pub names: HashMap<String, String>,
    pub descriptions: HashMap<String, String>,
    pub sketches: HashSet<String>,
    pub hidden: HashSet<String>,
    pub locked: HashSet<String>,
}

impl Old {
    /// The settings for a project of the old editor. Its own pictures go to
    /// `textures`.
    pub fn of(p: &l2d_moc2::Project) -> Result<Self, Error> {
        let picture = |(name, data): &(String, Vec<u8>)| {
            let picture = Picture::read_png(data);
            let picture = picture.map_err(|e| Error(format!("the texture {name}: {e}")))?;
            Ok((name.clone(), picture))
        };
        Ok(Old {
            name: p.name.clone(),
            textures: p
                .textures
                .iter()
                .map(picture)
                .collect::<Result<_, Error>>()?,
            names: p.names.clone(),
            descriptions: p.descriptions.clone(),
            sketches: p.sketches.clone(),
            hidden: p.hidden.clone(),
            locked: p.locked.clone(),
            ..Old::default()
        })
    }

    fn name_of<'a>(&'a self, id: &'a str) -> &'a str {
        self.names.get(id).map_or(id, String::as_str)
    }
}

/// New ids for old ones.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NewIds {
    pub parameters: HashMap<String, String>,
    pub parts: HashMap<String, String>,
    pub meshes: HashMap<String, String>,
    pub deformers: HashMap<String, String>,
}

/// All ids of a model are different, whatever they belong to.
fn free(used: &mut HashSet<String>, wanted: &str) -> String {
    // Room for a number.
    let stem: String = wanted.chars().take(63).collect();
    let more = (0..).map(|n| format!("{}__{n}", stem.chars().take(56).collect::<String>()));
    let mut all = std::iter::once(stem.clone()).chain(more);
    let id = all.find(|id| !used.contains(id));
    let id = id.expect("there is always another number");
    used.insert(id.clone());
    id
}

impl NewIds {
    fn of(model: &Model, undefined: &[&Keys], keep: bool) -> Self {
        let mut used: HashSet<String> = ["__RootPart__", "__RootDeformer__", "__NotInitialized__"]
            .map(str::to_owned)
            .into();
        let mut out = NewIds::default();
        let clean = l2d_play::old::clean;
        let words = |id: &str, part: bool| match keep {
            true => clean(id),
            false => new_id(id, part),
        };
        let defined = model.parameters.iter().map(|p| &p.id);
        for id in defined.chain(undefined.iter().map(|k| &k.parameter)) {
            let new = out.parameters.entry(id.clone());
            new.or_insert_with(|| free(&mut used, &words(id, false)));
        }
        for d in model.deformers() {
            let new = out.deformers.entry(d.id.clone());
            new.or_insert_with(|| free(&mut used, &clean(&d.id)));
        }
        for m in model.meshes() {
            let new = out.meshes.entry(m.id.clone());
            new.or_insert_with(|| free(&mut used, &clean(&m.id)));
        }
        for p in model.parts.iter().rev() {
            let new = out.parts.entry(p.id.clone());
            new.or_insert_with(|| free(&mut used, &words(&p.id, true)));
        }
        out
    }
}

/// Deformers whose parents all exist; the old runtime ignores the others.
fn rooted(model: &Model) -> HashSet<&str> {
    let parents: HashMap<&str, Option<&str>> = model
        .deformers()
        .map(|d| (d.id.as_str(), d.parent.as_deref()))
        .collect();
    let good = |id: &&str| {
        let mut at = Some(*id);
        // More steps than deformers mean a circle.
        for _ in 0..=parents.len() {
            match at {
                None => return true,
                Some(id) => match parents.get(id) {
                    Some(parent) => at = *parent,
                    None => return false,
                },
            }
        }
        false
    };
    parents.keys().copied().filter(good).collect()
}

/// Pixels of a picture that the triangles of a mesh cover, with a margin.
fn covered(m: &Mesh, width: usize, height: usize) -> HashSet<[u32; 2]> {
    let mut out = HashSet::new();
    let size = [width as f32, height as f32];
    let point = |i: usize| [m.uvs[2 * i] * size[0], m.uvs[2 * i + 1] * size[1]];
    for t in m.indices.chunks_exact(3) {
        let mut p = [point(t[0]), point(t[1]), point(t[2])];
        let cross = |a: [f32; 2], b: [f32; 2], c: [f32; 2]| {
            (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
        };
        if cross(p[0], p[1], p[2]) < 0.0 {
            p.swap(1, 2);
        }
        let range = |k: usize| {
            let (low, high) = p
                .iter()
                .fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(v[k]), b.max(v[k])));
            let end = |v: f32| v.clamp(0.0, size[k]) as u32;
            end((low - MARGIN).floor())..end((high + MARGIN).ceil())
        };
        for y in range(1) {
            for x in range(0) {
                let c = [x as f32 + 0.5, y as f32 + 0.5];
                let near = (0..3).all(|i| {
                    let (a, b) = (p[i], p[(i + 1) % 3]);
                    let long = (b[0] - a[0]).hypot(b[1] - a[1]);
                    long == 0.0 || cross(a, b, c) >= -MARGIN * long
                });
                if near {
                    out.insert([x, y]);
                }
            }
        }
    }
    out
}

/// What a mesh shows, without the picture.
fn plain_layer(name: &str) -> Layer {
    Layer {
        blend: *b"norm",
        ..Layer::new(name, Content::Group(Vec::new()))
    }
}

/// Meshes that show the same place of a texture.
struct Piece<'a> {
    meshes: Vec<&'a Mesh>,
    pixels: HashSet<[u32; 2]>,
}

/// Meshes share a picture when most of the smaller one lies in the other.
fn pieces<'a>(meshes: Vec<&'a Mesh>, width: usize, height: usize) -> Vec<Piece<'a>> {
    let mut out: Vec<Piece> = Vec::new();
    for m in meshes {
        let mut piece = Piece {
            pixels: covered(m, width, height),
            meshes: vec![m],
        };
        let mut i = 0;
        while i < out.len() {
            let (a, b) = (&out[i].pixels, &piece.pixels);
            let (small, large) = if a.len() < b.len() { (a, b) } else { (b, a) };
            let common = small.iter().filter(|p| large.contains(*p)).count();
            if 2 * common > small.len() {
                let other = out.remove(i);
                piece.pixels.extend(other.pixels);
                piece.meshes.splice(0..0, other.meshes);
            } else {
                i += 1;
            }
        }
        out.push(piece);
    }
    out
}

/// What a piece shows, cut out of the texture.
fn cut(texture: &Picture, pixels: &HashSet<[u32; 2]>) -> l2d_psd::Picture {
    let side = |k: usize| {
        let all = pixels.iter().map(|p| p[k] as usize);
        let (low, high) = all.fold((usize::MAX, 0), |(a, b), v| (a.min(v), b.max(v + 1)));
        if low < high {
            (low, high - low)
        } else {
            (0, 1)
        }
    };
    let ((x, width), (y, height)) = (side(0), side(1));
    let mut out = vec![[0; 4]; width * height];
    for p in pixels {
        let [px, py] = p.map(|v| v as usize);
        out[(py - y) * width + px - x] = texture.pixels[py * texture.width + px];
    }
    l2d_psd::Picture {
        x: x as i32,
        y: y as i32,
        width,
        height,
        pixels: out,
    }
}

/// A new project that looks and moves like an old model. The notes say what
/// could not be kept.
pub fn convert_moc(old: &Model, how: &Old) -> Result<(Editor, NewIds, Vec<String>), Error> {
    let mut notes = Vec::new();
    let size = [old.width, old.height].map(|v| v as usize);
    let mut e = Editor::bare(&how.name, size[0], size[1])?;

    // Parameters. The old runtime takes ones that are not defined as zero.
    let known: HashSet<&str> = old.parameters.iter().map(|p| p.id.as_str()).collect();
    let deformers = old.deformers().flat_map(|d| &d.keys);
    let mut undefined: Vec<&Keys> = deformers
        .chain(old.meshes().flat_map(|m| &m.keys))
        .filter(|k| !known.contains(k.parameter.as_str()))
        .collect();
    undefined.sort_by(|a, b| a.parameter.cmp(&b.parameter));
    let ids = NewIds::of(old, &undefined, how.keep_ids);
    let mut parameters: HashMap<&str, Node> = HashMap::new();
    for p in &old.parameters {
        if !parameters.contains_key(p.id.as_str()) {
            let default = p.default.clamp(p.min, p.max);
            let n = {
                let about = how.descriptions.get(&p.id).map_or("", String::as_str);
                let range = [p.min, p.max, default];
                e.plain_parameter(&ids.parameters[&p.id], how.name_of(&p.id), range, about)?
            };
            parameters.insert(&p.id, n);
        }
    }
    for all in undefined.chunk_by(|a, b| a.parameter == b.parameter) {
        let id = &all[0].parameter;
        let keys = all.iter().flat_map(|k| &k.keys);
        let (min, max) = keys.fold((0.0f32, 0.0f32), |(a, b), k| (a.min(*k), b.max(*k)));
        let n = e.plain_parameter(&ids.parameters[id], id, [min, max, 0.0], "")?;
        parameters.insert(id, n);
        notes.push(format!("the parameter {id} was not defined"));
    }
    e.sync_random_poses()?;
    for (effect, all) in EFFECTS {
        let all = all.iter().filter_map(|id| ids.parameters.get(*id));
        e.set_effect(effect, &all.cloned().collect::<Vec<_>>())?;
    }
    let bindings = |keys: &[Keys]| -> Vec<(Node, Vec<f32>)> {
        let one = |k: &Keys| (parameters[k.parameter.as_str()], k.keys.clone());
        keys.iter().map(one).collect()
    };

    // Deformers first without parents, because they come in any order.
    let rooted = rooted(old);
    let good = |parent: &Option<String>| match parent {
        Some(p) => rooted.contains(p.as_str()),
        None => true,
    };
    let mut bones: HashMap<&str, Node> = HashMap::new();
    for d in old.deformers() {
        if !rooted.contains(d.id.as_str()) {
            notes.push(format!("{} is left out, its deformer does not exist", d.id));
        } else if !bones.contains_key(d.id.as_str()) {
            let n = e.old_deformer(
                d,
                &ids.deformers[&d.id],
                how.name_of(&d.id),
                &bindings(&d.keys),
            )?;
            e.add_source("deformerSourceSet", n)?;
            bones.insert(&d.id, n);
        }
    }
    for d in old.deformers() {
        if let Some(&n) = bones.get(d.id.as_str()) {
            e.set_target(n, d.parent.as_deref().map(|p| bones[p]))?;
        }
    }

    // Pictures with their meshes.
    let mut drawn: HashMap<&str, Node> = HashMap::new();
    let mut by_texture: Vec<Vec<&Mesh>> = vec![Vec::new(); how.textures.len()];
    let mut without = Vec::new();
    let mut seen = HashSet::new();
    for m in old.meshes() {
        if !good(&m.parent) {
            notes.push(format!("{} is left out, its deformer does not exist", m.id));
        } else if m.indices.is_empty() || m.uvs.is_empty() {
            notes.push(format!("{} is left out, it has no triangles", m.id));
        } else if !seen.insert(m.id.as_str()) {
            notes.push(format!("a second mesh {} is left out", m.id));
        } else {
            match by_texture.get_mut(m.texture) {
                Some(all) => all.push(m),
                None => {
                    notes.push(format!("{} wants the texture {}", m.id, m.texture));
                    without.push(m);
                }
            }
        }
    }
    let empty = Picture {
        width: 64,
        height: 64,
        pixels: vec![[0; 4]; 64 * 64],
    };
    let mut textures: Vec<(&str, &Picture, Vec<&Mesh>)> = Vec::new();
    for ((name, picture), meshes) in how.textures.iter().zip(by_texture) {
        textures.push((name, picture, meshes));
    }
    if !without.is_empty() {
        textures.push(("missing", &empty, without));
    }
    for (name, picture, meshes) in textures {
        if meshes.is_empty() {
            notes.push(format!("nothing uses the texture {name}"));
            continue;
        }
        if picture.width == 0 || picture.height == 0 {
            return fail(format!("the texture {name} is empty"));
        }
        e.old_texture(name, picture, meshes, &ids, &mut drawn, &mut notes)?;
    }

    for m in old.meshes() {
        let Some(&n) = drawn.get(m.id.as_str()) else {
            continue;
        };
        e.set_target(n, m.parent.as_deref().map(|p| bones[p]))?;
        e.set_coordinates(n, m.parent.is_some())?;
        e.set_table(n, &bindings(&m.keys), |e, form, i| {
            e.put_points(form, &m.forms[i]);
            e.set_f32(form, "opacity", m.opacities[i]);
            e.set_i32(form, "drawOrder", m.orders[i]);
            Ok(())
        })?;
        let mut masks = Vec::new();
        for id in &m.masks {
            match drawn.get(id.as_str()) {
                Some(&mask) => masks.push(e.need(mask, "guid")?),
                None => notes.push(format!("{} has no mask {id}", m.id)),
            }
        }
        e.set_list(n, "clipGuidList", masks)?;
    }

    // Parts. Lists of projects begin at the front, old ones at the back.
    let mut placed = HashSet::new();
    for p in &old.parts {
        let id = &ids.parts[&p.id];
        if !placed.insert(id) {
            notes.push(format!("a second part {} is left out", p.id));
            continue;
        }
        e.create_part(how.name_of(&p.id), Some(id), None, &[])?;
        let part = e.part(Some(id))?;
        e.set_flag(part, "isLocked", p.locked);
        if how.sketches.contains(&p.id) {
            e.set_flag(part, "isSketch", true);
        }
        let shown = p.visible || how.needed.contains(&p.id);
        e.set_flag(part, "isVisible", shown);
        if !shown {
            notes.push(format!("the part {} is hidden", p.id));
        }
        let inside = p.deformers.iter().map(|d| bones.get(d.id.as_str()));
        let meshes = p.meshes.iter().rev();
        let inside = inside.chain(meshes.map(|m| drawn.get(m.id.as_str())));
        for &n in inside.flatten() {
            // Of two with the same id only one is here.
            if e.place_of(n).is_err() {
                e.put_in_part(n, part, usize::MAX)?;
                if e.tag(n) == "CArtMeshSource" {
                    e.add_source("drawableSourceSet", n)?;
                }
            }
        }
    }
    for (id, &n) in bones.iter().chain(&drawn) {
        e.set_text(n, "localName", "s", how.name_of(id));
        if how.hidden.contains(*id) {
            e.set_flag(n, "isVisible", false);
        }
        if how.locked.contains(*id) {
            e.set_flag(n, "isLocked", true);
        }
    }
    e.pending.clear();
    e.use_atlases(&HashSet::new(), None)?;
    Ok((e, ids, notes))
}

impl Editor {
    /// Points are pixels on the canvas and parts of something below a deformer.
    fn set_coordinates(&mut self, n: Node, local: bool) -> Result<(), Error> {
        let name = if local { "DeformerLocal" } else { "Canvas" };
        for f in self.items(n, "keyforms") {
            let c = self.need(f, "coordType")?;
            self.set_text(c, "coordName", "s", name);
        }
        Ok(())
    }

    fn old_deformer(
        &mut self,
        d: &Deformer,
        id: &str,
        name: &str,
        keys: &[(Node, Vec<f32>)],
    ) -> Result<Node, Error> {
        let n = match &d.kind {
            Kind::Warp { columns, rows, .. } => {
                let cells = [*columns as i32, *rows as i32];
                let n = self.even_warp(id, name, [0.0, 0.0, 1.0, 1.0], cells, [2, 2])?;
                self.set_flag(n, "isQuadTransform", false);
                n
            }
            Kind::Rotation(_) => self.rotation(id, name, [0.0; 2], 0.0, 100.0, 100.0 / 3.0)?,
        };
        self.set_coordinates(n, d.parent.is_some())?;
        self.set_table(n, keys, |e, form, i| {
            e.set_f32(form, "opacity", d.opacities[i]);
            match &d.kind {
                Kind::Warp { forms, .. } => e.put_points(form, &forms[i]),
                Kind::Rotation(forms) => {
                    let j = &forms[i];
                    e.set_f32(form, "originX", j.origin[0]);
                    e.set_f32(form, "originY", j.origin[1]);
                    e.set_f32(form, "scale", j.scale);
                    e.set_f32(form, "angle", j.angle);
                    e.set_flag(form, "isReflectX", j.reflect[0]);
                    e.set_flag(form, "isReflectY", j.reflect[1]);
                }
            }
            Ok(())
        })?;
        Ok(n)
    }

    /// A texture becomes an atlas with a fixed picture. What each mesh shows is
    /// cut out as a layer, so that other atlases can be made later.
    fn old_texture<'a>(
        &mut self,
        name: &str,
        picture: &Picture,
        meshes: Vec<&'a Mesh>,
        ids: &NewIds,
        drawn: &mut HashMap<&'a str, Node>,
        notes: &mut Vec<String>,
    ) -> Result<(), Error> {
        let (width, height) = (picture.width, picture.height);
        let how = Import {
            name: name.to_owned(),
            file: format!("{name}.png"),
            clipping: false,
        };
        let (mut source, root) = self.source()?;
        let mut places = Vec::new();
        for piece in pieces(meshes, width, height) {
            let shown = cut(picture, &piece.pixels);
            let layer = plain_layer(&piece.meshes[0].id);
            let (n, resource, own) = self.layer(&mut source, root, &layer, &shown)?;
            let image = self.model_image(&mut source, &layer, &shown, n, resource, &own)?;
            let place = Affine::translate(shown.x.into(), shown.y.into());
            places.push((image, place, place));
            for m in piece.meshes {
                let mode = COMPOSITIONS.iter().find(|(n, _)| *n == m.composition);
                let mode = mode.map_or_else(
                    || {
                        notes.push(format!(
                            "{} is drawn normally, not as {}",
                            m.id, m.composition
                        ));
                        "NORMAL"
                    },
                    |(_, mode)| mode,
                );
                let layer = plain_layer(&ids.meshes[&m.id]);
                let n = self.mesh(&layer, &shown, mode, image, resource, &own)?;
                self.set_text(n, "localName", "s", m.id.clone());
                self.set_flag(n, "culling", m.culling);
                let on = |p: &[f32; 2]| [p[0] * width as f32, p[1] * height as f32];
                let points: Vec<[f32; 2]> = m.uvs.as_chunks::<2>().0.iter().map(on).collect();
                let triangles: Vec<[usize; 3]> = m.indices.as_chunks::<3>().0.to_vec();
                self.put_mesh(n, &points, &triangles)?;
                drawn.insert(&m.id, n);
            }
        }
        let document = Document {
            width,
            height,
            layers: Vec::new(),
            notes: Vec::new(),
        };
        self.layered_image(&source, root, &document, &how)?;
        self.image_group(&source, &how)?;
        self.new_atlas(name, picture, &places, true)?;
        Ok(())
    }
}
