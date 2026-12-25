//! Warp deformers: a lattice of control points that bends the unit square.

/// A lattice after its own deformation, in the space of the canvas.
pub struct Warp<'a> {
    pub cols: usize,
    pub rows: usize,
    /// Bilinear cells instead of two triangles per cell.
    pub quad: bool,
    /// (cols + 1) * (rows + 1) points, row by row.
    pub points: &'a [f32],
}

/// Outside the unit square the lattice continues to this border and turns
/// into the affine map of [`Warp::plane`] on the way.
const NEAR: f32 = -2.0;
const FAR: f32 = 3.0;

type P = [f32; 2];

/// The point (u, v) of a cell that is split along the diagonal p10–p01.
fn split(p00: P, p10: P, p01: P, p11: P, u: f32, v: f32) -> P {
    let mix = |a: P, b: P, c: P, s: f32, t: f32| {
        [
            a[0] + (b[0] - a[0]) * s + (c[0] - a[0]) * t,
            a[1] + (b[1] - a[1]) * s + (c[1] - a[1]) * t,
        ]
    };
    if u + v <= 1.0 {
        mix(p00, p10, p01, u, v)
    } else {
        mix(p11, p01, p10, 1.0 - u, 1.0 - v)
    }
}

/// The affine map that fits the four corners: origin and the two axes.
struct Plane {
    origin: P,
    x: P,
    y: P,
}

impl Plane {
    /// The inverse of [`Plane::at`].
    fn place(&self, at: P) -> P {
        let [o, x, y, at] = [self.origin, self.x, self.y, at].map(|p| p.map(f64::from));
        let g = [at[0] - o[0], at[1] - o[1]];
        let area = x[0] * y[1] - x[1] * y[0];
        if area == 0.0 {
            return [0.0, 0.0];
        }
        [
            ((g[0] * y[1] - g[1] * y[0]) / area) as f32,
            ((x[0] * g[1] - x[1] * g[0]) / area) as f32,
        ]
    }

    fn at(&self, u: f32, v: f32) -> P {
        [0, 1].map(|i| self.origin[i] + u * self.x[i] + v * self.y[i])
    }
}

/// Where [`split`] gives this point, if it lies in one of the triangles.
fn unsplit([p00, p10, p01, p11]: [P; 4], at: P) -> Option<P> {
    let solve = |a: P, b: P, c: P| {
        let [a, b, c, at] = [a, b, c, at].map(|p| p.map(f64::from));
        let (e, f) = ([b[0] - a[0], b[1] - a[1]], [c[0] - a[0], c[1] - a[1]]);
        let g = [at[0] - a[0], at[1] - a[1]];
        let area = e[0] * f[1] - e[1] * f[0];
        if area == 0.0 {
            return None;
        }
        let u = (g[0] * f[1] - g[1] * f[0]) / area;
        let v = (e[0] * g[1] - e[1] * g[0]) / area;
        (u >= -EDGE && v >= -EDGE && u + v <= 1.0 + EDGE)
            .then(|| [u.clamp(0.0, 1.0) as f32, v.clamp(0.0, 1.0) as f32])
    };
    solve(p00, p10, p01).or_else(|| solve(p11, p01, p10).map(|[u, v]| [1.0 - u, 1.0 - v]))
}

/// The same for a bilinear cell.
fn unmix([p00, p10, p01, p11]: [P; 4], at: P) -> Option<P> {
    let [a, b, c, d, at] = [p00, p10, p01, p11, at].map(|p| p.map(f64::from));
    // at = a + u e + v f + u v g
    let part = |k: usize| {
        (
            b[k] - a[k],
            c[k] - a[k],
            a[k] - b[k] - c[k] + d[k],
            at[k] - a[k],
        )
    };
    let ((ex, fx, gx, hx), (ey, fy, gy, hy)) = (part(0), part(1));
    let near = |t: f64| (-EDGE..=1.0 + EDGE).contains(&t);
    let with = |v: f64| {
        let (dx, dy) = (ex + gx * v, ey + gy * v);
        let u = if dx.abs() >= dy.abs() {
            (hx - fx * v) / dx
        } else {
            (hy - fy * v) / dy
        };
        (near(u) && near(v)).then(|| [u.clamp(0.0, 1.0) as f32, v.clamp(0.0, 1.0) as f32])
    };
    // Without u: k2 v² + k1 v + k0 = 0.
    let k2 = gx * fy - gy * fx;
    let k1 = ex * fy - ey * fx + hx * gy - hy * gx;
    let k0 = hx * ey - hy * ex;
    let size = k1.abs().max(k0.abs());
    if k2.abs() <= 1e-9 * size {
        return with(-k0 / k1);
    }
    let root = (k1 * k1 - 4.0 * k0 * k2).sqrt();
    if root.is_nan() {
        return None;
    }
    // Both forms of the formula, to not lose digits when k2 is small.
    let q = -0.5 * (k1 + k1.signum() * root);
    let (first, second) = (q / k2, k0 / q);
    with(second).or_else(|| with(first))
}

/// How far beside a cell a point may lie.
const EDGE: f64 = 1e-6;

/// Position on one axis: the cell outside or inside the lattice, its two
/// borders and the place between them.
enum Span {
    /// Between the outer border and the lattice.
    Outside { lo: f32, hi: f32, t: f32 },
    /// In a cell of the lattice.
    Cell { index: usize, t: f32 },
}

fn span(v: f32, cells: usize) -> Span {
    if v <= 0.0 {
        Span::Outside {
            lo: NEAR,
            hi: 0.0,
            t: (v - NEAR) / -NEAR,
        }
    } else if v >= 1.0 {
        Span::Outside {
            lo: 1.0,
            hi: FAR,
            t: (v - 1.0) / (FAR - 1.0),
        }
    } else {
        let s = v * cells as f32;
        let index = (s as usize).min(cells - 1);
        Span::Cell {
            index,
            t: s - index as f32,
        }
    }
}

impl Warp<'_> {
    fn point(&self, col: usize, row: usize) -> P {
        let i = 2 * (col + row * (self.cols + 1));
        [self.points[i], self.points[i + 1]]
    }

    fn plane(&self) -> Plane {
        let (c, r) = (self.cols, self.rows);
        let [a, b, d, e] = [
            self.point(0, 0),
            self.point(c, 0),
            self.point(0, r),
            self.point(c, r),
        ];
        let axis = |i: usize| {
            let (main, anti) = (e[i] - a[i], b[i] - d[i]);
            let (x, y) = ((main + anti) * 0.5, (main - anti) * 0.5);
            let center = 0.25 * (a[i] + b[i] + d[i] + e[i]);
            (center - 0.5 * (x + y), x, y)
        };
        let (px, py) = (axis(0), axis(1));
        Plane {
            origin: [px.0, py.0],
            x: [px.1, py.1],
            y: [px.2, py.2],
        }
    }

    /// Map points from the unit square to the canvas, in place.
    pub fn apply(&self, xy: &mut [f32]) {
        let mut plane = None;
        let (cols, rows) = (self.cols as f32, self.rows as f32);
        for p in xy.chunks_exact_mut(2) {
            let (x, y) = (p[0], p[1]);
            let (sx, sy) = (x * cols, y * rows);
            let out = if sx >= 0.0 && sy >= 0.0 && sx < cols && sy < rows {
                let (c, r) = (sx as usize, sy as usize);
                let (u, v) = (sx - c as f32, sy - r as f32);
                let [a, b, d, e] = [
                    self.point(c, r),
                    self.point(c + 1, r),
                    self.point(c, r + 1),
                    self.point(c + 1, r + 1),
                ];
                if self.quad {
                    [0, 1].map(|i| {
                        a[i] * (1.0 - u) * (1.0 - v)
                            + b[i] * u * (1.0 - v)
                            + d[i] * (1.0 - u) * v
                            + e[i] * u * v
                    })
                } else {
                    split(a, b, d, e, u, v)
                }
            } else {
                let plane = plane.get_or_insert_with(|| self.plane());
                if x > NEAR && x < FAR && y > NEAR && y < FAR {
                    self.border(plane, x, y)
                } else {
                    plane.at(x, y)
                }
            };
            p.copy_from_slice(&out);
        }
    }

    /// Map points from the canvas into the unit square and around it.
    pub fn invert(&self, xy: &mut [f32]) {
        let plane = self.plane();
        let (cols, rows) = (self.cols, self.rows);
        let bounds = |axis: usize| {
            let all = self.points.iter().skip(axis).step_by(2);
            all.fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(*v), b.max(*v)))
        };
        let (left, right) = bounds(0);
        let (top, bottom) = bounds(1);
        // The area around the lattice, as far as it is bent: first the four
        // corners, then above and below each column, then beside each row.
        let mut outside = Vec::new();
        for r in [NEAR, 1.0] {
            for c in [NEAR, 1.0] {
                outside.push((c, r));
            }
        }
        let (wide, high) = (1.0 / cols as f32, 1.0 / rows as f32);
        for c in 0..cols {
            outside.extend([(c as f32 * wide, NEAR), (c as f32 * wide, 1.0)]);
        }
        for r in 0..rows {
            outside.extend([(NEAR, r as f32 * high), (1.0, r as f32 * high)]);
        }
        let inside = move |at: P| -> Option<P> {
            if !(left..right).contains(&at[0]) || !(top..bottom).contains(&at[1]) {
                return None;
            }
            for r in 0..rows {
                for c in 0..cols {
                    let cell = [
                        self.point(c, r),
                        self.point(c + 1, r),
                        self.point(c, r + 1),
                        self.point(c + 1, r + 1),
                    ];
                    let uv = if self.quad {
                        unmix(cell, at)
                    } else {
                        unsplit(cell, at)
                    };
                    if let Some([u, v]) = uv {
                        return Some([(c as f32 + u) / cols as f32, (r as f32 + v) / rows as f32]);
                    }
                }
            }
            None
        };
        for p in xy.chunks_exact_mut(2) {
            let at = [p[0], p[1]];
            let found = inside(at).or_else(|| {
                outside.iter().find_map(|&(u0, v0)| {
                    // A cell outside is as wide as the border or as a column.
                    let size = |from: f32, one: f32| match from {
                        f if f == NEAR => -NEAR,
                        1.0 => FAR - 1.0,
                        _ => one,
                    };
                    let (du, dv) = (size(u0, wide), size(v0, high));
                    // The middle of the cell tells which cell it is.
                    let (u, v) = (u0 + du * 0.5, v0 + dv * 0.5);
                    let [u, v] = unsplit(self.border_cell(&plane, u, v), at)?;
                    Some([u0 + u * du, v0 + v * dv])
                })
            });
            p.copy_from_slice(&found.unwrap_or_else(|| plane.place(at)));
        }
    }

    fn border(&self, plane: &Plane, x: f32, y: f32) -> P {
        let (sx, sy) = (span(x, self.cols), span(y, self.rows));
        let t = |s: &Span| match *s {
            Span::Outside { t, .. } | Span::Cell { t, .. } => t,
        };
        let [a, b, c, d] = self.border_cell(plane, x, y);
        split(a, b, c, d, t(&sx), t(&sy))
    }

    /// The corners of the cell around a place outside of the lattice.
    fn border_cell(&self, plane: &Plane, x: f32, y: f32) -> [P; 4] {
        let (sx, sy) = (span(x, self.cols), span(y, self.rows));
        // A corner of the cell lies on the lattice or on the plane.
        let corner = |right: bool, below: bool| {
            let side = |s: &Span, second: bool, cells: usize| match *s {
                Span::Outside { lo, hi, .. } => {
                    let at = if second { hi } else { lo };
                    let node = if at == 0.0 {
                        Some(0)
                    } else if at == 1.0 {
                        Some(cells)
                    } else {
                        None
                    };
                    (at, node)
                }
                Span::Cell { index, .. } => {
                    let i = index + usize::from(second);
                    (i as f32 / cells as f32, Some(i))
                }
            };
            let (u, col) = side(&sx, right, self.cols);
            let (v, row) = side(&sy, below, self.rows);
            match (col, row) {
                (Some(c), Some(r)) => self.point(c, r),
                _ => plane.at(u, v),
            }
        };
        [
            corner(false, false),
            corner(true, false),
            corner(false, true),
            corner(true, true),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A lattice that does nothing, except that one point is moved.
    fn lattice(dx: f32) -> Vec<f32> {
        let mut p: Vec<f32> = (0..9)
            .flat_map(|i| [(i % 3) as f32 / 2.0, (i / 3) as f32 / 2.0])
            .collect();
        p[2 * 4] += dx;
        p
    }

    fn map(points: &[f32], quad: bool, x: f32, y: f32) -> P {
        let mut p = [x, y];
        Warp {
            cols: 2,
            rows: 2,
            quad,
            points,
        }
        .apply(&mut p);
        p
    }

    #[test]
    fn an_undeformed_lattice_changes_nothing() {
        let l = lattice(0.0);
        for quad in [false, true] {
            for i in -40..80 {
                for j in -40..80 {
                    let (x, y) = (i as f32 / 10.0, j as f32 / 10.0);
                    let p = map(&l, quad, x, y);
                    assert!(
                        (p[0] - x).abs() < 1e-5 && (p[1] - y).abs() < 1e-5,
                        "{x} {y} {p:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn triangles_and_quads_differ_inside_a_cell_only() {
        let l = lattice(0.2);
        assert!((map(&l, false, 0.5, 0.5)[0] - 0.7).abs() < 1e-6);
        assert!((map(&l, true, 0.5, 0.5)[0] - 0.7).abs() < 1e-6);
        // In the middle of the first cell the moved corner counts 0 or 1/4.
        assert!((map(&l, false, 0.25, 0.25)[0] - 0.25).abs() < 1e-6);
        assert!((map(&l, true, 0.25, 0.25)[0] - 0.3).abs() < 1e-6);
    }
}
