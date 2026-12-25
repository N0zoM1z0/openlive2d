//! Evaluates a compiled model: parameter values in, drawable meshes out.
//!
//! The rules were read from the reference and are checked against its
//! runtime library, see `docs/reverse-engineering/05-evaluation.md`.

mod keys;
pub mod space;
mod warp;

use std::collections::HashMap;
use std::sync::Arc;

use l2d_moc3::{Count, Moc3, Sec};

use keys::{Place, curve, place, snap};
use space::{Shape, Space};

pub type Rgb = [f32; 3];

/// Inputs of an evaluation. Values outside a parameter's range are clamped,
/// or wrapped when the parameter repeats.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Pose {
    pub parameters: Vec<f32>,
    pub part_opacities: Vec<f32>,
    /// What an animation adds to single objects.
    pub changes: Arc<Changes>,
}

/// What is added to an object, whatever the parameters say. See
/// `docs/reverse-engineering/25-form-animation.md`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Change {
    /// For each vertex of a mesh or point of a warp, or empty.
    pub points: Vec<f32>,
    /// Of rotation deformers, in degrees.
    pub angle: f32,
    pub origin: [f32; 2],
    pub scale: f32,
    pub reflect: [bool; 2],
    pub order: i32,
    pub opacity: f32,
    pub multiply: Rgb,
    pub screen: Rgb,
}

/// Changes by the number of the object.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Layer {
    pub parts: HashMap<usize, Change>,
    pub deformers: HashMap<usize, Change>,
    pub meshes: HashMap<usize, Change>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Changes {
    /// Before the deformer above moves the object, in its coordinates.
    pub local: Layer,
    /// To the finished object: model units, y down.
    pub global: Layer,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Drawable {
    /// False when a parameter is outside the keys of the mesh or of an object
    /// above it, when the mesh or a part above it is hidden, or when the
    /// opacity is 0.
    pub visible: bool,
    pub opacity: f32,
    pub draw_order: i32,
    pub multiply: Rgb,
    pub screen: Rgb,
    /// x, y pairs in model units, y up.
    pub positions: Vec<f32>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Offscreen {
    pub opacity: f32,
    pub multiply: Rgb,
    pub screen: Rgb,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Frame {
    pub drawables: Vec<Drawable>,
    pub offscreens: Vec<Offscreen>,
    /// Place in the drawing sequence of every drawable, then of every
    /// offscreen.
    pub render_orders: Vec<i32>,
}

/// A few meshes and what moves them, see [`Model::few`].
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Few {
    pub meshes: Vec<usize>,
    /// By number.
    deformers: Vec<bool>,
    /// The parameters that move them.
    pub parameters: Vec<usize>,
}

/// One term of an interpolation: a form and its weight.
type Terms = Vec<(usize, f32)>;

#[derive(Clone, Copy)]
struct Colors {
    multiply: Rgb,
    screen: Rgb,
}

const NEUTRAL: Colors = Colors {
    multiply: [1.0; 3],
    screen: [0.0; 3],
};

impl Colors {
    fn add(&mut self, c: &Change) {
        for i in 0..3 {
            self.multiply[i] += c.multiply[i];
            self.screen[i] += c.screen[i];
        }
    }

    /// The color of an object under a parent.
    fn under(self, parent: Colors) -> Colors {
        let zip = |a: Rgb, b: Rgb, f: fn(f32, f32) -> f32| [0, 1, 2].map(|i| f(a[i], b[i]));
        Colors {
            multiply: zip(self.multiply, parent.multiply, |a, b| a * b),
            screen: zip(self.screen, parent.screen, |a, b| a + b - a * b),
        }
    }

    fn clamped(self) -> Colors {
        let clamp = |c: Rgb| c.map(|v| v.clamp(0.0, 1.0));
        Colors {
            multiply: clamp(self.multiply),
            screen: clamp(self.screen),
        }
    }
}

struct Deformer {
    space: Space,
    outside: bool,
    opacity: f32,
    colors: Colors,
}

impl Deformer {
    fn idle() -> Self {
        Deformer {
            space: Space {
                shape: Shape::Rotation {
                    angle: 0.0,
                    origin: [0.0; 2],
                    reflect: [false; 2],
                },
                scale: 1.0,
            },
            outside: false,
            opacity: 1.0,
            colors: NEUTRAL,
        }
    }
}

/// Blend shape grids by target object.
struct Blends {
    /// Range of blend grids per object.
    grids: Vec<std::ops::Range<usize>>,
}

pub struct Model {
    moc: Moc3,
    /// Parameter of every key binding and every blend binding.
    binding_parameter: Vec<usize>,
    blend_parameter: Vec<usize>,
    part_blends: Blends,
    warp_blends: Blends,
    rotation_blends: Blends,
    mesh_blends: Blends,
    glue_blends: Blends,
    offscreen_blends: Blends,
}

fn range(begin: i32, len: i32) -> std::ops::Range<usize> {
    let b = begin.max(0) as usize;
    b..b + len.max(0) as usize
}

/// The object that owns each element, from ranges given per object.
fn owners(begin: &[i32], len: &[i32], count: usize) -> Vec<usize> {
    let mut out = vec![0; count];
    for (owner, (&b, &n)) in begin.iter().zip(len).enumerate() {
        out[range(b, n)].fill(owner);
    }
    out
}

fn optional(index: i32) -> Option<usize> {
    usize::try_from(index).ok()
}

impl Model {
    pub fn new(moc: Moc3) -> Self {
        let blends = |count, target, begin, len| {
            let mut grids = vec![0..0; moc.count(count)];
            for ((&t, &b), &n) in moc.i32(target).iter().zip(moc.i32(begin)).zip(moc.i32(len)) {
                grids[t as usize] = range(b, n);
            }
            Blends { grids }
        };
        use Sec::*;
        Model {
            binding_parameter: owners(
                moc.i32(ParameterBindingBegin),
                moc.i32(ParameterBindingLen),
                moc.count(Count::Bindings),
            ),
            blend_parameter: owners(
                moc.i32(ParameterBlendBegin),
                moc.i32(ParameterBlendLen),
                moc.count(Count::BlendBindings),
            ),
            part_blends: blends(
                Count::Parts,
                BlendPartTarget,
                BlendPartGridBegin,
                BlendPartGridLen,
            ),
            warp_blends: blends(
                Count::Warps,
                BlendWarpTarget,
                BlendWarpGridBegin,
                BlendWarpGridLen,
            ),
            rotation_blends: blends(
                Count::Rotations,
                BlendRotationTarget,
                BlendRotationGridBegin,
                BlendRotationGridLen,
            ),
            mesh_blends: blends(
                Count::Meshes,
                BlendMeshTarget,
                BlendMeshGridBegin,
                BlendMeshGridLen,
            ),
            glue_blends: blends(
                Count::Glues,
                BlendGlueTarget,
                BlendGlueGridBegin,
                BlendGlueGridLen,
            ),
            offscreen_blends: blends(
                Count::Offscreens,
                BlendOffscreenTarget,
                BlendOffscreenGridBegin,
                BlendOffscreenGridLen,
            ),
            moc,
        }
    }

    pub fn moc(&self) -> &Moc3 {
        &self.moc
    }

    /// Default parameter values, all parts opaque.
    pub fn default_pose(&self) -> Pose {
        Pose {
            parameters: self.moc.f32(Sec::ParameterDefault).to_vec(),
            part_opacities: vec![1.0; self.moc.count(Count::Parts)],
            changes: Arc::default(),
        }
    }

    pub fn evaluate(&self, pose: &Pose) -> Frame {
        Evaluation::new(self, pose).run()
    }

    /// What has to be known for the positions of a few meshes.
    pub fn few(&self, meshes: &[usize]) -> Few {
        use Sec::*;
        let m = &self.moc;
        let mut all = meshes.to_vec();
        // Meshes that hang together by glue, however far.
        let glues = m.i32(GlueMeshA).iter().zip(m.i32(GlueMeshB));
        let glues: Vec<[usize; 2]> = glues.map(|(a, b)| [*a as usize, *b as usize]).collect();
        let mut at = 0;
        while let Some(&mesh) = all.get(at) {
            for g in glues.iter().filter(|g| g.contains(&mesh)) {
                for other in g {
                    if !all.contains(other) {
                        all.push(*other);
                    }
                }
            }
            at += 1;
        }
        let mut deformers = vec![false; m.count(Count::Deformers)];
        for &mesh in &all {
            let mut up = optional(m.i32(MeshDeformer)[mesh]);
            while let Some(d) = up.filter(|d| !deformers[*d]) {
                deformers[d] = true;
                up = optional(m.i32(DeformerParent)[d]);
            }
        }
        // Everything that keys one of these objects.
        let mut parameters = vec![false; m.count(Count::Parameters)];
        let mut keyed = |grid: i32, blends: std::ops::Range<usize>| {
            let g = grid as usize;
            for &b in &m.i32(BindingIndex)[range(m.i32(GridBegin)[g], m.i32(GridLen)[g])] {
                parameters[self.binding_parameter[b as usize]] = true;
            }
            for g in blends {
                parameters[self.blend_parameter[m.i32(BlendGridBinding)[g] as usize]] = true;
            }
        };
        for &mesh in &all {
            keyed(m.i32(MeshGrid)[mesh], self.mesh_blends.grids[mesh].clone());
        }
        for (d, _) in deformers.iter().enumerate().filter(|(_, d)| **d) {
            let i = m.i32(DeformerIndex)[d] as usize;
            match m.i32(DeformerKind)[d] {
                0 => keyed(m.i32(WarpGrid)[i], self.warp_blends.grids[i].clone()),
                _ => keyed(
                    m.i32(RotationGrid)[i],
                    self.rotation_blends.grids[i].clone(),
                ),
            }
        }
        for (i, g) in glues.iter().enumerate() {
            if all.contains(&g[0]) {
                keyed(m.i32(GlueGrid)[i], self.glue_blends.grids[i].clone());
            }
        }
        let parameters = parameters.iter().enumerate().filter(|(_, p)| **p);
        let parameters = parameters.map(|(i, _)| i).collect();
        Few {
            meshes: all,
            deformers,
            parameters,
        }
    }

    /// Positions of all meshes; those that are not wanted have none.
    pub fn positions(&self, pose: &Pose, few: &Few) -> Vec<Vec<f32>> {
        Evaluation::new(self, pose).positions(few)
    }
}

struct Evaluation<'a> {
    model: &'a Model,
    m: &'a Moc3,
    pose: &'a Pose,
    values: Vec<f32>,
    /// Place of the parameter in every key binding.
    places: Vec<Place>,
}

impl<'a> Evaluation<'a> {
    fn new(model: &'a Model, pose: &'a Pose) -> Self {
        let m = &model.moc;
        let (min, max) = (m.f32(Sec::ParameterMin), m.f32(Sec::ParameterMax));
        let repeat = m.i32(Sec::ParameterRepeat);
        let decimals = m.i32(Sec::ParameterDecimals);
        let values: Vec<f32> = (0..min.len())
            .map(|i| {
                let (lo, hi) = (min[i], max[i]);
                let v = pose
                    .parameters
                    .get(i)
                    .copied()
                    .unwrap_or(m.f32(Sec::ParameterDefault)[i]);
                if repeat[i] != 0 && hi > lo && !(lo..=hi).contains(&v) {
                    lo + (v - lo).rem_euclid(hi - lo)
                } else {
                    v.max(lo).min(hi)
                }
            })
            .collect();
        let places = (0..m.count(Count::Bindings))
            .map(|b| {
                let keys = &m.f32(Sec::Key)
                    [range(m.i32(Sec::BindingKeyBegin)[b], m.i32(Sec::BindingKeyLen)[b])];
                let p = model.binding_parameter[b];
                place(keys, values[p], snap(decimals[p]))
            })
            .collect();
        Evaluation {
            model,
            m,
            pose,
            values,
            places,
        }
    }

    /// The forms of a grid that count at the current values, by position from
    /// the first form of the object; and whether a value is outside.
    fn grid(&self, grid: i32) -> (Terms, bool) {
        let mut terms = vec![(0, 1.0)];
        let mut stride = 1;
        let mut outside = false;
        let g = grid as usize;
        let bindings = range(self.m.i32(Sec::GridBegin)[g], self.m.i32(Sec::GridLen)[g]);
        for &b in &self.m.i32(Sec::BindingIndex)[bindings] {
            let p = self.places[b as usize];
            outside |= p.outside;
            let n = terms.len();
            if p.next > 0.0 {
                for i in 0..n {
                    let (form, w) = terms[i];
                    terms.push((form + (p.key + 1) * stride, w * p.next));
                }
            }
            for t in &mut terms[..n] {
                t.0 += p.key * stride;
                if p.next > 0.0 {
                    t.1 *= 1.0 - p.next;
                }
            }
            stride *= self.m.i32(Sec::BindingKeyLen)[b as usize] as usize;
        }
        (terms, outside)
    }

    /// Terms of the blend shapes of an object, as absolute form numbers. The
    /// forms are differences, so the weights are simply added.
    fn blend(&self, blends: &Blends, object: usize) -> Terms {
        let m = self.m;
        let mut out = Vec::new();
        for g in blends.grids[object].clone() {
            let b = m.i32(Sec::BlendGridBinding)[g] as usize;
            let keys = &m.f32(Sec::Key)[range(
                m.i32(Sec::BlendBindingKeyBegin)[b],
                m.i32(Sec::BlendBindingKeyLen)[b],
            )];
            // These do not care for the decimals of the parameter.
            let p = place(keys, self.values[self.model.blend_parameter[b]], snap(3));
            let limits = range(
                m.i32(Sec::BlendGridLimitBegin)[g],
                m.i32(Sec::BlendGridLimitLen)[g],
            );
            let weight = m.i32(Sec::LimitIndex)[limits]
                .iter()
                .map(|&l| {
                    let l = l as usize;
                    let r = range(m.i32(Sec::LimitKeyBegin)[l], m.i32(Sec::LimitKeyLen)[l]);
                    let at = self.values[m.i32(Sec::LimitParameter)[l] as usize];
                    curve(
                        &m.f32(Sec::LimitKey)[r.clone()],
                        &m.f32(Sec::LimitWeight)[r],
                        at,
                    )
                })
                .fold(1.0, f32::min);
            let first = m.i32(Sec::BlendGridFormBegin)[g] as usize;
            for (form, w) in [(p.key, 1.0 - p.next), (p.key + 1, p.next)] {
                if w * weight != 0.0 {
                    out.push((first + form, w * weight));
                }
            }
        }
        out
    }

    /// Absolute terms of an object: its grid, then its blend shapes.
    fn terms(&self, grid: i32, first: i32, blends: &Blends, object: usize) -> (Terms, usize, bool) {
        let (mut terms, outside) = self.grid(grid);
        terms.iter_mut().for_each(|t| t.0 += first as usize);
        let own = terms.len();
        terms.extend(self.blend(blends, object));
        (terms, own, outside)
    }

    fn sum(&self, sec: Sec, terms: &Terms) -> f32 {
        let v = self.m.f32(sec);
        terms.iter().map(|&(i, w)| v[i] * w).sum()
    }

    /// A sum that blend shapes may push out of its range. Without blend
    /// shapes (`own` counts all terms) the stored values are used as they are.
    fn limited(&self, sec: Sec, terms: &Terms, own: usize, min: f32, max: f32) -> f32 {
        let v = self.sum(sec, terms);
        if terms.len() > own {
            v.clamp(min, max)
        } else {
            v
        }
    }

    /// Positions of a form are found through `sec`.
    fn points(&self, sec: Sec, terms: &Terms, floats: usize) -> Vec<f32> {
        let mut out = vec![0.0; floats];
        for &(form, w) in terms {
            let at = self.m.i32(sec)[form] as usize;
            for (o, p) in out
                .iter_mut()
                .zip(&self.m.f32(Sec::Position)[at..at + floats])
            {
                *o += p * w;
            }
        }
        out
    }

    /// Colors of an object. Since version 5 every form names its colors;
    /// version 4 has one range per object in the order of its forms, and none
    /// for blend shapes, which come after the `own` terms.
    fn colors(
        &self,
        terms: &Terms,
        own: usize,
        forms: [Sec; 2],
        old: Option<(Sec, usize, i32)>,
    ) -> Colors {
        let m = self.m;
        let terms = if m.version >= 5 {
            &terms[..]
        } else {
            &terms[..own]
        };
        let index = |form: usize, screen: usize| -> Option<usize> {
            if m.version >= 5 {
                return optional(m.i32(forms[screen])[form]);
            }
            let (sec, object, first) = old?;
            Some(*m.i32(sec).get(object)? as usize + form - first as usize)
        };
        if m.count(Count::MultiplyColors) == 0 {
            return NEUTRAL;
        }
        let mut c = Colors {
            multiply: [0.0; 3],
            screen: [0.0; 3],
        };
        for &(form, w) in terms {
            for (screen, out, secs) in [
                (
                    0,
                    &mut c.multiply,
                    [Sec::MultiplyR, Sec::MultiplyG, Sec::MultiplyB],
                ),
                (1, &mut c.screen, [Sec::ScreenR, Sec::ScreenG, Sec::ScreenB]),
            ] {
                let Some(i) = index(form, screen) else {
                    return NEUTRAL;
                };
                for (o, s) in out.iter_mut().zip(secs) {
                    *o += m.f32(s)[i] * w;
                }
            }
        }
        c.clamped()
    }

    fn run(&self) -> Frame {
        let m = self.m;
        let parts = self.parts();
        let deformers = self.deformers(|_| true);
        let mut drawables: Vec<Drawable> = (0..m.count(Count::Meshes))
            .map(|i| self.mesh(i, &parts, &deformers))
            .collect();
        let mut positions: Vec<_> = drawables.iter_mut().map(|d| &mut d.positions).collect();
        self.finish(&mut positions);
        Frame {
            render_orders: self.render_orders(&parts, &drawables),
            offscreens: self.offscreens(&parts),
            drawables,
        }
    }

    fn positions(&self, few: &Few) -> Vec<Vec<f32>> {
        let deformers = self.deformers(|i| few.deformers[i]);
        let mut out = vec![Vec::new(); self.m.count(Count::Meshes)];
        for &i in &few.meshes {
            let first = self.m.i32(Sec::MeshFormBegin)[i];
            let grid = self.m.i32(Sec::MeshGrid)[i];
            let (terms, ..) = self.terms(grid, first, &self.model.mesh_blends, i);
            out[i] = self.vertices(i, &terms, &deformers);
        }
        self.finish(&mut out.iter_mut().collect::<Vec<_>>());
        out
    }

    /// Both changes of an object.
    fn changes(
        &self,
        i: usize,
        kind: fn(&Layer) -> &HashMap<usize, Change>,
    ) -> impl Iterator<Item = &'a Change> {
        let both = [&self.pose.changes.local, &self.pose.changes.global];
        both.into_iter().filter_map(move |l| kind(l).get(&i))
    }

    /// The vertices of a mesh on the canvas, before they are glued.
    fn vertices(&self, i: usize, terms: &Terms, deformers: &[Deformer]) -> Vec<f32> {
        let floats = 2 * self.m.i32(Sec::MeshVertexLen)[i] as usize;
        let mut out = self.points(Sec::MeshFormPosition, terms, floats);
        if let Some(c) = self.pose.changes.local.meshes.get(&i) {
            shift(&mut out, &c.points);
        }
        if let Some(d) = optional(self.m.i32(Sec::MeshDeformer)[i]) {
            deformers[d].space.to_canvas(&mut out);
        }
        out
    }

    fn finish(&self, meshes: &mut [&mut Vec<f32>]) {
        self.glue(meshes);
        for (i, c) in &self.pose.changes.global.meshes {
            if let Some(p) = meshes.get_mut(*i) {
                shift(p, &c.points);
            }
        }
        if self.m.canvas.flags & 1 == 0 {
            for p in meshes {
                p.iter_mut().skip(1).step_by(2).for_each(|y| *y = -*y);
            }
        }
    }

    fn parts(&self) -> Vec<Part> {
        let m = self.m;
        let mut out: Vec<Part> = Vec::with_capacity(m.count(Count::Parts));
        for i in 0..m.count(Count::Parts) {
            let (terms, _, outside) = self.terms(
                m.i32(Sec::PartGrid)[i],
                m.i32(Sec::PartFormBegin)[i],
                &self.model.part_blends,
                i,
            );
            let own = self
                .pose
                .part_opacities
                .get(i)
                .copied()
                .unwrap_or(1.0)
                .clamp(0.0, 1.0);
            let parent = optional(m.i32(Sec::PartParent)[i]).map(|p| &out[p]);
            let (above, visible) = parent.map_or((1.0, true), |p| (p.passed, p.visible));
            let opacity = own * above;
            // An offscreen applies the opacity to its picture as a whole.
            let offscreen = m.i32(Sec::PartOffscreen).get(i).is_some_and(|&o| o >= 0);
            out.push(Part {
                opacity,
                passed: if offscreen { 1.0 } else { opacity },
                visible: visible
                    && !outside
                    && m.i32(Sec::PartVisible)[i] != 0
                    && m.i32(Sec::PartEnabled)[i] != 0,
                draw_order: order(self.sum(Sec::PartFormOrder, &terms))
                    + self.changes(i, |l| &l.parts).map(|c| c.order).sum::<i32>(),
                terms,
            });
        }
        out
    }

    /// All deformers; those that are not wanted do nothing.
    fn deformers(&self, wanted: impl Fn(usize) -> bool) -> Vec<Deformer> {
        let m = self.m;
        let mut out: Vec<Deformer> = Vec::with_capacity(m.count(Count::Deformers));
        for i in 0..m.count(Count::Deformers) {
            if !wanted(i) {
                out.push(Deformer::idle());
                continue;
            }
            let index = m.i32(Sec::DeformerIndex)[i] as usize;
            let mut d = if m.i32(Sec::DeformerKind)[i] == 0 {
                self.warp(index)
            } else {
                self.rotation(index)
            };
            let changes = &self.pose.changes;
            if let Some(c) = changes.local.deformers.get(&i) {
                d.space.change(c);
                d.space.scale += c.scale;
                d.opacity += c.opacity;
                d.colors.add(c);
            }
            d.outside |= m.i32(Sec::DeformerEnabled)[i] == 0;
            if let Some(p) = optional(m.i32(Sec::DeformerParent)[i]) {
                let parent = &out[p];
                d.outside |= parent.outside;
                d.opacity *= parent.opacity;
                d.colors = d.colors.under(parent.colors);
                d.space.under(&parent.space);
            }
            // What is inside follows the shape, but not the scale and colors.
            if let Some(c) = changes.global.deformers.get(&i) {
                d.space.change(c);
            }
            out.push(d);
        }
        out
    }

    fn warp(&self, i: usize) -> Deformer {
        let m = self.m;
        let first = m.i32(Sec::WarpFormBegin)[i];
        let (terms, own, outside) =
            self.terms(m.i32(Sec::WarpGrid)[i], first, &self.model.warp_blends, i);
        let floats = 2 * m.i32(Sec::WarpPointLen)[i] as usize;
        Deformer {
            space: Space {
                shape: Shape::Warp {
                    cols: m.i32(Sec::WarpCols)[i] as usize,
                    rows: m.i32(Sec::WarpRows)[i] as usize,
                    quad: m.i32(Sec::WarpQuad).get(i).is_some_and(|&q| q != 0),
                    points: self.points(Sec::WarpFormPosition, &terms, floats),
                },
                scale: 1.0,
            },
            outside,
            opacity: self.limited(Sec::WarpFormOpacity, &terms, own, 0.0, 1.0),
            colors: self.colors(
                &terms,
                own,
                [Sec::WarpFormMultiply, Sec::WarpFormScreen],
                Some((Sec::WarpColorBegin, i, first)),
            ),
        }
    }

    fn rotation(&self, i: usize) -> Deformer {
        let m = self.m;
        let first = m.i32(Sec::RotationFormBegin)[i];
        let (terms, own, outside) = self.terms(
            m.i32(Sec::RotationGrid)[i],
            first,
            &self.model.rotation_blends,
            i,
        );
        let angle = self.limited(Sec::RotationFormAngle, &terms, own, -3600.0, 3600.0);
        let scale = self.limited(Sec::RotationFormScale, &terms, own, 1e-4, 100.0);
        let form = terms[0].0;
        Deformer {
            space: Space {
                shape: Shape::Rotation {
                    angle: angle + m.f32(Sec::RotationBaseAngle)[i],
                    origin: [
                        self.sum(Sec::RotationFormX, &terms),
                        self.sum(Sec::RotationFormY, &terms),
                    ],
                    reflect: [
                        m.i32(Sec::RotationFormReflectX)[form] != 0,
                        m.i32(Sec::RotationFormReflectY)[form] != 0,
                    ],
                },
                scale,
            },
            outside,
            opacity: self.limited(Sec::RotationFormOpacity, &terms, own, 0.0, 1.0),
            colors: self.colors(
                &terms,
                own,
                [Sec::RotationFormMultiply, Sec::RotationFormScreen],
                Some((Sec::RotationColorBegin, i, first)),
            ),
        }
    }

    fn mesh(&self, i: usize, parts: &[Part], deformers: &[Deformer]) -> Drawable {
        let m = self.m;
        let first = m.i32(Sec::MeshFormBegin)[i];
        let (terms, own, mut outside) =
            self.terms(m.i32(Sec::MeshGrid)[i], first, &self.model.mesh_blends, i);
        let positions = self.vertices(i, &terms, deformers);
        let mut opacity = self.limited(Sec::MeshFormOpacity, &terms, own, 0.0, 1.0);
        let mut colors = self.colors(
            &terms,
            own,
            [Sec::MeshFormMultiply, Sec::MeshFormScreen],
            Some((Sec::MeshColorBegin, i, first)),
        );
        let mut draw_order = order(self.sum(Sec::MeshFormOrder, &terms));
        for c in self.changes(i, |l| &l.meshes) {
            opacity = (opacity + c.opacity).clamp(0.0, 1.0);
            colors.add(c);
            draw_order += c.order;
        }
        if let Some(d) = optional(m.i32(Sec::MeshDeformer)[i]) {
            let d = &deformers[d];
            outside |= d.outside;
            opacity *= d.opacity;
            colors = colors.under(d.colors);
        }
        let mut visible =
            !outside && m.i32(Sec::MeshVisible)[i] != 0 && m.i32(Sec::MeshEnabled)[i] != 0;
        if let Some(p) = optional(m.i32(Sec::MeshPart)[i]) {
            opacity *= parts[p].passed;
            visible &= parts[p].visible;
        }
        let colors = colors.clamped();
        Drawable {
            visible: visible && opacity > 0.0,
            opacity,
            draw_order,
            multiply: colors.multiply,
            screen: colors.screen,
            positions,
        }
    }

    /// Pull the glued vertices of two meshes together.
    fn glue(&self, meshes: &mut [&mut Vec<f32>]) {
        let m = self.m;
        for i in 0..m.count(Count::Glues) {
            if meshes[m.i32(Sec::GlueMeshA)[i] as usize].is_empty() {
                continue;
            }
            let (terms, ..) = self.terms(
                m.i32(Sec::GlueGrid)[i],
                m.i32(Sec::GlueFormBegin)[i],
                &self.model.glue_blends,
                i,
            );
            let strength = self.sum(Sec::GlueFormIntensity, &terms).clamp(0.0, 1.0);
            let (a, b) = (
                m.i32(Sec::GlueMeshA)[i] as usize,
                m.i32(Sec::GlueMeshB)[i] as usize,
            );
            let r = range(m.i32(Sec::GlueVertexBegin)[i], m.i32(Sec::GlueVertexLen)[i]);
            let vertices = m.i16(Sec::GlueVertex)[r.clone()].chunks_exact(2);
            for (v, w) in vertices.zip(m.f32(Sec::GlueWeight)[r].chunks_exact(2)) {
                for axis in 0..2 {
                    let (ia, ib) = (
                        2 * v[0] as u16 as usize + axis,
                        2 * v[1] as u16 as usize + axis,
                    );
                    let (pa, pb) = (meshes[a][ia], meshes[b][ib]);
                    meshes[a][ia] = pa + (pb - pa) * w[0] * strength;
                    meshes[b][ib] = pb + (pa - pb) * w[1] * strength;
                }
            }
        }
    }

    fn offscreens(&self, parts: &[Part]) -> Vec<Offscreen> {
        let m = self.m;
        (0..m.count(Count::Offscreens))
            .map(|i| {
                let owner = m.i32(Sec::OffscreenOwner)[i] as usize;
                let part = &parts[owner];
                let mut terms: Terms = part
                    .terms
                    .iter()
                    .filter_map(|&(f, w)| Some((optional(m.i32(Sec::PartFormOffscreen)[f])?, w)))
                    .collect();
                terms.extend(self.blend(&self.model.offscreen_blends, i));
                let mut colors = self.colors(
                    &terms,
                    terms.len(),
                    [Sec::OffscreenFormMultiply, Sec::OffscreenFormScreen],
                    None,
                );
                let mut opacity = self.sum(Sec::OffscreenFormOpacity, &terms);
                for c in self.changes(owner, |l| &l.parts) {
                    opacity += c.opacity;
                    colors.add(c);
                }
                let colors = colors.clamped();
                Offscreen {
                    opacity: opacity.clamp(0.0, 1.0) * part.opacity,
                    multiply: colors.multiply,
                    screen: colors.screen,
                }
            })
            .collect()
    }

    fn render_orders(&self, parts: &[Part], meshes: &[Drawable]) -> Vec<i32> {
        let mut out = vec![0; meshes.len() + self.m.count(Count::Offscreens)];
        if self.m.count(Count::OrderGroups) > 0 {
            self.order_group(0, parts, meshes, &mut 0, &mut out);
        }
        out
    }

    /// Number the items of a group from back to front. Items with equal draw
    /// order keep their order in the file.
    fn order_group(
        &self,
        group: usize,
        parts: &[Part],
        meshes: &[Drawable],
        next: &mut i32,
        out: &mut [i32],
    ) {
        let m = self.m;
        let items = range(
            m.i32(Sec::OrderGroupBegin)[group],
            m.i32(Sec::OrderGroupLen)[group],
        );
        let mut sorted: Vec<(i32, usize)> = items
            .map(|i| {
                let object = m.i32(Sec::OrderItemIndex)[i] as usize;
                let is_part = m.i32(Sec::OrderItemKind)[i] == 1;
                (
                    if is_part {
                        parts[object].draw_order
                    } else {
                        meshes[object].draw_order
                    },
                    i,
                )
            })
            .collect();
        sorted.sort_unstable();
        let take = |slot: usize, next: &mut i32, out: &mut [i32]| {
            out[slot] = *next;
            *next += 1;
        };
        for (_, i) in sorted {
            let object = m.i32(Sec::OrderItemIndex)[i] as usize;
            if m.i32(Sec::OrderItemKind)[i] == 1 {
                if let Some(o) = m
                    .i32(Sec::PartOffscreen)
                    .get(object)
                    .and_then(|&o| optional(o))
                {
                    take(meshes.len() + o, next, out);
                }
                if let Some(g) = optional(m.i32(Sec::OrderItemGroup)[i]) {
                    self.order_group(g, parts, meshes, next, out);
                }
            } else {
                take(object, next, out);
            }
        }
    }
}

struct Part {
    /// Own opacity and what the parts above pass down.
    opacity: f32,
    /// What it passes down.
    passed: f32,
    visible: bool,
    draw_order: i32,
    terms: Terms,
}

fn shift(points: &mut [f32], by: &[f32]) {
    points.iter_mut().zip(by).for_each(|(p, d)| *p += d);
}

/// Interpolated draw orders are cut to whole numbers.
fn order(v: f32) -> i32 {
    (v + 0.001).clamp(0.0, 1000.0) as i32
}
