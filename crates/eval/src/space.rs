//! The space inside of a deformer, and the ways between it and the canvas.

use crate::Change;
use crate::warp::Warp;

#[derive(Debug, Clone, PartialEq)]
pub enum Shape {
    Warp {
        cols: usize,
        rows: usize,
        /// Bilinear cells instead of two triangles per cell.
        quad: bool,
        /// (cols + 1) * (rows + 1) points on the canvas, row by row.
        points: Vec<f32>,
    },
    Rotation {
        /// In degrees, with those of all parents.
        angle: f32,
        origin: [f32; 2],
        reflect: [bool; 2],
    },
}

/// A deformer after its parents have moved it.
#[derive(Debug, Clone, PartialEq)]
pub struct Space {
    pub shape: Shape,
    /// Product of the scales of all rotation deformers down to here.
    pub scale: f32,
}

impl Space {
    /// Map points from this space to the canvas.
    pub fn to_canvas(&self, xy: &mut [f32]) {
        match &self.shape {
            Shape::Warp {
                cols,
                rows,
                quad,
                points,
            } => Warp {
                cols: *cols,
                rows: *rows,
                quad: *quad,
                points,
            }
            .apply(xy),
            Shape::Rotation {
                angle,
                origin,
                reflect,
            } => {
                let (sin, cos) = angle.to_radians().sin_cos();
                let [sx, sy] = reflect.map(|r| if r { -self.scale } else { self.scale });
                for p in xy.chunks_exact_mut(2) {
                    let (x, y) = (p[0] * sx, p[1] * sy);
                    p[0] = cos * x - sin * y + origin[0];
                    p[1] = sin * x + cos * y + origin[1];
                }
            }
        }
    }

    /// Map points from the canvas into this space. A warp that folds over
    /// itself has several answers; the first cell counts.
    pub fn from_canvas(&self, xy: &mut [f32]) {
        match &self.shape {
            Shape::Warp {
                cols,
                rows,
                quad,
                points,
            } => Warp {
                cols: *cols,
                rows: *rows,
                quad: *quad,
                points,
            }
            .invert(xy),
            Shape::Rotation {
                angle,
                origin,
                reflect,
            } => {
                let (sin, cos) = f64::from(*angle).to_radians().sin_cos();
                let scale = f64::from(self.scale);
                let [sx, sy] = reflect.map(|r| if r { -scale } else { scale });
                for p in xy.chunks_exact_mut(2) {
                    let x = f64::from(p[0]) - f64::from(origin[0]);
                    let y = f64::from(p[1]) - f64::from(origin[1]);
                    p[0] = ((cos * x + sin * y) / sx) as f32;
                    p[1] = ((cos * y - sin * x) / sy) as f32;
                }
            }
        }
    }

    /// Degrees by which this space turns the upward direction at a point.
    /// A short step is tried first in one direction, then in the other, and
    /// made ten times shorter while the deformer does not move it at all.
    pub fn turn(&self, at: [f32; 2]) -> f32 {
        let step = if matches!(self.shape, Shape::Rotation { .. }) {
            -10.0
        } else {
            -0.1
        };
        let mut from = at;
        self.to_canvas(&mut from);
        let mut size = 1.0;
        for _ in 0..10 {
            for sign in [1.0, -1.0] {
                let mut to = [at[0], at[1] + step * size * sign];
                self.to_canvas(&mut to);
                let v = [(to[0] - from[0]) * sign, (to[1] - from[1]) * sign];
                if v != [0.0, 0.0] {
                    // Upwards is (0, -1).
                    return v[0].atan2(-v[1]).to_degrees();
                }
            }
            size *= 0.1;
        }
        0.0
    }

    /// Move the shape; the scale stays.
    pub fn change(&mut self, by: &Change) {
        match &mut self.shape {
            Shape::Warp { points, .. } => crate::shift(points, &by.points),
            Shape::Rotation {
                angle,
                origin,
                reflect,
            } => {
                *angle += by.angle;
                for i in 0..2 {
                    origin[i] += by.origin[i];
                    reflect[i] |= by.reflect[i];
                }
            }
        }
    }

    /// Put this deformer below another one.
    pub fn under(&mut self, parent: &Space) {
        self.scale *= parent.scale;
        match &mut self.shape {
            Shape::Warp { points, .. } => parent.to_canvas(points),
            Shape::Rotation { angle, origin, .. } => {
                *angle += parent.turn(*origin);
                parent.to_canvas(origin);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn round_trip(s: &Space, inside: &[[f32; 2]], tolerance: f32) {
        for p in inside {
            let mut q = *p;
            s.to_canvas(&mut q);
            let canvas = q;
            s.from_canvas(&mut q);
            // Where a warp folds, another place can lead to the same point.
            s.to_canvas(&mut q);
            let d = (q[0] - canvas[0]).abs().max((q[1] - canvas[1]).abs());
            assert!(d < tolerance, "{p:?} {canvas:?} {q:?}");
        }
    }

    #[test]
    fn a_rotation_can_be_undone() {
        let s = Space {
            shape: Shape::Rotation {
                angle: 37.0,
                origin: [100.0, 200.0],
                reflect: [true, false],
            },
            scale: 1.5,
        };
        round_trip(&s, &[[0.0, 0.0], [10.0, -30.0], [-500.0, 80.0]], 1e-3);
    }

    #[test]
    fn a_warp_can_be_undone_inside_and_outside() {
        // A lattice of 3 by 2 cells that is bent but does not fold.
        let bend = |c: usize, r: usize| {
            let (u, v) = (c as f32 / 3.0, r as f32 / 2.0);
            [
                1000.0 + 600.0 * u + 40.0 * (v * 3.0).sin(),
                500.0 + 400.0 * v + 30.0 * (u * 4.0).cos(),
            ]
        };
        let points: Vec<f32> = (0..3)
            .flat_map(|r| (0..4).flat_map(move |c| bend(c, r)))
            .collect();
        let mut places = Vec::new();
        for i in -35..45 {
            for j in -35..45 {
                places.push([i as f32 * 0.1 + 0.013, j as f32 * 0.1 + 0.017]);
            }
        }
        for quad in [false, true] {
            let s = Space {
                shape: Shape::Warp {
                    cols: 3,
                    rows: 2,
                    quad,
                    points: points.clone(),
                },
                scale: 1.0,
            };
            round_trip(&s, &places, 0.05);
            // Inside, also the place itself comes back.
            let mut p = [0.4, 0.7];
            s.to_canvas(&mut p);
            s.from_canvas(&mut p);
            assert!((p[0] - 0.4).abs() < 1e-4 && (p[1] - 0.7).abs() < 1e-4);
        }
    }
}
