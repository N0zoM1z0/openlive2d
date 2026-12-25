//! Curves and surfaces for the lattices of warp deformers: another division,
//! and handles that move many points at once. Rules:
//! `docs/reverse-engineering/18-mesh-editing-and-rotation.md`, 2.4 and 2.6.

pub(crate) type P = [f64; 2];

fn mix(terms: &[(f64, P)]) -> P {
    let mut out = [0.0; 2];
    for (k, p) in terms {
        out[0] += k * p[0];
        out[1] += k * p[1];
    }
    out
}

fn bezier(p: [P; 4], t: f64) -> P {
    let u = 1.0 - t;
    mix(&[
        (u * u * u, p[0]),
        (3.0 * u * u * t, p[1]),
        (3.0 * u * t * t, p[2]),
        (t * t * t, p[3]),
    ])
}

/// First handle of the cubic through four points at 0, 1/3, 2/3 and 1.
fn third(p: P, q: P, r: P, s: P) -> P {
    mix(&[(-5.0 / 6.0, p), (3.0, q), (-1.5, r), (1.0 / 3.0, s)])
}

/// A smooth curve through points at even steps, cut into cubics.
pub(crate) struct Spline {
    points: Vec<P>,
    /// Second derivatives at the points.
    bends: Vec<P>,
}

impl Spline {
    pub fn new(points: &[P]) -> Self {
        let m = points.len() - 1;
        let end = |p: &dyn Fn(usize) -> P| match m {
            0 | 1 => [0.0; 2],
            2 => {
                let a = mix(&[(4.0 / 3.0, p(1)), (-1.0 / 3.0, p(2))]);
                let b = mix(&[(4.0 / 3.0, p(1)), (-1.0 / 3.0, p(0))]);
                mix(&[(1.5, p(0)), (-3.0, a), (1.5, b)])
            }
            _ => {
                let a = third(p(0), p(1), p(2), p(3));
                let b = third(p(3), p(2), p(1), p(0));
                mix(&[(2.0 / 3.0, p(0)), (-4.0 / 3.0, a), (2.0 / 3.0, b)])
            }
        };
        let mut bends = vec![[0.0; 2]; m + 1];
        bends[0] = end(&|i| points[i]);
        bends[m] = end(&|i| points[m - i]);
        // bends[i-1] + 4 bends[i] + bends[i+1] = 6 (p[i-1] - 2 p[i] + p[i+1])
        if m > 1 {
            let mut factor = vec![0.0; m];
            let mut value = vec![[0.0; 2]; m];
            let (first, last) = (bends[0], bends[m]);
            for i in 1..m {
                let mut r = mix(&[
                    (6.0, points[i - 1]),
                    (-12.0, points[i]),
                    (6.0, points[i + 1]),
                ]);
                if i == 1 {
                    r = mix(&[(1.0, r), (-1.0, first)]);
                }
                if i == m - 1 {
                    r = mix(&[(1.0, r), (-1.0, last)]);
                }
                let below = if i > 1 { factor[i - 1] } else { 0.0 };
                let before = if i > 1 { value[i - 1] } else { [0.0; 2] };
                let d = 4.0 - below;
                factor[i] = 1.0 / d;
                value[i] = mix(&[(1.0 / d, r), (-1.0 / d, before)]);
            }
            for i in (1..m).rev() {
                let next = if i + 1 < m { bends[i + 1] } else { [0.0; 2] };
                bends[i] = mix(&[(1.0, value[i]), (-factor[i], next)]);
            }
        }
        Spline {
            points: points.to_vec(),
            bends,
        }
    }

    /// `t` runs from 0 to 1 over the whole curve.
    pub fn at(&self, t: f64) -> P {
        let m = self.points.len() - 1;
        if m == 0 {
            return self.points[0];
        }
        let x = t * m as f64;
        let k = (x.max(0.0) as usize).min(m - 1);
        let (p, q) = (self.points[k], self.points[k + 1]);
        let (c, d) = (self.bends[k], self.bends[k + 1]);
        let a = mix(&[
            (2.0 / 3.0, p),
            (1.0 / 3.0, q),
            (-1.0 / 9.0, c),
            (-1.0 / 18.0, d),
        ]);
        let b = mix(&[
            (1.0 / 3.0, p),
            (2.0 / 3.0, q),
            (-1.0 / 18.0, c),
            (-1.0 / 9.0, d),
        ]);
        bezier([p, a, b, q], x - k as f64)
    }
}

/// Points in rows, `cols + 1` in each.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Lattice {
    pub cols: usize,
    pub rows: usize,
    pub points: Vec<P>,
}

impl Lattice {
    pub fn new(cols: usize, rows: usize, flat: &[f32]) -> Option<Self> {
        let all = flat.as_chunks::<2>().0.iter();
        let points: Vec<P> = all.map(|p| p.map(f64::from)).collect();
        (cols > 0 && rows > 0 && points.len() == (cols + 1) * (rows + 1)).then_some(Lattice {
            cols,
            rows,
            points,
        })
    }

    pub fn flat(&self) -> Vec<f32> {
        self.points.iter().flatten().map(|v| *v as f32).collect()
    }

    pub fn point(&self, col: usize, row: usize) -> P {
        self.points[row * (self.cols + 1) + col]
    }

    /// The same shape with another number of points.
    pub fn divided(&self, cols: usize, rows: usize) -> Lattice {
        let columns: Vec<Spline> = (0..=self.cols)
            .map(|i| {
                let column: Vec<P> = (0..=self.rows).map(|j| self.point(i, j)).collect();
                Spline::new(&column)
            })
            .collect();
        let mut points = Vec::new();
        for j in 0..=rows {
            let t = j as f64 / rows as f64;
            let row: Vec<P> = columns.iter().map(|c| c.at(t)).collect();
            let row = Spline::new(&row);
            points.extend((0..=cols).map(|i| row.at(i as f64 / cols as f64)));
        }
        Lattice { cols, rows, points }
    }

    /// A point of the smooth surface, from the lattice points around it.
    pub fn at(&self, s: f64, t: f64) -> P {
        /// First line, number of lines, place among them.
        fn base(x: f64, n: usize) -> (usize, usize, f64) {
            if n < 2 {
                return (0, 2, x);
            }
            let x = x * n as f64;
            let mut k = (x.max(0.0) as usize).min(n - 2);
            let mut f = x - k as f64;
            if k != 0 {
                k -= 1;
                f += 1.0;
            }
            (k, (n + 1 - k).min(4), f)
        }
        fn curve(p: &[P], f: f64) -> P {
            match *p {
                [a, b, c, d] => bezier([a, third(a, b, c, d), third(d, c, b, a), d], f / 3.0),
                [a, b, c] => {
                    // The parabola through three points.
                    let (u, v) = ((f - 1.0) * (f - 2.0) / 2.0, f * (2.0 - f));
                    mix(&[(u, a), (v, b), (f * (f - 1.0) / 2.0, c)])
                }
                [a, b] => mix(&[(1.0 - f, a), (f, b)]),
                _ => [f64::NAN; 2],
            }
        }
        let (c, width, x) = base(s, self.cols);
        let (r, height, y) = base(t, self.rows);
        let across: Vec<P> = (c..c + width)
            .map(|i| {
                let column: Vec<P> = (r..r + height).map(|j| self.point(i, j)).collect();
                curve(&column, y)
            })
            .collect();
        curve(&across, x)
    }
}

/// Sides of a node: north, south, west, east.
pub(crate) const SIDES: [(i32, i32); 4] = [(0, -1), (0, 1), (-1, 0), (1, 0)];

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Knot {
    pub place: P,
    pub handles: [Option<P>; 4],
}

/// A coarse grid of cubic patches over a lattice.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Patches {
    pub cols: usize,
    pub rows: usize,
    pub knots: Vec<Knot>,
}

impl Patches {
    pub fn new(lattice: &Lattice, cols: usize, rows: usize) -> Self {
        let mut knots = Vec::new();
        for j in 0..=rows {
            for i in 0..=cols {
                let (s, t) = (i as f64 / cols as f64, j as f64 / rows as f64);
                let place = lattice.at(s, t);
                let handles = SIDES.map(|(dx, dy)| {
                    let (x, y) = (i as i32 + dx, j as i32 + dy);
                    if x < 0 || y < 0 || x > cols as i32 || y > rows as i32 {
                        return None;
                    }
                    let step = |k: f64| {
                        lattice.at(
                            s + f64::from(dx) * k / cols as f64,
                            t + f64::from(dy) * k / rows as f64,
                        )
                    };
                    let cells = match dx {
                        0 => lattice.rows / rows,
                        _ => lattice.cols / cols,
                    };
                    Some(match cells {
                        2 => mix(&[(4.0 / 3.0, step(0.5)), (-1.0 / 3.0, step(1.0))]),
                        _ => third(place, step(1.0 / 3.0), step(2.0 / 3.0), step(1.0)),
                    })
                });
                knots.push(Knot { place, handles });
            }
        }
        Patches { cols, rows, knots }
    }

    pub fn number(&self, col: usize, row: usize) -> usize {
        row * (self.cols + 1) + col
    }

    fn cell(&self, col: usize, row: usize, s: f64, t: f64) -> P {
        let k = |c, r| &self.knots[self.number(c, r)];
        let (nw, ne) = (k(col, row), k(col + 1, row));
        let (sw, se) = (k(col, row + 1), k(col + 1, row + 1));
        let h = |k: &Knot, side: usize| k.handles[side].unwrap_or(k.place);
        let [n, south, w, e] = [0, 1, 2, 3];
        let away = |k: &Knot, side: usize| mix(&[(1.0, h(k, side)), (-1.0, k.place)]);
        let left = bezier([nw.place, h(nw, south), h(sw, n), sw.place], t);
        let right = bezier([ne.place, h(ne, south), h(se, n), se.place], t);
        let across = bezier(
            [
                left,
                mix(&[(1.0, left), (1.0 - t, away(nw, e)), (t, away(sw, e))]),
                mix(&[(1.0, right), (1.0 - t, away(ne, w)), (t, away(se, w))]),
                right,
            ],
            s,
        );
        let top = bezier([nw.place, h(nw, e), h(ne, w), ne.place], s);
        let bottom = bezier([sw.place, h(sw, e), h(se, w), se.place], s);
        let down = bezier(
            [
                top,
                mix(&[(1.0, top), (1.0 - s, away(nw, south)), (s, away(ne, south))]),
                mix(&[(1.0, bottom), (1.0 - s, away(sw, n)), (s, away(se, n))]),
                bottom,
            ],
            t,
        );
        if t == 0.0 || t == 1.0 {
            return down;
        }
        if s == 0.0 || s == 1.0 {
            return across;
        }
        let (a, b) = ((t * (1.0 - t)).powi(2), (s * (1.0 - s)).powi(2));
        mix(&[(a / (a + b), across), (b / (a + b), down)])
    }

    /// Cell and place in it for a point of a lattice.
    fn start(&self, x: f64, y: f64) -> (usize, usize, f64, f64) {
        let one = |x: f64, n: usize| {
            let x = x * n as f64;
            let k = ((x + 1e-4).max(0.0) as usize).min(n - 1);
            (k, x - k as f64)
        };
        let ((c, s), (r, t)) = (one(x, self.cols), one(y, self.rows));
        (c, r, s, t)
    }

    pub fn at(&self, x: f64, y: f64) -> P {
        let (c, r, s, t) = self.start(x, y);
        self.cell(c, r, s, t)
    }

    /// Where the points of a lattice go when the patches become `new`. What
    /// is finer than the patches stays as a distance from the surface.
    pub fn carry(&self, new: &Patches, lattice: &Lattice) -> Lattice {
        let mut out = lattice.clone();
        for j in 0..=lattice.rows {
            for i in 0..=lattice.cols {
                let p = lattice.point(i, j);
                let x = i as f64 / lattice.cols as f64;
                let y = j as f64 / lattice.rows as f64;
                let (c, r, mut s, mut t) = self.start(x, y);
                let gap = |s: f64, t: f64| mix(&[(1.0, p), (-1.0, self.cell(c, r, s, t))]);
                let size = |v: P| v[0] * v[0] + v[1] * v[1];
                let mut rest = gap(s, t);
                if size(rest) >= 1e-4 {
                    // Newton's way to the nearest place of the surface.
                    for _ in 0..12 {
                        let h = 1e-4;
                        let on = self.cell(c, r, s, t);
                        let ds = mix(&[(1.0 / h, self.cell(c, r, s + h, t)), (-1.0 / h, on)]);
                        let dt = mix(&[(1.0 / h, self.cell(c, r, s, t + h)), (-1.0 / h, on)]);
                        let det = ds[0] * dt[1] - ds[1] * dt[0];
                        if det.abs() < 1e-12 {
                            break;
                        }
                        let u = (rest[0] * dt[1] - rest[1] * dt[0]) / det;
                        let v = (ds[0] * rest[1] - ds[1] * rest[0]) / det;
                        let (s1, t1) = (s + u.clamp(-0.2, 0.2), t + v.clamp(-0.2, 0.2));
                        let next = gap(s1, t1);
                        if size(next) >= size(rest) {
                            break;
                        }
                        (s, t, rest) = (s1, t1, next);
                        if size(rest) < 1e-10 {
                            break;
                        }
                    }
                } else {
                    rest = [0.0; 2];
                }
                let to = new.cell(c, r, s, t);
                let k = j * (lattice.cols + 1) + i;
                out.points[k] = mix(&[(1.0, to), (1.0, rest)]);
            }
        }
        out
    }

    /// Move knots, given by number. `reach` says how far the lines through
    /// them are made smooth: 1 only the handles of the knots themselves, 2 the
    /// segments beside them, more goes farther. The reference puts smooth
    /// handles in place of the old ones; here only the difference that the
    /// move makes is added, so what is bent already stays bent.
    pub fn move_knots(&mut self, moves: &[(usize, P)], reach: usize) {
        let old = self.clone();
        for (k, to) in moves {
            self.knots[*k].place = *to;
        }
        let moved = |k: usize| moves.iter().any(|m| m.0 == k);
        for (k, _) in moves {
            let (col, row) = (k % (self.cols + 1), k / (self.cols + 1));
            let (from, to) = (old.knots[*k].place, self.knots[*k].place);
            for (side, (dx, dy)) in SIDES.into_iter().enumerate() {
                let Some(handle) = old.knots[*k].handles[side] else {
                    continue;
                };
                let (x, y) = ((col as i32 + dx) as usize, (row as i32 + dy) as usize);
                let other = self.number(x, y);
                let back = side ^ 1;
                let v = mix(&[(1.0, old.knots[other].place), (-1.0, from)]);
                let w = mix(&[(1.0, self.knots[other].place), (-1.0, to)]);
                // The same place beside the segment after it has moved.
                let beside = |q: P, low: f64, high: f64| {
                    let d = mix(&[(1.0, q), (-1.0, from)]);
                    let long = v[0] * v[0] + v[1] * v[1];
                    if long == 0.0 {
                        return mix(&[(1.0, to), (1.0, d)]);
                    }
                    let x = ((d[0] * v[0] + d[1] * v[1]) / long).clamp(low, high);
                    let y = (d[1] * v[0] - d[0] * v[1]) / long;
                    let n = [-(v[1] + w[1]) / 2.0, (v[0] + w[0]) / 2.0];
                    mix(&[(1.0, to), (x, w), (y, n)])
                };
                self.knots[*k].handles[side] = Some(match old.knots[*k].handles[back] {
                    Some(_) => mix(&[(1.0, handle), (1.0, to), (-1.0, from)]),
                    None => beside(handle, f64::MIN, 1.0),
                });
                let theirs = &old.knots[other].handles;
                if let (Some(h), None, false) = (theirs[back], theirs[side], moved(other)) {
                    self.knots[other].handles[back] = Some(beside(h, 0.0, f64::MAX));
                }
            }
        }
        let level = reach as f64 / 2.0;
        let rows = (0..=self.rows).map(|j| (false, j));
        let lines = rows.chain((0..=self.cols).map(|i| (true, i)));
        for (down, at) in lines.collect::<Vec<_>>() {
            let count = if down { self.rows } else { self.cols };
            let line: Vec<usize> = (0..=count)
                .map(|i| match down {
                    false => self.number(i, at),
                    true => self.number(at, i),
                })
                .collect();
            let changed: Vec<usize> = (0..=count).filter(|i| moved(line[*i])).collect();
            if count < 2 || changed.is_empty() {
                continue;
            }
            let places =
                |p: &Patches| -> Vec<P> { line.iter().map(|k| p.knots[*k].place).collect() };
            let (before, after) = (smooth(&places(&old)), smooth(&places(self)));
            let (first, second) = if down { (1, 0) } else { (3, 2) };
            for (i, (b, a)) in before.iter().zip(&after).enumerate() {
                let ends = [(0.1, line[i], first, 0), (0.9, line[i + 1], second, 1)];
                for (x, k, side, end) in ends {
                    let near = |m: &usize| (*m as f64 - (i as f64 + x)).abs() < level;
                    if let (Some(h), true) = (old.knots[k].handles[side], changed.iter().any(near))
                    {
                        let h = mix(&[(1.0, h), (1.0, a[end]), (-1.0, b[end])]);
                        self.knots[k].handles[side] = Some(h);
                    }
                }
            }
        }
    }

    /// Move a handle; the one opposite stays in line with it.
    pub fn move_handle(&mut self, col: usize, row: usize, side: usize, to: P, alone: bool) -> bool {
        let k = self.number(col, row);
        let knot = &mut self.knots[k];
        if knot.handles[side].is_none() {
            return false;
        }
        knot.handles[side] = Some(to);
        if let (Some(other), false) = (knot.handles[side ^ 1], alone) {
            let d = mix(&[(1.0, knot.place), (-1.0, to)]);
            let o = mix(&[(1.0, other), (-1.0, knot.place)]);
            let long = d[0].hypot(d[1]);
            if long > 0.0 {
                let k = o[0].hypot(o[1]) / long;
                knot.handles[side ^ 1] = Some(mix(&[(1.0, knot.place), (k, d)]));
            }
        }
        true
    }
}

/// Handles of a smooth line through points, two for each segment.
fn smooth(p: &[P]) -> Vec<[P; 2]> {
    let n = p.len() - 1;
    let minus = |a: P, b: P| [a[0] - b[0], a[1] - b[1]];
    let unit = |v: P| match v[0].hypot(v[1]) {
        0.0 => [0.0; 2],
        l => [v[0] / l, v[1] / l],
    };
    let d: Vec<f64> = p
        .windows(2)
        .map(|w| {
            let v = minus(w[1], w[0]);
            v[0].hypot(v[1]).max(1e-4)
        })
        .collect();
    let start = |v: &[P], k: usize| {
        let t = minus(p[k + 1], p[k]);
        [0, 1].map(|i| (3.0 * t[i] / d[k] - v[k + 1][i]) * 0.5)
    };
    let end = |v: &[P], k: usize| {
        let t = minus(p[k], p[k - 1]);
        [0, 1].map(|i| (3.0 * t[i] / d[k - 1] - v[k - 1][i]) * 0.5)
    };
    let mut v = vec![[0.0; 2]; n + 1];
    for k in 1..n {
        v[k] = unit(minus(
            unit(minus(p[k + 1], p[k])),
            unit(minus(p[k - 1], p[k])),
        ));
    }
    v[0] = start(&v, 0);
    v[n] = end(&v, n);
    for _ in 0..3 {
        let mut new = vec![start(&v, 0)];
        for k in 1..n {
            let (a, b) = (start(&v, k), end(&v, k));
            new.push([0, 1].map(|i| (a[i] * d[k - 1] + b[i] * d[k]) / (d[k - 1] + d[k])));
        }
        v[..n - 1].copy_from_slice(&new[..n - 1]);
        v[n] = end(&v, n);
        v[n - 1] = new[n - 1];
    }
    (0..n)
        .map(|i| {
            [
                [0, 1].map(|k| p[i][k] + v[i][k] * d[i] / 3.0),
                [0, 1].map(|k| p[i + 1][k] - v[i + 1][k] * d[i] / 3.0),
            ]
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid(cols: usize, rows: usize, f: impl Fn(f64, f64) -> P) -> Lattice {
        let place = |i: usize, j: usize| f(i as f64 / cols as f64, j as f64 / rows as f64);
        let points = (0..=rows).flat_map(|j| (0..=cols).map(move |i| (i, j)));
        Lattice {
            cols,
            rows,
            points: points.map(|(i, j)| place(i, j)).collect(),
        }
    }

    fn worst(a: &Lattice, b: &Lattice) -> f64 {
        assert_eq!(a.points.len(), b.points.len());
        let all = a.points.iter().zip(&b.points);
        all.map(|(a, b)| (a[0] - b[0]).hypot(a[1] - b[1]))
            .fold(0.0, f64::max)
    }

    /// A cubic surface is what all of these curves can draw exactly.
    fn cubic(s: f64, t: f64) -> P {
        [
            100.0 * s + 20.0 * t * t - 9.0 * s * s * s,
            80.0 * t - 30.0 * s * t + 12.0 * s * s,
        ]
    }

    #[test]
    fn another_division_keeps_the_shape() {
        for (cols, rows) in [(3, 3), (5, 4), (2, 7), (1, 1)] {
            let old = grid(cols, rows, cubic);
            assert!(worst(&old.divided(cols, rows), &old) < 1e-9);
            let back = old.divided(cols * 3, rows * 2).divided(cols, rows);
            assert!(worst(&back, &old) < 1e-9, "{cols} {rows}");
        }
        assert!(worst(&grid(4, 5, cubic).divided(7, 3), &grid(7, 3, cubic)) < 1e-9);
    }

    #[test]
    fn patches_lie_on_the_surface() {
        let lattice = grid(6, 6, cubic);
        let patches = Patches::new(&lattice, 2, 3);
        for (s, t) in [(0.0, 0.0), (0.21, 0.4), (0.5, 0.77), (1.0, 0.3), (1.0, 1.0)] {
            let (a, b) = (patches.at(s, t), cubic(s, t));
            assert!((a[0] - b[0]).hypot(a[1] - b[1]) < 0.02, "{a:?} {b:?}");
        }
        assert!(worst(&patches.carry(&patches, &lattice), &lattice) < 1e-9);
    }

    #[test]
    fn a_moved_knot_takes_its_neighbourhood_along() {
        let lattice = grid(8, 8, |s, t| [s * 100.0, t * 100.0]);
        let old = Patches::new(&lattice, 4, 4);
        let mut new = old.clone();
        new.move_knots(&[(new.number(1, 1), [30.0, 25.0])], 2);
        let moved = old.carry(&new, &lattice);
        let shift = |c: usize, r: usize| {
            let (a, b) = (lattice.point(c, r), moved.point(c, r));
            (a[0] - b[0]).hypot(a[1] - b[1])
        };
        assert!((shift(2, 2) - 5.0).abs() < 1e-6);
        assert!((1.0..4.5).contains(&shift(3, 2)), "{}", shift(3, 2));
        assert!(shift(8, 8) < 1e-9 && shift(2, 8) < 1e-9);
        // The whole row moved evenly is a plain shift there.
        let mut all = old.clone();
        let shift = |k: &Knot| [k.place[0] + 7.0, k.place[1] - 3.0];
        let moves: Vec<(usize, P)> = old.knots.iter().map(shift).enumerate().collect();
        all.move_knots(&moves, 2);
        let moved = old.carry(&all, &lattice);
        let want = grid(8, 8, |s, t| [s * 100.0 + 7.0, t * 100.0 - 3.0]);
        assert!(worst(&moved, &want) < 1e-6);
    }

    /// Numbers of the reference's own classes.
    #[test]
    fn curves_are_those_of_the_reference() {
        #[rustfmt::skip]
        let old = [
            -4.6, 1.3, 40.5, 6.8, 84.1, -3.8, 8.6, 23.1, 38.5, 34.6, 73.7, 29.8,
            -8.3, 63.0, 44.8, 61.3, 86.8, 56.6, 3.5, 91.7, 41.4, 89.2, 86.1, 98.0,
        ];
        #[rustfmt::skip]
        let want = [
            -4.6, 1.3, 18.13757, 6.0624957, 40.5, 6.8, 62.487457, 3.5125027, 84.1, -3.8,
            10.224799, 10.567183, 22.68745, 19.471504, 37.295998, 23.740786, 54.05056, 23.375074,
            72.95117, 18.374384, 5.746398, 30.569601, 22.454754, 37.052017, 39.671997, 39.9544,
            57.398262, 39.27679, 75.63359, 35.0192, -5.3344016, 54.9784, 20.293371, 56.22547,
            43.74, 55.9376, 65.00566, 54.11472, 84.09041, 50.7568, -10.3168, 77.4648,
            19.05718, 74.41347, 45.612, 72.187195, 69.347855, 70.78591, 90.2648, 70.209595,
            3.5, 91.7, 21.600067, 89.03759, 41.4, 89.2, 62.899963, 92.187454, 86.1, 98.0,
        ];
        let new = Lattice::new(2, 3, &old).unwrap().divided(4, 5).flat();
        assert_eq!(new.len(), want.len());
        for (a, b) in new.iter().zip(want) {
            assert!((a - b).abs() < 2e-3, "{a} {b}");
        }
        #[rustfmt::skip]
        let old = [
            -0.3, 2.0, 14.7, 2.4, 41.8, 5.9, 63.9, -2.6, 78.6, 2.0, 94.3, -0.5,
            -4.0, 20.4, 14.7, 28.2, 35.6, 22.0, 58.7, 29.5, 75.0, 24.4, 100.6, 29.6,
            3.8, 54.4, 17.3, 49.0, 38.3, 54.6, 65.5, 45.8, 76.1, 46.8, 96.8, 49.8,
            1.1, 72.2, 14.0, 74.0, 38.4, 75.8, 65.4, 77.3, 80.2, 76.4, 102.1, 69.6,
            4.8, 103.4, 24.5, 103.6, 38.7, 98.8, 55.2, 101.6, 74.7, 94.8, 96.5, 95.9,
        ];
        let p = Lattice::new(5, 4, &old).unwrap().at(0.37, 0.81);
        assert!((p[0] - 34.45613).hypot(p[1] - 80.584625) < 1e-3, "{p:?}");
    }
}
