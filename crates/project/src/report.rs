//! What is in a model, and what may go wrong with it. The numbers and checks
//! are those of the reference (`docs/reverse-engineering/16-modeling-tools.md`,
//! part 4), with more words about where something is.

use std::collections::{HashMap, HashSet};

use crate::Guid;
use crate::model::{Compose, Deformer, Grid, Model, Object, Shape};

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Statistics {
    pub parts: usize,
    pub warps: usize,
    pub rotations: usize,
    pub deformer_forms: usize,
    /// Deformers with one drawable and nothing else.
    pub deformers_with_one_mesh: usize,
    pub deformers_with_one_deformer: usize,
    pub empty_deformers: usize,
    pub meshes: usize,
    pub mesh_forms: usize,
    pub vertices: usize,
    pub triangles: usize,
    /// Meshes with a blend mode that only version 5.3 has.
    pub new_blend_modes: usize,
    pub line_art: usize,
    pub glues: usize,
    pub parameters: usize,
    /// Parts that are drawn on a picture of their own.
    pub offscreen_parts: usize,
    pub offscreen_blend_modes: usize,
    pub offscreen_depth: usize,
    /// Objects with masks, and how many different sets of masks there are.
    pub masked: usize,
    pub mask_sets: usize,
}

/// A mask that will not do what it should in the exported model.
#[derive(Debug, Clone, PartialEq)]
pub enum MaskTrouble {
    /// The mask of this object does not exist.
    Missing { object: String },
    /// A mask is not exported because this object, the mask itself or a part
    /// around it, is hidden or a sketch.
    Hidden { mask: String, because: String },
    /// A mask vanishes where this object, the mask or something above it, has
    /// no keys: they only go from and to these values.
    Vanishes {
        mask: String,
        because: String,
        parameter: String,
        keys: [f32; 2],
    },
}

/// An object with points outside of the warp deformer it is in, which only
/// bends what is inside well.
#[derive(Debug, Clone, PartialEq)]
pub struct Outside {
    pub object: String,
    pub deformer: String,
    /// The keys where it is worst; empty when only blend shapes together lead
    /// there.
    pub at: Vec<(String, f32)>,
    /// How far, where 1 is the size of the deformer.
    pub distance: f32,
    /// Number of forms with points outside.
    pub forms: usize,
    /// Only when all blend shapes push in one direction at once.
    pub by_blend_shapes: bool,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Report {
    pub statistics: Statistics,
    pub masks: Vec<MaskTrouble>,
    pub outside: Vec<Outside>,
    /// Objects with keys on three or more parameters, which need many forms.
    pub many_parameters: Vec<(String, Vec<String>)>,
    /// Parameters that nothing uses: no keys, no physics, no blinking.
    pub unused_parameters: Vec<String>,
    /// Visible meshes whose picture is on no atlas; they are not exported.
    pub without_atlas: Vec<String>,
}

fn is_new(c: &Compose) -> bool {
    !matches!(c.color.as_str(), "" | "NORMAL" | "ADD" | "MULTIPLY")
        || !matches!(c.alpha.as_str(), "" | "OVER")
}

/// What the checks need of an object of any kind.
struct Thing<'a> {
    id: &'a str,
    visible: bool,
    sketch: bool,
    parent: Option<&'a Guid>,
    deformer: Option<&'a Guid>,
    grid: &'a Grid,
}

struct Look<'a> {
    model: &'a Model,
    things: HashMap<&'a Guid, Thing<'a>>,
    parameters: HashMap<&'a Guid, usize>,
}

impl<'a> Look<'a> {
    fn new(model: &'a Model) -> Self {
        fn thing<K>(o: &Object<K>, sketch: bool) -> (&Guid, Thing<'_>) {
            let thing = Thing {
                id: &o.id,
                visible: o.visible,
                sketch,
                parent: o.parent.as_ref(),
                deformer: o.deformer.as_ref(),
                grid: &o.grid,
            };
            (&o.guid, thing)
        }
        let parts = model.parts.iter().map(|p| thing(p, p.own.sketch));
        let deformers = model.deformers.iter().map(|d| thing(d, false));
        let meshes = model.meshes.iter().map(|m| thing(m, false));
        let parameters = model.parameters.iter().zip(0..);
        Look {
            model,
            things: parts.chain(deformers).chain(meshes).collect(),
            parameters: parameters.map(|(p, i)| (&p.guid, i)).collect(),
        }
    }

    fn parameter(&self, guid: &Guid) -> String {
        let id = self
            .parameters
            .get(guid)
            .map(|i| &self.model.parameters[*i].id);
        id.cloned().unwrap_or_else(|| "?".into())
    }

    /// Parts around something, the innermost first.
    fn parts_above(&self, guid: &'a Guid) -> Vec<&Thing<'a>> {
        let mut out: Vec<&Thing> = Vec::new();
        let mut at = self.things.get(guid).and_then(|t| t.parent);
        while let Some(t) = at.and_then(|g| self.things.get(g)) {
            if out.len() > self.model.parts.len() {
                break;
            }
            out.push(t);
            at = t.parent;
        }
        out
    }

    fn can_be_seen(&self, guid: &'a Guid) -> bool {
        self.things.get(guid).is_some_and(|t| t.visible)
            && self.parts_above(guid).iter().all(|p| p.visible)
    }

    fn masks(&self) -> Vec<MaskTrouble> {
        let m = self.model;
        let mut out = Vec::new();
        let parts = m.parts.iter().filter(|p| p.own.offscreen);
        let parts = parts.map(|p| (&p.guid, &p.id, &p.own.compose.masks));
        let meshes = m.meshes.iter();
        let meshes = meshes.map(|x| (&x.guid, &x.id, &x.own.compose.masks));
        let drawable = |g: &Guid| {
            m.meshes.iter().any(|x| x.guid == *g) || m.lines.iter().any(|x| x.guid == *g)
        };
        let mut used: Vec<&Guid> = Vec::new();
        for (guid, id, masks) in meshes.chain(parts) {
            if masks.iter().any(|g| !drawable(g)) {
                out.push(MaskTrouble::Missing { object: id.clone() });
            }
            if self.can_be_seen(guid) {
                for g in masks {
                    if self.things.contains_key(g) && !used.contains(&g) {
                        used.push(g);
                    }
                }
            }
        }
        for g in used {
            let own = &self.things[g];
            let above = self.parts_above(g);
            let hidden = [own].into_iter().filter(|t| !t.visible);
            let hidden = hidden.chain(above.into_iter().filter(|p| !p.visible || p.sketch));
            out.extend(hidden.map(|t| MaskTrouble::Hidden {
                mask: own.id.to_owned(),
                because: t.id.to_owned(),
            }));
            let mut stack = vec![g];
            let mut seen = HashSet::new();
            while let Some(g) = stack.pop() {
                let Some(t) = self.things.get(g).filter(|_| seen.insert(g)) else {
                    continue;
                };
                for b in &t.grid.bindings {
                    let Some(p) = self.parameters.get(&b.parameter) else {
                        continue;
                    };
                    let p = &m.parameters[*p];
                    let low = b.keys.iter().copied().fold(f32::INFINITY, f32::min);
                    let high = b.keys.iter().copied().fold(f32::NEG_INFINITY, f32::max);
                    if !b.keys.is_empty() && !p.repeat && (low > p.min || high < p.max) {
                        out.push(MaskTrouble::Vanishes {
                            mask: own.id.to_owned(),
                            because: t.id.to_owned(),
                            parameter: p.id.clone(),
                            keys: [low, high],
                        });
                    }
                }
                stack.extend(t.deformer);
                stack.extend(t.parent);
            }
        }
        out
    }

    /// Points outside of 0 to 1 by more than `tolerance`.
    fn outside<K>(&self, o: &'a Object<K>, tolerance: f32) -> Option<Outside> {
        let parent = self
            .model
            .deformers
            .iter()
            .find(|d| Some(&d.guid) == o.deformer.as_ref())?;
        if !matches!(parent.own, Deformer::Warp { .. }) {
            return None;
        }
        let points = |shape: &Shape| match shape {
            Shape::Points(p) => p.clone(),
            Shape::Rotation { x, y, .. } => vec![*x, *y],
            Shape::Part | Shape::Glue(_) => Vec::new(),
        };
        let far = |v: f32| (0.0 - v).max(v - 1.0);
        let mut found = Outside {
            object: o.id.clone(),
            deformer: parent.id.clone(),
            at: Vec::new(),
            distance: tolerance.max(0.0),
            forms: 0,
            by_blend_shapes: false,
        };
        let cells: Vec<Vec<f32>> = o
            .grid
            .forms
            .iter()
            .filter_map(|g| o.form(g).map(|f| points(&f.shape)))
            .collect();
        for (cell, form) in cells.iter().enumerate() {
            let most = form.iter().map(|v| far(*v)).fold(f32::MIN, f32::max);
            if most > tolerance.max(0.0) {
                found.forms += 1;
                if most > found.distance {
                    found.distance = most;
                    let mut rest = cell;
                    found.at = o
                        .grid
                        .bindings
                        .iter()
                        .map(|b| {
                            let n = b.keys.len().max(1);
                            let key = b.keys.get(rest % n).copied().unwrap_or_default();
                            rest /= n;
                            (self.parameter(&b.parameter), key)
                        })
                        .collect();
                }
            }
        }
        if found.forms > 0 {
            return Some(found);
        }

        // The worst case: every blend shape goes as far as it can.
        let base = cells.get(self.resting_cell(&o.grid))?;
        let mut by_parameter: HashMap<&Guid, Vec<Vec<f32>>> = HashMap::new();
        for b in &o.blends {
            if let Some(f) = o.form(&b.form) {
                by_parameter
                    .entry(&b.parameter)
                    .or_default()
                    .push(points(&f.shape));
            }
        }
        if by_parameter.is_empty() {
            return None;
        }
        for sign in [-1.0f32, 1.0] {
            for (i, rest) in base.iter().enumerate() {
                let most = |forms: &Vec<Vec<f32>>| {
                    let all = forms.iter().filter_map(|f| f.get(i));
                    all.map(|v| sign * v - sign * rest).fold(0.0f32, f32::max)
                };
                let extra: f32 = by_parameter.values().map(most).sum();
                for form in &cells {
                    let Some(v) = form.get(i) else { continue };
                    let v = v + sign * extra;
                    found.distance = found.distance.max(far(v));
                }
            }
        }
        found.by_blend_shapes = found.distance > tolerance.max(0.0);
        found.by_blend_shapes.then_some(found)
    }

    /// The cell at the default values, or as near as there are keys.
    fn resting_cell(&self, grid: &Grid) -> usize {
        let (mut cell, mut stride) = (0, 1);
        for b in &grid.bindings {
            let default = self.parameters.get(&b.parameter);
            let default = default.map_or(0.0, |i| self.model.parameters[*i].default);
            let mut nearest = 0;
            for (i, k) in b.keys.iter().enumerate() {
                if (k - default).abs() < (b.keys[nearest] - default).abs() {
                    nearest = i;
                }
            }
            cell += nearest * stride;
            stride *= b.keys.len().max(1);
        }
        cell
    }

    fn statistics(&self) -> Statistics {
        let m = self.model;
        let mut s = Statistics {
            parts: m.parts.len().saturating_sub(1),
            meshes: m.meshes.len(),
            line_art: m.lines.len(),
            glues: m.glues.len(),
            parameters: m.parameters.len(),
            ..Statistics::default()
        };
        for d in &m.deformers {
            match d.own {
                Deformer::Warp { .. } => s.warps += 1,
                Deformer::Rotation { .. } => s.rotations += 1,
            }
            s.deformer_forms += d.forms.len();
            let on_it = |x: &Option<Guid>| x.as_ref() == Some(&d.guid);
            let meshes = m.meshes.iter().filter(|x| on_it(&x.deformer)).count();
            let deformers = m.deformers.iter().filter(|x| on_it(&x.deformer)).count();
            match (meshes, deformers) {
                (1, 0) => s.deformers_with_one_mesh += 1,
                (0, 1) => s.deformers_with_one_deformer += 1,
                (0, 0) => s.empty_deformers += 1,
                _ => {}
            }
        }
        let mut sets: HashSet<&[Guid]> = HashSet::new();
        for x in &m.meshes {
            s.mesh_forms += x.forms.len();
            s.vertices += x.own.positions.len() / 2;
            s.triangles += x.own.indices.len() / 3;
            s.new_blend_modes += usize::from(is_new(&x.own.compose));
            if !x.own.compose.masks.is_empty() {
                s.masked += 1;
                sets.insert(&x.own.compose.masks);
            }
        }
        for p in m.parts.iter().filter(|p| p.own.offscreen) {
            s.offscreen_parts += 1;
            s.offscreen_blend_modes += usize::from(is_new(&p.own.compose));
            if !p.own.compose.masks.is_empty() {
                s.masked += 1;
                sets.insert(&p.own.compose.masks);
            }
        }
        s.mask_sets = sets.len();
        let parts: HashMap<&Guid, &Object<_>> = m.parts.iter().map(|p| (&p.guid, p)).collect();
        let mut stack = vec![(&m.root_part, 0, 0)];
        while let Some((g, depth, level)) = stack.pop() {
            match parts.get(g).filter(|_| level <= m.parts.len()) {
                Some(p) => {
                    let depth = depth + usize::from(p.own.offscreen);
                    stack.extend(p.own.children.iter().map(|c| (c, depth, level + 1)));
                }
                None => s.offscreen_depth = s.offscreen_depth.max(depth),
            }
        }
        s
    }
}

/// Look at a model. Points may be outside of their warp deformers by
/// `tolerance`, where 1 is the size of the deformer.
pub fn report(model: &Model, tolerance: f32) -> Report {
    let look = Look::new(model);
    let mut out = Report {
        statistics: look.statistics(),
        masks: look.masks(),
        ..Report::default()
    };
    let deformers = model.deformers.iter();
    out.outside
        .extend(deformers.filter_map(|d| look.outside(d, tolerance)));
    let meshes = model.meshes.iter();
    out.outside
        .extend(meshes.filter_map(|m| look.outside(m, tolerance)));

    let grids = model.parts.iter().map(|o| (&o.id, &o.grid, &o.blends));
    let grids = grids.chain(model.deformers.iter().map(|o| (&o.id, &o.grid, &o.blends)));
    let grids = grids.chain(model.meshes.iter().map(|o| (&o.id, &o.grid, &o.blends)));
    let grids = grids.chain(model.glues.iter().map(|o| (&o.id, &o.grid, &o.blends)));
    let mut used: HashSet<&Guid> = model.eye_blink.iter().chain(&model.lip_sync).collect();
    for (id, grid, blends) in grids {
        used.extend(grid.bindings.iter().map(|b| &b.parameter));
        used.extend(blends.iter().map(|b| &b.parameter));
        if grid.bindings.len() > 2 {
            let names = grid.bindings.iter().map(|b| look.parameter(&b.parameter));
            out.many_parameters.push((id.clone(), names.collect()));
        }
    }
    let synced = model.motion_sync.iter().flat_map(|s| &s.followers);
    let synced: HashSet<&str> = synced.map(|f| f.id.as_str()).collect();
    let synced = model
        .parameters
        .iter()
        .filter(|p| synced.contains(p.id.as_str()));
    used.extend(synced.map(|p| &p.guid));
    for p in &model.physics.pendulums {
        used.extend(p.inputs.iter().filter_map(|i| i.parameter.as_ref()));
        used.extend(p.outputs.iter().filter_map(|o| o.parameter.as_ref()));
    }
    let unused = model.parameters.iter().filter(|p| !used.contains(&p.guid));
    out.unused_parameters = unused.map(|p| p.id.clone()).collect();
    let missing = model.meshes.iter();
    let missing = missing.filter(|m| m.own.placement.is_none() && look.can_be_seen(&m.guid));
    out.without_atlas = missing.map(|m| m.id.clone()).collect();
    out
}
