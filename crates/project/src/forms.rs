//! Shapes that an animation gives to objects at some frames, without any
//! parameter. Rules: `docs/reverse-engineering/25-form-animation.md`.

use std::sync::Arc;

use l2d_eval::{Change, Changes};
use l2d_xml::Element;

use crate::animation::Attribute;
use crate::model::{Deformer, Form, Model, ROOT_DEFORMER, Shape};
use crate::read::{Reader, missing};
use crate::{Error, Guid, export};

/// What the curves of forms are called, before the id of the object: of local
/// ones and of those on the canvas.
pub const PREFIXES: [&str; 2] = ["live2DFormEdit_", "live2DFormEditGlobal_"];

/// What an object looked like when its first form was made. Forms fit only as
/// long as that stays.
#[derive(Debug, Clone, PartialEq)]
pub enum Cut {
    /// The triangles of a mesh.
    Triangles(Vec<i32>),
    /// Columns and rows of a warp deformer.
    Division([i32; 2]),
    None,
}

/// The forms of one object.
#[derive(Debug, Clone, PartialEq)]
pub struct ObjectForms {
    pub object: Guid,
    pub name: String,
    /// Added before the deformer above moves the object, else on the canvas.
    pub local: bool,
    pub cut: Cut,
    /// Guid and class of the deformer above. Old files lack them.
    pub parent: Option<(Guid, String)>,
    /// From frames to the frames of the forms. This is how the ways between
    /// forms get other speeds.
    pub time: Attribute,
    /// In canvas pixels, by frame.
    pub keys: Vec<(i32, Change)>,
}

/// All forms of a track.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Forms {
    pub active: bool,
    pub all: Vec<ObjectForms>,
}

/// What a form has more than another one.
fn difference(to: Form, from: &Form) -> Option<Change> {
    let less = |a: [f32; 3], b: [f32; 3]| [0, 1, 2].map(|i| a[i] - b[i]);
    let mut out = Change {
        order: to.order - from.order,
        opacity: to.opacity - from.opacity,
        multiply: less(to.multiply, from.multiply),
        screen: less(to.screen, from.screen),
        ..Change::default()
    };
    match (to.shape, &from.shape) {
        (Shape::Points(mut a), Shape::Points(b)) if a.len() == b.len() => {
            a.iter_mut().zip(b).for_each(|(a, b)| *a -= b);
            out.points = a;
        }
        (
            Shape::Rotation {
                angle,
                x,
                y,
                scale,
                reflect_x,
                reflect_y,
            },
            Shape::Rotation {
                angle: angle_0,
                x: x_0,
                y: y_0,
                scale: scale_0,
                reflect_x: reflect_x_0,
                reflect_y: reflect_y_0,
            },
        ) => {
            out.angle = angle - angle_0;
            out.origin = [x - x_0, y - y_0];
            out.scale = scale - scale_0;
            out.reflect = [reflect_x || *reflect_x_0, reflect_y || *reflect_y_0];
        }
        (Shape::Part, Shape::Part) => {}
        _ => return None,
    }
    Some(out)
}

/// `a` at 0, `b` at 1.
fn mix(a: &Change, b: &Change, t: f32) -> Change {
    let mix = |a: f32, b: f32| a * (1.0 - t) + b * t;
    let three = |a: [f32; 3], b: [f32; 3]| [0, 1, 2].map(|i| mix(a[i], b[i]));
    let order = mix(a.order as f32, b.order as f32);
    Change {
        points: a
            .points
            .iter()
            .zip(&b.points)
            .map(|(a, b)| mix(*a, *b))
            .collect(),
        angle: mix(a.angle, b.angle),
        origin: [0, 1].map(|i| mix(a.origin[i], b.origin[i])),
        scale: mix(a.scale, b.scale),
        reflect: [0, 1].map(|i| a.reflect[i] || b.reflect[i]),
        order: (order + 0.001f32.copysign(order)) as i32,
        opacity: mix(a.opacity, b.opacity),
        multiply: three(a.multiply, b.multiply),
        screen: three(a.screen, b.screen),
    }
}

impl ObjectForms {
    /// The id of the object, which only the name of the curve tells.
    pub fn id(&self) -> &str {
        let id = &self.time.id;
        let short = PREFIXES.iter().find_map(|p| id.strip_prefix(p));
        short.unwrap_or(&self.name)
    }

    /// What is added at a frame, in canvas pixels.
    pub fn at(&self, frame: f64) -> Option<Change> {
        let at = match self.time.keys.is_empty() {
            true => frame,
            false => self.time.value(frame),
        };
        let next = self.keys.partition_point(|(f, _)| f64::from(*f) <= at);
        Some(match (next.checked_sub(1), self.keys.get(next)) {
            (Some(i), Some((end, b))) => {
                let (start, a) = &self.keys[i];
                let way = f64::from(end - start);
                mix(a, b, ((at - f64::from(*start)) / way) as f32)
            }
            (Some(i), None) => self.keys[i].1.clone(),
            (None, first) => first?.1.clone(),
        })
    }
}

/// The forms in one of the two tables of a track.
fn table<'a>(r: &Reader<'a>, set: &'a Element, local: bool) -> Result<Vec<ObjectForms>, Error> {
    let name = if local {
        "formMapOnLocal"
    } else {
        "formMapOnGlobal"
    };
    let Some(map) = r.object(set, name) else {
        return Ok(Vec::new());
    };
    let entries = map.children.iter().filter(|e| &*e.tag == "entry");
    let values = entries.filter_map(|e| r.object(e, "value"));
    let mut out = Vec::new();
    for e in values {
        let form = |k, field| r.object(k, field).map(|f| r.form(f)).transpose();
        let mut keys = Vec::new();
        for k in r.list(e, "framePosKeyformList") {
            // Without one of the two there is nothing to add.
            if let (Some(to), Some(from)) = (form(k, "targetForm")?, form(k, "originalForm")?)
                && let Some(change) = difference(to, &from)
            {
                keys.push((r.number(k, "framePos")?, change));
            }
        }
        keys.sort_by_key(|(f, _)| *f);
        keys.dedup_by_key(|(f, _)| *f);
        // All of them have as many points, or there is nothing to mix.
        let points = keys.first().map_or(0, |k| k.1.points.len());
        keys.retain(|k| k.1.points.len() == points);
        let class = r.text(e, "parentDeformerTypeName").map(str::to_owned);
        out.push(ObjectForms {
            object: r.guid(e, "guid").ok_or_else(|| missing(e, "guid"))?,
            name: r.string(e, "nameForDebug"),
            local,
            cut: match &*e.tag {
                "KeyFormsForArtMesh" => Cut::Triangles(r.numbers(e, "indices")?),
                "KeyFormsForWarpDeformer" => {
                    Cut::Division([r.number(e, "col")?, r.number(e, "row")?])
                }
                _ => Cut::None,
            },
            parent: r.guid(e, "parentDeformerGuid").zip(class),
            time: crate::animation::attribute(r, r.need(e, "attrTimeRemapping")?)?,
            keys,
        });
    }
    // Tables have no order that means something.
    out.sort_by(|a, b| (&a.name, &a.object).cmp(&(&b.name, &b.object)));
    Ok(out)
}

pub(crate) fn forms<'a>(r: &Reader<'a>, track: &'a Element) -> Result<Forms, Error> {
    let mut out = Forms::default();
    if let Some(set) = r.object(track, "formAnimationSet") {
        out.all = table(r, set, true)?;
        out.all.extend(table(r, set, false)?);
    }
    let effect = r.object(track, "formEditEffect");
    out.active = effect.is_some_and(|e| r.flag(e, "isApplyEditResult"));
    Ok(out)
}

#[derive(Debug, Clone, Copy)]
enum Kind {
    Part,
    Deformer,
    Mesh,
}

/// The forms of a track that fit a compiled model.
#[derive(Debug, Default)]
pub struct Fitted<'a> {
    all: Vec<(Kind, usize, f32, f32, &'a ObjectForms)>,
    /// About those that do not.
    pub notes: Vec<String>,
}

impl<'a> Fitted<'a> {
    /// `model` is what went into the file, see [`export::Exported`].
    pub fn new(forms: &'a Forms, model: &Model, pixels_per_unit: f32) -> Self {
        let mut out = Fitted::default();
        if !forms.active {
            return out;
        }
        let unit = 1.0 / pixels_per_unit;
        let topmost = export::topmost(model);
        for f in forms.all.iter().filter(|f| !f.keys.is_empty()) {
            let points = f.keys[0].1.points.len();
            let mesh = model.meshes.iter().position(|o| o.guid == f.object);
            let deformer = model.deformers.iter().position(|o| o.guid == f.object);
            let part = model.parts.iter().position(|o| o.guid == f.object);
            let (kind, i, parent, same) = if let Some(i) = mesh {
                let o = &model.meshes[i];
                let same = matches!(&f.cut, Cut::Triangles(t) if *t == o.own.indices);
                let same = same && points == o.own.positions.len();
                (Kind::Mesh, i, o.deformer.as_ref(), same)
            } else if let Some(i) = deformer {
                let o = &model.deformers[i];
                let same = match o.own {
                    Deformer::Warp { rows, cols, .. } => {
                        let all = (rows + 1) as usize * (cols + 1) as usize * 2;
                        f.cut == Cut::Division([cols, rows]) && points == all
                    }
                    Deformer::Rotation { .. } => f.cut == Cut::None && points == 0,
                };
                (Kind::Deformer, i, o.deformer.as_ref(), same)
            } else if let Some(i) = part {
                (Kind::Part, i, None, points == 0)
            } else {
                let what = "are not shown: the object is not there, not visible or a line";
                out.notes.push(format!("forms of {} {what}", f.name));
                continue;
            };
            let above = parent.filter(|p| ***p != *ROOT_DEFORMER);
            let above = above.and_then(|p| model.deformers.iter().find(|d| d.guid == *p));
            if let Some((guid, class)) = f.parent.as_ref().filter(|_| !matches!(kind, Kind::Part)) {
                let now = match above.map(|d| &d.own) {
                    None => "FA_ROOT_DEFORMER",
                    Some(Deformer::Warp { .. }) => "CWarpDeformerSource",
                    Some(Deformer::Rotation { .. }) => "CRotationDeformerSource",
                };
                if class != now || above.is_some_and(|d| d.guid != *guid) {
                    let what = "are not shown: it is on another deformer now";
                    out.notes.push(format!("forms of {} {what}", f.name));
                    continue;
                }
            }
            if !same {
                let what = "are not shown: its mesh or division is another one now";
                out.notes.push(format!("forms of {} {what}", f.name));
                continue;
            }
            // Below a deformer places have the units of that one.
            let place = if f.local && above.is_some() {
                1.0
            } else {
                unit
            };
            let scale = match kind {
                Kind::Deformer if topmost[i] => unit,
                _ => 1.0,
            };
            out.all.push((kind, i, place, scale, f));
        }
        out
    }

    /// What is added at a frame of the track.
    pub fn at(&self, frame: f64) -> Arc<Changes> {
        let mut out = Changes::default();
        for (kind, i, place, scale, f) in &self.all {
            let Some(mut c) = f.at(frame) else { continue };
            c.points.iter_mut().for_each(|v| *v *= place);
            c.origin = c.origin.map(|v| v * place);
            c.scale *= scale;
            let layer = if f.local {
                &mut out.local
            } else {
                &mut out.global
            };
            let table = match kind {
                Kind::Part => &mut layer.parts,
                Kind::Deformer => &mut layer.deformers,
                Kind::Mesh => &mut layer.meshes,
            };
            table.insert(*i, c);
        }
        Arc::new(out)
    }
}
