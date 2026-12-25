//! Meshes for pictures: points around and inside of what can be seen, edges
//! between them, and triangles.
//!
//! The steps are those of the reference, down to the order of points and
//! triangles; see `docs/reverse-engineering/14-meshes-and-atlases.md`.

mod edges;
mod picture;
mod points;
pub mod stroke;
mod thin;
mod triangles;

pub use triangles::{outlines, triangles};

/// Distances are canvas pixels for pictures up to 512 pixels long. Larger ones
/// get larger distances, because the work is done on a small copy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Settings {
    /// Between points on the border.
    pub outer: i32,
    /// Between points inside.
    pub inner: i32,
    /// Of the border around the picture.
    pub margin: i32,
    /// Of the first points inside.
    pub inner_margin: i32,
    /// What the border keeps where it has to cut a corner.
    pub min_margin: i32,
    /// On the border of a round part.
    pub min_points: i32,
    /// Alpha up to this counts as empty.
    pub threshold: i32,
}

impl Settings {
    pub const STANDARD: Settings = Settings {
        outer: 50,
        inner: 50,
        margin: 14,
        inner_margin: 14,
        min_margin: 5,
        min_points: 10,
        threshold: 0,
    };
    /// For things that hardly bend.
    pub const COARSE: Settings = Settings {
        outer: 80,
        inner: 80,
        min_points: 15,
        ..Settings::STANDARD
    };
    /// For things that bend a lot, such as mouths and eyelids.
    pub const FINE: Settings = Settings {
        outer: 25,
        inner: 25,
        margin: 3,
        inner_margin: 2,
        min_margin: 2,
        min_points: 5,
        threshold: 0,
    };
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Mesh {
    /// In pixels of the picture.
    pub points: Vec<[f64; 2]>,
    /// The smaller number first, each pair once.
    pub edges: Vec<[usize; 2]>,
}

/// One connected part of the picture on the small copy.
#[derive(Debug, Default)]
struct Part {
    points: Vec<[f64; 2]>,
    /// The first ones are the outer ring, the next ones up to `inner` the
    /// inner ring.
    outer: usize,
    inner: usize,
    /// Thin parts know their edges already.
    edges: Option<Vec<[usize; 2]>>,
}

/// A mesh for the alpha of a picture, row by row. Nothing when nothing can be
/// seen.
pub fn generate(alpha: &[u8], width: usize, height: usize, s: &Settings) -> Option<Mesh> {
    if width == 0 || height == 0 || alpha.len() < width * height {
        return None;
    }
    let small = picture::Small::new(alpha, width, height, 2 * s.margin.max(0));
    let parts = points::Maker::new(&small, s).parts();
    let mut mesh = Mesh::default();
    for mut part in parts {
        let edges = match part.edges.take() {
            Some(e) => e,
            None => edges::connect(&mut part),
        };
        let first = mesh.points.len();
        let back = |v: f64| (v - small.pad as f64) / small.scale;
        mesh.points.extend(part.points.iter().map(|p| p.map(back)));
        for [a, b] in edges {
            let e = [a.min(b) + first, a.max(b) + first];
            if a != b && !mesh.edges.contains(&e) {
                mesh.edges.push(e);
            }
        }
    }
    (!mesh.points.is_empty()).then_some(mesh)
}

fn distance(a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// Rounds halves up.
fn round(v: f64) -> i32 {
    (v + 0.5).floor() as i32
}

/// Whether two lines cross inside of both.
fn cross(p: [f64; 2], q: [f64; 2], r: [f64; 2], s: [f64; 2]) -> bool {
    let side = |a: [f64; 2], b: [f64; 2], c: [f64; 2]| {
        (a[0] - b[0]) * (c[1] - a[1]) - (a[1] - b[1]) * (c[0] - a[0])
    };
    side(p, q, r) * side(p, q, s) < 0.0 && side(r, s, p) * side(r, s, q) < 0.0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(width: usize, height: usize, solid: impl Fn(f64, f64) -> bool) -> Vec<u8> {
        let one = |i: usize| solid((i % width) as f64 + 0.5, (i / width) as f64 + 0.5);
        (0..width * height)
            .map(|i| if one(i) { 255 } else { 0 })
            .collect()
    }

    /// Every solid pixel lies in a triangle, and the triangles do not overlap.
    fn covers(alpha: &[u8], width: usize, mesh: &Mesh) {
        let points: Vec<[f32; 2]> = mesh.points.iter().map(|p| p.map(|v| v as f32)).collect();
        let all = triangles(&points, &mesh.edges);
        assert!(!all.is_empty());
        for (i, _) in alpha.iter().enumerate().filter(|(_, a)| **a > 0) {
            let p = [(i % width) as f32 + 0.5, (i / width) as f32 + 0.5];
            let inside = |t: &&[usize; 3]| {
                let [a, b, c] = t.map(|k| points[k]);
                let side = |a: [f32; 2], b: [f32; 2]| {
                    (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])
                };
                side(a, b) > 0.0 && side(b, c) > 0.0 && side(c, a) > 0.0
            };
            let edge = |t: &&[usize; 3]| {
                let [a, b, c] = t.map(|k| points[k]);
                let side = |a: [f32; 2], b: [f32; 2]| {
                    (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])
                };
                [side(a, b), side(b, c), side(c, a)]
                    .iter()
                    .all(|v| *v > -1e-2)
            };
            assert!(all.iter().filter(inside).count() <= 1, "{p:?}");
            assert!(all.iter().any(|t| edge(&t)), "{p:?} is not covered");
        }
    }

    #[test]
    fn shapes_are_covered() {
        let round = |x: f64, y: f64| (x - 100.0).hypot(y - 80.0) < 70.0;
        let ring = |x: f64, y: f64| (25.0..70.0).contains(&(x - 100.0).hypot(y - 80.0));
        let two = |x: f64, y: f64| {
            (x - 45.0).hypot(y - 60.0) < 30.0
                || (120.0..180.0).contains(&x) && (90.0..150.0).contains(&y)
        };
        let line = |x: f64, y: f64| {
            (y - 60.0 - (x * 0.04).sin() * 20.0).abs() < 2.5 && (20.0..180.0).contains(&x)
        };
        let shapes: [&dyn Fn(f64, f64) -> bool; 4] = [&round, &ring, &two, &line];
        for shape in shapes {
            let alpha = picture(200, 160, shape);
            for s in [Settings::STANDARD, Settings::COARSE, Settings::FINE] {
                let mesh = generate(&alpha, 200, 160, &s).unwrap();
                covers(&alpha, 200, &mesh);
            }
        }
    }

    #[test]
    fn unusual_pictures_do_not_fail() {
        let empty = vec![0; 64 * 64];
        assert_eq!(generate(&empty, 64, 64, &Settings::STANDARD), None);
        for (w, h) in [(1, 1), (3, 200), (900, 7), (64, 64), (2000, 1500)] {
            let full = vec![255; w * h];
            for s in [Settings::STANDARD, Settings::FINE] {
                if let Some(mesh) = generate(&full, w, h, &s) {
                    let points: Vec<[f32; 2]> =
                        mesh.points.iter().map(|p| p.map(|v| v as f32)).collect();
                    assert!(!triangles(&points, &mesh.edges).is_empty(), "{w} {h}");
                }
            }
        }
        // Scattered pixels.
        let mut seed = 7u32;
        let noise: Vec<u8> = (0..120 * 90)
            .map(|_| {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                if seed >> 24 > 200 { 255 } else { 0 }
            })
            .collect();
        if let Some(mesh) = generate(&noise, 120, 90, &Settings::FINE) {
            let points: Vec<[f32; 2]> = mesh.points.iter().map(|p| p.map(|v| v as f32)).collect();
            let _ = triangles(&points, &mesh.edges);
        }
    }
}
