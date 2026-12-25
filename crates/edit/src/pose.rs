//! What an object looks like at given parameter values, and the spaces of
//! deformers there.

use std::collections::HashMap;

use l2d_eval::Change;
use l2d_eval::space::{Shape, Space};
use l2d_project::model::ROOT_DEFORMER;
use l2d_xml::Node;

use crate::keys::neighbours;
use crate::{Editor, Error};

/// Parameter values by guid; others have their default.
pub(crate) type Values = HashMap<String, f32>;

/// The numbers of a form, mixed from several ones.
#[derive(Debug, Clone, Default)]
pub(crate) struct Posed {
    pub positions: Vec<f32>,
    pub angle: f32,
    pub origin: [f32; 2],
    pub scale: f32,
    pub reflect: [bool; 2],
    pub opacity: f32,
    pub multiply: [f32; 3],
    pub screen: [f32; 3],
}

impl Posed {
    pub fn add(&mut self, c: &Change) {
        let points = self.positions.iter_mut().zip(&c.points);
        points.for_each(|(p, d)| *p += d);
        self.angle += c.angle;
        self.scale += c.scale;
        self.opacity += c.opacity;
        for i in 0..2 {
            self.origin[i] += c.origin[i];
            self.reflect[i] |= c.reflect[i];
        }
        for i in 0..3 {
            self.multiply[i] += c.multiply[i];
            self.screen[i] += c.screen[i];
        }
    }
}

pub(crate) const CHANNELS: [&str; 3] = ["red", "green", "blue"];

impl Editor {
    pub(crate) fn defaults(&self) -> Result<Values, Error> {
        let all = self.table("parameterSourceSet", "_sources").into_iter();
        all.map(|p| {
            Ok((
                self.guid(p, "guid").to_owned(),
                self.number(p, "defaultValue")?,
            ))
        })
        .collect()
    }

    /// The forms that count at these values, with their weights.
    pub(crate) fn terms(&self, object: Node, values: &Values) -> Result<Vec<(Node, f32)>, Error> {
        let mut forms = HashMap::new();
        for f in self.items(object, "keyforms") {
            forms.insert(self.guid(f, "guid").to_owned(), f);
        }
        let lost = || Error(format!("{} has lost a form", self.id(object)));
        let form = |holder: Node| {
            let guid = self.guid(holder, "keyformGuid");
            forms.get(guid).copied().ok_or_else(lost)
        };
        let info = |guid: &str| -> Result<(f32, Option<f32>), Error> {
            let Some(p) = self.parameter_by_guid(guid) else {
                return Ok((0.001, None));
            };
            let range = match self.flag(p, "isRepeat") {
                true => {
                    Some(self.number::<f32>(p, "maxValue")? - self.number::<f32>(p, "minValue")?)
                }
                false => None,
            };
            Ok((self.number(p, "snapEpsilon")?, range))
        };

        // Cells are in order, the first binding running fastest.
        let grid = self.grid(object)?;
        let cells = self.items(grid, "keyformsOnGrid");
        let mut corners = vec![(0, 1.0f32)];
        let mut stride = 1;
        for b in self.items(grid, "keyformBindings") {
            let guid = self.guid(b, "parameterGuid");
            let (snap, range) = info(guid)?;
            let keys = self.keys_of(b);
            let v = values.get(guid).copied().unwrap_or(0.0);
            let near = neighbours(&keys, v, snap, range);
            let next = corners
                .iter()
                .flat_map(|(cell, w)| near.iter().map(move |(i, x)| (cell + i * stride, w * x)));
            corners = next.collect();
            stride *= keys.len().max(1);
        }
        let mut out = Vec::new();
        for (cell, w) in corners {
            out.push((form(*cells.get(cell).ok_or_else(lost)?)?, w));
        }

        // Blend shapes add what differs from the resting form.
        let targets = self.blend_targets(object);
        let mut done: Vec<&str> = Vec::new();
        for t in &targets {
            let guid = self.guid(*t, "parameterGuid");
            let v = values.get(guid).copied().unwrap_or(0.0);
            if v == 0.0 || done.contains(&guid) {
                continue;
            }
            done.push(guid);
            let base = self.base_form(object)?;
            let mut keys = vec![(0.0f32, base)];
            for t in targets
                .iter()
                .filter(|t| self.guid(**t, "parameterGuid") == guid)
            {
                keys.push((self.number(*t, "keyValue")?, form(*t)?));
            }
            keys.sort_by(|a, b| a.0.total_cmp(&b.0));
            let places: Vec<f32> = keys.iter().map(|(k, _)| *k).collect();
            let limit = self.limit_at(object, guid, values)?;
            for (i, w) in neighbours(&places, v, info(guid)?.0, None) {
                let w = w * limit;
                out.push((keys[i].1, w));
                out.push((base, -w));
            }
        }
        out.retain(|(_, w)| *w != 0.0);
        Ok(out)
    }

    /// How much the blend shapes of a parameter count at some values: the
    /// smallest of their limits.
    fn limit_at(&self, object: Node, blend: &str, values: &Values) -> Result<f32, Error> {
        let mut curves: HashMap<&str, Vec<(f32, f32)>> = HashMap::new();
        let limits = self.limits(object);
        for l in &limits {
            if self.guid(*l, "morphTargetParameterGuid") == blend {
                let curve = curves.entry(self.guid(*l, "constraintParameterGuid"));
                curve.or_default().push((
                    self.number(*l, "constraintParameterValue")?,
                    self.number(*l, "blendWeight")?,
                ));
            }
        }
        let mut least = 1.0f32;
        for (guid, mut curve) in curves {
            curve.sort_by(|a, b| a.0.total_cmp(&b.0));
            let v = values.get(guid).copied().unwrap_or(0.0);
            let next = curve.partition_point(|(k, _)| *k <= v);
            let w = match (next.checked_sub(1).map(|i| curve[i]), curve.get(next)) {
                (Some((a, x)), Some((b, y))) => x + (y - x) * (v - a) / (b - a),
                (Some((_, x)), None) => x,
                (None, first) => first.map_or(1.0, |f| f.1),
            };
            least = least.min(w);
        }
        Ok(least)
    }

    pub(crate) fn posed(&self, object: Node, values: &Values) -> Result<Posed, Error> {
        let mut out = Posed {
            multiply: [0.0; 3],
            ..Posed::default()
        };
        for (f, w) in self.terms(object, values)? {
            let one = self.read_form(f)?;
            out.positions.resize(one.positions.len(), 0.0);
            let points = out.positions.iter_mut().zip(&one.positions);
            points.for_each(|(o, p)| *o += p * w);
            out.angle += one.angle * w;
            out.scale += one.scale * w;
            out.opacity += one.opacity * w;
            for i in 0..2 {
                out.origin[i] += one.origin[i] * w;
                out.reflect[i] |= one.reflect[i];
            }
            for i in 0..3 {
                out.multiply[i] += one.multiply[i] * w;
                out.screen[i] += one.screen[i] * w;
            }
        }
        if let Some(c) = self.extra[0].get(&object) {
            out.add(c);
        }
        Ok(out)
    }

    pub(crate) fn read_form(&self, f: Node) -> Result<Posed, Error> {
        let or = |name: &str, other: f32| self.number(f, name).unwrap_or(other);
        let color = |name: &str, other: f32| {
            let c = self.get(f, name);
            CHANNELS.map(|k| c.and_then(|c| self.number(c, k).ok()).unwrap_or(other))
        };
        Ok(Posed {
            positions: match self.get(f, "positions") {
                Some(p) => self.floats(p),
                None => Vec::new(),
            },
            angle: or("angle", 0.0),
            origin: [or("originX", 0.0), or("originY", 0.0)],
            scale: or("scale", 1.0),
            reflect: ["isReflectX", "isReflectY"].map(|n| self.flag(f, n)),
            opacity: or("opacity", 1.0),
            multiply: color("multiplyColor", 1.0),
            screen: color("screenColor", 0.0),
        })
    }

    // --- Spaces ------------------------------------------------------------------

    /// What moves an object; nothing for the canvas.
    pub(crate) fn parent_deformer(&self, object: Node) -> Option<Node> {
        let guid = self.guid(object, "targetDeformerGuid");
        if guid == ROOT_DEFORMER {
            return None;
        }
        let all = self.table("deformerSourceSet", "_sources").into_iter();
        all.into_iter().find(|d| self.guid(*d, "guid") == guid)
    }

    /// Whether the forms of an object have places: meshes, lines, deformers.
    pub(crate) fn has_place(&self, n: Node) -> bool {
        let tag = self.tag(n);
        tag.ends_with("DeformerSource") || matches!(tag, "CArtMeshSource" | "CArtPathSource")
    }

    /// The space of a deformer on the canvas.
    pub(crate) fn space(&self, deformer: Node, values: &Values) -> Result<Space, Error> {
        let form = self.posed(deformer, values)?;
        let mut space = if &*self.o[deformer].tag == "CWarpDeformerSource" {
            Space {
                shape: Shape::Warp {
                    cols: self.number(deformer, "col")?,
                    rows: self.number(deformer, "row")?,
                    quad: self.flag(deformer, "isQuadTransform"),
                    points: form.positions,
                },
                scale: 1.0,
            }
        } else {
            let base: f32 = self.number(deformer, "baseAngle").unwrap_or(0.0);
            Space {
                shape: Shape::Rotation {
                    angle: form.angle + base,
                    origin: form.origin,
                    reflect: form.reflect,
                },
                scale: form.scale,
            }
        };
        if let Some(parent) = self.parent_deformer(deformer) {
            space.under(&self.space(parent, values)?);
        }
        if let Some(c) = self.extra[1].get(&deformer) {
            space.change(c);
        }
        Ok(space)
    }

    /// The boxes of these objects on the canvas at the default values: left,
    /// top, width and height. Things without a place are left out.
    pub fn boxes(&self, ids: &[String]) -> Result<HashMap<String, [f32; 4]>, Error> {
        let values = self.defaults()?;
        let wanted: std::collections::HashSet<&str> = ids.iter().map(String::as_str).collect();
        let mut out = HashMap::new();
        for n in self.things() {
            if !wanted.contains(self.id(n)) || !self.has_place(n) {
                continue;
            }
            let points = self.outline(n, &values)?;
            let side = |axis: usize| {
                let v = points.iter().skip(axis).step_by(2);
                v.fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(*v), b.max(*v)))
            };
            let ((x0, x1), (y0, y1)) = (side(0), side(1));
            if x0 <= x1 {
                out.insert(self.id(n).to_owned(), [x0, y0, x1 - x0, y1 - y0]);
            }
        }
        Ok(out)
    }

    /// Points an object consists of, on the canvas.
    pub(crate) fn outline(&self, object: Node, values: &Values) -> Result<Vec<f32>, Error> {
        let form = self.posed(object, values)?;
        let mut points = match form.positions.is_empty() {
            true => form.origin.to_vec(),
            false => form.positions,
        };
        if let Some(d) = self.parent_deformer(object) {
            self.space(d, values)?.to_canvas(&mut points);
        }
        Ok(points)
    }
}
