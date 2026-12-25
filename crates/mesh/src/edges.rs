//! Edges between the points of a part, from a first triangulation.

use std::collections::HashSet;

use crate::{Part, cross};

type P = [f64; 2];

fn pair(a: usize, b: usize) -> [usize; 2] {
    [a.min(b), a.max(b)]
}

/// Whether two lines touch or cross.
fn meet(a: P, b: P, c: P, d: P) -> bool {
    let turn = |a: P, b: P, p: P| {
        let (x, y) = (b[0] - a[0], b[1] - a[1]);
        let (mut px, mut py) = (p[0] - a[0], p[1] - a[1]);
        let mut v = px * y - py * x;
        if v == 0.0 {
            v = px * x + py * y;
            if v > 0.0 {
                (px, py) = (px - x, py - y);
                v = (px * x + py * y).max(0.0);
            }
        }
        match v {
            v if v < 0.0 => -1,
            v if v > 0.0 => 1,
            _ => 0,
        }
    };
    turn(a, b, c) * turn(a, b, d) <= 0 && turn(c, d, a) * turn(c, d, b) <= 0
}

fn opposite(t: [usize; 3], e: [usize; 2]) -> usize {
    let other = t.into_iter().find(|i| !e.contains(i));
    other.unwrap_or(t[0])
}

/// Delaunay triangles with fixed edges.
fn triangulate(points: &[P], fixed: &HashSet<[usize; 2]>) -> Vec<[usize; 3]> {
    let n = points.len();
    let (mut lo, mut hi) = ([i32::MAX as f32; 2], [0.0f32; 2]);
    for p in points {
        for k in 0..2 {
            lo[k] = lo[k].min(p[k] as f32);
            hi[k] = hi[k].max(p[k] as f32);
        }
    }
    let [cx, cy] = [0, 1].map(|k| f64::from(lo[k]) + (f64::from(hi[k]) - f64::from(lo[k])) / 2.0);
    let r = f64::from(((cx - f64::from(lo[0])).hypot(cy - f64::from(lo[1])) + 1.0) as f32);
    let wide = 3f64.sqrt() * r;
    let single = |v: f64| f64::from(v as f32);
    let mut q = points.to_vec();
    q.push([single(cx - wide), single(cy - r)]);
    q.push([single(cx + wide), single(cy - r)]);
    q.push([single(cx), single(cy + 2.0 * r)]);

    let side =
        |a: P, b: P, c: P| b[0] * (a[1] - c[1]) + a[0] * (c[1] - b[1]) + c[0] * (b[1] - a[1]);
    let within = |p: P, t: &[usize; 3]| {
        let [a, b, c] = t.map(|i| q[i]);
        let s = [side(a, p, b), side(b, p, c), side(c, p, a)];
        s.iter().all(|v| *v >= 0.0) || s.iter().all(|v| *v <= 0.0)
    };
    // Center and radius, worked out in single precision.
    let circle = |t: [usize; 3]| {
        let [[x1, y1], [x2, y2], [x3, y3]] = t.map(|i| q[i].map(|v| v as f32));
        let d = 2.0 * ((x2 - x1) * (y3 - y1) - (y2 - y1) * (x3 - x1));
        let u = x2 * x2 - x1 * x1 + y2 * y2 - y1 * y1;
        let v = x3 * x3 - x1 * x1 + y3 * y3 - y1 * y1;
        let x = f64::from(((y3 - y1) * u + (y1 - y2) * v) / d);
        let y = f64::from(((x1 - x3) * u + (x2 - x1) * v) / d);
        let p = q[t[0]];
        (x, y, ((x - p[0]).powi(2) + (y - p[1]).powi(2)).sqrt())
    };

    let mut all = vec![[n, n + 1, n + 2]];
    for i in 0..n {
        let Some(at) = all.iter().position(|t| within(q[i], t)) else {
            continue;
        };
        let [a, b, c] = all.remove(at);
        all.extend([[i, a, b], [i, b, c], [i, c, a]]);
        let mut stack = vec![[a, b], [b, c], [c, a]];
        while let Some(e) = stack.pop() {
            let with = |t: &&[usize; 3]| t.contains(&e[0]) && t.contains(&e[1]);
            let both: Vec<[usize; 3]> = all.iter().filter(with).copied().collect();
            if both.len() < 2 || fixed.contains(&pair(e[0], e[1])) {
                continue;
            }
            let (g, h) = (opposite(both[0], e), opposite(both[1], e));
            let forced = fixed.contains(&pair(g, h)) && meet(q[e[0]], q[e[1]], q[g], q[h]);
            let flip = forced || {
                let (x, y, r) = circle(both[0]);
                let d = ((x - q[h][0]).powi(2) + (y - q[h][1]).powi(2)).sqrt();
                d < r && (r - d).abs() > 1e-5
            };
            if flip {
                all.retain(|t| *t != both[0] && *t != both[1]);
                all.extend([[g, h, e[0]], [g, h, e[1]]]);
                stack.extend([[g, e[0]], [h, e[0]], [g, e[1]], [h, e[1]]]);
            }
        }
    }
    all.retain(|t| t.iter().all(|i| *i < n));
    all
}

fn turn(a: P, b: P, c: P, d: P) -> f64 {
    (b[0] - a[0]) * (d[1] - c[1]) - (b[1] - a[1]) * (d[0] - c[0])
}

/// Whether the way from a corner to a point starts inside of the corner.
fn inside_corner(at: P, next: P, before: P, to: P) -> bool {
    let a = turn(at, next, at, to) > 0.0;
    let b = turn(at, before, at, to) < 0.0;
    if turn(at, next, at, before) > 0.0 {
        a && b
    } else {
        a || b
    }
}

/// Find the edges, and smooth the points of the grid.
pub fn connect(part: &mut Part) -> Vec<[usize; 2]> {
    let (h, g) = (part.outer, part.inner);
    let p = &mut part.points;
    let ring = (0..h).map(|i| pair(i, (i + 1) % h));
    let inner = (h..g).map(|i| pair(i, if i + 1 < g { i + 1 } else { h }));
    let fixed: HashSet<[usize; 2]> = ring.chain(inner).filter(|e| e[0] != e[1]).collect();
    let mut triangles = triangulate(p, &fixed);

    let mut edges: Vec<[usize; 2]> = Vec::new();
    let mut seen = HashSet::new();
    for t in &triangles {
        for [a, b] in [[t[0], t[1]], [t[1], t[2]], [t[2], t[0]]] {
            if seen.contains(&pair(a, b)) {
                continue;
            }
            if a < h && b < h {
                let [lo, hi] = pair(a, b);
                let around = |i: usize, to: usize| {
                    inside_corner(p[i], p[(i + 1) % h], p[(i + h - 1) % h], p[to])
                };
                let step = hi - lo == 1 || lo == (hi + 1) % h;
                if !(step || around(a, b) && around(b, a)) {
                    continue;
                }
            }
            seen.insert(pair(a, b));
            edges.push([a, b]);
        }
    }
    let mut near = vec![Vec::new(); p.len()];
    for [a, b] in &edges {
        near[*a].push(*b);
        near[*b].push(*a);
    }
    for _ in 0..100 {
        for i in g..p.len() {
            let count = near[i].len();
            if count == 0 {
                continue;
            }
            let sum = |k: usize| near[i].iter().rev().map(|j| p[*j][k]).sum::<f64>();
            let mean = [0, 1].map(|k| sum(k) / count as f64);
            p[i] = [0, 1].map(|k| (p[i][k] + mean[k]) * 0.5);
        }
    }

    flatten(p, &mut triangles, &mut edges, &mut near);

    let mut closed = vec![false; h];
    for [a, b] in edges.iter().map(|[a, b]| pair(*a, *b)) {
        if b < h && (b - a == 1 || a == 0 && b == h - 1) {
            closed[a] = true;
        }
    }
    for i in (0..h).filter(|i| !closed[*i]) {
        edges.push([i, (i + 1) % h]);
    }
    let borders: Vec<[usize; 2]> = edges
        .iter()
        .copied()
        .filter(|e| e[0] < h && e[1] < h)
        .collect();
    edges.retain(|e| {
        !borders
            .iter()
            .any(|f| cross(p[e[0]], p[e[1]], p[f[0]], p[f[1]]))
    });
    edges
}

/// Replace the long side of triangles that are almost lines.
fn flatten(
    p: &[P],
    triangles: &mut [[usize; 3]],
    edges: &mut Vec<[usize; 2]>,
    near: &mut [Vec<usize>],
) {
    let sorted = |mut t: [usize; 3]| {
        t.sort_unstable();
        t
    };
    triangles.iter_mut().for_each(|t| *t = sorted(*t));
    for q in 0..triangles.len() {
        let t = triangles[q];
        let [a, b, c] = t.map(|i| p[i]);
        let size = |a: P, b: P| (b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2);
        let d = [size(a, b), size(b, c), size(c, a)];
        let most = d[0].max(d[1]).max(d[2]);
        if turn(a, b, b, c).abs() >= most * f64::from(0.1f32) {
            continue;
        }
        let k = match (d[0] > d[1], d[0] > d[2], d[1] > d[2]) {
            (true, true, _) => 0,
            (false, _, true) => 1,
            _ => 2,
        };
        let (a, b, c) = (t[k], t[(k + 1) % 3], t[(k + 2) % 3]);
        let Some(z) = edges.iter().position(|e| pair(e[0], e[1]) == pair(a, b)) else {
            continue;
        };
        let other = near[a]
            .iter()
            .copied()
            .find(|i| *i != b && *i != c && near[b].contains(i));
        let Some(o) = other else {
            edges.remove(z);
            continue;
        };
        edges[z] = [c, o];
        near[a].retain(|i| *i != b);
        near[b].retain(|i| *i != a);
        if !near[c].contains(&o) {
            near[c].push(o);
        }
        if !near[o].contains(&c) {
            near[o].push(c);
        }
        triangles[q] = sorted([c, o, a]);
        let twin = sorted([o, a, b]);
        if let Some(i) = triangles.iter().position(|t| *t == twin) {
            triangles[i] = sorted([c, o, b]);
        }
    }
}
