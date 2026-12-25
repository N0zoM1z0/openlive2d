//! Deformers for a whole figure or a face, from what its layers show. Somebody
//! says what that is, or the network of the reference guesses it.

use std::collections::HashMap;
use std::path::PathBuf;

use l2d_net::{Network, Tensor};
use l2d_project::Project;
use l2d_project::export::Settings;
use l2d_render::{Texture, render_at};
use l2d_xml::Node;

use crate::compile::{compile, ready};
use crate::{Editor, Error, fail};

/// What a mesh shows, in the order of the network's results.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Role {
    Nothing,
    Arm,
    UpperBody,
    LowerBody,
    /// Everything of the head that is not in the face, above all the hair.
    Head,
    Face,
    Brow,
    Eye,
    Eyeball,
    Nose,
    Mouth,
    Ear,
    Neck,
}

impl Role {
    pub const ALL: [(&str, Role); 13] = [
        ("none", Role::Nothing),
        ("arm", Role::Arm),
        ("upper body", Role::UpperBody),
        ("lower body", Role::LowerBody),
        ("head", Role::Head),
        ("face", Role::Face),
        ("brow", Role::Brow),
        ("eye", Role::Eye),
        ("eyeball", Role::Eyeball),
        ("nose", Role::Nose),
        ("mouth", Role::Mouth),
        ("ear", Role::Ear),
        ("neck", Role::Neck),
    ];

    pub fn name(self) -> &'static str {
        Role::ALL[self as usize].0
    }

    /// Whether there are two of them.
    fn paired(self) -> bool {
        matches!(
            self,
            Role::Arm | Role::Brow | Role::Eye | Role::Eyeball | Role::Ear
        )
    }

    /// Words like `eye L`: the side is that of the character. Without a side
    /// the place on the canvas decides.
    pub fn read(text: &str) -> Result<(Role, Option<bool>), Error> {
        let (name, left) = match text.rsplit_once(' ') {
            Some((name, "L")) => (name, Some(true)),
            Some((name, "R")) => (name, Some(false)),
            _ => (text, None),
        };
        let found = Role::ALL.iter().find(|(n, _)| *n == name);
        match found {
            Some((_, role)) if left.is_none() || role.paired() => Ok((*role, left)),
            _ => fail(format!(
                "{text:?} is none of {}; arm, brow, eye, eyeball and ear can have a side, \
                 like \"eye L\"",
                Role::ALL.map(|(n, _)| n).join(", ")
            )),
        }
    }
}

/// What the network says about a mesh.
#[derive(Debug, Clone, PartialEq)]
pub struct Guess {
    pub mesh: String,
    pub role: Role,
    /// Share of the best answer among all, up to 1.
    pub sure: f32,
    /// The next best answer.
    pub or: Role,
}

/// A new deformer.
#[derive(Debug, Clone, PartialEq)]
pub struct Built {
    pub id: String,
    pub name: String,
    /// The meshes that hang on it directly.
    pub meshes: Vec<String>,
}

/// Which deformers to make.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Plan {
    /// Only warps for the parts of a face, without a body around them.
    pub face_only: bool,
    /// Make both sides equal.
    pub symmetric: bool,
    pub cells: [i32; 2],
}

/// Left, top, width and height.
type Box4 = [f32; 4];

fn join(a: Box4, b: Box4) -> Box4 {
    let (x, y) = (a[0].min(b[0]), a[1].min(b[1]));
    let (r, d) = (
        (a[0] + a[2]).max(b[0] + b[2]),
        (a[1] + a[3]).max(b[1] + b[3]),
    );
    [x, y, r - x, d - y]
}

/// Move all sides away by a share of the size.
fn widen([x, y, w, h]: Box4, share: f32) -> Box4 {
    let (dx, dy) = (w * share, h * share);
    [x - dx, y - dy, w + 2.0 * dx, h + 2.0 * dy]
}

/// Another size around the same middle.
fn sized([x, y, w, h]: Box4, [nw, nh]: [f32; 2]) -> Box4 {
    [x + (w - nw) / 2.0, y + (h - nh) / 2.0, nw, nh]
}

fn mirrored([x, y, w, h]: Box4, axis: f32) -> Box4 {
    [2.0 * axis - x - w, y, w, h]
}

/// How much larger the warps of the face are than what is in them: a share of
/// the size and one of the distance of the eyes. Then the handles.
const FACE_PARTS: [(&str, [f32; 2], [i32; 2]); 9] = [
    ("Face Warp", [1.1, 0.25], [2, 2]),
    ("Eye", [1.13, 0.4], [3, 3]),
    ("Eyeball", [0.98, 0.14], [2, 2]),
    ("Eyebrow Warp", [0.87, 0.98], [2, 2]),
    ("Eyebrow Position", [0.83, 0.63], [2, 2]),
    ("Eyebrow Angle", [0.89, 0.23], [2, 2]),
    ("Ear", [0.85, 0.3], [2, 2]),
    ("Mouth Warp", [0.95, 0.43], [3, 2]),
    ("Nose Warp", [1.1, 0.14], [2, 2]),
];

enum Shape {
    Warp(Box4, [i32; 2]),
    Joint([f32; 2]),
}

struct Planned {
    name: String,
    /// Place in the list of deformers.
    parent: Option<usize>,
    shape: Shape,
    holds: Option<(Role, bool)>,
}

/// Meshes by what they show; the side is false for things without one.
type Groups = HashMap<(Role, bool), Vec<Node>>;

struct Draft {
    list: Vec<Planned>,
}

impl Draft {
    fn add(
        &mut self,
        name: impl Into<String>,
        parent: Option<usize>,
        shape: Shape,
        holds: Option<(Role, bool)>,
    ) -> Option<usize> {
        self.list.push(Planned {
            name: name.into(),
            parent,
            shape,
            holds,
        });
        Some(self.list.len() - 1)
    }
}

/// The folder with the network files: the one that is given, `L2D_NETWORKS`,
/// or `l2d/networks` among the settings of the user. The files belong to the
/// reference program and do not come with this one.
pub fn network(dir: Option<&str>, file: &str) -> Result<Network, Error> {
    let set = |name: &str| {
        std::env::var_os(name)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    let config = || {
        let base = set("XDG_CONFIG_HOME")
            .or_else(|| set("APPDATA"))
            .or_else(|| set("HOME").map(|h| h.join(".config")))?;
        Some(base.join("l2d").join("networks"))
    };
    let dir = dir
        .map(PathBuf::from)
        .or_else(|| set("L2D_NETWORKS"))
        .or_else(config);
    let path = dir.unwrap_or_default().join(file);
    let data = std::fs::read(&path).map_err(|e| {
        Error(format!(
            "{}: {e}. The networks are in the folder data/AI of the Cubism editor; name a folder \
             with them in `networks` or in the variable L2D_NETWORKS",
            path.display()
        ))
    })?;
    Network::read(&data).map_err(|e| Error(format!("{}: {e}", path.display())))
}

/// Side of the pictures that the network looks at.
const SIDE: usize = 224;
/// How dark the rest of the figure is behind the mesh in question.
const DARK: f32 = 1.0 - 0.941_176_5;
const MEAN: [f32; 3] = [0.485, 0.456, 0.406];
const DEVIATION: [f32; 3] = [0.229, 0.224, 0.225];

/// A picture of any size as the network wants it, without keeping its
/// proportions. Colors go from 0 to 255.
fn stretched(pixels: &[[f32; 3]], [w, h]: [usize; 2]) -> Vec<f32> {
    let along = |i: usize, n: usize| {
        let at = ((i as f32 + 0.5) * n as f32 / SIDE as f32 - 0.5).clamp(0.0, (n - 1) as f32);
        let low = at as usize;
        (low, (low + 1).min(n - 1), at.fract())
    };
    let mut out = vec![0.0; 3 * SIDE * SIDE];
    for y in 0..SIDE {
        let (y0, y1, fy) = along(y, h);
        for x in 0..SIDE {
            let (x0, x1, fx) = along(x, w);
            for c in 0..3 {
                let at = |x: usize, y: usize| pixels[y * w + x][c];
                let top = at(x0, y0) + (at(x1, y0) - at(x0, y0)) * fx;
                let low = at(x0, y1) + (at(x1, y1) - at(x0, y1)) * fx;
                let v = (top + (low - top) * fy) / 255.0;
                out[(c * SIDE + y) * SIDE + x] = (v - MEAN[c]) / DEVIATION[c];
            }
        }
    }
    out
}

impl Editor {
    /// Let the network look at meshes, each drawn over a dark picture of the
    /// whole figure. Without `ids` all that can be seen; those that are not
    /// drawn in the resting pose are left out.
    pub fn classify(&self, network: &Network, ids: Option<&[String]>) -> Result<Vec<Guess>, Error> {
        let wanted: Vec<Node> = match ids {
            Some(ids) => ids
                .iter()
                .map(|i| self.art_mesh(i))
                .collect::<Result<_, _>>()?,
            None => self.shown_meshes(),
        };
        let bad = |e: &dyn std::fmt::Display| Error(e.to_string());
        let project = Project::read(&self.write()).map_err(|e| bad(&e))?;
        let (project, model, _) = ready(project, false)?;
        let choices = Settings {
            version: l2d_moc3::LATEST_VERSION,
            images: true,
            ..Settings::of(&model)
        };
        let (result, _) = compile(&project, &model, &choices)?;
        let mut textures = Vec::new();
        for atlas in &result.textures {
            let p = project.atlas(atlas).map_err(|e| bad(&e))?;
            let image = l2d_render::Image::from_straight(p.width, p.height, p.pixels);
            textures.push(Texture::layer(image));
        }
        let model = l2d_eval::Model::new(result.moc);
        let moc = model.moc();
        let frame = model.evaluate(&model.default_pose());
        let canvas = [moc.canvas.width, moc.canvas.height];
        let scale = 1280.0 / canvas[0].max(canvas[1]);
        let size = canvas.map(|v| ((v * scale).round() as usize).max(1));
        let matrix = [scale, 0.0, 0.0, scale, 0.0, 0.0];
        let full = render_at(moc, &frame, &textures, &matrix, size, 2).map_err(|e| bad(&e))?;

        let places = moc.ids(l2d_moc3::Sec::MeshId);
        let mut alone = frame.clone();
        alone.drawables.iter_mut().for_each(|d| d.visible = false);
        let mut out = Vec::new();
        for n in wanted {
            let id = self.id(n).to_owned();
            let Some(i) = places.iter().position(|p| *p == id) else {
                continue;
            };
            if !frame.drawables[i].visible {
                continue;
            }
            // Its box with some room, in whole pixels.
            let (mut low, mut high) = ([f32::MAX; 2], [f32::MIN; 2]);
            for p in frame.drawables[i].positions.chunks_exact(2) {
                let unit = moc.canvas.pixels_per_unit;
                let p = [
                    moc.canvas.origin_x + p[0] * unit,
                    moc.canvas.origin_y - p[1] * unit,
                ];
                for a in 0..2 {
                    low[a] = low[a].min(p[a] * scale);
                    high[a] = high[a].max(p[a] * scale);
                }
            }
            let room = 0.03 * size[1] as f32;
            let from = low.map(|v| (v - room).max(0.0) as usize);
            let to = [0, 1].map(|a| ((high[a] + room).max(0.0) as usize).min(size[a]));
            if to[0] <= from[0] || to[1] <= from[1] {
                continue;
            }
            let crop = [to[0] - from[0], to[1] - from[1]];
            let matrix = [scale, 0.0, 0.0, scale, -(from[0] as f32), -(from[1] as f32)];
            alone.drawables[i].visible = true;
            let own = render_at(moc, &alone, &textures, &matrix, crop, 2);
            alone.drawables[i].visible = false;
            let own = own.map_err(|e| bad(&e))?;
            let pixels: Vec<[f32; 3]> = own
                .data
                .iter()
                .enumerate()
                .map(|(k, top)| {
                    let (x, y) = (from[0] + k % crop[0], from[1] + k / crop[0]);
                    let below = full.data[y * size[0] + x];
                    let rest = DARK * (1.0 - f32::from(top[3]) / 255.0);
                    [0, 1, 2].map(|c| f32::from(top[c]) + f32::from(below[c]) * rest)
                })
                .collect();
            let input = Tensor::new(&[1, 3, SIDE, SIDE], stretched(&pixels, crop));
            let scores = input
                .and_then(|i| network.run(i))
                .map_err(|e| bad(&e))?
                .data;
            if scores.len() != Role::ALL.len() {
                return fail("this network answers other questions");
            }
            let mut order: Vec<usize> = (0..scores.len()).collect();
            order.sort_by(|a, b| scores[*b].total_cmp(&scores[*a]));
            let all: f32 = scores.iter().map(|s| (s - scores[order[0]]).exp()).sum();
            out.push(Guess {
                mesh: id,
                role: Role::ALL[order[0]].1,
                sure: 1.0 / all,
                or: Role::ALL[order[1]].1,
            });
        }
        Ok(out)
    }

    /// Meshes among some objects, also inside of parts.
    pub(crate) fn mesh_ids_in(&self, ids: &[String]) -> Result<Vec<String>, Error> {
        let all = self.meshes_in(ids)?.into_iter();
        Ok(all.map(|n| self.id(n).to_owned()).collect())
    }

    /// Build deformers for a figure and hang the meshes on them. Nothing moves:
    /// there are no keys yet. Parts among the ids stand for all meshes in them.
    pub fn build_deformers(
        &mut self,
        roles: &[(String, Role, Option<bool>)],
        plan: &Plan,
    ) -> Result<Vec<Built>, Error> {
        if plan.cells.iter().any(|c| !(2..=100).contains(c)) {
            return fail("a warp deformer has 2 to 100 columns and rows");
        }
        let middle = self.canvas()?[0] as f32 / 2.0;
        let mut groups = Groups::new();
        let mut boxes: HashMap<(Role, bool), Box4> = HashMap::new();
        let mut seen = Vec::new();
        for (id, role, left) in roles {
            let meshes = match self.art_mesh(id) {
                Ok(n) => vec![n],
                Err(_) => self.meshes_in(std::slice::from_ref(id))?,
            };
            for n in meshes {
                if seen.contains(&n) {
                    return fail(format!("{} has two roles", self.id(n)));
                }
                seen.push(n);
                let Some((at, center)) = self.box_of(n)? else {
                    continue;
                };
                // The left side of the character is on the right.
                let left = role.paired() && left.unwrap_or(center >= middle);
                let key = (*role, left);
                groups.entry(key).or_default().push(n);
                let all = boxes.entry(key).or_insert(at);
                *all = join(*all, at);
            }
        }
        groups.retain(|(role, _), _| *role != Role::Nothing);
        if groups.is_empty() {
            return fail("no mesh has a role");
        }
        let draft = self.draft(&boxes, plan)?;
        self.make(draft, groups, plan)
    }

    /// The box of a mesh on the canvas, and the mean of its points.
    fn box_of(&self, n: Node) -> Result<Option<(Box4, f32)>, Error> {
        let points = self.outline(n, &self.defaults()?)?;
        let (points, _) = points.as_chunks::<2>();
        let Some(first) = points.first() else {
            return Ok(None);
        };
        let (mut low, mut high) = (*first, *first);
        for p in points {
            for a in 0..2 {
                low[a] = low[a].min(p[a]);
                high[a] = high[a].max(p[a]);
            }
        }
        let mean = points.iter().map(|p| p[0]).sum::<f32>() / points.len() as f32;
        let size = [high[0] - low[0], high[1] - low[1]];
        Ok(Some(([low[0], low[1], size[0], size[1]], mean)))
    }

    /// All deformers that a figure can have, with their shapes on the canvas.
    fn draft(&self, boxes: &HashMap<(Role, bool), Box4>, plan: &Plan) -> Result<Draft, Error> {
        let canvas = self.canvas()?.map(|v| v as f32);
        let axis = canvas[0] / 2.0;
        let one = |role: Role, left: bool| boxes.get(&(role, left)).copied();
        let several = |keep: &dyn Fn(Role) -> bool| {
            let all = boxes.iter().filter(|((r, _), _)| keep(*r));
            all.map(|(_, b)| *b).reduce(join)
        };
        // Things in the middle reach as far to both sides.
        let even = |b: Box4| match plan.symmetric {
            true => {
                let half = (axis - b[0]).abs().max((axis - b[0] - b[2]).abs());
                [axis - half, b[1], 2.0 * half, b[3]]
            }
            false => b,
        };
        // Of pairs, both get the box around the right one and the mirrored
        // left one.
        let pair = |role: Role, left: bool| {
            let own = one(role, left)?;
            Some(match (plan.symmetric, one(role, !left)) {
                (true, Some(other)) => join(own, mirrored(other, axis)),
                _ => own,
            })
        };
        let eye = |left: bool| {
            let all = [Role::Eye, Role::Eyeball].map(|r| pair(r, left));
            all.into_iter().flatten().reduce(join)
        };
        let across = match (eye(true), eye(false)) {
            (Some(l), Some(r)) => ((l[0] + l[2] / 2.0) - (r[0] + r[2] / 2.0)).abs(),
            _ => canvas[1] / 10.0,
        };
        let part = |name: &str, b: Box4| {
            let known = FACE_PARTS.iter().find(|(n, ..)| *n == name);
            let ([a, e], grid) = known.map_or(([1.1, 0.0], [2, 2]), |(_, f, g)| (*f, *g));
            let size = [b[2], b[3]].map(|v| (a * v + e * across).max(1.0));
            Shape::Warp(sized(b, size), grid)
        };
        let plain = |b: Box4| Shape::Warp([b[0], b[1], b[2].max(1.0), b[3].max(1.0)], [2, 3]);

        let mut d = Draft { list: Vec::new() };
        let mut head = None;
        if !plan.face_only {
            if let Some(b) = one(Role::LowerBody, false) {
                let shape = plain(widen(even(b), 0.04));
                d.add(
                    "Lower Body Warp",
                    None,
                    shape,
                    Some((Role::LowerBody, false)),
                );
            }
            let body = several(&|r| !matches!(r, Role::Nothing | Role::LowerBody));
            let mut breath = None;
            if let Some(b) = body {
                let b = even([b[0], b[1] + b[3] * 0.25, b[2], b[3] * 0.75]);
                let z = d.add("Upper Body Warp Z", None, plain(widen(b, 0.12)), None);
                let y = d.add("Upper Body Warp Y", z, plain(widen(b, 0.08)), None);
                let holds = Some((Role::UpperBody, false));
                breath = d.add("Breath", y, plain(widen(b, 0.04)), holds);
            }
            for left in [false, true] {
                let Some(b) = pair(Role::Arm, left) else {
                    continue;
                };
                let across = if left { 0.3 } else { 0.7 };
                let shoulder = [b[0] + across * b[2], b[1] + 0.1 * b[3]];
                let holds = Some((Role::Arm, left));
                d.add(
                    sided("Arm", left, "Rotation"),
                    breath,
                    Shape::Joint(shoulder),
                    holds,
                );
            }
            // The chin; without a face what is nearest to it.
            let face = one(Role::Face, false)
                .or_else(|| several(&|r| r as usize >= Role::Head as usize && r != Role::Neck))
                .or_else(|| one(Role::Neck, false).map(|n| [n[0], n[1], n[2], 0.0]));
            if let Some(b) = face {
                let x = if plan.symmetric {
                    axis
                } else {
                    b[0] + b[2] / 2.0
                };
                let low = Shape::Joint([x, b[1] + 1.1 * b[3]]);
                let neck = d.add("Neck Position", breath, low, None);
                if let Some(b) = one(Role::Neck, false) {
                    let shape = plain(widen(even(b), 0.04));
                    d.add("Neck Warp", neck, shape, Some((Role::Neck, false)));
                }
                let chin = Shape::Joint([x, b[1] + b[3]]);
                head = d.add("Face Rotation", neck, chin, Some((Role::Head, false)));
            }
        }
        for (name, role) in [
            ("Face Warp", Role::Face),
            ("Nose Warp", Role::Nose),
            ("Mouth Warp", Role::Mouth),
        ] {
            if let Some(b) = one(role, false) {
                d.add(name, head, part(name, even(b)), Some((role, false)));
            }
        }
        for left in [false, true] {
            if let Some(b) = pair(Role::Ear, left) {
                let holds = Some((Role::Ear, left));
                d.add(sided("Ear", left, "Warp"), head, part("Ear", b), holds);
            }
            if let Some(b) = pair(Role::Brow, left) {
                let mut parent = head;
                for kind in ["Warp", "Position", "Angle"] {
                    let holds = (kind == "Angle").then_some((Role::Brow, left));
                    let shape = part(&format!("Eyebrow {kind}"), b);
                    parent = d.add(sided("Eyebrow", left, kind), parent, shape, holds);
                }
            }
            if let Some(b) = eye(left) {
                let holds = Some((Role::Eye, left));
                let own = pair(Role::Eye, left).unwrap_or(b);
                let lid = d.add(sided("Eye", left, "Warp"), head, part("Eye", own), holds);
                if let Some(b) = pair(Role::Eyeball, left) {
                    let holds = Some((Role::Eyeball, left));
                    d.add(
                        sided("Eyeball", left, "Warp"),
                        lid,
                        part("Eyeball", b),
                        holds,
                    );
                }
            }
        }
        Ok(d)
    }

    fn make(&mut self, draft: Draft, mut groups: Groups, plan: &Plan) -> Result<Vec<Built>, Error> {
        // The first mesh that each one carries, directly or not.
        let mut carries: Vec<Option<Node>> = vec![None; draft.list.len()];
        for (i, p) in draft.list.iter().enumerate().rev() {
            let own = p.holds.and_then(|h| groups.get(&h)?.first().copied());
            carries[i] = own.or(carries[i]);
            if let Some(parent) = p.parent {
                carries[parent] = carries[parent].or(carries[i]);
            }
        }
        let values = self.defaults()?;
        let handle = self.canvas()?[0] as f32 / 10.0;
        let root = self.root_part()?;
        let mut nodes: Vec<Option<Node>> = vec![None; draft.list.len()];
        let mut out = Vec::new();
        for (i, p) in draft.list.iter().enumerate() {
            let Some(first) = carries[i] else {
                continue;
            };
            let parent = p.parent.and_then(|p| nodes[p]);
            let space = parent.map(|n| self.space(n, &values)).transpose()?;
            let inside = |points: &mut [f32]| {
                if let Some(s) = &space {
                    s.from_canvas(points);
                }
            };
            let id = self.free_id(&p.name.replace(' ', ""));
            let n = match &p.shape {
                Shape::Warp([x, y, w, h], grid) => {
                    let mut c = [*x, *y, x + w, y + h];
                    inside(&mut c);
                    let at = [c[0], c[1], c[2] - c[0], c[3] - c[1]];
                    self.even_warp(&id, &p.name, at, plan.cells, *grid)?
                }
                Shape::Joint(origin) => {
                    let mut at = *origin;
                    inside(&mut at);
                    // Its circle keeps its size on the canvas.
                    self.rotation(&id, &p.name, at, 0.0, handle, handle / 3.0)?
                }
            };
            let meshes = p.holds.and_then(|h| groups.remove(&h)).unwrap_or_default();
            let (part, index) = match plan.face_only {
                true => self.place_of(first)?,
                false => (root, usize::MAX),
            };
            self.add_source("deformerSourceSet", n)?;
            self.put_in_part(n, part, index)?;
            self.set_target(n, parent)?;
            for m in &meshes {
                self.reparent(*m, Some(n), false)?;
            }
            nodes[i] = Some(n);
            out.push(Built {
                id,
                name: p.name.clone(),
                meshes: meshes.iter().map(|m| self.id(*m).to_owned()).collect(),
            });
        }
        Ok(out)
    }
}

fn sided(what: &str, left: bool, kind: &str) -> String {
    format!("{what} {} {kind}", if left { "L" } else { "R" })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roles_have_names() {
        for (i, (name, role)) in Role::ALL.iter().enumerate() {
            assert_eq!((*role as usize, role.name()), (i, *name));
            assert_eq!(Role::read(name), Ok((*role, None)));
        }
        assert_eq!(Role::read("eye L"), Ok((Role::Eye, Some(true))));
        assert_eq!(Role::read("upper body"), Ok((Role::UpperBody, None)));
        assert!(Role::read("mouth L").is_err() && Role::read("L").is_err());
    }

    #[test]
    fn pictures_are_stretched() {
        // One black and one white pixel: a ramp in the middle.
        let out = stretched(&[[0.0; 3], [255.0; 3]], [2, 1]);
        let red = |x: usize| out[x] * DEVIATION[0] + MEAN[0];
        assert!(red(0).abs() < 1e-6 && (red(SIDE - 1) - 1.0).abs() < 1e-6);
        assert!((red(111) + red(112) - 1.0).abs() < 1e-5);
    }
}
