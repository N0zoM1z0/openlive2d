//! Shapes of forms: taken from another pose or object, put back, bent with
//! handles, and the division of warp deformers. Rules:
//! `docs/reverse-engineering/18-mesh-editing-and-rotation.md`, part 2.

use l2d_eval::space::{Shape, Space};
use l2d_xml::Node;

use crate::lattice::{Lattice, P, Patches};
use crate::pose::{CHANNELS, Values};
use crate::{Editor, Error, fail};

type Point = [f32; 2];

/// What a form takes from another one.
#[derive(Debug, Clone, PartialEq)]
pub struct Paste {
    /// The object to look at; without it the same one.
    pub from: Option<String>,
    /// Its pose. Values do not have to be keys.
    pub pose: Vec<(String, f32)>,
    /// 1 takes the shape as it is, 0.5 goes half way.
    pub weight: f32,
    /// Only these points.
    pub points: Option<Vec<usize>>,
    /// Shape only, or opacity, colors and order, too.
    pub shape_only: bool,
    /// Take the place on the canvas, not the one in the deformer.
    pub on_canvas: bool,
}

/// A knot of the coarse grid over a warp deformer.
#[derive(Debug, Clone, PartialEq)]
pub struct Pull {
    /// Column and row, from 0.
    pub knot: [usize; 2],
    pub to: Point,
    /// `to` is a way, not a place.
    pub relative: bool,
    /// A handle of the knot: 0 up, 1 down, 2 left, 3 right.
    pub handle: Option<usize>,
}

/// Points around a place that move together.
#[derive(Debug, Clone, PartialEq)]
pub struct Brush {
    pub centre: Point,
    pub radius: f32,
    /// Share of the radius that moves fully, 0 to 1.
    pub hardness: f32,
    pub shift: Point,
    /// Factor for the distance to the centre.
    pub scale: f32,
    /// Degrees, clockwise on the screen.
    pub turn: f32,
}

/// A frame around points that gets another shape.
#[derive(Debug, Clone, PartialEq)]
pub struct Distort {
    /// Left, top, width and height; without it the box around the points.
    pub frame: Option<[f32; 4]>,
    /// Columns and rows of cells. One of each makes a perspective.
    pub grid: [usize; 2],
    /// The new places of the corners of the cells, row by row.
    pub to: Vec<Point>,
}

impl Distort {
    pub(crate) fn apply(&self, points: &mut [Point]) -> Result<(), Error> {
        let ([cols, rows], to) = (self.grid, &self.to);
        if cols == 0 || rows == 0 || to.len() != (cols + 1) * (rows + 1) {
            return fail(format!(
                "a grid of {cols} by {rows} cells has {} points, not {}",
                (cols + 1) * (rows + 1),
                to.len()
            ));
        }
        let grid = Lattice::new(cols, rows, to.as_flattened());
        let grid = grid.ok_or_else(|| Error("no grid".into()))?;
        let [x, y, w, h] = self.frame.unwrap_or_else(|| bounds(points));
        if w <= 0.0 || h <= 0.0 {
            return fail("the box around the points is empty");
        }
        let corners = (cols, rows) == (1, 1);
        let perspective = corners.then(|| perspective(&grid.points)).flatten();
        if corners && perspective.is_none() {
            return fail("the four corners do not span anything");
        }
        for p in points {
            let s = f64::from((p[0] - x) / w);
            let t = f64::from((p[1] - y) / h);
            let q = match &perspective {
                Some(m) => {
                    let k = m[6] * s + m[7] * t + 1.0;
                    [
                        (m[0] * s + m[1] * t + m[2]) / k,
                        (m[3] * s + m[4] * t + m[5]) / k,
                    ]
                }
                None => grid.at(s, t),
            };
            *p = q.map(|v| v as f32);
        }
        Ok(())
    }
}

impl Brush {
    pub(crate) fn apply(&self, points: &mut [Point]) -> Result<(), Error> {
        if self.radius.is_nan() || self.radius <= 0.0 || !(0.0..=1.0).contains(&self.hardness) {
            return fail("a brush needs a radius, and a hardness between 0 and 1");
        }
        for p in points {
            let d = [p[0] - self.centre[0], p[1] - self.centre[1]];
            let far = d[0].hypot(d[1]) / self.radius;
            let k = match self.hardness {
                1.0 => f32::from(u8::from(far <= 1.0)),
                h => ((1.0 - far) / (1.0 - h)).clamp(0.0, 1.0),
            };
            // Without a crease at the border and in the middle.
            let k = k * k * (3.0 - 2.0 * k);
            let (sin, cos) = (self.turn * k).to_radians().sin_cos();
            let s = 1.0 + (self.scale - 1.0) * k;
            *p = [
                self.centre[0] + (cos * d[0] - sin * d[1]) * s + self.shift[0] * k,
                self.centre[1] + (sin * d[0] + cos * d[1]) * s + self.shift[1] * k,
            ];
        }
        Ok(())
    }
}

impl Editor {
    /// Change the points of forms on the canvas.
    pub(crate) fn reshape(
        &mut self,
        n: Node,
        at: &[(String, f32)],
        change: &mut dyn FnMut(&mut [Point]) -> Result<(), Error>,
    ) -> Result<usize, Error> {
        let forms = self.forms_at(n, at)?;
        let defaults = self.defaults()?;
        let parent = self.parent_deformer(n);
        for (keys, form) in &forms {
            let mut values = defaults.clone();
            values.extend(keys.clone());
            let space = parent.map(|p| self.space(p, &values)).transpose()?;
            self.bend_form(n, *form, space.as_ref(), change)?;
        }
        Ok(forms.len())
    }

    /// Change the points of one form on the canvas; `space` is that of the
    /// deformer above at its pose.
    pub(crate) fn bend_form(
        &mut self,
        n: Node,
        form: Node,
        space: Option<&Space>,
        change: &mut dyn FnMut(&mut [Point]) -> Result<(), Error>,
    ) -> Result<(), Error> {
        let Some(array) = self.get(form, "positions") else {
            return fail(format!("{} has no points", self.id(n)));
        };
        let mut points = self.floats(array);
        if let Some(s) = space {
            s.to_canvas(&mut points);
        }
        change(points.as_chunks_mut::<2>().0)?;
        if points.iter().any(|v| !v.is_finite()) {
            return fail(format!("{} cannot get this shape", self.id(n)));
        }
        if let Some(s) = space {
            s.from_canvas(&mut points);
        }
        self.put_points(form, &points);
        Ok(())
    }

    pub(crate) fn values_of(&self, pose: &[(String, f32)]) -> Result<Values, Error> {
        let mut values = self.defaults()?;
        for (id, v) in pose {
            let p = self.parameter(id)?;
            values.insert(self.guid(p, "guid").to_owned(), *v);
        }
        Ok(values)
    }

    /// Give forms the look that an object has at some pose.
    pub fn paste_form(
        &mut self,
        id: &str,
        at: &[(String, f32)],
        p: &Paste,
    ) -> Result<usize, Error> {
        let n = self.thing(id)?;
        let from = match &p.from {
            Some(f) => self.thing(f)?,
            None => n,
        };
        if self.tag(from) != self.tag(n) {
            return fail(format!("{id} is of another kind"));
        }
        if !(-10.0..=10.0).contains(&p.weight) {
            return fail("the weight lies between -10 and 10");
        }
        let source = self.values_of(&p.pose)?;
        let mut look = self.posed(from, &source)?;
        if p.on_canvas
            && let Some(d) = self.parent_deformer(from)
        {
            let space = self.space(d, &source)?;
            space.to_canvas(&mut look.positions);
            look.angle += space.turn(look.origin);
            space.to_canvas(&mut look.origin);
        }
        let forms = self.forms_at(n, at)?;
        let defaults = self.defaults()?;
        let parent = self.parent_deformer(n);
        let w = p.weight;
        for (keys, form) in &forms {
            let mut look = look.clone();
            if p.on_canvas
                && let Some(d) = parent
            {
                let mut values = defaults.clone();
                values.extend(keys.clone());
                let space = self.space(d, &values)?;
                space.from_canvas(&mut look.positions);
                space.from_canvas(&mut look.origin);
                look.angle -= space.turn(look.origin);
            }
            let own = self.read_form(*form)?;
            if self.has(*form, "positions") {
                if own.positions.len() != look.positions.len() {
                    return fail(format!(
                        "{id} has {} points and not {}",
                        own.positions.len() / 2,
                        look.positions.len() / 2
                    ));
                }
                let mut points = own.positions.clone();
                let count = points.len() / 2;
                let all: Vec<usize> = match &p.points {
                    Some(v) => v.clone(),
                    None => (0..count).collect(),
                };
                if let Some(i) = all.iter().find(|i| **i >= count) {
                    return fail(format!("{id} has {count} points and no {i}"));
                }
                for k in all.into_iter().flat_map(|i| [2 * i, 2 * i + 1]) {
                    points[k] += (look.positions[k] - own.positions[k]) * w;
                }
                self.put_points(*form, &points);
            } else if self.has(*form, "originX") {
                for (name, a, b) in [
                    ("originX", own.origin[0], look.origin[0]),
                    ("originY", own.origin[1], look.origin[1]),
                    ("angle", own.angle, look.angle),
                    ("scale", own.scale, look.scale),
                ] {
                    self.set_f32(*form, name, a + (b - a) * w);
                }
            }
            if p.shape_only || p.points.is_some() || !self.has(*form, "opacity") {
                continue;
            }
            let k = w.clamp(0.0, 1.0);
            let between = |a: f32, b: f32| (a + (b - a) * k).clamp(0.0, 1.0);
            self.set_f32(*form, "opacity", between(own.opacity, look.opacity));
            for (field, a, b) in [
                ("multiplyColor", own.multiply, look.multiply),
                ("screenColor", own.screen, look.screen),
            ] {
                if let Some(c) = self.get(*form, field) {
                    for (i, channel) in CHANNELS.into_iter().enumerate() {
                        self.set_f32(c, channel, between(a[i], b[i]));
                    }
                }
            }
        }
        Ok(forms.len())
    }

    /// Put forms back to the shape the object had before it was changed: the
    /// record of a deformer, the mesh at rest, or without them the look at
    /// the default values.
    pub fn restore_form(&mut self, id: &str, at: &[(String, f32)]) -> Result<usize, Error> {
        let n = self.thing(id)?;
        let defaults = self.defaults()?;
        let record = self
            .extension(n, "CDeformerOriginalShapeExtension")
            .and_then(|x| self.get(x, "originalShape"));
        match self.tag(n) {
            "CArtMeshSource" => {
                let rest = self.floats(self.need(n, "positions")?);
                self.reshape(n, at, &mut |points| {
                    points.copy_from_slice(rest.as_chunks::<2>().0);
                    Ok(())
                })
            }
            "CWarpDeformerSource" => {
                let size = [self.number(n, "col")?, self.number(n, "row")?];
                let mut shape = None;
                if let Some(r) = record {
                    let points = self.floats(self.need(r, "positions")?);
                    let old = [self.number(r, "col")?, self.number(r, "row")?];
                    shape = Lattice::new(old[0], old[1], &points)
                        .map(|l| {
                            if old == size {
                                l
                            } else {
                                l.divided(size[0], size[1])
                            }
                        })
                        .map(|l| l.flat());
                }
                let shape = match shape {
                    Some(s) => s,
                    None => self.outline(n, &defaults)?,
                };
                self.reshape(n, at, &mut |points| {
                    points.copy_from_slice(shape.as_chunks::<2>().0);
                    Ok(())
                })
            }
            "CRotationDeformerSource" => {
                let look = self.space(n, &defaults)?;
                let (mut origin, mut turn, mut scale) = {
                    let form = self.posed(n, &defaults)?;
                    let base: f32 = self.number(n, "baseAngle").unwrap_or(0.0);
                    let parent = self.parent_deformer(n);
                    let parent = parent.map(|p| self.space(p, &defaults)).transpose()?;
                    let mut origin = form.origin;
                    let mut turn = form.angle + base;
                    if let Some(s) = parent {
                        turn += s.turn(origin);
                        s.to_canvas(&mut origin);
                    }
                    (origin, turn, look.scale)
                };
                if let Some(r) = record {
                    let p = self.floats(self.need(r, "positions")?);
                    if let [x, y] = p[..] {
                        origin = [x, y];
                        turn = self.number(r, "globalAngle")?;
                        scale = self.number(r, "globalScale")?;
                    }
                }
                let base: f32 = self.number(n, "baseAngle").unwrap_or(0.0);
                let parent = self.parent_deformer(n);
                let forms = self.forms_at(n, at)?;
                for (keys, form) in &forms {
                    let mut values = defaults.clone();
                    values.extend(keys.clone());
                    let (mut o, mut a, mut s) = (origin, turn, scale);
                    if let Some(p) = parent {
                        let space = self.space(p, &values)?;
                        if space.scale <= 0.01 {
                            return fail(format!("the deformers above {id} are scaled to nothing"));
                        }
                        space.from_canvas(&mut o);
                        a -= space.turn(o);
                        s /= space.scale;
                    }
                    self.set_f32(*form, "originX", o[0]);
                    self.set_f32(*form, "originY", o[1]);
                    self.set_f32(*form, "angle", a - base);
                    self.set_f32(*form, "scale", s);
                }
                Ok(forms.len())
            }
            _ => fail(format!("{id} has no shape")),
        }
    }

    fn warp(&self, id: &str) -> Result<(Node, [usize; 2]), Error> {
        let n = self.thing(id)?;
        match self.tag(n) {
            "CWarpDeformerSource" => Ok((n, [self.number(n, "col")?, self.number(n, "row")?])),
            _ => fail(format!("{id} is no warp deformer")),
        }
    }

    /// Give a warp deformer other numbers of columns and rows. All forms keep
    /// their shape as well as the new division can follow it.
    pub fn divide_warp(&mut self, id: &str, [cols, rows]: [usize; 2]) -> Result<(), Error> {
        let (n, old) = self.warp(id)?;
        if !(1..=100).contains(&cols) || !(1..=100).contains(&rows) {
            return fail("a warp deformer has 1 to 100 columns and rows");
        }
        for f in self.items(n, "keyforms") {
            let points = self.floats(self.need(f, "positions")?);
            let shape = Lattice::new(old[0], old[1], &points);
            let shape = shape.ok_or_else(|| Error(format!("{id} has a form with other points")))?;
            let points = self.new_floats(&shape.divided(cols, rows).flat());
            self.o.set_field(f, "positions", points);
        }
        self.set_i32(n, "col", cols as i32);
        self.set_i32(n, "row", rows as i32);
        Ok(())
    }

    /// Pull knots of a coarse grid over a warp deformer; the lattice follows
    /// smoothly, and finer details stay.
    pub fn pull_warp(
        &mut self,
        id: &str,
        at: &[(String, f32)],
        [cols, rows]: [usize; 2],
        pulls: &[Pull],
        reach: usize,
    ) -> Result<usize, Error> {
        let (n, size) = self.warp(id)?;
        if !(1..=20).contains(&cols) || !(1..=20).contains(&rows) {
            return fail("the grid has 1 to 20 columns and rows");
        }
        if let Some(p) = pulls.iter().find(|p| p.knot[0] > cols || p.knot[1] > rows) {
            return fail(format!("the grid has no knot {:?}", p.knot));
        }
        self.reshape(n, at, &mut |points| {
            let lattice = Lattice::new(size[0], size[1], points.as_flattened());
            let lattice = lattice.ok_or_else(|| Error(format!("{id} has a broken form")))?;
            let old = Patches::new(&lattice, cols, rows);
            let mut new = old.clone();
            // Places first, then handles, which want to be the last word.
            let mut moves: Vec<(usize, P)> = Vec::new();
            for p in pulls.iter().filter(|p| p.handle.is_none()) {
                let k = old.number(p.knot[0], p.knot[1]);
                moves.retain(|m| m.0 != k);
                moves.push((k, target(p, old.knots[k].place)));
            }
            new.move_knots(&moves, reach);
            for p in pulls {
                let Some(side) = p.handle else { continue };
                let knot = &new.knots[new.number(p.knot[0], p.knot[1])];
                let from = knot.handles.get(side).copied().flatten();
                let Some(from) = from else {
                    return fail(format!("the knot {:?} has no such handle", p.knot));
                };
                new.move_handle(p.knot[0], p.knot[1], side, target(p, from), false);
            }
            let moved = old.carry(&new, &lattice).flat();
            points.copy_from_slice(moved.as_chunks::<2>().0);
            Ok(())
        })
    }

    /// Take everything out of a warp that is finer than a coarse grid.
    pub fn smooth_warp(
        &mut self,
        id: &str,
        at: &[(String, f32)],
        [cols, rows]: [usize; 2],
    ) -> Result<usize, Error> {
        let (n, size) = self.warp(id)?;
        if !(1..=20).contains(&cols) || !(1..=20).contains(&rows) {
            return fail("the grid has 1 to 20 columns and rows");
        }
        self.reshape(n, at, &mut |points| {
            let lattice = Lattice::new(size[0], size[1], points.as_flattened());
            let lattice = lattice.ok_or_else(|| Error(format!("{id} has a broken form")))?;
            let grid = Patches::new(&lattice, cols, rows);
            for (k, p) in points.iter_mut().enumerate() {
                let (i, j) = (k % (size[0] + 1), k / (size[0] + 1));
                let at = grid.at(i as f64 / size[0] as f64, j as f64 / size[1] as f64);
                *p = at.map(|v| v as f32);
            }
            Ok(())
        })
    }

    /// Put a mesh or warp into another frame.
    pub fn distort(&mut self, id: &str, at: &[(String, f32)], d: &Distort) -> Result<usize, Error> {
        let n = self.thing(id)?;
        self.reshape(n, at, &mut |points| d.apply(points))
    }

    /// Move, turn or scale what is near a place, less and less outwards.
    pub fn brush(&mut self, id: &str, at: &[(String, f32)], b: &Brush) -> Result<usize, Error> {
        let n = self.thing(id)?;
        self.reshape(n, at, &mut |points| b.apply(points))
    }

    /// Give a warp more columns and rows at its sides until everything below
    /// it lies inside, in all forms. Returns the new division.
    pub fn cover_with_warp(&mut self, id: &str) -> Result<[usize; 2], Error> {
        let (n, [cols, rows]) = self.warp(id)?;
        let below: Vec<Node> = self
            .things()
            .into_iter()
            .filter(|t| self.has_place(*t) && self.parent_deformer(*t) == Some(n))
            .collect();
        let mut sides = [0.0f32, 0.0, 1.0, 1.0];
        for b in &below {
            for f in self.items(*b, "keyforms") {
                let form = self.read_form(f)?;
                let points = match form.positions.is_empty() {
                    true => form.origin.to_vec(),
                    false => form.positions,
                };
                for p in points.as_chunks::<2>().0 {
                    sides[0] = sides[0].min(p[0]);
                    sides[1] = sides[1].min(p[1]);
                    sides[2] = sides[2].max(p[0]);
                    sides[3] = sides[3].max(p[1]);
                }
            }
        }
        let more = |v: f32, n: usize| (v * n as f32 - 1e-4).ceil().max(0.0) as usize;
        let (left, up) = (more(-sides[0], cols), more(-sides[1], rows));
        let (right, down) = (more(sides[2] - 1.0, cols), more(sides[3] - 1.0, rows));
        if left + right + up + down == 0 {
            return Ok([cols, rows]);
        }
        let new = [cols + left + right, rows + up + down];
        if new.iter().any(|v| *v > 100) {
            return fail(format!("things below {id} are too far outside of it"));
        }
        for f in self.items(n, "keyforms") {
            let points = self.floats(self.need(f, "positions")?);
            let shape = Lattice::new(cols, rows, &points);
            let shape = shape.ok_or_else(|| Error(format!("{id} has a form with other points")))?;
            // Outside the lattice goes on like the deformer moves things there,
            // so nothing changes its place.
            let space = Space {
                shape: Shape::Warp {
                    cols,
                    rows,
                    quad: self.flag(n, "isQuadTransform"),
                    points: shape.flat(),
                },
                scale: 1.0,
            };
            let mut flat = Vec::new();
            for j in 0..=new[1] {
                for i in 0..=new[0] {
                    flat.push((i as f32 - left as f32) / cols as f32);
                    flat.push((j as f32 - up as f32) / rows as f32);
                }
            }
            space.to_canvas(&mut flat);
            for j in 0..=rows {
                for i in 0..=cols {
                    let k = (j + up) * (new[0] + 1) + i + left;
                    let p = shape.point(i, j).map(|v| v as f32);
                    flat[2 * k..2 * k + 2].copy_from_slice(&p);
                }
            }
            self.put_points(f, &flat);
        }
        for b in &below {
            for f in self.items(*b, "keyforms") {
                let place = |p: [f32; 2]| {
                    [
                        (p[0] * cols as f32 + left as f32) / new[0] as f32,
                        (p[1] * rows as f32 + up as f32) / new[1] as f32,
                    ]
                };
                if let Some(array) = self.get(f, "positions") {
                    let points = self.floats(array);
                    let points: Vec<f32> = points
                        .as_chunks::<2>()
                        .0
                        .iter()
                        .flat_map(|p| place(*p))
                        .collect();
                    self.put_points(f, &points);
                } else {
                    let p = place([self.number(f, "originX")?, self.number(f, "originY")?]);
                    self.set_f32(f, "originX", p[0]);
                    self.set_f32(f, "originY", p[1]);
                }
            }
        }
        self.set_i32(n, "col", new[0] as i32);
        self.set_i32(n, "row", new[1] as i32);
        Ok(new)
    }
}

fn target(p: &Pull, from: P) -> P {
    let to = p.to.map(f64::from);
    match p.relative {
        true => [from[0] + to[0], from[1] + to[1]],
        false => to,
    }
}

fn bounds(points: &[Point]) -> [f32; 4] {
    let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    for p in points {
        b = [
            b[0].min(p[0]),
            b[1].min(p[1]),
            b[2].max(p[0]),
            b[3].max(p[1]),
        ];
    }
    [b[0], b[1], b[2] - b[0], b[3] - b[1]]
}

/// The map from the unit square to four corners: top left, top right, bottom
/// left, bottom right.
fn perspective(c: &[P]) -> Option<[f64; 8]> {
    let [p, q, r, s] = <[P; 4]>::try_from(c).ok()?;
    let sum = [0, 1].map(|k| p[k] - q[k] - r[k] + s[k]);
    let (a, b) = ([0, 1].map(|k| q[k] - s[k]), [0, 1].map(|k| r[k] - s[k]));
    let det = a[0] * b[1] - a[1] * b[0];
    if det.abs() < 1e-9 {
        return None;
    }
    let g = (sum[0] * b[1] - sum[1] * b[0]) / det;
    let h = (a[0] * sum[1] - a[1] * sum[0]) / det;
    (1.0 + g > 0.0 && 1.0 + h > 0.0 && 1.0 + g + h > 0.0).then_some([
        q[0] - p[0] + g * q[0],
        r[0] - p[0] + h * r[0],
        p[0],
        q[1] - p[1] + g * q[1],
        r[1] - p[1] + h * r[1],
        p[1],
        g,
        h,
    ])
}
