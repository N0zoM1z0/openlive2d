//! What objects look like at their keys.

use l2d_eval::space::Space;
use l2d_xml::Node;

use crate::pose::{CHANNELS, Values};
use crate::{Editor, Error, fail};

/// Values to set in forms; the rest stays.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct FormChange {
    pub opacity: Option<f32>,
    pub order: Option<i32>,
    pub multiply: Option<[f32; 3]>,
    pub screen: Option<[f32; 3]>,
    /// Of rotation deformers, in degrees.
    pub angle: Option<f32>,
    pub scale: Option<f32>,
    /// Of glues, 0 to 1.
    pub intensity: Option<f32>,
    /// Points in the space of the deformer above, x and y in turns.
    pub positions: Option<Vec<f32>>,
}

/// A movement on the canvas, as it looks at the pose of each form.
#[derive(Debug, Clone, PartialEq)]
pub struct Movement {
    pub shift: [f32; 2],
    /// In degrees, clockwise on the screen.
    pub turn: f32,
    pub scale: [f32; 2],
    /// The point that turning and scaling leave in place; without it the
    /// middle of the object.
    pub about: Option<[f32; 2]>,
}

impl Default for Movement {
    fn default() -> Self {
        Movement {
            shift: [0.0; 2],
            turn: 0.0,
            scale: [1.0; 2],
            about: None,
        }
    }
}

/// Colors are stored in steps of 1/65536.
fn step(v: f32) -> f32 {
    ((f64::from(v) * 65536.0 + 0.5).floor() / 65536.0).clamp(0.0, 1.0) as f32
}

impl Editor {
    /// Forms of an object with the parameter values they stand for.
    pub(crate) fn cell_keys(&self, n: Node) -> Result<Vec<(Values, Node)>, Error> {
        self.cells(n)?
            .into_iter()
            .map(|c| {
                let mut at = Values::new();
                for (b, i) in &c.at {
                    let key = self.keys_of(*b).get(*i).copied();
                    let key = key.ok_or_else(|| Error(format!("{} has lost a key", self.id(n))))?;
                    at.insert(self.guid(*b, "parameterGuid").to_owned(), key);
                }
                Ok((at, self.form(n, c.form)?))
            })
            .collect()
    }

    /// The forms at some keys. Parameters that are not named can have any key.
    pub(crate) fn forms_at(
        &self,
        n: Node,
        at: &[(String, f32)],
    ) -> Result<Vec<(Values, Node)>, Error> {
        let mut wanted = Vec::new();
        for (id, v) in at {
            let p = self.parameter(id)?;
            wanted.push((self.guid(p, "guid").to_owned(), *v, id, self.is_blend(p)));
        }
        if let [(guid, v, id, true)] = wanted.as_slice() {
            let mut targets = self.blend_targets(n).into_iter();
            let t = targets.find(|t| {
                self.guid(*t, "parameterGuid") == guid
                    && self.number::<f32>(*t, "keyValue") == Ok(*v)
            });
            let t = t.ok_or_else(|| Error(format!("{} has no key at {id}={v}", self.id(n))))?;
            let form = self.form(n, self.need(t, "keyformGuid")?)?;
            return Ok(vec![([(guid.clone(), *v)].into(), form)]);
        }
        if let Some((_, _, id, _)) = wanted.iter().find(|w| w.3) {
            return fail(format!("{id} drives blend shapes; name it alone"));
        }
        for (guid, v, id, _) in &wanted {
            let keys = self
                .binding(n, guid)
                .map(|b| self.keys_of(b))
                .unwrap_or_default();
            if !keys.contains(v) {
                return fail(format!(
                    "{} has no key at {id}={v}; it has {keys:?}",
                    self.id(n)
                ));
            }
        }
        let mut forms = self.cell_keys(n)?;
        forms.retain(|(at, _)| wanted.iter().all(|(g, v, ..)| at.get(g) == Some(v)));
        Ok(forms)
    }

    /// Change the forms at some keys. Returns how many there were.
    pub fn change_forms(
        &mut self,
        id: &str,
        at: &[(String, f32)],
        change: &FormChange,
        movement: Option<&Movement>,
    ) -> Result<usize, Error> {
        let n = self.thing(id)?;
        let forms = self.forms_at(n, at)?;
        let defaults = self.defaults()?;
        let parent = self.parent_deformer(n);
        for (keys, form) in &forms {
            let mut values = defaults.clone();
            values.extend(keys.clone());
            let space = match movement {
                Some(_) => parent.map(|p| self.space(p, &values)).transpose()?,
                None => None,
            };
            self.change_form(n, *form, space.as_ref(), change, movement)?;
        }
        Ok(forms.len())
    }

    /// Change one form. The movement is one on the canvas; `space` is that of
    /// the deformer above at the pose of the form.
    pub(crate) fn change_form(
        &mut self,
        n: Node,
        form: Node,
        space: Option<&Space>,
        change: &FormChange,
        movement: Option<&Movement>,
    ) -> Result<(), Error> {
        self.set_form(n, form, change)?;
        let Some(m) = movement else { return Ok(()) };
        let id = self.id(n);
        let array = self.get(form, "positions");
        let mut points = match array {
            Some(p) => self.floats(p),
            None if self.has(form, "originX") => {
                vec![self.number(form, "originX")?, self.number(form, "originY")?]
            }
            None => return fail(format!("{id} has no place that could move")),
        };
        if array.is_none() && m.scale[0] != m.scale[1] {
            return fail(format!("{id} can only be scaled evenly"));
        }
        if let Some(s) = space {
            s.to_canvas(&mut points);
        }
        let middle = |axis: usize| {
            let v = points.iter().skip(axis).step_by(2);
            let (a, b) = v.fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(*v), b.max(*v)));
            (a + b) * 0.5
        };
        let about = m.about.unwrap_or_else(|| [middle(0), middle(1)]);
        let (sin, cos) = m.turn.to_radians().sin_cos();
        for p in points.chunks_exact_mut(2) {
            let x = (p[0] - about[0]) * m.scale[0];
            let y = (p[1] - about[1]) * m.scale[1];
            p[0] = cos * x - sin * y + about[0] + m.shift[0];
            p[1] = sin * x + cos * y + about[1] + m.shift[1];
        }
        if let Some(s) = space {
            s.from_canvas(&mut points);
        }
        if array.is_some() {
            self.put_points(form, &points);
            return Ok(());
        }
        self.set_f32(form, "originX", points[0]);
        self.set_f32(form, "originY", points[1]);
        let angle: f32 = self.number(form, "angle")?;
        let scale: f32 = self.number(form, "scale")?;
        self.set_f32(form, "angle", (angle + m.turn).clamp(-3600.0, 3600.0));
        self.set_f32(form, "scale", (scale * m.scale[0]).clamp(1e-4, 100.0));
        Ok(())
    }

    fn set_form(&mut self, n: Node, form: Node, c: &FormChange) -> Result<(), Error> {
        let id = self.id(n).to_owned();
        for (field, v, low, high) in [
            ("opacity", c.opacity, 0.0, 1.0),
            ("intensity", c.intensity, 0.0, 1.0),
            ("angle", c.angle, -3600.0, 3600.0),
            ("scale", c.scale, 1e-4, 100.0),
        ] {
            let Some(v) = v else { continue };
            if !self.has(form, field) {
                return fail(format!("{id} has no {field}"));
            }
            if !(low..=high).contains(&v) {
                return fail(format!("{field} lies between {low} and {high}"));
            }
            self.set_f32(form, field, v);
        }
        if let Some(order) = c.order {
            if !self.has(form, "drawOrder") {
                return fail(format!("{id} has no draw order"));
            }
            if !(0..=1000).contains(&order) {
                return fail("a draw order lies between 0 and 1000");
            }
            self.set_i32(form, "drawOrder", order);
        }
        for (field, color) in [("multiplyColor", c.multiply), ("screenColor", c.screen)] {
            let Some(color) = color else { continue };
            let Some(node) = self.get(form, field) else {
                return fail(format!("{id} has no {field}"));
            };
            for (channel, v) in CHANNELS.into_iter().zip(color) {
                self.set_f32(node, channel, step(v));
            }
        }
        if let Some(points) = &c.positions {
            let Some(old) = self.get(form, "positions") else {
                return fail(format!("{id} has no points"));
            };
            let count = self.floats(old).len();
            if points.len() != count {
                return fail(format!(
                    "{id} has {} points, not {}",
                    count / 2,
                    points.len() / 2
                ));
            }
            let points = self.new_floats(points);
            self.o.set_field(form, "positions", points);
        }
        Ok(())
    }
}
