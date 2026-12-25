//! Lines through control points, as deform paths and chains of rotation
//! deformers have them. Rules: `docs/reverse-engineering/17-glue-paths-physics.md`,
//! part 3.2.

use crate::curves::{Line, Point, minus, plus, times};

fn size(v: Point) -> f32 {
    f64::from(v[0] * v[0] + v[1] * v[1]).sqrt() as f32
}

fn unit(v: Point) -> Point {
    match size(v) {
        0.0 => [0.0; 2],
        s => times(v, 1.0 / s),
    }
}

/// A stretch without corners.
struct Piece {
    points: Vec<Point>,
    /// Nothing for a straight line between two points.
    line: Option<Line>,
}

impl Piece {
    fn new(points: Vec<Point>) -> Self {
        let line = (points.len() > 2).then(|| Line::new(&points));
        Piece { points, line }
    }

    fn at(&self, i: usize, t: f32) -> Point {
        match &self.line {
            Some(line) => line.at(&self.points, i, t),
            None => {
                let (a, b) = (self.points[i], self.points[i + 1]);
                plus(a, times(minus(b, a), t))
            }
        }
    }
}

/// A line through all its points. The parameter counts segments: 1.5 is half
/// way between the second and the third point.
pub struct Path {
    pieces: Vec<Piece>,
    /// Piece and place in it for each segment.
    segments: Vec<(usize, usize)>,
}

impl Path {
    /// Nothing for less than two points.
    pub fn new(points: &[Point], corners: &[bool], closed: bool) -> Option<Path> {
        let n = points.len();
        if n < 2 {
            return None;
        }
        let corner = |i: usize| corners.get(i).copied().unwrap_or(false);
        let closed = closed && n > 2;
        let mut path = Path {
            pieces: Vec::new(),
            segments: Vec::new(),
        };
        let first = (0..n).find(|i| corner(*i));
        if closed && first.is_none() {
            let mut ring = points.to_vec();
            ring.push(points[0]);
            path.segments = (0..n).map(|i| (0, i)).collect();
            path.pieces.push(Piece {
                line: Some(Line::ring(points)),
                points: ring,
            });
            return Some(path);
        }
        // Around once from a corner back to it, or from end to end.
        let (start, count) = match (closed, first) {
            (true, Some(c)) => (c, n + 1),
            _ => (0, n),
        };
        let mut piece = vec![points[start]];
        for k in 1..count {
            let i = (start + k) % n;
            path.segments.push((path.pieces.len(), piece.len() - 1));
            piece.push(points[i]);
            if k + 1 == count || corner(i) {
                let done = std::mem::replace(&mut piece, vec![points[i]]);
                path.pieces.push(Piece::new(done));
            }
        }
        path.segments.rotate_right(start);
        Some(path)
    }

    pub fn segments(&self) -> usize {
        self.segments.len()
    }

    pub fn at(&self, t: f32) -> Point {
        let last = self.segments.len() - 1;
        let i = (t.max(0.0).floor() as usize).min(last);
        let (piece, place) = self.segments[i];
        self.pieces[piece].at(place, t.max(0.0).min(last as f32 + 1.0) - i as f32)
    }

    pub fn direction(&self, t: f32) -> Point {
        let step = 0.05;
        match t + step < self.segments.len() as f32 {
            true => unit(minus(self.at(t + step), self.at(t))),
            false => unit(minus(self.at(t), self.at(t - step))),
        }
    }

    /// Parameter of the nearest point and how far it is, in steps of 1/24.
    pub fn nearest(&self, q: Point) -> (f32, f32) {
        let m = self.segments.len() as f32;
        let far = |t: f32| size(minus(self.at(t), q));
        let mut best = (0.0, far(0.0));
        for k in 1..=self.segments.len() * 8 {
            let t = k as f32 / 8.0;
            let d = far(t);
            if d < best.1 {
                best = (t, d);
            }
        }
        let end = m.min(best.0 + 0.125);
        let mut t = (best.0 - 0.125).max(0.0);
        while t < end {
            let d = far(t);
            if d < best.1 {
                best = (t, d);
            }
            t += 1.0 / 24.0;
        }
        best
    }
}

/// A line that is bent, and what follows it.
pub struct Bend {
    from: Path,
    to: Path,
    /// Up to here points turn with the line; half way out they only move.
    near: f32,
    far: f32,
}

impl Bend {
    /// `hardness` lies between 0 and 1.
    pub fn new(from: Path, to: Path, width: f32, hardness: f32) -> Option<Bend> {
        (from.segments() == to.segments()).then_some(Bend {
            from,
            to,
            near: width * hardness,
            far: width,
        })
    }

    pub fn apply(&self, p: Point) -> Point {
        let (t, _) = self.from.nearest(p);
        let (a, u) = (self.from.at(t), self.from.direction(t));
        let (b, v) = (self.to.at(t), self.to.direction(t));
        let d = minus(p, a);
        let along = d[0] * u[0] + d[1] * u[1];
        let across = d[1] * u[0] - d[0] * u[1];
        let turned = [
            b[0] + along * v[0] - across * v[1],
            b[1] + along * v[1] + across * v[0],
        ];
        let moved = plus(b, d);
        let k = match self.far - self.near {
            0.0 if size(d) <= self.far => 0.0,
            0.0 => 1.0,
            w => ((size(d) - self.near) / w).clamp(0.0, 1.0),
        };
        plus(times(turned, 1.0 - k), times(moved, k))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SQUARE: [Point; 4] = [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]];

    #[test]
    fn a_line_goes_through_its_points() {
        for corners in [
            [false; 4],
            [true, false, true, false],
            [false, true, false, false],
        ] {
            for closed in [false, true] {
                let p = Path::new(&SQUARE, &corners, closed).unwrap();
                assert_eq!(p.segments(), if closed { 4 } else { 3 });
                for i in 0..=p.segments() {
                    let far = size(minus(p.at(i as f32), SQUARE[i % 4]));
                    assert!(far < 1e-4, "{corners:?} {closed} {i}: {far}");
                }
            }
        }
    }

    #[test]
    fn a_ring_through_a_square_is_even() {
        let p = Path::new(&SQUARE, &[], true).unwrap();
        for i in 0..4 {
            let d = size(minus(p.at(i as f32 + 0.5), [5.0, 5.0]));
            assert!((d - 7.0).abs() < 0.3, "{d}");
        }
    }

    #[test]
    fn a_bend_carries_points_along() {
        let line = |p: &[Point]| Path::new(p, &[], false).unwrap();
        let from = [[0.0, 0.0], [0.0, 100.0]];
        // A quarter turn about the first point.
        let bend = Bend::new(line(&from), line(&[[0.0, 0.0], [-100.0, 0.0]]), 200.0, 0.5).unwrap();
        for (p, q) in [
            ([10.0, 50.0], [-50.0, 10.0]),
            ([-5.0, 100.0], [-100.0, -5.0]),
        ] {
            assert!(size(minus(bend.apply(p), q)) < 1e-3, "{:?}", bend.apply(p));
        }
        // Far away it is only a shift.
        assert_eq!(bend.apply([300.0, 100.0]), [200.0, 0.0]);
        let still = Bend::new(line(&from), line(&from), 200.0, 0.5).unwrap();
        assert!(size(minus(still.apply([33.0, 44.0]), [33.0, 44.0])) < 1e-4);
    }
}
