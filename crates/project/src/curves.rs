//! Curved interpolation: between two keys of a parameter more keys are put in,
//! whose points lie on a curve through the forms of the neighbours. The project
//! stores the result, too, but the reference always computes it again.
//!
//! Rules: `docs/reverse-engineering/13-curves.md`.

use crate::Guid;
use crate::model::{BlendKey, Form, Object, Parameter, Shape};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CurveKind {
    /// Arcs of ellipses; keys are angles.
    Ellipse,
    /// A smooth line through all points.
    Smooth,
}

/// How the keys of one parameter are connected.
#[derive(Debug, Clone, PartialEq)]
pub struct Curve {
    pub parameter: Guid,
    pub kind: CurveKind,
    /// Keys to put between two.
    pub count: usize,
    /// Degrees per unit of the parameter.
    pub scale: f32,
}

pub(crate) type Point = [f32; 2];

pub(crate) fn plus(a: Point, b: Point) -> Point {
    [a[0] + b[0], a[1] + b[1]]
}

pub(crate) fn minus(a: Point, b: Point) -> Point {
    [a[0] - b[0], a[1] - b[1]]
}

pub(crate) fn times(a: Point, f: f32) -> Point {
    [a[0] * f, a[1] * f]
}

/// The arc through three points at three angles.
fn arc(at: [f32; 3], points: [Point; 3], x: f32) -> Point {
    let s = |u: f32| (f64::from(u) * (std::f64::consts::PI / 180.0)).sin();
    let [a0, a1, a2] = at;
    let d = s(a0 - a1) + s(a1 - a2) + s(a2 - a0);
    let w0 = (s(a1 - a2) + s(x - a1) + s(a2 - x)) / d;
    let w2 = (s(a0 - a1) + s(x - a0) + s(a1 - x)) / d;
    let w1 = 1.0 - w0 - w2;
    let [p0, p1, p2] = points.map(|p| p.map(f64::from));
    [0, 1].map(|i| (w0 * p0[i] + w1 * p1[i] + w2 * p2[i]) as f32)
}

/// Points between the keys, by segment and place in it.
fn ellipse(angles: &[f32], points: &[Point], i: usize, t: f32) -> Point {
    let last = points.len() - 2;
    let x = angles[i] + (angles[i + 1] - angles[i]) * t;
    let through = |a: usize| {
        let pick = |k: usize| (angles[a + k], points[a + k]);
        let [(a0, p0), (a1, p1), (a2, p2)] = [pick(0), pick(1), pick(2)];
        arc([a0, a1, a2], [p0, p1, p2], x)
    };
    match i {
        0 => through(0),
        i if i == last => through(i - 1),
        i => plus(times(through(i), t), times(through(i - 1), 1.0 - t)),
    }
}

/// Velocities and distances of a smooth line.
pub(crate) struct Line {
    distances: Vec<f32>,
    velocities: Vec<Point>,
}

impl Line {
    pub(crate) fn new(p: &[Point]) -> Self {
        let n = p.len() - 1;
        let length = |v: Point| f64::from(v[0] * v[0] + v[1] * v[1]).sqrt() as f32;
        let mut d: Vec<f32> = p.windows(2).map(|w| length(minus(w[0], w[1]))).collect();
        d.push(0.0);
        let over = |v: Point, f: f32| times(v, 1.0 / f);
        let start = |v: &[Point], k: usize| {
            let chord = match d[k] {
                0.0 => [0.0; 2],
                f => over(times(minus(p[k + 1], p[k]), 3.0), f),
            };
            times(minus(chord, v[k + 1]), 0.5)
        };
        let end = |v: &[Point], k: usize| {
            let chord = match d[k - 1] {
                0.0 => [0.0; 2],
                f => over(times(minus(p[k], p[k - 1]), 3.0), f),
            };
            times(minus(chord, v[k - 1]), 0.5)
        };
        let mut v = vec![[0.0; 2]; n + 1];
        for k in 1..n {
            let sum = minus(minus(p[k + 1], p[k]), minus(p[k - 1], p[k]));
            let size = length(sum);
            if size > 0.0 {
                v[k] = over(sum, size);
            }
        }
        v[0] = start(&v, 0);
        v[n] = end(&v, n);
        for _ in 0..3 {
            let mut new = vec![start(&v, 0)];
            let mut c = [0.0; 2];
            for k in 1..n {
                let s = d[k - 1] + d[k];
                if s > 0.0 {
                    c = over(
                        plus(times(start(&v, k), d[k - 1]), times(end(&v, k), d[k])),
                        s,
                    );
                }
                new.push(c);
            }
            // The end still sees the old value of its neighbour.
            v[..n - 1].copy_from_slice(&new[..n - 1]);
            v[n] = end(&v, n);
            v[n - 1] = new[n - 1];
        }
        Line {
            distances: d,
            velocities: v,
        }
    }

    /// A line that comes back to its first point. `at` wants this point at the
    /// end again.
    pub(crate) fn ring(p: &[Point]) -> Self {
        let n = p.len();
        let length = |v: Point| f64::from(v[0] * v[0] + v[1] * v[1]).sqrt() as f32;
        let (next, before) = (|k: usize| (k + 1) % n, |k: usize| (k + n - 1) % n);
        let d: Vec<f32> = (0..n).map(|k| length(minus(p[k], p[next(k)]))).collect();
        let over = |v: Point, f: f32| times(v, 1.0 / f);
        let start = |v: &[Point], k: usize| {
            let chord = match d[k] {
                0.0 => [0.0; 2],
                f => over(times(minus(p[next(k)], p[k]), 3.0), f),
            };
            times(minus(chord, v[next(k)]), 0.5)
        };
        let end = |v: &[Point], k: usize| {
            let chord = match d[before(k)] {
                0.0 => [0.0; 2],
                f => over(times(minus(p[k], p[before(k)]), 3.0), f),
            };
            times(minus(chord, v[before(k)]), 0.5)
        };
        let mut v: Vec<Point> = (0..n)
            .map(|k| {
                let sum = minus(minus(p[next(k)], p[k]), minus(p[before(k)], p[k]));
                match length(sum) {
                    0.0 => [0.0; 2],
                    size => over(sum, size),
                }
            })
            .collect();
        for _ in 0..3 {
            let (mut first, mut c) = ([0.0; 2], [0.0; 2]);
            for k in 0..n {
                let old = c;
                let s = d[before(k)] + d[k];
                if s > 0.0 {
                    c = over(
                        plus(times(end(&v, k), d[k]), times(start(&v, k), d[before(k)])),
                        s,
                    );
                }
                match k {
                    0 => first = c,
                    1 => {}
                    // The next points see values that are partly new.
                    _ => v[k - 1] = old,
                }
            }
            v[0] = first;
            v[n - 1] = c;
        }
        let (mut distances, mut velocities) = (d, v);
        distances.push(0.0);
        velocities.push(velocities[0]);
        Line {
            distances,
            velocities,
        }
    }

    pub(crate) fn at(&self, p: &[Point], i: usize, t: f32) -> Point {
        let (p0, p1) = (p[i], p[i + 1]);
        let m0 = times(self.velocities[i], self.distances[i]);
        let m1 = times(self.velocities[i + 1], self.distances[i]);
        [0, 1].map(|k| {
            let c3 = 2.0 * p0[k] - 2.0 * p1[k] + m0[k] + m1[k];
            let c2 = -3.0 * p0[k] + 3.0 * p1[k] - 2.0 * m0[k] - m1[k];
            t * t * t * c3 + t * t * c2 + t * m0[k] + p0[k]
        })
    }
}

/// The form between two others, everything linear.
fn between(a: &Form, b: &Form, t: f32, guid: Guid) -> Form {
    let mix = |a: f32, b: f32| a * (1.0 - t) + b * t;
    let color = |a: [f32; 3], b: [f32; 3]| [0, 1, 2].map(|i| mix(a[i], b[i]));
    let order = mix(a.order as f32, b.order as f32);
    let nudge = match order {
        o if o > 0.0 => 0.001,
        o if o < 0.0 => -0.001,
        _ => 0.0,
    };
    Form {
        guid,
        order: (order + nudge) as i32,
        opacity: mix(a.opacity, b.opacity),
        multiply: color(a.multiply, b.multiply),
        screen: color(a.screen, b.screen),
        shape: match (&a.shape, &b.shape) {
            (Shape::Points(a), Shape::Points(b)) => {
                Shape::Points(a.iter().zip(b).map(|(a, b)| mix(*a, *b)).collect())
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
                    angle: angle_b,
                    x: x_b,
                    y: y_b,
                    scale: scale_b,
                    reflect_x: reflect_x_b,
                    reflect_y: reflect_y_b,
                },
            ) => Shape::Rotation {
                angle: mix(*angle, *angle_b),
                x: mix(*x, *x_b),
                y: mix(*y, *y_b),
                scale: mix(*scale, *scale_b),
                reflect_x: *reflect_x || *reflect_x_b,
                reflect_y: *reflect_y || *reflect_y_b,
            },
            (Shape::Glue(a), Shape::Glue(b)) => Shape::Glue(mix(*a, *b)),
            (shape, _) => shape.clone(),
        },
    }
}

/// All points of a form that a curve can move.
fn points(f: &Form) -> Vec<Point> {
    match &f.shape {
        Shape::Points(p) => p.as_chunks::<2>().0.to_vec(),
        Shape::Rotation { x, y, .. } => vec![[*x, *y]],
        _ => Vec::new(),
    }
}

/// The forms of one parameter with those between them.
fn row(keys: &[f32], forms: &[&Form], curve: &Curve, name: &dyn Fn(usize) -> Guid) -> Vec<Form> {
    let angles: Vec<f32> = keys.iter().map(|k| k * curve.scale).collect();
    let all: Vec<Vec<Point>> = forms.iter().map(|f| points(f)).collect();
    let count = all.iter().map(Vec::len).min().unwrap_or(0);
    let lines: Vec<Vec<Point>> = (0..count)
        .map(|q| all.iter().map(|p| p[q]).collect())
        .collect();
    let smooth: Vec<Line> = match curve.kind {
        CurveKind::Smooth => lines.iter().map(|l| Line::new(l)).collect(),
        CurveKind::Ellipse => Vec::new(),
    };
    let mut out = Vec::new();
    for i in 0..forms.len() {
        out.push(forms[i].clone());
        if i + 1 == forms.len() {
            break;
        }
        for j in 1..=curve.count {
            let t = j as f32 / (curve.count as f32 + 1.0);
            let mut form = between(forms[i], forms[i + 1], t, name(out.len()));
            let moved: Vec<Point> = (0..count)
                .map(|q| match curve.kind {
                    CurveKind::Ellipse => ellipse(&angles, &lines[q], i, t),
                    CurveKind::Smooth => smooth[q].at(&lines[q], i, t),
                })
                .collect();
            // Keys that are a full turn apart have no arc; a straight line then.
            if moved.iter().flatten().all(|v| v.is_finite()) {
                match &mut form.shape {
                    Shape::Points(p) => *p = moved.concat(),
                    Shape::Rotation { x, y, .. } => [*x, *y] = moved[0],
                    _ => {}
                }
            }
            out.push(form);
        }
    }
    out
}

fn snap(parameters: &[Parameter], guid: &Guid) -> f32 {
    let p = parameters.iter().find(|p| p.guid == *guid);
    p.map_or(0.001, |p| 0.1f64.powi(p.decimals) as f32)
}

/// Replace the curves of an object by the keys and forms they stand for.
pub(crate) fn bake<K>(o: &mut Object<K>, parameters: &[Parameter]) {
    let curves = std::mem::take(&mut o.curves);
    // The resting form, before the grid changes.
    let base = base(o, parameters);
    let mut stride = 1;
    for b in 0..o.grid.bindings.len() {
        let binding = &o.grid.bindings[b];
        let curve = curves.iter().find(|c| c.parameter == binding.parameter);
        let keys = binding.keys.clone();
        let curve = curve.filter(|c| c.count > 0 && keys.len() >= 3);
        if let Some(curve) = curve
            && let Some(fine) = refine(
                &keys,
                curve.count,
                snap(parameters, &binding.parameter),
                false,
            )
        {
            let block = stride * keys.len();
            let old = o.grid.forms.clone();
            let mut new = vec![None; old.len() / keys.len() * fine.len()];
            for (n, cells) in old.chunks_exact(block).enumerate() {
                for low in 0..stride {
                    let at = |k: usize| o.form(&cells[low + k * stride]);
                    let Some(forms) = (0..keys.len()).map(at).collect::<Option<Vec<_>>>() else {
                        return;
                    };
                    let name = |i: usize| format!("{}/curve/{b}/{n}/{low}/{i}", o.guid).into();
                    let row = row(&keys, &forms, curve, &name);
                    for (i, form) in row.into_iter().enumerate() {
                        let cell = n * stride * fine.len() + low + i * stride;
                        new[cell] = Some(form.guid.clone());
                        if o.form(&form.guid).is_none() {
                            o.forms.push(form);
                        }
                    }
                }
            }
            o.grid.forms = new.into_iter().flatten().collect();
            o.grid.bindings[b].keys = fine;
        }
        stride *= o.grid.bindings[b].keys.len();
    }

    let Some(base) = base else { return };
    for curve in curves.iter().filter(|c| c.count > 0) {
        let mut own: Vec<(f32, Form)> = vec![(0.0, base.clone())];
        for k in o.blends.iter().filter(|k| k.parameter == curve.parameter) {
            let Some(f) = o.form(&k.form) else { return };
            own.push((k.key, f.clone()));
        }
        own.sort_by(|a, b| a.0.total_cmp(&b.0));
        let keys: Vec<f32> = own.iter().map(|(k, _)| *k).collect();
        if keys.len() < 3 {
            continue;
        }
        let Some(fine) = refine(&keys, curve.count, 0.001, true) else {
            continue;
        };
        let forms: Vec<&Form> = own.iter().map(|(_, f)| f).collect();
        let name = |i: usize| format!("{}/curve/{}/{i}", o.guid, curve.parameter).into();
        for (key, form) in fine.into_iter().zip(row(&keys, &forms, curve, &name)) {
            if keys.contains(&key) {
                continue;
            }
            o.blends.push(BlendKey {
                parameter: curve.parameter.clone(),
                key,
                form: form.guid.clone(),
            });
            o.forms.push(form);
        }
    }
}

/// The keys with those between them; nothing when they come too close.
fn refine(keys: &[f32], count: usize, snap: f32, blend: bool) -> Option<Vec<f32>> {
    let mut out = Vec::new();
    for w in keys.windows(2) {
        let [a, b] = [w[0], w[1]];
        out.push(a);
        for j in 1..=count {
            let t = j as f32 / (count as f32 + 1.0);
            out.push(if blend {
                a - (a - b) * t
            } else {
                a + t * (b - a)
            });
        }
    }
    out.extend(keys.last());
    let apart = |w: &[f32]| w[1] - w[0] > snap;
    out.windows(2).all(apart).then_some(out)
}

/// The form at the default values, or the nearest one.
fn base<K>(o: &Object<K>, parameters: &[Parameter]) -> Option<Form> {
    let (mut cell, mut stride) = (0, 1);
    for b in &o.grid.bindings {
        let p = parameters.iter().find(|p| p.guid == b.parameter)?;
        let distance = |k: f32| (k - p.default).abs();
        let mut nearest = 0;
        for (i, k) in b.keys.iter().enumerate() {
            if distance(*k) < distance(b.keys[nearest]) {
                nearest = i;
            }
        }
        cell += nearest * stride;
        stride *= b.keys.len();
    }
    o.form(o.grid.forms.get(cell)?).cloned()
}

#[cfg(test)]
mod tests {
    use super::*;

    const POINTS: [Point; 4] = [[0.0, 0.0], [100.0, 20.0], [120.0, 80.0], [60.0, 130.0]];

    fn near(a: Point, b: Point) {
        let d = (a[0] - b[0]).abs().max((a[1] - b[1]).abs());
        assert!(d < 2e-4, "{a:?} {b:?}");
    }

    /// Numbers from an independent program written from the same notes.
    #[test]
    fn curves_go_through_known_points() {
        let keys = [0.0, 10.0, 30.0, 60.0];
        near(ellipse(&keys, &POINTS, 0, 0.5), [57.300556, 9.089389]);
        near(ellipse(&keys, &POINTS, 1, 0.5), [128.22612, 49.547905]);
        near(ellipse(&keys, &POINTS, 2, 0.5), [103.112976, 111.87102]);
        let line = Line::new(&POINTS);
        near(line.at(&POINTS, 0, 0.5), [54.85735, 0.1577692]);
        near(line.at(&POINTS, 1, 0.5), [117.51463, 48.445347]);
        near(line.at(&POINTS, 2, 0.5), [97.83077, 109.028076]);
    }

    #[test]
    fn points_on_a_circle_stay_on_it() {
        let circle = |a: f32| [a.to_radians().cos() * 50.0, a.to_radians().sin() * 50.0];
        let keys = [-60.0f32, -10.0, 30.0, 70.0];
        let points = keys.map(circle);
        for i in 0..3 {
            let x = keys[i] + (keys[i + 1] - keys[i]) * 0.3;
            near(ellipse(&keys, &points, i, 0.3), circle(x));
        }
    }

    #[test]
    fn keys_that_come_too_close_make_no_curve() {
        assert_eq!(
            refine(&[0.0, 1.0, 2.0], 1, 0.001, false).unwrap(),
            [0.0, 0.5, 1.0, 1.5, 2.0]
        );
        assert_eq!(refine(&[0.0, 0.004, 2.0], 5, 0.001, false), None);
    }
}
