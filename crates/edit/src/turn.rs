//! Turning drawn things like solid ones: forms at the keys of two parameters
//! are made from the form in the middle by a rotation in space. Rules:
//! `docs/reverse-engineering/18-mesh-editing-and-rotation.md`, part 3.

use l2d_xml::Node;

use crate::{Editor, Error, Keys, fail};

type Point = [f32; 2];
type P2 = [f64; 2];
type P3 = [f64; 3];

/// How far points are from the middle plane, towards the viewer.
#[derive(Debug, Clone, PartialEq)]
pub enum Depth {
    /// A flat sheet.
    Flat,
    /// One number for each point.
    Each(Vec<f32>),
    /// The front of an ellipsoid: middle and half axes. Outside of it the
    /// depth is 0.
    Ball { centre: Point, axes: [f32; 3] },
    /// What makes the form at these keys out of the one in the middle.
    Drawn(Vec<(String, f32)>),
}

/// The order of the two rotations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Order {
    /// Both at once, about an axis between them.
    #[default]
    Together,
    /// First about the upright axis.
    XFirst,
    YFirst,
}

/// Which forms are made.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Which {
    #[default]
    All,
    /// Those where only the first parameter is away from its middle.
    X,
    Y,
    /// Those where both are.
    Corners,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Turn {
    /// Parameters for looking left and right, and for up and down.
    pub parameters: [Option<String>; 2],
    /// Degrees at the ends of the parameters.
    pub range: Point,
    /// What stays in place; without it the middle of the canvas.
    pub centre: Option<Point>,
    /// The point of the canvas in front of the viewer; without it `centre`.
    pub camera: Option<Point>,
    /// 0 without perspective, 1 for a near viewer.
    pub perspective: f32,
    pub depth: Depth,
    /// Added to every depth, in pixels.
    pub offset: f32,
    pub order: Order,
    pub which: Which,
}

impl Default for Turn {
    fn default() -> Self {
        Turn {
            parameters: [Some("ParamAngleX".into()), Some("ParamAngleY".into())],
            range: [30.0; 2],
            centre: None,
            camera: None,
            perspective: 1.0,
            depth: Depth::Flat,
            offset: 0.0,
            order: Order::Together,
            which: Which::All,
        }
    }
}

/// Eye and rotation centre.
#[derive(Clone, Copy)]
struct Scene {
    camera: P2,
    centre: P2,
    /// Height of the eye over the plane; nothing for parallel lines.
    height: Option<f64>,
    order: Order,
}

/// Height of the eye for a canvas of some width.
fn eye_height(width: f64, perspective: f64) -> Option<f64> {
    let (near, far) = (width * 0.5, width * 100.0);
    (perspective > 0.0).then(|| far / (perspective * (far - near) / near + 1.0))
}

fn about_y([x, y, z]: P3, degrees: f64) -> P3 {
    let (sin, cos) = degrees.to_radians().sin_cos();
    [x * cos + z * sin, y, z * cos - x * sin]
}

fn about_x([x, y, z]: P3, degrees: f64) -> P3 {
    let (sin, cos) = degrees.to_radians().sin_cos();
    [x, y * cos - z * sin, y * sin + z * cos]
}

impl Scene {
    fn unproject(&self, p: P2, z: f64) -> P3 {
        let k = self.height.map_or(1.0, |c| 1.0 - z / c);
        let at = |i: usize| self.camera[i] + k * (p[i] - self.camera[i]);
        [at(0), at(1), z]
    }

    fn project(&self, q: P3) -> P2 {
        let k = self.height.map_or(1.0, |c| c / (c - q[2]));
        [0, 1].map(|i| self.camera[i] + (q[i] - self.camera[i]) * k)
    }

    /// `angles`: to the side and up or down, in degrees.
    fn turn(&self, q: P3, angles: P2) -> P3 {
        let v = [q[0] - self.centre[0], q[1] - self.centre[1], q[2]];
        let r = match self.order {
            Order::XFirst => about_x(about_y(v, angles[0]), angles[1]),
            Order::YFirst => about_y(about_x(v, angles[1]), angles[0]),
            Order::Together => {
                let long = angles[0].hypot(angles[1]);
                if long == 0.0 {
                    return q;
                }
                let n = [angles[1] / long, angles[0] / long];
                let (sin, cos) = long.to_radians().sin_cos();
                let along = (n[0] * v[0] + n[1] * v[1]) * (1.0 - cos);
                [
                    v[0] * cos + n[1] * v[2] * sin + n[0] * along,
                    v[1] * cos - n[0] * v[2] * sin + n[1] * along,
                    v[2] * cos + (n[0] * v[1] - n[1] * v[0]) * sin,
                ]
            }
        };
        [r[0] + self.centre[0], r[1] + self.centre[1], r[2]]
    }

    fn look(&self, p: P2, z: f64, angles: P2) -> P2 {
        self.project(self.turn(self.unproject(p, z), angles))
    }

    /// The depth with which `p` comes nearest to `to`.
    fn depth(&self, p: P2, to: P2, angles: P2, reach: f64) -> f64 {
        if angles == [0.0; 2] {
            return 0.0;
        }
        let far = |z: f64| {
            let q = self.look(p, z, angles);
            (q[0] - to[0]).powi(2) + (q[1] - to[1]).powi(2)
        };
        // The distance has one valley for all depths that make sense.
        let steps = 64;
        let at = |i: i32| reach * f64::from(i) / f64::from(steps);
        let best = (-steps..=steps).min_by(|a, b| far(at(*a)).total_cmp(&far(at(*b))));
        let best = best.unwrap_or(0);
        let (mut a, mut b) = (at(best - 1), at(best + 1));
        for _ in 0..80 {
            let (c, d) = (a + (b - a) / 3.0, b - (b - a) / 3.0);
            if far(c) < far(d) { b = d } else { a = c }
        }
        (a + b) * 0.5
    }
}

/// A parameter with what its keys mean.
struct Axis {
    guid: String,
    default: f32,
    /// Degrees per unit.
    step: f64,
}

impl Editor {
    /// Make the forms of objects at the keys of two parameters by turning the
    /// form in the middle in space. Objects without keys on them get some at
    /// both ends and in the middle. Deformers come before what hangs on them,
    /// whatever the order of the list is. Returns the number of forms.
    pub fn turn(&mut self, ids: &[String], t: &Turn) -> Result<usize, Error> {
        if !(0.0..=1.0).contains(&t.perspective) {
            return fail("the perspective lies between 0 and 1");
        }
        let canvas = self.need(self.model, "canvas")?;
        let width = f64::from(self.number::<f32>(canvas, "pixelWidth")?);
        let height = f64::from(self.number::<f32>(canvas, "pixelHeight")?);
        let wide = |p: Point| p.map(f64::from);
        let centre = t.centre.map_or([width / 2.0, height / 2.0], wide);
        let scene = Scene {
            camera: t.camera.map_or(centre, wide),
            centre,
            height: eye_height(width, f64::from(t.perspective)),
            order: t.order,
        };
        let mut axes: [Option<Axis>; 2] = [None, None];
        for ((axis, id), range) in axes.iter_mut().zip(&t.parameters).zip(t.range) {
            let Some(id) = id else { continue };
            let p = self.parameter(id)?;
            if self.is_blend(p) {
                return fail(format!("{id} drives blend shapes"));
            }
            let ends: (f32, f32) = (self.number(p, "minValue")?, self.number(p, "maxValue")?);
            *axis = Some(Axis {
                guid: self.guid(p, "guid").to_owned(),
                default: self.number(p, "defaultValue")?,
                step: f64::from(range) * 2.0 / f64::from(ends.1 - ends.0),
            });
        }
        if axes.iter().all(Option::is_none) {
            return fail("turning needs a parameter");
        }

        let mut nodes: Vec<(usize, Node)> = Vec::new();
        for id in ids {
            let n = self.thing(id)?;
            if !self.has_place(n) || self.tag(n) == "CArtPathSource" {
                return fail(format!("{id} cannot be turned"));
            }
            nodes.push((self.deformers_above(n).len(), n));
        }
        nodes.sort_by_key(|(depth, _)| *depth);
        nodes.dedup();
        // All look at the canvas before the first one changes.
        let defaults = self.defaults()?;
        let mut plans = Vec::new();
        for (_, n) in &nodes {
            let id = self.id(*n).to_owned();
            for (axis, name) in axes.iter().zip(&t.parameters) {
                if let (Some(a), Some(name)) = (axis, name)
                    && self.binding(*n, &a.guid).is_none()
                {
                    self.add_keys(&id, name, &Keys::Three)?;
                }
            }
            let base = self.outline(*n, &defaults)?;
            let base = base.as_chunks::<2>().0.to_vec();
            let depth = self.depths(*n, &base, t, &scene, &axes)?;
            plans.push((*n, base, depth));
        }

        let mut count = 0;
        for (n, base, depth) in plans {
            let parent = self.parent_deformer(n);
            for (keys, form) in self.cell_keys(n)? {
                // Other parameters stay where they are now.
                let other = |g: &String| !axes.iter().flatten().any(|a| a.guid == *g);
                if keys
                    .iter()
                    .any(|(g, v)| other(g) && defaults.get(g) != Some(v))
                {
                    continue;
                }
                let away = axes.each_ref().map(|a| {
                    let a = a.as_ref()?;
                    let v = keys.get(&a.guid)? - a.default;
                    (v != 0.0).then_some(f64::from(v) * a.step)
                });
                let wanted = match (t.which, away[0].is_some(), away[1].is_some()) {
                    (_, false, false) => false,
                    (Which::All, ..) => true,
                    (Which::X, _, y) => !y,
                    (Which::Y, x, _) => !x,
                    (Which::Corners, x, y) => x && y,
                };
                if !wanted {
                    continue;
                }
                let angles = away.map(|a| a.unwrap_or(0.0));
                let mut points = Vec::new();
                for (p, z) in base.iter().zip(&depth) {
                    points.extend(scene.look(wide(*p), *z, angles).map(|v| v as f32));
                }
                if points.iter().any(|v| !v.is_finite()) {
                    return fail(format!("{} comes too near to the viewer", self.id(n)));
                }
                if let Some(d) = parent {
                    let mut values = defaults.clone();
                    values.extend(keys);
                    self.space(d, &values)?.from_canvas(&mut points);
                }
                if self.has(form, "positions") {
                    self.put_points(form, &points);
                } else {
                    self.set_f32(form, "originX", points[0]);
                    self.set_f32(form, "originY", points[1]);
                }
                count += 1;
            }
        }
        match count {
            0 => fail("no form fits: the objects need keys away from the defaults"),
            n => Ok(n),
        }
    }

    fn depths(
        &self,
        n: Node,
        base: &[Point],
        t: &Turn,
        scene: &Scene,
        axes: &[Option<Axis>; 2],
    ) -> Result<Vec<f64>, Error> {
        let offset = f64::from(t.offset);
        let id = self.id(n);
        Ok(match &t.depth {
            Depth::Flat => vec![offset; base.len()],
            Depth::Each(z) => {
                if z.len() != base.len() {
                    return fail(format!("{id} has {} points, not {}", base.len(), z.len()));
                }
                z.iter().map(|z| f64::from(*z) + offset).collect()
            }
            Depth::Ball { centre, axes } => {
                if axes[0] <= 0.0 || axes[1] <= 0.0 {
                    return fail("a ball needs a width and a height");
                }
                let one = |p: &Point| {
                    let u = f64::from((p[0] - centre[0]) / axes[0]);
                    let v = f64::from((p[1] - centre[1]) / axes[1]);
                    (1.0 - u * u - v * v).max(0.0).sqrt() * f64::from(axes[2]) + offset
                };
                base.iter().map(one).collect()
            }
            Depth::Drawn(at) => {
                let mut values = self.defaults()?;
                for (id, v) in at {
                    values.insert(self.guid(self.parameter(id)?, "guid").to_owned(), *v);
                }
                let angles = axes.each_ref().map(|a| match a {
                    Some(a) => {
                        let v = values.get(&a.guid).copied().unwrap_or(a.default);
                        f64::from(v - a.default) * a.step
                    }
                    None => 0.0,
                });
                if angles == [0.0; 2] {
                    return fail("the drawn form has to be away from the middle");
                }
                let drawn = self.outline(n, &values)?;
                let reach = scene
                    .height
                    .map_or(f64::MAX, |h| h * 0.9)
                    .min(scene.camera[0].abs().max(1000.0) * 4.0);
                let pairs = base.iter().zip(drawn.as_chunks::<2>().0);
                pairs
                    .map(|(p, q)| {
                        let (p, q) = (p.map(f64::from), q.map(f64::from));
                        scene.depth(p, q, angles, reach) + offset
                    })
                    .collect()
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EYE: Scene = Scene {
        camera: [500.0, 400.0],
        centre: [480.0, 450.0],
        height: Some(500.0),
        order: Order::Together,
    };

    fn far(a: P2, b: P2) -> f64 {
        (a[0] - b[0]).hypot(a[1] - b[1])
    }

    #[test]
    fn depth_is_found_again() {
        for order in [Order::Together, Order::XFirst, Order::YFirst] {
            for height in [None, Some(500.0)] {
                let s = Scene {
                    order,
                    height,
                    ..EYE
                };
                for (p, z) in [
                    ([300.0, 500.0], 120.0),
                    ([700.0, 100.0], -60.0),
                    ([480.0, 450.0], 200.0),
                ] {
                    let angles = [20.0, -13.0];
                    let q = s.look(p, z, angles);
                    let found = s.depth(p, q, angles, 450.0);
                    assert!((found - z).abs() < 1e-3, "{order:?} {found} {z}");
                    assert!(far(s.look(p, z, [0.0; 2]), p) < 1e-9);
                }
            }
        }
    }

    #[test]
    fn one_axis_alone_is_the_same_in_every_order() {
        for angles in [[25.0, 0.0], [0.0, -17.0]] {
            let all = [Order::Together, Order::XFirst, Order::YFirst].map(|order| {
                let s = Scene { order, ..EYE };
                s.look([300.0, 520.0], 80.0, angles)
            });
            assert!(far(all[0], all[1]) < 1e-9 && far(all[0], all[2]) < 1e-9);
        }
        // What is in front goes right when the angle grows, what is behind left.
        let x = |z: f64| EYE.look([480.0, 450.0], z, [10.0, 0.0])[0];
        assert!(x(50.0) > 485.0 && x(-50.0) < 475.0);
    }

    /// Numbers of the reference's own classes, on a canvas 1000 pixels wide.
    #[test]
    fn points_turn_like_in_the_reference() {
        type Case = (f64, Order, P2, [P3; 3], [P2; 3]);
        #[rustfmt::skip]
        let cases: [Case; 4] = [
            (1.0, Order::XFirst, [-4.0, -25.8],
             [[394.3, 290.5, -66.7], [590.6, 243.5, 36.7], [521.5, 419.4, -71.4]],
             [[367.7606, 235.65002], [611.0498, 227.77885], [526.48486, 394.34937]]),
            (0.5, Order::YFirst, [28.6, -27.2],
             [[254.4, 454.7, 138.0], [696.1, 274.3, 52.7], [333.9, 576.5, 11.2]],
             [[350.47186, 544.1716], [749.17834, 329.5185], [337.85797, 582.10333]]),
            (0.8, Order::Together, [-7.7, 2.9],
             [[715.1, 373.8, -38.4], [286.6, 270.7, 53.8], [385.1, 689.7, 67.0]],
             [[725.891, 371.1286], [296.05194, 281.70514], [376.94855, 683.9099]]),
            (0.0, Order::Together, [17.7, 11.9],
             [[237.7, 235.8, 54.7], [323.6, 608.2, 24.2], [456.6, 388.5, -11.1]],
             [[256.78143, 222.97122], [341.23315, 596.345], [450.33777, 392.7102]]),
        ];
        for (perspective, order, angles, points, want) in cases {
            let s = Scene {
                camera: [520.0, 480.0],
                centre: [490.0, 530.0],
                height: eye_height(1000.0, perspective),
                order,
            };
            for ([x, y, z], want) in points.into_iter().zip(want) {
                let got = s.look([x, y], z, angles);
                assert!(far(got, want) < 2e-3, "{got:?} {want:?}");
            }
        }
    }
}
