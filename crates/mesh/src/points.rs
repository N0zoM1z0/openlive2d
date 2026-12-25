//! Where the points of a mesh go.

use std::collections::HashSet;

use crate::picture::{Distances, Info, Labels, Small};
use crate::{Part, Settings, distance, round, thin};

pub struct Maker<'a> {
    pub picture: &'a Small,
    pub labels: Labels,
    /// Distances from the parts, and into the parts.
    pub outside: Distances,
    pub inside: Distances,
    pub margin: i32,
    pub threshold: i32,
    inner_margin: f64,
    min_margin: i32,
    min_points: i32,
    /// Distances between points on the small copy.
    pub outer: f64,
    inner: f64,
}

/// Distances of the settings count half on the small copy.
pub const HALF: f64 = 0.5;

/// A point on the ring with its place on the traced border.
type Ring = Vec<([f64; 2], usize)>;

type Pixel = (i32, i32);

const AROUND: [Pixel; 8] = [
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

/// Which of the best neighbours to go to: a place among the eight, which can
/// lie between two of them.
type Pick<'a> = dyn Fn(&[Option<u8>; 8], u8, [f64; 2], [f64; 2]) -> f64 + 'a;

impl<'a> Maker<'a> {
    pub fn new(picture: &'a Small, s: &Settings) -> Self {
        let labels = Labels::new(picture, s.threshold);
        let map = |outside| Distances::new(&labels, picture.width, picture.height, outside);
        let half = |v: i32| f64::from(v.max(1)) * HALF;
        Maker {
            picture,
            outside: map(true),
            inside: map(false),
            labels,
            margin: s.margin,
            threshold: s.threshold,
            inner_margin: f64::from(s.inner_margin) * HALF,
            min_margin: s.min_margin.max(0).min(s.margin - 2),
            min_points: s.min_points,
            outer: half(s.outer),
            inner: half(s.inner),
        }
    }

    pub fn parts(&self) -> Vec<Part> {
        let info = &self.labels.info;
        let alone = info.iter().filter(|i| !i.gone).count() == 1;
        let flat = alone && self.inside.distance.iter().all(|d| *d <= 10);
        let mut out = Vec::new();
        for (k, q) in info.iter().enumerate().skip(1) {
            if q.gone {
                continue;
            }
            let thin = flat.then(|| thin::part(self, k as u32)).flatten();
            out.extend(thin.or_else(|| self.normal(k as u32, q)));
        }
        out
    }

    pub fn has(&self, x: i32, y: i32) -> bool {
        (0..self.picture.width as i32).contains(&x) && (0..self.picture.height as i32).contains(&y)
    }

    fn normal(&self, k: u32, q: &Info) -> Option<Part> {
        let margin = f64::from(self.margin) * HALF;
        let reach = margin as i32;
        let (w, h) = (self.picture.width as i32, self.picture.height as i32);
        let (x0, y0) = ((q.x - reach).max(0), (q.y - reach).max(0));
        let (x1, y1) = ((q.x + q.w + reach).min(w), (q.y + q.h + reach).min(h));
        let rect = [x0, y0, x1 - x0, y1 - y0];

        let (path, length) = self.trace(k, reach, rect)?;
        let ring = self.ring(&path, length);
        let outer: Vec<[f64; 2]> = ring.iter().map(|(p, _)| *p).collect();
        let inner = self.inner_ring(k, &outer);
        let mut grid = Vec::new();
        if !inner.is_empty() {
            self.grid(k, rect, &inner, margin, &mut grid);
        }

        let mut part = Part::default();
        let mut add = |list: &[[f64; 2]]| {
            for p in list {
                if !part.points.contains(p) {
                    part.points.push(*p);
                }
            }
            part.points.len()
        };
        let (outer, inner) = (add(&outer), add(&inner));
        add(&grid);
        (part.outer, part.inner) = (outer, inner);
        Some(part)
    }

    // --- The border -----------------------------------------------------------------

    /// Follow the line that keeps a distance from the part. Returns its pixels
    /// and its length.
    fn trace(&self, k: u32, reach: i32, rect: [i32; 4]) -> Option<(Vec<Pixel>, f64)> {
        let map = &self.outside;
        let value = |p: Pixel| {
            let i = map.index(p.0, p.1);
            (map.label[i], i32::from(map.distance[i]))
        };
        let [x, y, w, h] = rect;
        let mut all = (y..y + h).flat_map(|y| (x..x + w).map(move |x| (x, y)));
        let start = all.find(|p| {
            let (label, d) = value(*p);
            label == k && d <= reach
        })?;
        // A step is good when the inner pixel is the last one on the inside.
        let good = |outer: Pixel, inner: Pixel| {
            if !self.has(inner.0, inner.1) {
                return false;
            }
            let (label, d) = value(inner);
            if label != k || d > reach {
                return false;
            }
            if !self.has(outer.0, outer.1) {
                return true;
            }
            let (l, u) = value(outer);
            if l == k && u == reach {
                return false;
            }
            if d != reach || (u <= reach && l == k) {
                return l != k;
            }
            true
        };
        let turned = |p: Pixel, dx: i32, dy: i32, d: i32| match d {
            0 => (p.0 + dx, p.1 + dy),
            1 => (p.0 - dy, p.1 + dx),
            2 => (p.0 - dx, p.1 - dy),
            _ => (p.0 + dy, p.1 - dx),
        };
        let first = (start.0, start.1 - 1);
        let (mut outer, mut inner, mut d) = (first, start, 1);
        let (mut moves, mut length) = (0, 0.0);
        let mut path = vec![start];
        let mut mark = start;
        let gap = |a: Pixel, b: Pixel| distance(real(a), real(b));
        for round in 0..w * h {
            if moves > 3 && outer == first && inner == start {
                break;
            }
            for (ox, oy, ix, iy, turn) in [(0, 0, -1, -1, -1), (0, -1, 0, -1, 0), (1, -1, 0, 0, 1)]
            {
                let (o, i) = (turned(outer, ox, oy, d), turned(inner, ix, iy, d));
                if !good(o, i) {
                    continue;
                }
                (outer, inner) = (o, i);
                d = (d + turn).rem_euclid(4);
                moves += 1;
                if path.last() != Some(&inner) {
                    path.push(inner);
                }
                if round % 5 == 0 {
                    length += gap(inner, mark);
                    mark = inner;
                }
                break;
            }
        }
        length += gap(start, mark);
        Some((path, length))
    }

    /// How much the border turns at each pixel, smoothed.
    fn turning(path: &[Pixel]) -> Vec<f64> {
        let n = path.len();
        let angle = |a: Pixel, b: Pixel| f64::from(b.1 - a.1).atan2(f64::from(b.0 - a.0));
        let mut out: Vec<f64> = (0..n)
            .map(|i| {
                let before = path[(i + n * 8 - 8) % n];
                let mut t = angle(path[i], path[(i + 8) % n]) - angle(before, path[i]);
                while t > std::f64::consts::PI {
                    t -= std::f64::consts::TAU;
                }
                while t < -std::f64::consts::PI {
                    t += std::f64::consts::TAU;
                }
                t
            })
            .collect();
        for _ in 0..5 {
            let (mut a, mut b, mut c) = (out[n - 1], out[0], out[1 % n]);
            for i in 0..n {
                out[i] = 0.5 * b + 0.25 * a + 0.25 * c;
                (a, b) = (b, c);
                c = out[(i + 2) % n];
            }
        }
        out
    }

    fn ring(&self, path: &[Pixel], length: f64) -> Ring {
        let n = path.len();
        let mut used = HashSet::new();
        let mut ring: Ring = Vec::new();
        let turn = Self::turning(path);
        let mut corners = Vec::new();
        let mut before = turn[n - 1];
        let mut change = turn[n - 1] - turn[(2 * n - 2) % n];
        for (i, t) in turn.iter().enumerate() {
            let d = t - before;
            if change * d < 0.0 && t.abs() > 30.0 * 0.017453292519943295 {
                corners.push(i);
            }
            (change, before) = (d, *t);
        }
        let mut sharpest = 0;
        for (i, c) in corners.iter().enumerate() {
            if turn[*c].abs() > turn[corners[sharpest]].abs() {
                sharpest = i;
            }
        }
        if !corners.is_empty() {
            add(&mut ring, corners[sharpest], &mut used, path);
            let mut last = path[corners[sharpest]];
            let mut sum = 0.0;
            for i in 1..corners.len() {
                let c = corners[(sharpest + i) % corners.len()];
                sum += distance(real(path[c]), real(last));
                if sum > self.outer {
                    add(&mut ring, c, &mut used, path);
                    last = path[c];
                    sum = 0.0;
                }
            }
        }
        let min_margin = f64::from(self.min_margin) * HALF;
        if ring.len() < 2 {
            ring.clear();
            used.clear();
            let count = ((0.5 + length / self.outer) as i32)
                .max(self.min_points)
                .max(1) as usize;
            for i in 0..count {
                add(&mut ring, (n - 1) * i / count, &mut used, path);
            }
            self.widen(&mut ring, min_margin, path, &mut used);
            // The direction of the other way is that of the border.
            let mut low = 0;
            for (i, (p, _)) in ring.iter().enumerate() {
                if p[1] > ring[low].0[1] {
                    low = i;
                }
            }
            let m = ring.len();
            let (next, before) = (ring[(low + 1) % m].0, ring[(low + m - 1) % m].0);
            if next[0] >= before[0] {
                ring.reverse();
            }
        } else {
            let unit = length / n as f64;
            let places: Vec<usize> = ring.iter().map(|(_, i)| *i).collect();
            for (a, &i) in places.iter().enumerate() {
                let j = places[(a + 1) % places.len()];
                let gap = if j > i { j - i } else { n - i + j };
                let count = (gap as f64 * unit / self.outer * 1.2).floor() as i32;
                for z in 1..count {
                    let at = i as f32 + gap as f32 / count as f32 * z as f32;
                    add(
                        &mut ring,
                        round(f64::from(at)) as usize % n,
                        &mut used,
                        path,
                    );
                }
            }
            self.widen(&mut ring, min_margin, path, &mut used);
        }
        ring
    }

    /// Smallest distance from the part on the way between two points.
    fn low(&self, a: [f64; 2], b: [f64; 2]) -> f64 {
        let m = round(distance(a, b) / 3.0);
        let mut out = f64::MAX;
        for i in 1..m {
            let t = f64::from(i) / f64::from(m);
            out = out.min(
                self.outside
                    .at([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]),
            );
        }
        out
    }

    /// Put in more points where the ring would cut into the part.
    fn widen(&self, ring: &mut Ring, least: f64, path: &[Pixel], used: &mut HashSet<Pixel>) {
        let n = path.len();
        let Some(&(mut before)) = ring.last() else {
            return;
        };
        let mut i = 0;
        while i < ring.len() {
            let here = ring[i];
            let near = self.low(before.0, here.0) < least * 1.2;
            if near && (self.outside.at(before.0) > least || self.outside.at(here.0) > least) {
                for count in 1..4 {
                    let gap = if here.1 >= before.1 {
                        here.1 - before.1
                    } else {
                        here.1 + n - before.1
                    };
                    let between = (0..count).map(|j| {
                        let part = (j as f64 + 1.0) / (count as f64 + 1.0);
                        let k = (before.1 + (gap as f64 * part) as usize) % n;
                        (real(path[k]), k)
                    });
                    let mut line = vec![before];
                    line.extend(between);
                    line.push(here);
                    let clear = line
                        .windows(2)
                        .all(|w| self.low(w[0].0, w[1].0) >= least * 1.2);
                    if clear || count == 3 {
                        for (_, k) in &line[1..=count] {
                            add(ring, *k, used, path);
                        }
                        break;
                    }
                }
                i = ring.iter().position(|(p, _)| *p == here.0).unwrap_or(i);
            }
            before = here;
            i += 1;
        }
    }

    // --- Inside -----------------------------------------------------------------------

    /// Go one step to a neighbour that is nearer to the part, or deeper in it.
    fn step(
        &self,
        deeper: bool,
        k: u32,
        p: [f64; 2],
        from: [f64; 2],
        pick: &Pick,
    ) -> Option<[f64; 2]> {
        let map = if deeper { &self.inside } else { &self.outside };
        let now = map.at(p);
        let around = AROUND.map(|(dx, dy)| {
            let (x, y) = (round(p[0] + f64::from(dx)), round(p[1] + f64::from(dy)));
            let i = self.has(x, y).then(|| map.index(x, y))?;
            (map.label[i] == k).then(|| map.distance[i])
        });
        let known = || around.iter().flatten();
        let (low, high) = (*known().min()?, *known().max()?);
        let want = if deeper { high } else { low };
        if low == high || f64::from(want) == now {
            return None;
        }
        let angle = std::f64::consts::TAU * pick(&around, want, p, from) / 8.0;
        let length = if deeper { 1.0 } else { (now * 0.5).max(1.0) };
        let part = |v: f64| f64::from(v as f32);
        Some([
            p[0] + length * part(angle.cos()),
            p[1] + length * part(angle.sin()),
        ])
    }

    fn pull(&self, k: u32, start: [f64; 2], pick: &Pick) -> Option<[f64; 2]> {
        let (w, h) = (self.picture.width as f64, self.picture.height as f64);
        let left = |p: [f64; 2]| p[0] < 0.0 || p[1] < 0.0 || p[0] >= w || p[1] >= h;
        if left(start) {
            return None;
        }
        let mut p = start;
        for _ in 0..9999 {
            if self.outside.at(p) == 0.0 {
                break;
            }
            p = self.step(false, k, p, start, pick).filter(|q| !left(*q))?;
        }
        for _ in 0..self.outer as i32 {
            let (x, y) = (round(p[0]), round(p[1]));
            if !self.has(x, y) {
                return None;
            }
            if self.picture.alpha[y as usize * self.picture.width + x as usize] >= 245 {
                break;
            }
            let Some(q) = self.step(true, k, p, start, pick) else {
                break;
            };
            p = q;
            if left(p) {
                return None;
            }
        }
        for _ in 0..self.inner_margin as i32 {
            let Some(q) = self.step(true, k, p, start, pick) else {
                break;
            };
            p = q;
            if left(p) {
                return None;
            }
        }
        Some(p)
    }

    /// A point inside for a place between two others.
    fn between(&self, k: u32, a: [f64; 2], b: [f64; 2], t: f64) -> Option<[f64; 2]> {
        if a == b {
            let mean = |v: &[Option<u8>; 8], want: u8, _: [f64; 2], _: [f64; 2]| {
                let (mut n, mut r) = (0.0, 0.0);
                for (i, _) in v.iter().enumerate().filter(|(_, x)| **x == Some(want)) {
                    let i = i as f64;
                    n += 1.0;
                    r = match n {
                        1.0 => i,
                        _ if i - r < r - (i - 8.0) => (r * (n - 1.0) + i) / n,
                        _ => (r * (n - 1.0) + i - 8.0) / n,
                    };
                }
                r
            };
            return self.pull(k, a, &mean);
        }
        let start = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
        let (mut dx, mut dy) = ((b[0] - a[0]) as f32, (b[1] - a[1]) as f32);
        let size = dx * dx + dy * dy;
        if size > 0.0 {
            let one = 1.0 / f64::from(size).sqrt() as f32;
            (dx, dy) = (dx * one, dy * one);
        }
        // The neighbour that lies most at right angles to the line.
        let across = |v: &[Option<u8>; 8], want: u8, p: [f64; 2], from: [f64; 2]| {
            let (mut best, mut at) = (1.0f32, 0);
            for (i, _) in v.iter().enumerate().filter(|(_, x)| **x == Some(want)) {
                let vx = (p[0] + f64::from(AROUND[i].0) - from[0]) as f32;
                let vy = (p[1] + f64::from(AROUND[i].1) - from[1]) as f32;
                let n = f64::from(vx * vx + vy * vy).sqrt() as f32;
                if n != 0.0 {
                    let c = (vx * dx + vy * dy).abs() / n;
                    if c <= best {
                        (best, at) = (c, i);
                    }
                }
            }
            at as f64
        };
        self.pull(k, start, &across)
    }

    fn inner_ring(&self, k: u32, outer: &[[f64; 2]]) -> Vec<[f64; 2]> {
        let pairs = (0..outer.len()).map(|i| (outer[i], outer[(i + 1) % outer.len()]));
        let mut ring: Vec<[f64; 2]> = pairs
            .filter_map(|(a, b)| self.between(k, a, b, 0.5))
            .collect();
        let Some(&(mut before)) = ring.last() else {
            return ring;
        };
        let most = self.outer * 0.9;
        let mut i = 0;
        while i < ring.len() {
            let here = ring[i];
            let gaps = (distance(here, before) / most - 0.3) as i32;
            if gaps > 0 {
                for z in 0..gaps {
                    let t = (f64::from(z) + 1.0) / (f64::from(gaps) + 1.0);
                    if let Some(p) = self.between(k, before, here, t) {
                        ring.insert((i + z as usize).min(ring.len()), p);
                    }
                }
                i += gaps as usize;
            }
            i += 1;
            before = here;
        }
        // Points that are almost the same become the same.
        let near = (self.outer * 0.2).powi(2);
        let mut rest: Vec<usize> = (0..ring.len()).collect();
        while !rest.is_empty() {
            let a = ring[rest.remove(0)];
            rest.retain(|b| {
                let q = ring[*b];
                let close = (q[0] - a[0]).powi(2) + (q[1] - a[1]).powi(2) < near;
                if close {
                    ring[*b] = a;
                }
                !close
            });
        }
        let mut i = 0;
        while i < ring.len() {
            while ring.len() > 1 {
                let next = (i + 1) % ring.len();
                if next == i || ring[i] != ring[next] {
                    break;
                }
                ring.remove(next);
                if next == 0 {
                    break;
                }
            }
            i += 1;
        }
        ring
    }

    fn grid(
        &self,
        k: u32,
        rect: [i32; 4],
        ring: &[[f64; 2]],
        margin: f64,
        out: &mut Vec<[f64; 2]>,
    ) {
        let [x, y, w, h] = rect.map(f64::from);
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        let gap = self.inner;
        let nx = (w / gap).ceil();
        let ny = (h / (gap * 3f64.sqrt() * 0.5)).ceil();
        let (dx, dy) = (w / nx, h / ny);
        let map = if margin - gap * 0.25 < 0.0 {
            &self.inside
        } else {
            &self.outside
        };
        for j in 0..ny as i32 {
            let odd = j % 2;
            let py = y + dy / 2.0 + f64::from(j) * dy;
            for i in 0..nx as i32 + odd {
                let shift = if odd == 1 { -dx / 2.0 } else { 0.0 };
                let px = x + dx / 2.0 + f64::from(i) * dx + shift;
                let at = map.index((px + 0.5) as i32, (py + 0.5) as i32);
                if map.label[at] != k || !winds(ring, [px, py]) {
                    continue;
                }
                let far =
                    |p: &[f64; 2]| (p[0] - px).powi(2) + (p[1] - py).powi(2) > (gap * 0.6).powi(2);
                if ring.iter().all(far) {
                    out.push([px, py]);
                }
            }
        }
    }
}

/// Add a pixel of the border to the ring, at its place. A pixel counts once.
fn add(ring: &mut Ring, i: usize, used: &mut HashSet<Pixel>, path: &[Pixel]) {
    if used.insert(path[i]) {
        let before = ring.iter().rposition(|(_, k)| *k < i);
        ring.insert(before.map_or(0, |b| b + 1), (real(path[i]), i));
    }
}

/// Whether a closed line goes around a point.
fn winds(line: &[[f64; 2]], p: [f64; 2]) -> bool {
    let mut w = 0;
    let mut a = line[0];
    let (mut ax, mut ay) = (p[0] <= a[0], p[1] <= a[1]);
    for i in 1..=line.len() {
        let b = line[i % line.len()];
        let (bx, by) = (p[0] <= b[0], p[1] <= b[1]);
        if ay != by {
            let right = match ax == bx {
                true => ax,
                false => p[0] <= a[0] + (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]),
            };
            if right {
                w += if ay { -1 } else { 1 };
            }
        }
        (a, ax, ay) = (b, bx, by);
    }
    w != 0
}
