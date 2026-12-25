//! Parts that are nothing but a line: a spine in the middle, a side to the
//! left and one to the right.

use crate::points::{HALF, Maker};
use crate::{Part, cross, distance, round};

type Pixel = (i32, i32);

const FORWARD: [Pixel; 8] = [
    (-1, 1),
    (0, 1),
    (1, 1),
    (1, 0),
    (1, -1),
    (0, -1),
    (-1, -1),
    (-1, 0),
];
const BACKWARD: [Pixel; 8] = [
    (1, 0),
    (1, 1),
    (0, 1),
    (-1, 1),
    (-1, 0),
    (-1, -1),
    (0, -1),
    (1, -1),
];

fn real(p: Pixel) -> [f64; 2] {
    [f64::from(p.0), f64::from(p.1)]
}

struct Mask {
    width: i32,
    height: i32,
    set: Vec<bool>,
}

impl Mask {
    fn at(&self, p: Pixel) -> bool {
        let inside = (0..self.width).contains(&p.0) && (0..self.height).contains(&p.1);
        inside && self.set[(p.1 * self.width + p.0) as usize]
    }

    fn pixels(&self) -> impl Iterator<Item = Pixel> + '_ {
        (0..self.height)
            .flat_map(|y| (0..self.width).map(move |x| (x, y)))
            .filter(|p| self.at(*p))
    }
}

/// Take pixels off both sides until only a line is left.
fn skeleton(mask: &Mask) -> Mask {
    let mut out = Mask {
        width: mask.width,
        height: mask.height,
        set: mask.set.clone(),
    };
    let around = [
        (0, -1),
        (1, -1),
        (1, 0),
        (1, 1),
        (0, 1),
        (-1, 1),
        (-1, 0),
        (-1, -1),
    ];
    loop {
        let mut changed = false;
        for first in [true, false] {
            let goes = |p: &Pixel| {
                let empty = around.map(|(dx, dy)| !out.at((p.0 + dx, p.1 + dy)));
                let count = empty.iter().filter(|e| **e).count();
                let turns = (0..8).filter(|i| empty[*i] && !empty[(i + 1) % 8]).count();
                let [u, r, d, l] = [empty[0], empty[2], empty[4], empty[6]];
                let side = match first {
                    true => r || d || u && l,
                    false => u || l || r && d,
                };
                (2..=6).contains(&count) && turns == 1 && side
            };
            let gone: Vec<Pixel> = out.pixels().filter(goes).collect();
            changed |= !gone.is_empty();
            for p in gone {
                out.set[(p.1 * out.width + p.0) as usize] = false;
            }
        }
        if !changed {
            return out;
        }
    }
}

/// Follow a line from a pixel to its end. A closed line has none.
fn follow(line: &Mask, start: Pixel, table: &[Pixel; 8]) -> (Vec<Pixel>, f64) {
    let (mut here, mut k) = (start, 2);
    let (mut path, mut length): (Vec<Pixel>, f64) = (Vec::new(), 0.0);
    loop {
        let next = (0..5).map(|j| (k + 6 + j) % 8).find_map(|i| {
            let p = (here.0 + table[i].0, here.1 + table[i].1);
            line.at(p).then_some((i, p))
        });
        let Some((i, p)) = next else {
            return (path, length);
        };
        if path.first() == Some(&p) || path.len() > line.set.len() {
            return (Vec::new(), 0.0);
        }
        path.push(p);
        let (dx, dy) = table[i];
        length += f64::from(f64::from(dx * dx + dy * dy).sqrt() as f32);
        (here, k) = (p, i);
    }
}

fn unit(dx: f32, dy: f32) -> (f32, f32) {
    let size = dx * dx + dy * dy;
    if size > 0.0 {
        let one = 1.0 / f64::from(size).sqrt() as f32;
        return (dx * one, dy * one);
    }
    (dx, dy)
}

/// Go on from the end of a path while there is something to be seen.
fn extend(mask: &Mask, path: &mut Vec<Pixel>) -> f64 {
    let (a, b) = (path[path.len() - 6], path[path.len() - 1]);
    let (dx, dy) = unit((b.0 - a.0) as f32, (b.1 - a.1) as f32);
    let step = [f64::from(dx * 0.5), f64::from(dy * 0.5)];
    let mut added = 0.0;
    if step == [0.0, 0.0] {
        return added;
    }
    let mut p = real(b);
    loop {
        let last = path[path.len() - 1];
        let mut pixel = last;
        while pixel == last {
            p = [p[0] + step[0], p[1] + step[1]];
            pixel = (round(p[0]), round(p[1]));
        }
        if !mask.at(pixel) {
            return added;
        }
        added += distance(real(pixel), real(last));
        path.push(pixel);
    }
}

/// Whether a path three pixels wide covers all of a line.
fn covers(path: &[Pixel], line: &Mask) -> bool {
    let near = |p: Pixel| {
        path.windows(2).any(|w| {
            let (a, b) = (real(w[0]), real(w[1]));
            let length = distance(a, b);
            let (ux, uy) = ((b[0] - a[0]) / length, (b[1] - a[1]) / length);
            let (x, y) = (f64::from(p.0) - a[0], f64::from(p.1) - a[1]);
            let along = x * ux + y * uy;
            (-1.5..=length + 1.5).contains(&along) && (x * uy - y * ux).abs() <= 1.5
        })
    };
    line.pixels().all(near)
}

/// One side of the spine, with a point per segment.
fn side(m: &Maker, line: &[[f64; 2]], off: f64) -> Vec<[f64; 2]> {
    let mut out = Vec::new();
    for w in line.windows(2) {
        let [a, b] = [w[0], w[1]];
        let c = [a[0] + (b[0] - a[0]) * 0.5, a[1] + (b[1] - a[1]) * 0.5];
        let (nx, ny) = unit(-((b[1] - a[1]) as f32), (b[0] - a[0]) as f32);
        let at = |t: i32| {
            [
                c[0] + f64::from(nx * t as f32),
                c[1] + f64::from(ny * t as f32),
            ]
        };
        let inside = |p: [f64; 2]| m.has(round(p[0]), round(p[1]));
        let mut before = at(1);
        if !inside(before) {
            break;
        }
        let mut depth = m.outside.at(before);
        let mut found = None;
        for t in 2.. {
            let p = at(t);
            if !inside(p) {
                break;
            }
            let d = m.outside.at(p);
            if f64::from(t) > off {
                if d >= off {
                    found = Some(p);
                    break;
                }
                if d < depth {
                    found = Some(before);
                    break;
                }
            }
            (before, depth) = (p, d);
        }
        out.extend(found);
    }
    let mut smooth = Vec::new();
    for (i, p) in out.iter().enumerate() {
        let mut p = *p;
        if i > 0 && i + 1 < out.len() {
            let mean = |k: usize| (out[i - 1][k] + out[i][k] + out[i + 1][k]) / 3.0;
            let q = [mean(0), mean(1)];
            if m.outside.at(q) > 1.0 {
                p = q;
            }
        }
        smooth.push(p);
    }
    smooth
}

/// The pixels of a thin line.
fn pixels(a: Pixel, b: Pixel) -> Vec<Pixel> {
    let (dx, dy) = ((b.0 - a.0).abs(), (b.1 - a.1).abs());
    let sign = |a: i32, b: i32| if b >= a { 1 } else { -1 };
    let (sx, sy) = (sign(a.0, b.0), sign(a.1, b.1));
    let (mut x, mut y) = a;
    let flat = dx >= dy;
    let (long, short) = if flat { (dx, dy) } else { (dy, dx) };
    let mut error = -long;
    let mut out = Vec::new();
    for _ in 0..=long {
        out.push((x, y));
        error += 2 * short;
        if flat {
            x += sx;
        } else {
            y += sy;
        }
        if error >= 0 {
            if flat {
                y += sy;
            } else {
                x += sx;
            }
            error -= 2 * long;
        }
    }
    out
}

/// A part made of a spine and two sides, or nothing when it is no simple line.
pub fn part(m: &Maker, k: u32) -> Option<Part> {
    let mask = Mask {
        width: m.picture.width as i32,
        height: m.picture.height as i32,
        set: m.labels.label.iter().map(|l| *l == k).collect(),
    };
    let line = skeleton(&mask);
    let start = line.pixels().next()?;
    let (a, length_a) = follow(&line, start, &FORWARD);
    let (b, length_b) = follow(&line, start, &BACKWARD);
    let mut path = Vec::new();
    let mut length = 0.0;
    if let Some(first) = a.first() {
        path.extend(a.iter().rev());
        length += length_a + distance(real(start), real(*first));
    }
    path.push(start);
    if let Some(first) = b.first()
        && a.last() != b.last()
    {
        path.extend(&b);
        length += length_b + distance(real(start), real(*first));
    }
    if path.len() < 6 {
        return None;
    }
    length += extend(&mask, &mut path);
    path.reverse();
    length += extend(&mask, &mut path);
    path.reverse();
    let mut seen = path.clone();
    seen.sort_unstable();
    seen.dedup();
    if seen.len() < path.len() || path.len() < 15 || !covers(&path, &line) {
        return None;
    }

    // Points on the spine.
    let aim = (m.outer * 0.5).max(5.0);
    let gap = length / f64::from(round(length / aim).max(3));
    let path: Vec<[f64; 2]> = path.into_iter().map(real).collect();
    let mut spine: Vec<[f64; 2]> = Vec::new();
    let mut sum = 0.0;
    for w in path.windows(2) {
        sum += distance(w[0], w[1]);
        let most = if spine.is_empty() { gap / 2.0 } else { gap };
        if sum > most {
            spine.push(w[1]);
            sum -= most;
        }
    }
    if spine.len() < 2 {
        return None;
    }
    let mirror = |a: [f64; 2], b: [f64; 2]| [2.0 * a[0] - b[0], 2.0 * a[1] - b[1]];
    let middle = |a: [f64; 2], b: [f64; 2]| [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
    let n = spine.len();
    let first = middle(mirror(path[0], spine[0]), mirror(spine[0], spine[1]));
    let last = path[path.len() - 1];
    let last = middle(
        mirror(last, spine[n - 1]),
        mirror(spine[n - 1], spine[n - 2]),
    );

    let mut middle_line = vec![first];
    middle_line.extend(&spine);
    middle_line.push(last);
    let off = (f64::from(m.margin) * HALF * 0.5).max(1.0);
    let mut ring = vec![first];
    ring.extend(side(m, &middle_line, off));
    ring.push(last);
    middle_line.reverse();
    ring.extend(side(m, &middle_line, off));
    let r = ring.len();
    if r != (n + 2) * 2 {
        return None;
    }
    let pixel = |p: [f64; 2]| (round(p[0]), round(p[1]));
    let empty = |p: &Pixel| {
        let i = (p.1 * mask.width + p.0) as usize;
        !m.has(p.0, p.1) || i32::from(m.picture.alpha[i]) <= m.threshold
    };
    for i in 0..r {
        if !pixels(pixel(ring[i]), pixel(ring[(i + 1) % r]))
            .iter()
            .all(empty)
        {
            return None;
        }
    }
    let mut ribs = vec![first];
    ribs.extend(&spine);
    for i in 0..ribs.len() {
        for j in i + 1..ribs.len() {
            if cross(ribs[i], ring[i + 1], ribs[j], ring[j + 1])
                || cross(ribs[i], ring[r - 1 - i], ribs[j], ring[r - 1 - j])
            {
                return None;
            }
        }
    }

    let mut edges: Vec<[usize; 2]> = (0..r).map(|i| [i, (i + 1) % r]).collect();
    let mut chain = vec![0];
    chain.extend(r..r + n);
    chain.push(r / 2);
    edges.extend(chain.windows(2).map(|w| [w[0], w[1]]));
    for i in 0..n {
        let c = r + i;
        edges.extend([[c, i + 1], [c, i + 2], [c, r - 1 - i], [c, r - 2 - i]]);
    }
    let mut points = ring;
    points.extend(spine);
    Some(Part {
        outer: r,
        inner: points.len(),
        points,
        edges: Some(edges),
    })
}
