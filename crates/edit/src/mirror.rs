//! Forms made from others: corners of two parameters, the other side of a
//! movement, and objects turned over.

use l2d_eval::space::Space;
use l2d_xml::Node;

use crate::keys::{COLORS, Keys, NUMBERS, SWITCHES};
use crate::pose::Values;
use crate::{Editor, Error, fail};

/// Which corner of two parameters: is it the upper end of each?
pub type Corner = [bool; 2];

pub const CORNERS: [Corner; 4] = [[false, false], [false, true], [true, false], [true, true]];

/// What to turn over, and how.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reflection {
    /// Left and right change places.
    pub horizontal: bool,
    /// Top and bottom change places.
    pub vertical: bool,
    /// Rotation deformers at the top move to the other side too.
    pub places: bool,
    /// Parameters whose keys are reversed.
    pub reverse: Vec<String>,
}

/// Moves objects from one side to the other.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Mirror {
    pub vertical: bool,
    /// Canvas position of the axis; without it the middle of the canvas.
    pub axis: Option<f32>,
}

impl Editor {
    /// Values of all parameters: the defaults, and what is given by id.
    pub(crate) fn pose(&self, at: &[(String, f32)]) -> Result<Values, Error> {
        let mut values = self.defaults()?;
        for (id, v) in at {
            let p = self.parameter(id)?;
            values.insert(self.guid(p, "guid").to_owned(), *v);
        }
        Ok(values)
    }

    /// The form for exactly these values, if there are keys at all of them.
    fn exact_form(&self, n: Node, values: &Values) -> Result<Option<Node>, Error> {
        let same = |at: &Values| at.iter().all(|(g, v)| values.get(g) == Some(v));
        let cells = self.cell_keys(n)?.into_iter();
        Ok(cells.into_iter().find(|(at, _)| same(at)).map(|(_, f)| f))
    }

    /// The form of a blend shape at a key.
    fn blend_form(&self, n: Node, guid: &str, v: f32) -> Result<Option<Node>, Error> {
        let mut targets = self.blend_targets(n).into_iter();
        let target = targets.find(|t| {
            self.guid(*t, "parameterGuid") == guid && self.number::<f32>(*t, "keyValue") == Ok(v)
        });
        let form = |t| self.form(n, self.need(t, "keyformGuid")?);
        target.map(form).transpose()
    }

    /// Give a form the numbers of another one. It stays the same form.
    fn take_values(&mut self, to: Node, from: Node) -> Result<(), Error> {
        for name in NUMBERS {
            if self.has(to, name) {
                let v = self.number(from, name)?;
                self.set_f32(to, name, v);
            }
        }
        if self.has(to, "drawOrder") {
            let v = self.number(from, "drawOrder")?;
            self.set_i32(to, "drawOrder", v);
        }
        for name in COLORS {
            if let (Some(a), Some(b)) = (self.get(to, name), self.get(from, name)) {
                for channel in ["red", "green", "blue", "alpha"] {
                    let v = self.number(b, channel)?;
                    self.set_f32(a, channel, v);
                }
            }
        }
        for name in SWITCHES {
            if self.has(to, name) {
                let v = self.flag(from, name);
                self.set_flag(to, name, v);
            }
        }
        if let Some(p) = self.get(from, "positions") {
            let points = self.floats(p);
            self.put_points(to, &points);
        }
        Ok(())
    }

    /// Bring the numbers of a form back into their ranges.
    fn limit_values(&mut self, form: Node) -> Result<(), Error> {
        for (name, low, high) in [
            ("opacity", 0.0, 1.0),
            ("intensity", 0.0, 1.0),
            ("scale", 1e-4, 100.0),
            ("angle", -3600.0, 3600.0),
        ] {
            if self.has(form, name) {
                let v: f32 = self.number(form, name)?;
                self.set_f32(form, name, v.clamp(low, high));
            }
        }
        if self.has(form, "drawOrder") {
            let v: i32 = self.number(form, "drawOrder")?;
            self.set_i32(form, "drawOrder", v.clamp(0, 1000));
        }
        for name in COLORS {
            let Some(color) = self.get(form, name) else {
                continue;
            };
            for channel in ["red", "green", "blue", "alpha"] {
                let v: f32 = self.number(color, channel)?;
                self.set_f32(color, channel, v.clamp(0.0, 1.0));
            }
        }
        Ok(())
    }

    // --- Corners ---------------------------------------------------------------

    /// Make the forms where two parameters are both at an end from the forms
    /// where only one of them is: what each of them does is added. `at` holds
    /// values for other parameters. Without `objects` all that can be seen and
    /// are not locked. Returns the objects that changed, with the number of
    /// forms.
    pub fn synthesize_corners(
        &mut self,
        parameters: [&str; 2],
        objects: Option<&[String]>,
        corners: &[Corner],
        center: bool,
        at: &[(String, f32)],
    ) -> Result<Vec<(String, usize)>, Error> {
        let nodes = [
            self.parameter(parameters[0])?,
            self.parameter(parameters[1])?,
        ];
        if nodes[0] == nodes[1] {
            return fail("corners need two different parameters");
        }
        let mut guids = Vec::new();
        let mut ends = Vec::new();
        for (p, id) in nodes.into_iter().zip(parameters) {
            if self.is_blend(p) {
                return fail(format!(
                    "{id} drives blend shapes, which add up by themselves"
                ));
            }
            let (min, max) = (self.number(p, "minValue")?, self.number(p, "maxValue")?);
            let base: f32 = match center {
                true => (max + min) * 0.5,
                false => self.number(p, "defaultValue")?,
            };
            guids.push(self.guid(p, "guid").to_owned());
            ends.push(([min, max], base));
        }
        let pose = self.pose(at)?;

        let named = objects.is_some();
        let things = match objects {
            Some(ids) => ids
                .iter()
                .map(|i| self.thing(i))
                .collect::<Result<_, _>>()?,
            None => {
                let mut all = self.things();
                all.retain(|n| {
                    self.has_place(*n) && self.flag(*n, "isVisible") && !self.flag(*n, "isLocked")
                });
                all
            }
        };
        let mut out = Vec::new();
        for n in things {
            let id = self.id(n).to_owned();
            let few = guids.iter().any(|g| {
                let keys = self.binding(n, g).map_or(0, |b| self.keys_of(b).len());
                keys < 3
            });
            if few {
                if named {
                    return fail(format!("{id} needs 3 keys on both parameters"));
                }
                continue;
            }
            let mut count = 0;
            for corner in corners {
                let with = |values: [f32; 2]| {
                    let mut pose = pose.clone();
                    pose.extend(guids.iter().cloned().zip(values));
                    pose
                };
                let end = [0, 1].map(|i| ends[i].0[usize::from(corner[i])]);
                let base = [ends[0].1, ends[1].1];
                let Some(form) = self.exact_form(n, &with(end))? else {
                    continue;
                };
                let mut parts = self.terms(n, &with([end[0], base[1]]))?;
                parts.extend(self.terms(n, &with([base[0], end[1]]))?);
                let less = self.terms(n, &with(base))?;
                parts.extend(less.into_iter().map(|(f, w)| (f, -w)));
                let mixed = self.mix(n, &parts)?;
                self.take_values(form, mixed)?;
                self.limit_values(form)?;
                count += 1;
            }
            if count > 0 {
                out.push((id, count));
            } else if named {
                return fail(format!("{id} has no keys at the ends of both parameters"));
            }
        }
        Ok(out)
    }

    // --- The other side of a movement ------------------------------------------

    /// Make what objects do at the other side of a parameter from what they do
    /// at `from`: a head that turns left also turns right. The other side has
    /// the same distance to the default value; a key is added there if there
    /// is none. Returns the value.
    pub fn mirror_motion(
        &mut self,
        objects: &[String],
        parameter: &str,
        from: f32,
        at: &[(String, f32)],
        how: Mirror,
    ) -> Result<f32, Error> {
        let p = self.parameter(parameter)?;
        let guid = self.guid(p, "guid").to_owned();
        let blend = self.is_blend(p);
        if self.flag(p, "isRepeat") {
            return fail(format!("{parameter} goes around and has no other side"));
        }
        let default: f32 = self.number(p, "defaultValue")?;
        let mut to = default - (from - default);
        if to == from {
            return fail("the default value has no other side");
        }
        let snap: f32 = self.number(p, "snapEpsilon")?;
        let canvas = self.canvas()?;
        let axis = how
            .axis
            .unwrap_or(canvas[usize::from(how.vertical)] as f32 / 2.0);
        let along = usize::from(how.vertical);
        let flip = |xy: &mut [f32]| {
            for v in xy.iter_mut().skip(along).step_by(2) {
                *v = axis + (axis - *v);
            }
        };
        let rest = self.defaults()?;
        let mut pose = self.pose(at)?;
        pose.insert(guid.clone(), from);

        // What is above moves first, because the places of the others follow.
        let mut things: Vec<Node> = objects
            .iter()
            .map(|i| self.thing(i))
            .collect::<Result<_, _>>()?;
        things.sort_by_key(|n| self.deformers_above(*n).len());
        for n in things {
            let id = self.id(n).to_owned();
            let kind = self.tag(n).to_owned();
            if ![
                "CArtMeshSource",
                "CWarpDeformerSource",
                "CRotationDeformerSource",
            ]
            .contains(&kind.as_str())
            {
                return fail(format!("{id} has no movement to mirror"));
            }
            // The keys that are there now; one that is nearly right will do.
            let keys: Vec<f32> = match blend {
                true => {
                    let targets = self.blend_targets(n).into_iter();
                    let own = targets.filter(|t| self.guid(*t, "parameterGuid") == guid);
                    own.map(|t| self.number(t, "keyValue"))
                        .collect::<Result<_, _>>()?
                }
                false => self
                    .binding(n, &guid)
                    .map(|b| self.keys_of(b))
                    .unwrap_or_default(),
            };
            if !keys.contains(&from) {
                return fail(format!(
                    "{id} has no key at {parameter}={from}; it has {keys:?}"
                ));
            }
            if let Some(near) = keys.iter().find(|k| (**k - to).abs() <= snap) {
                to = *near;
            }
            self.add_keys(&id, parameter, &Keys::At(vec![to]))?;
            let mut still = pose.clone();
            still.insert(guid.clone(), default);
            let mut goal = pose.clone();
            goal.insert(guid.clone(), to);

            let missing =
                |v: f32| Error(format!("{id} has no form at {parameter}={v} in this pose"));
            let find = |e: &Self, values: &Values, v: f32| match blend {
                true => e.blend_form(n, &guid, v)?.ok_or_else(|| missing(v)),
                false => e.exact_form(n, values)?.ok_or_else(|| missing(v)),
            };
            let source = find(self, &pose, from)?;
            let target = find(self, &goal, to)?;
            let middle = self
                .exact_form(n, &still)?
                .ok_or_else(|| missing(default))?;

            let parent = self.parent_deformer(n);
            let space = |e: &Self, values: &Values| -> Result<Option<Space>, Error> {
                parent.map(|d| e.space(d, values)).transpose()
            };
            let on_canvas = |e: &Self, form: Node, values: &Values| -> Result<Vec<f32>, Error> {
                let mut points = match e.get(form, "positions") {
                    Some(p) => e.floats(p),
                    None => vec![e.number(form, "originX")?, e.number(form, "originY")?],
                };
                if let Some(s) = space(e, values)? {
                    s.to_canvas(&mut points);
                }
                Ok(points)
            };
            let there = space(self, &goal)?;
            let mut points;
            let mut angle = None;
            if kind == "CArtMeshSource" {
                let moved = self.outline(n, &pose)?;
                let mut partners = self.outline(n, &rest)?;
                flip(&mut partners);
                let list = self.need(n, "indices")?;
                let words = self.o[list].text.split_ascii_whitespace();
                let indices: Vec<usize> = words.filter_map(|w| w.parse().ok()).collect();
                points = follow(&partners, &self.outline(n, &rest)?, &moved, &indices);
                flip(&mut points);
            } else {
                let moved = on_canvas(self, source, &pose)?;
                points = on_canvas(self, middle, &still)?;
                let count = points.len() / 2;
                let partner: Vec<usize> = if kind == "CWarpDeformerSource" {
                    let row = self.number::<usize>(n, "col")? + 1;
                    let rows = self.number::<usize>(n, "row")? + 1;
                    let other = |i: usize| match how.vertical {
                        false => i / row * row + (row - 1 - i % row),
                        true => (rows - 1 - i / row) * row + i % row,
                    };
                    (0..count).map(other).collect()
                } else {
                    (0..count).collect()
                };
                let by: Vec<f32> = points.iter().zip(&moved).map(|(d, s)| d - s).collect();
                for (i, k) in partner.into_iter().enumerate() {
                    let sign = |axis: usize| if axis == along { 1.0 } else { -1.0 };
                    for axis in 0..2 {
                        points[2 * i + axis] += sign(axis) * by[2 * k + axis];
                    }
                }
                if kind == "CRotationDeformerSource" {
                    let turned = |e: &Self, form: Node, values: &Values| -> Result<f32, Error> {
                        let at = [e.number(form, "originX")?, e.number(form, "originY")?];
                        let own: f32 = e.number(form, "angle")?;
                        Ok(own + space(e, values)?.map_or(0.0, |s| s.turn(at)))
                    };
                    let still = turned(self, middle, &still)?;
                    angle = Some(still + (still - turned(self, source, &pose)?));
                }
            }
            if let Some(s) = &there {
                s.from_canvas(&mut points);
            }

            self.take_values(target, source)?;
            if let Some(mut angle) = angle {
                let origin = [points[0], points[1]];
                if let Some(s) = &there {
                    angle -= s.turn(origin);
                }
                self.set_f32(target, "originX", origin[0]);
                self.set_f32(target, "originY", origin[1]);
                self.set_f32(target, "angle", angle.clamp(-3600.0, 3600.0));
            } else {
                self.put_points(target, &points);
            }
        }
        Ok(to)
    }

    // --- Turning over ----------------------------------------------------------

    /// Turn objects over in all their forms, with everything below them. The
    /// axis is the middle of the canvas or of the deformer above. Returns the
    /// ids of all objects whose forms changed.
    pub fn reflect(&mut self, objects: &[String], how: &Reflection) -> Result<Vec<String>, Error> {
        if !how.horizontal && !how.vertical {
            return fail("nothing to turn over: neither horizontal nor vertical");
        }
        let chosen: Vec<Node> = objects
            .iter()
            .map(|i| self.thing(i))
            .collect::<Result<_, _>>()?;
        for (n, id) in chosen.iter().zip(objects) {
            if !self.has_place(*n) {
                return fail(format!("{id} cannot be turned over"));
            }
        }
        for p in &how.reverse {
            self.parameter(p)?;
        }
        let mut below = Vec::new();
        for n in self.things() {
            if self.has_place(n) {
                let above = self.deformers_above(n);
                let inside = above.iter().any(|d| chosen.contains(d));
                if inside || chosen.contains(&n) {
                    below.push((n, inside));
                }
            }
        }
        let mut changed = Vec::new();
        for vertical in [false, true] {
            if !(if vertical {
                how.vertical
            } else {
                how.horizontal
            }) {
                continue;
            }
            for (n, inside) in &below {
                if self.turn_over(*n, *inside, vertical, how.places)? {
                    let id = self.id(*n).to_owned();
                    if !changed.contains(&id) {
                        changed.push(id);
                    }
                }
            }
        }
        for (n, _) in &below {
            // Triangles show their backs now.
            if how.horizontal != how.vertical && self.flag(*n, "culling") {
                self.set_flag(*n, "culling", false);
            }
            let id = self.id(*n).to_owned();
            let keys = self.keys_by_parameter(*n);
            for p in &how.reverse {
                if keys.iter().any(|(k, _)| k == p) {
                    self.reverse_keys(&id, p)?;
                }
            }
        }
        Ok(changed)
    }

    fn turn_over(
        &mut self,
        n: Node,
        inside: bool,
        vertical: bool,
        places: bool,
    ) -> Result<bool, Error> {
        let parent = self.parent_deformer(n);
        let under_warp = parent.is_some_and(|p| self.tag(p) == "CWarpDeformerSource");
        let is_joint = self.tag(n) == "CRotationDeformerSource";
        // Below something that was turned over, a joint has its left and right
        // exchanged, whatever the direction. A lattice takes all along.
        let (axis, along) = match (inside, parent) {
            (false, None) => {
                let canvas = self.canvas()?;
                (
                    canvas[usize::from(vertical)] as f32 * 0.5,
                    usize::from(vertical),
                )
            }
            (false, Some(_)) if under_warp => (0.5, usize::from(vertical)),
            (false, Some(_)) => (0.0, usize::from(vertical)),
            (true, _) => (0.0, 0),
        };
        let moves = match (inside, is_joint) {
            (true, _) => !under_warp,
            (false, true) => places,
            (false, false) => true,
        };
        if !moves && !is_joint {
            return Ok(false);
        }
        for f in self.items(n, "keyforms") {
            if let Some(p) = self.get(f, "positions") {
                let mut points = self.floats(p);
                for v in points.iter_mut().skip(along).step_by(2) {
                    *v = 2.0 * axis - *v;
                }
                self.put_points(f, &points);
                continue;
            }
            if !is_joint {
                return fail(format!("{} cannot be turned over yet", self.id(n)));
            }
            if moves {
                let name = ["originX", "originY"][along];
                let v: f32 = self.number(f, name)?;
                self.set_f32(f, name, 2.0 * axis - v);
            }
            let angle: f32 = self.number(f, "angle")?;
            self.set_f32(f, "angle", 0.0 - angle);
        }
        if is_joint && self.has(n, "baseAngle") {
            let base: f32 = self.number(n, "baseAngle")?;
            let half = if vertical && !inside { 180.0 } else { 0.0 };
            self.set_f32(n, "baseAngle", half - base);
        }
        Ok(true)
    }
}

/// Where points of a mesh go that lie at `at` while the mesh rests: with the
/// triangle they are in, or beyond the edges of the nearest one.
fn follow(at: &[f32], rest: &[f32], moved: &[f32], indices: &[usize]) -> Vec<f32> {
    let point = |p: &[f32], i: usize| [f64::from(p[2 * i]), f64::from(p[2 * i + 1])];
    let mut out = Vec::with_capacity(at.len());
    for q in at.as_chunks::<2>().0 {
        let q = q.map(f64::from);
        let mut best: Option<(f64, &[usize; 3], [f64; 3])> = None;
        for t in indices.as_chunks::<3>().0 {
            let [a, b, c] = t.map(|i| point(rest, i));
            let area = (b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1]);
            if area == 0.0 {
                continue;
            }
            let v = ((q[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (q[1] - a[1])) / area;
            let w = ((b[0] - a[0]) * (q[1] - a[1]) - (q[0] - a[0]) * (b[1] - a[1])) / area;
            let weights = [1.0 - v - w, v, w];
            // One inside of the triangle, more the farther outside.
            let size: f64 = weights.iter().map(|w| w.abs()).sum();
            if best.is_none_or(|(s, ..)| size < s - 1e-9) {
                best = Some((size, t, weights));
            }
        }
        match best {
            Some((_, t, weights)) => {
                for axis in 0..2 {
                    let sum: f64 = t
                        .iter()
                        .zip(weights)
                        .map(|(i, w)| point(moved, *i)[axis] * w)
                        .sum();
                    out.push(sum as f32);
                }
            }
            None => out.extend(q.map(|v| v as f32)),
        }
    }
    out
}
