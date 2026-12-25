//! Lines drawn with a pen: a curve through points, a band of triangles around
//! it, and its picture laid out straight.
//!
//! The curves are those of the reference
//! (`docs/reverse-engineering/20-line-art.md`, 4); band and picture are ours.

pub type Point = [f32; 2];

fn sub(a: Point, b: Point) -> Point {
    [a[0] - b[0], a[1] - b[1]]
}

fn lerp(a: Point, b: Point, t: f32) -> Point {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
}

fn length(v: Point) -> f32 {
    v[0].hypot(v[1])
}

/// To the right of a direction, with y down: up for a line to the right.
fn side(v: Point) -> Point {
    let l = length(v);
    if l > 0.0 {
        [v[1] / l, -v[0] / l]
    } else {
        [0.0; 2]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Curve {
    /// Bends as little as possible.
    #[default]
    Even,
    /// Bends only near its points.
    Local,
}

/// A place on a line.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sample {
    pub at: Point,
    /// Between which points it lies, and where.
    pub piece: usize,
    pub share: f32,
}

/// Directions at the points of a curve that bends evenly, per length.
fn even_tangents(p: &[Point], lengths: &[f32]) -> Vec<Point> {
    let n = p.len();
    let mut v = vec![[0.0f32; 2]; n];
    for i in 1..n - 1 {
        let (a, b) = (lengths[i - 1], lengths[i]);
        let r = a / (a + b);
        for c in 0..2 {
            v[i][c] = ((2.0 * r - 1.0) / (r * (r - 1.0)) * p[i][c]
                + (r - 1.0) / r * p[i - 1][c]
                + r / (1.0 - r) * p[i + 1][c])
                / (a + b);
        }
    }
    let end = |a: usize, b: usize, l: f32, inner: Point| -> Point {
        std::array::from_fn(|c| (p[b][c] - p[a][c]) * 2.0 / l - inner[c])
    };
    v[0] = end(0, 1, lengths[0], v[1]);
    v[n - 1] = end(n - 2, n - 1, lengths[n - 2], v[n - 2]);
    // Two points at one place.
    for v in &mut v {
        if !v.iter().all(|c| c.is_finite()) {
            *v = [0.0; 2];
        }
    }
    v
}

/// Places on the curve through points, `parts[i]` steps from point `i` to the
/// next one. The straight pieces lie next to points that are corners. A closed
/// line does not come back to its first point.
pub fn sample(
    points: &[Point],
    corners: &[bool],
    closed: bool,
    curve: Curve,
    parts: &[usize],
) -> Vec<Sample> {
    let n = points.len();
    let closed = closed && n > 2;
    let pieces = if closed { n } else { n.saturating_sub(1) };
    if pieces == 0 {
        return Vec::new();
    }
    // Neighbours beyond the ends make a closed curve smooth there.
    let (all, first): (Vec<Point>, usize) = if closed {
        let around = [n - 1].into_iter().chain(0..n).chain([0, 1]);
        (around.map(|i| points[i]).collect(), 1)
    } else {
        (points.to_vec(), 0)
    };
    let chords: Vec<f32> = all.windows(2).map(|w| length(sub(w[1], w[0]))).collect();
    let whole: f32 = chords.iter().sum();
    let lengths: Vec<f32> = chords.iter().map(|c| c / whole.max(1e-9)).collect();
    let tangents = match curve {
        _ if all.len() < 3 => Vec::new(),
        Curve::Even => even_tangents(&all, &lengths),
        Curve::Local => local_tangents(&all, &chords),
    };
    let corner = |i: usize| corners.get(i % n).copied().unwrap_or(false);
    let mut out = Vec::new();
    for i in 0..pieces {
        let k = i + first;
        let (a, b) = (all[k], all[k + 1]);
        let straight = all.len() < 3 || corner(i) || corner(i + 1);
        // Directions at both ends for the length of this piece.
        let ends = if straight {
            [[0.0; 2]; 2]
        } else {
            let long = match curve {
                Curve::Even => lengths[k],
                Curve::Local => chords[k],
            };
            [tangents[k], tangents[k + 1]].map(|v| v.map(|c| c * long))
        };
        let steps = parts.get(i).copied().unwrap_or(1).max(1);
        for j in 0..steps {
            let s = j as f32 / steps as f32;
            out.push(Sample {
                at: match straight {
                    true => lerp(a, b, s),
                    false => hermite(a, b, ends, s),
                },
                piece: i,
                share: s,
            });
        }
    }
    if !closed {
        out.push(Sample {
            at: points[n - 1],
            piece: pieces - 1,
            share: 1.0,
        });
    }
    out
}

fn hermite(a: Point, b: Point, [m0, m1]: [Point; 2], s: f32) -> Point {
    let (s2, s3) = (s * s, s * s * s);
    std::array::from_fn(|c| {
        a[c] * (2.0 * s3 - 3.0 * s2 + 1.0)
            + b[c] * (3.0 * s2 - 2.0 * s3)
            + m0[c] * (s3 - 2.0 * s2 + s)
            + m1[c] * (s3 - s2)
    })
}

/// Directions at the points of a curve that takes the way past each point
/// from its neighbours, for a length of 1.
fn local_tangents(p: &[Point], d: &[f32]) -> Vec<Point> {
    let last = p.len() - 1;
    let halfway = |k: usize, other: Point| -> Point {
        std::array::from_fn(|c| {
            let way = match d[k] > 0.0 {
                true => (p[k + 1][c] - p[k][c]) * 3.0 / d[k],
                false => 0.0,
            };
            (way - other[c]) * 0.5
        })
    };
    let mut v = vec![[0.0f32; 2]; last + 1];
    for k in 1..last {
        let way = sub(p[k + 1], p[k - 1]);
        let l = length(way);
        if l > 0.0 {
            v[k] = way.map(|c| c / l);
        }
    }
    v[0] = halfway(0, v[1]);
    v[last] = halfway(last - 1, v[last - 1]);
    for _ in 0..3 {
        let old = v.clone();
        v[0] = halfway(0, old[1]);
        let mut now = [0.0; 2];
        for k in 1..last {
            let both = d[k - 1] + d[k];
            if both > 0.0 {
                let (a, b) = (halfway(k, old[k + 1]), halfway(k - 1, old[k - 1]));
                now = std::array::from_fn(|c| (a[c] * d[k - 1] + b[c] * d[k]) / both);
            }
            v[k] = now;
        }
        v[last] = halfway(last - 1, old[last - 1]);
    }
    v
}

/// Points beside the samples of a line, `reach[i]` away from sample `i`, first
/// on the one side and then on the other. Bends keep the width of the line, up
/// to a limit at sharp ones.
pub fn beside(line: &[Point], reach: &[f32], closed: bool) -> Vec<[Point; 2]> {
    let n = line.len();
    let way = |a: usize, b: usize| side(sub(line[b], line[a]));
    (0..n)
        .map(|i| {
            let before = (i > 0 || closed).then(|| way((i + n - 1) % n, i));
            let after = (i + 1 < n || closed).then(|| way(i, (i + 1) % n));
            let some = |v: Option<Point>| v.filter(|v| *v != [0.0; 2]);
            let normal = match (some(before), some(after)) {
                (Some(a), Some(b)) => {
                    let sum = [a[0] + b[0], a[1] + b[1]];
                    let l = length(sum);
                    if l < 1e-3 {
                        // A line that turns back.
                        a
                    } else {
                        // Half of the sum is the cosine of half the bend.
                        let wider = (2.0 / l).min(2.0);
                        [sum[0] / l * wider, sum[1] / l * wider]
                    }
                }
                (Some(v), None) | (None, Some(v)) => v,
                (None, None) => [0.0; 2],
            };
            let (p, w) = (line[i], reach[i]);
            [1.0, -1.0].map(|s| [p[0] + normal[0] * w * s, p[1] + normal[1] * w * s])
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const P: [Point; 4] = [[0.0, 0.0], [100.0, 20.0], [120.0, 80.0], [60.0, 130.0]];

    fn close(got: &[Sample], want: &[Point]) {
        assert_eq!(got.len(), want.len());
        for (a, b) in got.iter().zip(want) {
            assert!(length(sub(a.at, *b)) < 2e-3, "{:?} {b:?}", a.at);
        }
    }

    /// Numbers of the reference for the same points.
    #[test]
    fn curves_are_those_of_the_reference() {
        let none = [false; 4];
        let even = [
            [0.0, 0.0],
            [32.840706, -3.881812],
            [60.454277, -1.8424163],
            [82.840706, 6.1181865],
            [100.0, 20.0],
            [108.70027, 32.847168],
            [115.84653, 48.81389],
            [120.06953, 65.373665],
            [120.0, 80.0],
            [113.77507, 94.99629],
            [101.70009, 108.32838],
            [83.77507, 119.99628],
            [60.0, 130.0],
        ];
        close(&sample(&P, &none, false, Curve::Even, &[4; 3]), &even);
        let local = [
            [0.0, 0.0],
            [27.99393, -1.0689439],
            [54.85735, 0.1577692],
            [79.2921, 6.3055973],
            [100.0, 20.0],
            [110.22492, 33.05791],
            [117.51463, 48.445347],
            [121.04703, 64.61011],
            [120.0, 80.0],
            [111.88942, 96.03092],
            [97.83077, 109.028076],
            [79.856735, 120.011185],
            [60.0, 130.0],
        ];
        close(&sample(&P, &none, false, Curve::Local, &[4; 3]), &local);
        let closed = sample(&P, &none, true, Curve::Even, &[4; 4]);
        assert_eq!(closed.len(), 16);
        let some = [
            closed[1], closed[2], closed[3], closed[9], closed[13], closed[15],
        ];
        let want = [
            [18.610594, -3.8068457],
            [47.80529, -1.7757797],
            [78.097336, 6.143176],
            [111.13011, 96.37272],
            [34.96506, 113.34139],
            [-2.9745865, 26.240204],
        ];
        close(&some, &want);
        let corner = [false, true, false, false];
        let mixed = sample(&P, &corner, false, Curve::Even, &[4; 3]);
        close(
            &mixed[..5],
            &[
                [0.0, 0.0],
                [25.0, 5.0],
                [50.0, 10.0],
                [75.0, 15.0],
                [100.0, 20.0],
            ],
        );
        close(&mixed[9..], &even[9..]);
    }

    #[test]
    fn bends_keep_the_width() {
        let line = [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0]];
        let b = beside(&line, &[1.0; 3], false);
        assert_eq!(b[0], [[0.0, -1.0], [0.0, 1.0]]);
        let near = |a: Point, b: Point| length(sub(a, b)) < 1e-5;
        assert!(
            near(b[1][0], [11.0, -1.0]) && near(b[1][1], [9.0, 1.0]),
            "{b:?}"
        );
        assert_eq!(b[2], [[11.0, 10.0], [9.0, 10.0]]);
        let twice = [[0.0, 0.0], [0.0, 0.0], [5.0, 0.0]];
        assert_eq!(beside(&twice, &[1.0; 3], false)[1][0], [0.0, -1.0]);
    }
}
