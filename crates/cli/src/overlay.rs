//! What can be drawn over a picture: meshes, deformers, names, a grid, the same
//! model in other poses, and the ways of objects.

use std::collections::BTreeSet;

use l2d_edit::{Editor, Outline};
use l2d_eval::{Frame, Pose};
use l2d_moc3::{Moc3, Sec};
use l2d_render::{Image, Ink, Texture, View};

use crate::Outcome;
use crate::scene::{Options, Scene, number, numbers};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Layer {
    Meshes,
    Points,
    Numbers,
    Deformers,
    Boxes,
    Names,
    Grid,
}

const LAYERS: [(&str, Layer); 7] = [
    ("meshes", Layer::Meshes),
    ("points", Layer::Points),
    ("numbers", Layer::Numbers),
    ("deformers", Layer::Deformers),
    ("boxes", Layer::Boxes),
    ("names", Layer::Names),
    ("grid", Layer::Grid),
];

/// Something whose way is drawn: the middle of an object or one of its points.
struct Trace {
    id: String,
    point: Option<usize>,
}

/// Options for what is drawn over a picture.
#[derive(Default)]
pub struct Overlay {
    show: BTreeSet<Layer>,
    of: Vec<String>,
    fade: Option<f32>,
    onion: Option<Onion>,
    trace: Vec<Trace>,
}

/// Which other poses are drawn below.
enum Onion {
    /// A parameter and its values.
    Values(String, Vec<f32>),
    /// How many moments before and after, and the frames between them.
    Moments(usize, usize),
}

/// Poses around the one that is drawn.
#[derive(Default)]
pub struct Others {
    /// With true for those that come later.
    pub ghosts: Vec<(Pose, bool)>,
    /// Where the traced things go, and where they are at marked poses.
    pub way: Vec<Vec<[f32; 2]>>,
    pub stops: Vec<Vec<[f32; 2]>>,
}

/// Draws over the pictures of one model.
pub struct Painter<'a> {
    overlay: &'a Overlay,
    scene: &'a Scene,
    textures: &'a [Texture],
    editor: Option<Editor>,
    deformers: BTreeSet<String>,
}

const MESH: Ink = [20, 110, 220, 200];
const POINT: Ink = [220, 30, 60, 255];
const WARP: [Ink; 3] = [[0, 140, 70, 255], [120, 150, 0, 255], [0, 140, 150, 255]];
const JOINT: Ink = [230, 100, 0, 255];
const BOX: Ink = [130, 60, 200, 220];
const LINES: Ink = [90, 90, 90, 110];
const WHITE: Ink = [255, 255, 255, 215];
const BLACK: Ink = [20, 20, 20, 255];
const WAY: Ink = [200, 0, 160, 255];
/// Poses with lower and with higher values.
const GHOSTS: [[u8; 3]; 2] = [[40, 110, 255], [255, 80, 40]];
/// Steps in which a way is followed.
const STEPS: usize = 48;

/// Canvas positions of a mesh.
fn places(moc: &Moc3, frame: &Frame, i: usize) -> Vec<[f32; 2]> {
    let c = &moc.canvas;
    let points = frame.drawables[i].positions.chunks_exact(2);
    let unit = c.pixels_per_unit;
    points
        .map(|p| [p[0] * unit + c.origin_x, c.origin_y - p[1] * unit])
        .collect()
}

/// Low and high corner.
fn bounds(points: &[[f32; 2]]) -> [[f32; 2]; 2] {
    points
        .iter()
        .fold([[f32::MAX; 2], [f32::MIN; 2]], |[l, h], p| {
            [
                [l[0].min(p[0]), l[1].min(p[1])],
                [h[0].max(p[0]), h[1].max(p[1])],
            ]
        })
}

fn middle(points: &[[f32; 2]]) -> [f32; 2] {
    let [l, h] = bounds(points);
    [(l[0] + h[0]) / 2.0, (l[1] + h[1]) / 2.0]
}

/// 1, 2 or 5 with zeros, not below a number.
fn round_step(least: f32) -> f32 {
    let ten = 10f32.powf(least.max(1e-3).log10().floor());
    let steps = [1.0, 2.0, 5.0, 10.0].map(|k| k * ten);
    steps
        .into_iter()
        .find(|s| *s >= least * 0.999)
        .unwrap_or(least)
}

struct Drawing<'a> {
    image: &'a mut Image,
    view: &'a View,
}

impl Drawing<'_> {
    fn at(&self, p: [f32; 2]) -> [f32; 2] {
        [0, 1].map(|i| (p[i] - self.view.area[i]) * self.view.scale)
    }

    fn line(&mut self, a: [f32; 2], b: [f32; 2], width: f32, ink: Ink) {
        let (a, b) = (self.at(a), self.at(b));
        self.image.line(a, b, width, ink);
    }

    fn label(&mut self, p: [f32; 2], text: &str, ink: Ink) {
        let [x, y] = self.at(p);
        let [w, h] = Image::label_size(text, 1).map(|v| v as f32);
        // Names of things outside of the picture would only pile up at its side.
        let (wide, high) = (self.image.width as f32, self.image.height as f32);
        if (0.0..wide).contains(&x) && (0.0..high).contains(&y) {
            self.image
                .label([x - w / 2.0, y - h / 2.0], text, 1, ink, WHITE);
        }
    }

    fn grid(&mut self) {
        let [x, y, w, h] = self.view.area;
        let step = round_step(60.0 / self.view.scale);
        let from = |a: f32| (a / step).ceil() as i64;
        let to = |a: f32| (a / step).floor() as i64;
        for i in from(x)..=to(x + w) {
            let v = i as f32 * step;
            self.line([v, y], [v, y + h], 1.0, LINES);
        }
        for i in from(y)..=to(y + h) {
            let v = i as f32 * step;
            self.line([x, v], [x + w, v], 1.0, LINES);
        }
        for i in from(x)..=to(x + w) {
            let v = i as f32 * step;
            let at = self.at([v, y]);
            self.image
                .label([at[0] + 1.0, 0.0], &v.to_string(), 1, BLACK, WHITE);
        }
        for i in from(y)..=to(y + h) {
            let v = i as f32 * step;
            let at = self.at([x, v]);
            self.image
                .label([0.0, at[1] + 1.0], &v.to_string(), 1, BLACK, WHITE);
        }
    }

    /// The lines of a lattice, or only its sides.
    fn lattice(&mut self, points: &[[f32; 2]], cells: [usize; 2], whole: bool, ink: Ink) {
        let [cols, rows] = cells;
        for r in 0..=rows {
            for c in 0..=cols {
                let i = r * (cols + 1) + c;
                let (flat, steep) = (r == 0 || r == rows, c == 0 || c == cols);
                for (there, to, side) in [(c < cols, i + 1, flat), (r < rows, i + cols + 1, steep)]
                {
                    if there && (whole || side) {
                        let width = if side && whole { 2.0 } else { 1.0 };
                        self.line(points[i], points[to], width, ink);
                    }
                }
            }
        }
    }
}

impl Overlay {
    /// Take an option if it is one of these.
    pub fn option(&mut self, name: &str, options: &mut Options) -> Outcome<bool> {
        match name {
            "--show" => {
                for word in options.value(name)?.split(',') {
                    let found = LAYERS.iter().find(|(n, _)| *n == word.trim());
                    let names = LAYERS.map(|(n, _)| n).join(", ");
                    let found =
                        found.ok_or_else(|| format!("--show: {word:?} is none of {names}"))?;
                    self.show.insert(found.1);
                }
            }
            "--of" => {
                let ids = options.value(name)?.split(',');
                self.of.extend(ids.map(|i| i.trim().to_owned()));
            }
            "--fade" => {
                let v = number(name, options.value(name)?)?;
                self.fade = Some(v.clamp(0.0, 1.0));
            }
            "--onion" => {
                self.onion = Some(match options.value(name)?.split_once('=') {
                    Some((id, values)) => Onion::Values(id.to_owned(), numbers(name, values)?),
                    None => return Err("--onion needs PARAMETER=VALUE,VALUE,...".into()),
                });
            }
            "--ghosts" => {
                let v = numbers(name, options.value(name)?)?;
                let v: Vec<usize> = v.iter().map(|v| *v as usize).collect();
                self.onion = Some(match v[..] {
                    [n] if n > 0 => Onion::Moments(n, 1),
                    [n, step] if n > 0 && step > 0 => Onion::Moments(n, step),
                    _ => return Err("--ghosts needs COUNT or COUNT,FRAMES".into()),
                });
            }
            "--trace" => {
                for word in options.value(name)?.split(',') {
                    let (id, point) = match word.trim().split_once('#') {
                        Some((id, n)) => {
                            let n = n.parse().map_err(|_| "--trace needs ID or ID#POINT")?;
                            (id, Some(n))
                        }
                        None => (word.trim(), None),
                    };
                    let id = id.to_owned();
                    self.trace.push(Trace { id, point });
                }
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    fn is_empty(&self) -> bool {
        self.show.is_empty()
            && self.onion.is_none()
            && self.trace.is_empty()
            && self.of.is_empty()
            && self.fade.is_none()
    }

    fn wants(&self, id: &str) -> bool {
        self.of.is_empty() || self.of.iter().any(|o| o == id)
    }
}

impl<'a> Painter<'a> {
    pub fn new(overlay: &'a Overlay, scene: &'a Scene, textures: &'a [Texture]) -> Outcome<Self> {
        let mut out = Painter {
            overlay,
            scene,
            textures,
            editor: None,
            deformers: BTreeSet::new(),
        };
        if overlay.is_empty() {
            return Ok(out);
        }
        if let Some(data) = scene.project() {
            let editor = Editor::open(&data?)?;
            let all = editor.outlines(None, &[])?.into_iter();
            out.deformers = all.map(|o| o.id).collect();
            out.editor = Some(editor);
        }
        if overlay.show.contains(&Layer::Deformers) && out.editor.is_none() {
            return Err("only projects (.cmo3) still have deformers to show".into());
        }
        let ids = scene.model.moc().ids(Sec::MeshId);
        for id in overlay.of.iter().chain(overlay.trace.iter().map(|t| &t.id)) {
            if !ids.contains(id) && !out.deformers.contains(id) {
                return Err(format!("the model shows no mesh or deformer {id}").into());
            }
        }
        Ok(out)
    }

    /// The other values of a parameter.
    pub fn at_values(&self, pose: &Pose) -> Outcome<Others> {
        let mut out = Others::default();
        let (id, values) = match &self.overlay.onion {
            Some(Onion::Values(id, values)) => (id, values),
            Some(Onion::Moments(..)) => return Err("--ghosts is for movies; use --onion".into()),
            None if self.overlay.trace.is_empty() => return Ok(out),
            None => return Err("--trace shows what --onion moves; give it a parameter".into()),
        };
        let parameters = self.scene.model.moc().ids(Sec::ParameterId);
        let i = parameters.iter().position(|p| p == id);
        let i = i.ok_or_else(|| format!("--onion: the model has no {id:?}"))?;
        let with = |v: f32| {
            let mut other = pose.clone();
            other.parameters[i] = v;
            other
        };
        let later = |v: &f32| (with(*v), *v >= pose.parameters[i]);
        out.ghosts = values.iter().map(later).collect();
        if !self.overlay.trace.is_empty() {
            let (from, to) = (values[0], values[values.len() - 1]);
            for k in 0..=STEPS {
                let v = from + (to - from) * k as f32 / STEPS as f32;
                out.way.push(self.traced(&with(v))?);
            }
            for v in values {
                out.stops.push(self.traced(&with(*v))?);
            }
        }
        Ok(out)
    }

    /// The ways through a whole movie.
    pub fn ways<'b>(&self, poses: impl Iterator<Item = &'b Pose>) -> Outcome<Vec<Vec<[f32; 2]>>> {
        match self.overlay.trace.is_empty() {
            true => Ok(Vec::new()),
            false => poses.map(|p| self.traced(p)).collect(),
        }
    }

    /// Numbers of the moments that shine through at moment `n`, the farthest
    /// first.
    pub fn moments(&self, n: usize, count: usize) -> Outcome<Vec<(usize, bool)>> {
        let (most, step) = match &self.overlay.onion {
            Some(Onion::Moments(most, step)) => (*most, *step),
            Some(Onion::Values(..)) => return Err("--onion is for pictures; use --ghosts".into()),
            None => return Ok(Vec::new()),
        };
        let mut out = Vec::new();
        for k in (1..=most).rev() {
            out.extend(n.checked_sub(k * step).map(|i| (i, false)));
            out.extend(Some(n + k * step).filter(|i| *i < count).map(|i| (i, true)));
        }
        Ok(out)
    }

    /// Draw a pose with everything that was asked for.
    pub fn render(&self, pose: &Pose, others: &Others, view: &View) -> Outcome<Image> {
        let (overlay, textures) = (self.overlay, self.textures);
        let model = &self.scene.model;
        let moc = model.moc();
        let ids = moc.ids(Sec::MeshId);
        let frame = model.evaluate(pose);
        let mut image = l2d_render::render(moc, &frame, textures, view)?;
        if overlay.is_empty() {
            return Ok(image);
        }

        // Below, the other poses, with only the objects in question.
        let covers = overlay.show.iter().any(|l| *l != Layer::Grid);
        let usual = if covers || !others.ghosts.is_empty() {
            0.6
        } else {
            1.0
        };
        image = image.fade(overlay.fade.unwrap_or(usual));
        if !others.ghosts.is_empty() {
            let mut below = Image::new(image.width, image.height);
            let all = overlay.of.iter().all(|o| self.deformers.contains(o));
            for (other, later) in &others.ghosts {
                let mut frame = model.evaluate(other);
                for (d, id) in frame.drawables.iter_mut().zip(ids) {
                    d.visible &= all || overlay.wants(id);
                }
                let ghost = l2d_render::render(moc, &frame, textures, view)?;
                below.cover(&ghost.tinted(GHOSTS[usize::from(*later)]), 0.45);
            }
            below.cover(&image, 1.0);
            image = below;
        }

        let mut drawing = Drawing {
            image: &mut image,
            view,
        };
        let has = |l: Layer| overlay.show.contains(&l);
        if has(Layer::Grid) {
            drawing.grid();
        }
        let shown = |i: usize| frame.drawables[i].visible && overlay.wants(&ids[i]);
        for i in (0..ids.len()).filter(|i| shown(*i)) {
            let points = places(moc, &frame, i);
            if !points.is_empty() {
                self.mesh(&mut drawing, i, &points);
            }
        }
        let mut names = Vec::new();
        if let (true, Some(e)) = (has(Layer::Deformers), &self.editor) {
            for o in e.outlines(None, &self.values(pose))? {
                if overlay.wants(&o.id) {
                    // Names of lattices stand at their left top corners.
                    let ink = self.deformer(&mut drawing, &o);
                    names.push((o.points[0], o.id, ink));
                }
            }
        }
        if has(Layer::Names) {
            // Both kinds of names at once would be too many.
            let meshes = !has(Layer::Deformers) || !overlay.of.is_empty();
            for i in (0..ids.len()).filter(|i| meshes && shown(*i)) {
                let points = places(moc, &frame, i);
                if !points.is_empty() {
                    names.push((middle(&points), ids[i].clone(), MESH));
                }
            }
            for (p, id, ink) in names {
                drawing.label(p, &id, [ink[0], ink[1], ink[2], 255]);
            }
        }

        for pair in others.way.windows(2) {
            for (a, b) in pair[0].iter().zip(&pair[1]) {
                drawing.line(*a, *b, 2.0, WAY);
            }
        }
        for p in others.stops.iter().flatten() {
            let at = drawing.at(*p);
            drawing.image.dot(at, 3.5, WAY);
        }
        Ok(image)
    }

    fn mesh(&self, drawing: &mut Drawing, i: usize, points: &[[f32; 2]]) {
        let moc = self.scene.model.moc();
        let has = |l: Layer| self.overlay.show.contains(&l);
        if has(Layer::Meshes) {
            let of = |s: Sec| moc.i32(s)[i] as usize;
            let indices = &moc.i16(Sec::Index)[of(Sec::MeshIndexBegin)..][..of(Sec::MeshIndexLen)];
            let mut edges = BTreeSet::new();
            for t in indices.chunks_exact(3) {
                let [a, b, c] = [t[0], t[1], t[2]].map(|v| usize::from(v as u16));
                for (a, b) in [(a, b), (b, c), (c, a)] {
                    edges.insert((a.min(b), a.max(b)));
                }
            }
            for (a, b) in edges {
                drawing.line(points[a], points[b], 1.0, MESH);
            }
        }
        if has(Layer::Boxes) {
            let [l, h] = bounds(points);
            let corners = [l, [h[0], l[1]], h, [l[0], h[1]]];
            for k in 0..4 {
                drawing.line(corners[k], corners[(k + 1) % 4], 1.0, BOX);
            }
        }
        for (k, p) in points.iter().enumerate() {
            if has(Layer::Points) {
                let at = drawing.at(*p);
                drawing.image.dot(at, 2.0, POINT);
            }
            if has(Layer::Numbers) {
                drawing.label(*p, &k.to_string(), POINT);
            }
        }
    }

    fn deformer(&self, drawing: &mut Drawing, o: &Outline) -> Ink {
        let Some(cells) = o.cells else {
            drawing.line(o.points[0], o.points[1], 2.0, JOINT);
            let at = drawing.at(o.points[0]);
            drawing.image.ring(at, 6.0, 2.0, JOINT);
            return JOINT;
        };
        let ink = WARP[o.depth % WARP.len()];
        // All of them with all lines would cover the picture.
        let whole = !self.overlay.of.is_empty();
        drawing.lattice(&o.points, cells, whole, ink);
        if whole && self.overlay.show.contains(&Layer::Numbers) {
            for (k, p) in o.points.iter().enumerate() {
                drawing.label(*p, &k.to_string(), ink);
            }
        }
        ink
    }

    fn values(&self, pose: &Pose) -> Vec<(String, f32)> {
        let ids = self.scene.model.moc().ids(Sec::ParameterId).iter();
        ids.cloned().zip(pose.parameters.iter().copied()).collect()
    }

    /// Where the traced things are in a pose.
    fn traced(&self, pose: &Pose) -> Outcome<Vec<[f32; 2]>> {
        let moc = self.scene.model.moc();
        let frame = self.scene.model.evaluate(pose);
        let mut out = Vec::new();
        for t in &self.overlay.trace {
            let mesh = moc.ids(Sec::MeshId).iter().position(|m| *m == t.id);
            let (points, middle_of) = match (mesh, &self.editor) {
                (Some(i), _) => (places(moc, &frame, i), true),
                (None, Some(e)) => {
                    let own = e.outlines(Some(std::slice::from_ref(&t.id)), &self.values(pose))?;
                    let own = own.into_iter().next().ok_or("nothing to trace")?;
                    // A joint is where its origin is.
                    (own.points, own.cells.is_some())
                }
                (None, None) => return Err(format!("there is no mesh {}", t.id).into()),
            };
            let at = match t.point {
                Some(n) => points.get(n).copied(),
                None if middle_of && !points.is_empty() => Some(middle(&points)),
                None => points.first().copied(),
            };
            out.push(at.ok_or_else(|| format!("{} has no such point", t.id))?);
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_of_a_grid_are_round() {
        for (least, want) in [
            (60.0, 100.0),
            (100.0, 100.0),
            (13.0, 20.0),
            (0.3, 0.5),
            (4000.0, 5000.0),
        ] {
            assert!((round_step(least) - want).abs() < want * 1e-4, "{least}");
        }
    }
}
