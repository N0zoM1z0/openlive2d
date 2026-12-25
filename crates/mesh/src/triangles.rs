//! From points and edges to the triangles that are drawn, in the order the
//! reference lists them. Everything in single precision.

use std::collections::{HashSet, VecDeque};

type P = [f32; 2];
type Edge = [usize; 2];
type Triangle = [usize; 3];

const PI: f32 = std::f32::consts::PI;
const TURN: f32 = 2.0 * PI;
const LITTLE: f32 = 1e-6;

fn atan2(y: f32, x: f32) -> f32 {
    f64::from(y).atan2(f64::from(x)) as f32
}

fn root(v: f32) -> f32 {
    f64::from(v).sqrt() as f32
}

fn pair(e: Edge) -> Edge {
    [e[0].min(e[1]), e[0].max(e[1])]
}

fn sorted(mut t: Triangle) -> Triangle {
    t.sort_unstable();
    t
}

fn apart(a: Edge, b: Edge) -> bool {
    !a.contains(&b[0]) && !a.contains(&b[1])
}

fn sides([a, b, c]: Triangle) -> [Edge; 3] {
    [[a, b], [b, c], [c, a]]
}

/// The outer borders of all connected groups of edges, corner after corner.
pub fn outlines(points: &[P], edges: &[Edge]) -> Vec<Vec<usize>> {
    let n = edges.len();
    let angle: Vec<f32> = edges
        .iter()
        .map(|[a, b]| atan2(points[*b][1] - points[*a][1], points[*b][0] - points[*a][0]))
        .collect();
    let mut near = vec![Vec::new(); points.len()];
    for (i, [a, b]) in edges.iter().enumerate() {
        near[*a].push(i);
        if a != b {
            near[*b].push(i);
        }
    }
    let mut used = vec![false; 2 * n];
    let mut out = Vec::new();
    for k in 0..2 * n {
        if used[k] {
            continue;
        }
        used[k] = true;
        let (mut e, mut forward) = (k / 2, k % 2 == 0);
        let [a, b] = edges[e];
        let (start, mut here) = if forward { (a, b) } else { (b, a) };
        let mut path = vec![start];
        loop {
            if path.len() >= 2 * points.len() {
                path.clear();
                break;
            }
            path.push(here);
            let back = if forward { angle[e] + PI } else { angle[e] };
            let mut best = (f32::MAX, None);
            for &i in near[here].iter().filter(|i| **i != e) {
                let f = edges[i][0] == here;
                if used[2 * i + usize::from(!f)] {
                    continue;
                }
                let mut d = back - if f { angle[i] } else { angle[i] + PI };
                while d < 0.0 {
                    d += TURN;
                }
                while d > TURN {
                    d -= TURN;
                }
                if d < best.0 {
                    best = (d, Some((i, f)));
                }
            }
            let Some((i, f)) = best.1 else { break };
            used[2 * i + usize::from(!f)] = true;
            here = edges[i][usize::from(f)];
            (e, forward) = (i, f);
            if here == start {
                break;
            }
        }
        if path.len() < 3 {
            continue;
        }
        // The lowest corner tells the direction.
        let mut low = f32::NEG_INFINITY;
        let mut flag = false;
        let (mut p, mut c) = (points[path[path.len() - 2]], points[path[path.len() - 1]]);
        for i in &path {
            let q = points[*i];
            if c[1] > low {
                flag = if c[1] == p[1] {
                    c[0] < p[0]
                } else if c[1] == q[1] {
                    c[0] > q[0]
                } else {
                    atan2(q[1] - c[1], q[0] - c[0]) < atan2(p[1] - c[1], p[0] - c[0])
                };
                low = c[1];
            }
            (p, c) = (c, q);
        }
        let ends = pair([path[0], path[path.len() - 1]]);
        if !flag && edges.iter().any(|e| pair(*e) == ends) {
            path.reverse();
            out.push(path);
        }
    }
    out
}

/// Whether two lines cross or touch.
fn crosses(a: P, b: P, c: P, d: P) -> bool {
    let u = (d[1] - c[1]) * (d[0] - a[0]) - (d[0] - c[0]) * (d[1] - a[1]);
    let v = (b[0] - a[0]) * (d[1] - a[1]) - (b[1] - a[1]) * (d[0] - a[0]);
    let w = (b[0] - a[0]) * (d[1] - c[1]) - (b[1] - a[1]) * (d[0] - c[0]);
    (0.0..=1.0).contains(&(u / w)) && (0.0..=1.0).contains(&(v / w))
}

/// Counts the borders above a place; odd means inside.
fn above(points: &[P], line: &[usize], [x, y]: P) -> usize {
    let one = |i: usize| {
        let (a, b) = (points[line[i]], points[line[(i + 1) % line.len()]]);
        if (x > a[0] && x > b[0]) || (y >= a[1] && y >= b[1]) || (y < a[1] && y < b[1]) {
            return false;
        }
        let (u, v) = if a[1] > b[1] { (a, b) } else { (b, a) };
        (v[0] - u[0]) * (y - u[1]) - (v[1] - u[1]) * (x - u[0]) < 0.0
    };
    (0..line.len()).filter(|i| one(*i)).count()
}

/// Whether a point is inside of a border or on it.
fn holds(points: &[P], line: &[usize], i: usize) -> bool {
    let p = points[i];
    let on = |k: usize| {
        let (a, b) = (points[line[k]], points[line[(k + 1) % line.len()]]);
        let (v, w) = ([p[0] - a[0], p[1] - a[1]], [p[0] - b[0], p[1] - b[1]]);
        let m = root(v[0] * v[0] + v[1] * v[1]) * root(w[0] * w[0] + w[1] * w[1]);
        m + (v[0] * w[0] + v[1] * w[1]) <= m * LITTLE
    };
    (0..line.len()).any(on) || !above(points, line, p).is_multiple_of(2)
}

struct Work<'a> {
    /// The given points and the three corners of the triangle around them.
    points: Vec<P>,
    count: usize,
    fixed: &'a [Edge],
    is_fixed: HashSet<Edge>,
    all: Vec<Triangle>,
    /// Pairs of triangles that were looked at since the last point.
    seen: HashSet<[Triangle; 2]>,
}

impl<'a> Work<'a> {
    fn new(points: &[P], fixed: &'a [Edge]) -> Self {
        let n = points.len();
        let (mut lo, mut hi) = ([i32::MAX as f32; 2], [0.0f32; 2]);
        for p in points {
            for k in 0..2 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        let [cx, cy] = [0, 1].map(|k| lo[k] + (hi[k] - lo[k]) / 2.0);
        let (dx, dy) = (cx - lo[0], cy - lo[1]);
        let r = root(dx * dx + dy * dy) + 1.0;
        let wide = 3f64.sqrt() as f32 * r;
        let mut all = points.to_vec();
        all.extend([[cx - wide, cy - r], [cx + wide, cy - r], [cx, cy + 2.0 * r]]);
        Work {
            points: all,
            count: n,
            fixed,
            is_fixed: fixed.iter().map(|e| pair(*e)).collect(),
            all: vec![[n, n + 1, n + 2]],
            seen: HashSet::new(),
        }
    }

    fn with(&self, e: Edge) -> Vec<Triangle> {
        let all = self.all.iter().copied();
        all.filter(|t| t.contains(&e[0]) && t.contains(&e[1]))
            .collect()
    }

    fn opposite(t: Triangle, e: Edge) -> usize {
        let is = |a: usize, b: usize| pair([a, b]) == pair(e);
        let [a, b, c] = t;
        if is(a, b) {
            c
        } else if is(b, c) {
            a
        } else {
            b
        }
    }

    fn has(&self, t: Triangle) -> bool {
        self.all.iter().any(|u| sorted(*u) == sorted(t))
    }

    fn remove(&mut self, t: Triangle) {
        if let Some(i) = self.all.iter().position(|u| sorted(*u) == sorted(t)) {
            self.all.remove(i);
        }
    }

    fn put(&mut self, t: Triangle) {
        if !self.has(t) {
            self.all.push(t);
        }
    }

    fn flat(&self, a: usize, b: usize, c: usize) -> bool {
        let [a, b, c] = [a, b, c].map(|i| self.points[i]);
        let d = atan2(a[1] - c[1], a[0] - c[0]) - atan2(b[1] - c[1], b[0] - c[0]);
        d.abs() < LITTLE
    }

    fn add(&mut self, t: Triangle) {
        if !self.flat(t[0], t[1], t[2]) {
            self.put(t);
        }
    }

    fn cross(&self, e: Edge, f: Edge) -> bool {
        let p = |i: usize| self.points[i];
        crosses(p(e[0]), p(e[1]), p(f[0]), p(f[1]))
    }

    fn within(&self, t: Triangle, p: P) -> bool {
        let side =
            |a: P, b: P, c: P| b[0] * (a[1] - c[1]) + a[0] * (c[1] - b[1]) + c[0] * (b[1] - a[1]);
        let [a, b, c] = t.map(|i| self.points[i]);
        let s = [side(a, p, b), side(b, p, c), side(c, p, a)];
        s.iter().all(|v| *v >= 0.0) || s.iter().all(|v| *v <= 0.0)
    }

    /// The side of a triangle a point lies on.
    fn side_at(&self, t: Triangle, p: P) -> Option<Edge> {
        sides(t).into_iter().find(|e| {
            let (a, b) = (self.points[e[0]], self.points[e[1]]);
            let (v, w) = ([b[0] - a[0], b[1] - a[1]], [p[0] - a[0], p[1] - a[1]]);
            let l = root(v[0] * v[0] + v[1] * v[1]).max(root(w[0] * w[0] + w[1] * w[1]));
            (v[0] * w[1] - v[1] * w[0]).abs() / (l * l) < LITTLE
        })
    }

    fn insert(&mut self, n: usize) {
        self.seen.clear();
        let p = self.points[n];
        let mut all = self.all.iter().copied();
        let Some(t) = all.find(|t| self.within(*t, p) && !t.contains(&n)) else {
            return;
        };
        let edge = self.side_at(t, p).map(|e| (e, self.with(e)));
        let mut stack = match edge {
            Some((e, both)) if both.len() == 2 => {
                let (c, d) = (Self::opposite(both[0], e), Self::opposite(both[1], e));
                self.remove(both[0]);
                self.remove(both[1]);
                for u in [[n, e[0], c], [n, e[1], c], [n, e[0], d], [n, e[1], d]] {
                    self.add(u);
                }
                [sides(both[0]), sides(both[1])].concat()
            }
            _ => {
                self.remove(t);
                let [a, b, c] = t;
                for u in [[n, b, c], [n, a, b], [n, c, a]] {
                    self.add(u);
                }
                sides(t).to_vec()
            }
        };
        self.settle(&mut stack);
    }

    /// Flip edges until all of them are good.
    fn settle(&mut self, stack: &mut Vec<Edge>) {
        while let Some(e) = stack.pop() {
            let both = self.with(e);
            let [t, u] = both[..] else { continue };
            let (p, q) = (Self::opposite(t, e), Self::opposite(u, e));
            let mut key = [sorted(t), sorted(u)];
            key.sort_unstable();
            if !self.is_fixed.contains(&pair(e)) {
                let forced = self.is_fixed.contains(&pair([p, q])) && self.cross(e, [p, q]);
                if (forced || self.in_circle(t, q)) && !self.seen.contains(&key) {
                    stack.extend(self.flip(t, u, e));
                }
            }
            self.seen.insert(key);
        }
    }

    fn in_circle(&self, t: Triangle, q: usize) -> bool {
        let [[x1, y1], [x2, y2], [x3, y3]] = t.map(|i| self.points[i]);
        let k = 2.0 * ((x2 - x1) * (y3 - y1) - (y2 - y1) * (x3 - x1));
        let u = x2 * x2 - x1 * x1 + y2 * y2 - y1 * y1;
        let v = x3 * x3 - x1 * x1 + y3 * y3 - y1 * y1;
        let x = ((y3 - y1) * u + (y1 - y2) * v) / k;
        let y = ((x1 - x3) * u + (x2 - x1) * v) / k;
        let far = |p: P| root((x - p[0]) * (x - p[0]) + (y - p[1]) * (y - p[1]));
        far([x1, y1]) - far(self.points[q]) > LITTLE
    }

    fn flip(&mut self, t: Triangle, u: Triangle, e: Edge) -> [Edge; 4] {
        let (c, d) = (Self::opposite(t, e), Self::opposite(u, e));
        self.remove(t);
        self.remove(u);
        self.put([c, d, e[0]]);
        self.put([c, d, e[1]]);
        [[c, e[0]], [d, e[0]], [c, e[1]], [d, e[1]]]
    }

    /// All triangles between the points, with the fixed edges among them.
    fn run(&mut self) {
        let mut ends = vec![false; self.count];
        for e in self.fixed {
            ends[e[0]] = true;
            ends[e[1]] = true;
        }
        for i in (0..self.count).filter(|i| ends[*i]) {
            self.insert(i);
        }
        let mut queue = VecDeque::new();
        for f in self.fixed {
            for g in self.all.iter().flat_map(|t| sides(*t)) {
                if apart(*f, g) && self.cross(*f, g) {
                    queue.push_back(g);
                }
            }
        }
        let mut new = Vec::new();
        for _ in 0..500 {
            let Some(e) = queue.pop_front() else { break };
            let both = self.with(e);
            let [t, u] = both[..] else { continue };
            let (p, q) = (Self::opposite(t, e), Self::opposite(u, e));
            let [a, b] = e;
            let flat = self.flat(a, b, p)
                || self.flat(a, b, q)
                || self.flat(a, p, q)
                || self.flat(b, p, q);
            if !flat && self.cross(e, [p, q]) {
                self.flip(t, u, e);
                new.push([p, q]);
            } else {
                queue.push_back(e);
            }
        }
        self.settle(&mut new);
        for i in (0..self.count).filter(|i| !ends[*i]) {
            self.insert(i);
        }
        self.split_touched();
        let n = self.count;
        self.all.retain(|t| t.iter().all(|i| *i < n));
    }

    fn edges(&self) -> Vec<Edge> {
        let mut seen = HashSet::new();
        let all = self.all.iter().flat_map(|t| sides(*t));
        all.filter(|e| seen.insert(pair(*e))).collect()
    }

    /// Points that lie on an edge split the triangles beside it.
    fn split_touched(&mut self) {
        let mut edges = self.edges();
        let mut changed = false;
        for i in 0..self.count {
            if changed {
                edges = self.edges();
                changed = false;
            }
            let p = self.points[i];
            for e in &edges {
                if e.contains(&i) {
                    continue;
                }
                let (a, b) = (self.points[e[0]], self.points[e[1]]);
                let (v, w) = ([b[0] - a[0], b[1] - a[1]], [p[0] - a[0], p[1] - a[1]]);
                let mut angle = atan2(v[0] * w[1] - v[1] * w[0], v[0] * w[0] + v[1] * w[1]);
                if angle < 0.0 {
                    angle += TURN;
                }
                if angle > LITTLE {
                    continue;
                }
                let along = root(w[0] * w[0] + w[1] * w[1]) * f64::from(angle).cos() as f32;
                if along <= 0.0 || along >= root(v[0] * v[0] + v[1] * v[1]) {
                    continue;
                }
                for t in self.with(*e) {
                    let o = Self::opposite(t, *e);
                    let uses = self.all.iter().filter(|u| u.contains(&i)).count();
                    if o == i && uses > 1 {
                        self.remove(t);
                        changed = true;
                    } else if !t.contains(&i) {
                        self.put([e[0], i, o]);
                        self.put([e[1], i, o]);
                        self.remove(t);
                        changed = true;
                    }
                }
            }
        }
    }

    fn keep_inside(&mut self, loops: &[Vec<usize>]) {
        let points = &self.points;
        self.all.retain(|t| {
            let [a, b, c] = t.map(|i| points[i]);
            let middle = [0, 1].map(|k| (a[k] + b[k] + c[k]) / 3.0);
            loops
                .iter()
                .any(|l| !above(points, l, middle).is_multiple_of(2))
        });
    }

    // --- Where borders of parts cross ----------------------------------------------

    /// Take out triangles that still cross a fixed edge and fill the holes.
    fn repair(&mut self) {
        let mut bad: Vec<Triangle> = Vec::new();
        for e in self.edges() {
            if self.is_fixed.contains(&pair(e)) {
                continue;
            }
            for f in self.fixed {
                if !apart(e, *f) || !self.cross(e, *f) {
                    continue;
                }
                for t in self.with(e) {
                    self.remove(t);
                    if !bad.iter().any(|u| sorted(*u) == sorted(t)) {
                        bad.push(t);
                    }
                }
            }
        }
        let touching = |list: &[Triangle], e: Edge| -> Vec<Triangle> {
            let all = list.iter().copied();
            all.filter(|t| t.contains(&e[0]) && t.contains(&e[1]))
                .collect()
        };
        let mut jobs = Vec::new();
        while let Some(first) = bad.first() {
            let mut group = vec![*first];
            let mut next = 0;
            while next < group.len() {
                for e in sides(group[next]) {
                    for u in touching(&bad, e) {
                        if !group.contains(&u) {
                            group.push(u);
                        }
                    }
                }
                next += 1;
            }
            bad.retain(|t| !group.contains(t));
            jobs.extend(self.pieces(&group));
        }
        for (points, loops) in jobs {
            let place = |i: &usize| points.iter().position(|p| p == i);
            let inner = |e: &Edge| Some([place(&e[0])?, place(&e[1])?]);
            let fixed: Vec<Edge> = self.fixed.iter().filter_map(inner).collect();
            let loops: Vec<Vec<usize>> = loops
                .iter()
                .map(|l| l.iter().filter_map(place).collect())
                .collect();
            let own: Vec<P> = points.iter().map(|i| self.points[*i]).collect();
            let mut work = Work::new(&own, &fixed);
            work.run();
            work.keep_inside(&loops);
            for t in work.all {
                self.put(t.map(|i| points[i]));
            }
        }
    }

    /// The hole that a group of triangles leaves, cut along the fixed edges.
    fn pieces(&self, group: &[Triangle]) -> Vec<Piece> {
        let mut points: Vec<usize> = Vec::new();
        let mut border: VecDeque<Edge> = VecDeque::new();
        for t in group {
            for i in t {
                if !points.contains(i) {
                    points.push(*i);
                }
            }
            for e in sides(*t) {
                let users = group
                    .iter()
                    .filter(|t| t.contains(&e[0]) && t.contains(&e[1]));
                if users.count() == 1 && !border.iter().any(|b| pair(*b) == pair(e)) {
                    border.push_back(e);
                }
            }
        }
        let mut chains: Vec<Vec<usize>> =
            border.pop_front().map(|e| e.to_vec()).into_iter().collect();
        while !border.is_empty() {
            let hit = border.iter().enumerate().find_map(|(i, e)| {
                let c = chains
                    .iter()
                    .position(|c| c.last().is_some_and(|l| e.contains(l)));
                c.map(|c| (i, c))
            });
            match hit {
                Some((i, c)) => {
                    let e = border.remove(i).unwrap_or_default();
                    let last = chains[c][chains[c].len() - 1];
                    chains[c].push(if e[0] == last { e[1] } else { e[0] });
                }
                None => chains.extend(border.pop_front().map(|e| e.to_vec())),
            }
        }
        let mut loops = Vec::new();
        for mut c in chains {
            if c.len() < 4 || c.first() != c.last() {
                continue;
            }
            c.pop();
            let mut m = 0;
            for (i, k) in c.iter().enumerate() {
                if self.points[*k][0] > self.points[c[m]][0] {
                    m = i;
                }
            }
            let at = |i: usize| self.points[c[i % c.len()]];
            let (p, a, b) = (at(m), at(m + c.len() - 1), at(m + 1));
            if (p[0] - a[0]) * (b[1] - p[1]) - (p[1] - a[1]) * (b[0] - p[0]) <= 0.0 {
                c.reverse();
            }
            loops.push(c);
        }
        let step = |l: &Vec<usize>, e: &Edge| {
            let at = |i| l.iter().position(|x| *x == i);
            let gap = at(e[0]).zip(at(e[1])).map(|(a, b)| a.abs_diff(b));
            gap.is_some_and(|g| g == 1 || g == l.len() - 1)
        };
        let mut cuts: Vec<Edge> = Vec::new();
        for e in self.fixed {
            let known = points.contains(&e[0]) && points.contains(&e[1]);
            let inside =
                |l: &Vec<usize>| holds(&self.points, l, e[0]) && holds(&self.points, l, e[1]);
            if known && loops.iter().any(inside) && !loops.iter().any(|l| step(l, e)) {
                cuts.push(*e);
            }
        }
        let mut done = Vec::new();
        let mut todo = VecDeque::from([(points, loops)]);
        while let Some(piece) = todo.pop_front() {
            let path = self.way(&piece, &cuts);
            let parts = path.as_ref().map(|p| self.divide(&piece, p));
            match (path, parts) {
                (Some(path), Some(parts)) if parts.len() > 1 => {
                    cuts.retain(|e| !path.contains(e));
                    todo.extend(parts);
                }
                _ => done.push(piece),
            }
        }
        done
    }

    /// A series of cuts from one corner of a border to another.
    fn way(&self, (points, loops): &Piece, cuts: &[Edge]) -> Option<Vec<Edge>> {
        fn go(
            work: &Work,
            (points, border): (&[usize], &[usize]),
            cuts: &[Edge],
            from: usize,
            used: &mut Vec<Edge>,
        ) -> bool {
            let ahead: Vec<Edge> = cuts
                .iter()
                .copied()
                .filter(|e| e.contains(&from))
                .filter(|e| {
                    let to = if e[0] == from { e[1] } else { e[0] };
                    points.contains(&to)
                        && holds(&work.points, border, to)
                        && !used.iter().any(|u| u.contains(&to))
                })
                .collect();
            for e in ahead {
                let to = if e[0] == from { e[1] } else { e[0] };
                used.push(e);
                if border.contains(&to) || go(work, (points, border), cuts, to, used) {
                    return true;
                }
                used.pop();
            }
            false
        }
        for l in loops {
            for p in l {
                let mut used = Vec::new();
                if go(self, (points, l), cuts, *p, &mut used) {
                    return Some(used);
                }
            }
        }
        None
    }

    fn divide(&self, (points, loops): &Piece, path: &[Edge]) -> Vec<Piece> {
        let (first, last) = (path[0], path[path.len() - 1]);
        let free = |e: Edge, other: Option<&Edge>| match other {
            Some(o) => e.into_iter().find(|i| !o.contains(i)),
            None => Some(e[0]),
        };
        let start_end = match path.len() {
            1 => Some((first[0], first[1])),
            n => free(first, Some(&path[1])).zip(free(last, Some(&path[n - 2]))),
        };
        let Some((a, b)) = start_end else {
            return Vec::new();
        };
        let Some(line) = loops.iter().find(|l| l.contains(&a) && l.contains(&b)) else {
            return Vec::new();
        };
        let mut middle = Vec::new();
        let mut at = a;
        for e in &path[..path.len() - 1] {
            at = if e[0] == at { e[1] } else { e[0] };
            middle.push(at);
        }
        let place = |i: usize| line.iter().position(|x| *x == i).unwrap_or(0);
        let (from, to, n) = (place(a), place(b), line.len());
        let way = |from: usize, to: usize| -> Vec<usize> {
            let count = (to + n - from) % n;
            (0..=count).map(|i| line[(from + i) % n]).collect()
        };
        let mut one = way(from, to);
        one.extend(middle.iter().rev());
        let mut two = way(to, from);
        two.extend(&middle);
        let in_two: Vec<usize> = points
            .iter()
            .copied()
            .filter(|p| holds(&self.points, &two, *p))
            .collect();
        let mut rest: Vec<usize> = points
            .iter()
            .copied()
            .filter(|p| !in_two.contains(p))
            .collect();
        for i in path.iter().flatten() {
            if !rest.contains(i) {
                rest.push(*i);
            }
        }
        let mut others: Vec<Vec<usize>> = loops.iter().filter(|l| *l != line).cloned().collect();
        others.push(one);
        others.retain(|l| l.iter().all(|i| rest.contains(i)));
        let whole = |(p, l): &Piece| {
            let distinct = |l: &Vec<usize>| {
                let mut s = l.clone();
                s.sort_unstable();
                s.windows(2).all(|w| w[0] != w[1])
            };
            let known = |l: &Vec<usize>| l.iter().all(|i| p.contains(i));
            !p.is_empty()
                && distinct(p)
                && !l.is_empty()
                && l.iter().all(|l| distinct(l) && known(l))
        };
        [(in_two, vec![two]), (rest, others)]
            .into_iter()
            .filter(whole)
            .collect()
    }
}

/// Points and the borders around them.
type Piece = (Vec<usize>, Vec<Vec<usize>>);

/// The triangles inside of the outlines of a mesh. `edges` are those that were
/// set, without the ones an earlier triangulation added.
pub fn triangles(points: &[P], edges: &[Edge]) -> Vec<Triangle> {
    let loops = outlines(points, edges);
    if loops.is_empty() {
        return Vec::new();
    }
    let mut work = Work::new(points, edges);
    work.run();
    work.repair();
    work.keep_inside(&loops);
    let turned = |t: Triangle| {
        let [a, b, c] = t.map(|i| points[i]);
        let area = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
        if area > 0.0 { t } else { [t[0], t[2], t[1]] }
    };
    work.all.into_iter().map(turned).collect()
}
