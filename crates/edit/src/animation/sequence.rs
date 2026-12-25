//! The keys of one curve over time, without the project around them.
//!
//! Rules: `docs/reverse-engineering/13-curves.md` part B and
//! `19-animation-editing.md`, 2 and 4.

use l2d_project::animation::{Curve, Handle, Key, value_at};

/// What a curve has to keep to.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rules {
    /// Smallest and largest value.
    pub range: [f64; 2],
    /// Handles stay at a third of the way to the next key.
    pub thirds: bool,
    /// Old projects leave handles beside curves made by hand alone.
    pub legacy: bool,
    /// How many decimals a value that is set can have.
    pub digits: i32,
    /// The curve of keys outside of the others.
    pub curve: Curve,
}

/// Curves are not drawn beyond these values.
const FAR: f64 = 100_000.0;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Sequence {
    pub keys: Vec<Key>,
}

/// Handles of a key as shares of the way to its neighbours.
#[derive(Clone, Copy)]
struct Shape {
    before: [f64; 2],
    after: [f64; 2],
}

/// A key that was taken out of a curve.
#[derive(Clone, Copy)]
pub struct Loose {
    pub frame: f64,
    pub value: f64,
    pub curve: Curve,
    shape: Shape,
}

impl Loose {
    /// Another frame, and the value `v * scale + shift`; handles go along.
    pub fn move_by(&mut self, frames: f64, scale: f64, shift: f64) {
        self.frame += frames;
        self.value = self.value * scale + shift;
        self.shape.before[1] *= scale;
        self.shape.after[1] *= scale;
    }
}

/// Rounded in decimal, half to even, like the reference does with input.
pub fn rounded(v: f64, digits: i32) -> f64 {
    let scale = 10f64.powi(digits);
    let at = v * scale;
    let near = at.round_ties_even();
    // Halves are those of the decimal number, not of the binary one.
    let text = format!("{v}");
    let decimals = text.split_once('.').map_or(0, |(_, d)| d.len());
    let half = decimals == digits as usize + 1 && text.ends_with('5');
    let whole = if half {
        let low = (at - 0.5).round();
        if low % 2.0 == 0.0 { low } else { low + 1.0 }
    } else {
        near
    };
    // The nearest number with these decimals.
    format!("{:.*}", digits as usize, whole / scale)
        .parse()
        .unwrap_or(v)
}

impl Sequence {
    pub fn value(&self, frame: f64) -> f64 {
        value_at(&self.keys, 0.0, frame)
    }

    pub fn at(&self, frame: i32) -> Option<usize> {
        self.keys.binary_search_by_key(&frame, |k| k.frame).ok()
    }

    /// Everything that follows from the keys. `touched` are the frames of keys
    /// that were changed; it only matters in old projects.
    pub fn update(&mut self, r: &Rules, touched: &[i32]) {
        if !self.keys.is_sorted_by(|a, b| a.frame < b.frame) {
            self.keys.sort_by_key(|k| k.frame);
        }
        self.smooth(r, touched);
        self.clip(r);
        if r.thirds {
            for i in 1..self.keys.len() {
                self.bend_at_thirds(i - 1);
            }
        }
        for k in &mut self.keys {
            k.value = (k.value * 10_000.0 + 0.5).floor() / 10_000.0;
        }
    }

    /// Handles of all ways that were not made by hand.
    fn smooth(&mut self, r: &Rules, touched: &[i32]) {
        let n = self.keys.len();
        if n < 2 {
            return;
        }
        let old = self.keys.clone();
        let p: Vec<i32> = old.iter().map(|k| k.frame).collect();
        let v: Vec<f64> = old.iter().map(|k| k.value).collect();
        let free = |i: usize| old[i].curve != Curve::Bezier;
        let flat = |i: usize| {
            i == 0
                || i == n - 1
                || v[i] == v[i - 1]
                || v[i] == v[i + 1]
                || (v[i] < v[i - 1]) == (v[i] < v[i + 1])
        };
        let near = |i: usize| {
            let around = i.saturating_sub(1)..=(i + 1).min(n - 1);
            around.into_iter().any(|j| touched.contains(&p[j]))
        };
        for i in 0..n {
            if r.legacy && !free(i) && !near(i) {
                continue;
            }
            let left = i > 0 && free(i - 1);
            let right = i < n - 1 && free(i);
            let mut slope = 0.0;
            if !flat(i) {
                let part = |j: usize| if flat(j) { 2.0 / 3.0 } else { 1.0 / 3.0 };
                let d0 = f64::from(p[i] - p[i - 1]) / 3.0;
                let g0 = ((v[i] - v[i - 1]) * part(i - 1)).atan2(d0);
                let d1 = f64::from(p[i + 1] - p[i]) / 3.0;
                let g1 = ((v[i + 1] - v[i]) * part(i + 1)).atan2(d1);
                let quarter = std::f64::consts::FRAC_PI_2;
                // Written like this, very small slopes count as none.
                let w0 = d0 / (1.0 - (1.0 - g0.abs() / quarter));
                let w1 = d1 / (1.0 - (1.0 - g1.abs() / quarter));
                let g = (g0 * w0 + g1 * w1) / (w0 + w1);
                slope = if g.is_nan() { 0.0 } else { g.tan() };
            }
            let k = &mut self.keys[i];
            if left {
                let way = p[i] - p[i - 1];
                k.before = Handle {
                    frame: p[i] as f32 - way as f32 / 3.0,
                    value: v[i] - f64::from(way) / 3.0 * slope,
                };
            }
            if right {
                let way = p[i + 1] - p[i];
                k.after = Handle {
                    frame: p[i] as f32 + way as f32 / 3.0,
                    value: v[i] + f64::from(way) / 3.0 * slope,
                };
            }
        }
    }

    /// Keep keys and handles inside of the range.
    fn clip(&mut self, r: &Rules) {
        let [low, high] = [r.range[0].max(-FAR), r.range[1].min(FAR)];
        for k in &mut self.keys {
            let to = k.value.max(low).min(high);
            let by = to - k.value;
            if by != 0.0 {
                k.value = to;
                k.before.value += by;
                k.after.value += by;
            }
        }
        for i in 1..self.keys.len() {
            let ends = [self.keys[i - 1].frame, self.keys[i].frame].map(|f| f as f32);
            let a = &mut self.keys[i - 1];
            a.after = pulled([a.frame as f32, a.value as f32], a.after, ends, [low, high]);
            let b = &mut self.keys[i];
            b.before = pulled(
                [b.frame as f32, b.value as f32],
                b.before,
                ends,
                [low, high],
            );
        }
    }

    /// Handles of the way after a key to a third of it; values stay.
    fn bend_at_thirds(&mut self, i: usize) {
        let [a, b] = [self.keys[i].frame, self.keys[i + 1].frame];
        self.keys[i].after.frame = a as f32 + (b - a) as f32 / 3.0;
        self.keys[i + 1].before.frame = b as f32 - (b - a) as f32 / 3.0;
    }

    // --- Changes ---------------------------------------------------------------

    /// Distances to the neighbours of a key.
    fn ways(&self, i: usize) -> [f64; 2] {
        let f = |i: usize| f64::from(self.keys[i].frame);
        [
            if i > 0 {
                (f(i) - f(i - 1)).max(1e-5)
            } else {
                1.0
            },
            match i + 1 < self.keys.len() {
                true => (f(i + 1) - f(i)).max(1e-5),
                false => 1.0,
            },
        ]
    }

    fn loose(&self, i: usize) -> Loose {
        let k = &self.keys[i];
        let ways = self.ways(i);
        let share = |h: Handle, way: f64| {
            [
                (f64::from(h.frame) - f64::from(k.frame)) / way,
                (h.value - k.value) / way,
            ]
        };
        Loose {
            frame: f64::from(k.frame),
            value: k.value,
            curve: k.curve,
            shape: Shape {
                before: share(k.before, ways[0]),
                after: share(k.after, ways[1]),
            },
        }
    }

    /// Put the handles back that were remembered as shares.
    fn restore(&mut self, shapes: &[Option<Shape>]) {
        for (i, shape) in shapes.iter().enumerate() {
            let Some(shape) = shape else { continue };
            let ways = self.ways(i);
            let last = self.keys.len() - 1;
            let k = &mut self.keys[i];
            let to = |mut s: [f64; 2], way: f64| {
                let far = s[0].hypot(s[1]);
                if far > 2048.0 {
                    s = s.map(|v| v / far);
                }
                Handle {
                    frame: (f64::from(k.frame) + s[0] * way) as f32,
                    value: k.value + s[1] * way,
                }
            };
            let (before, after) = (to(shape.before, ways[0]), to(shape.after, ways[1]));
            if i > 0 {
                k.before = before;
            }
            if i < last {
                k.after = after;
            }
        }
    }

    /// Take keys out and put others in. Curves made by hand keep their shape
    /// relative to their keys. New keys replace those on the same frame.
    pub fn exchange(&mut self, out: impl Fn(&Key) -> bool, new: &[Loose], r: &Rules) {
        let mut all: Vec<(i32, Loose)> = Vec::new();
        for i in 0..self.keys.len() {
            if !out(&self.keys[i]) {
                all.push((self.keys[i].frame, self.loose(i)));
            }
        }
        let mut touched = Vec::new();
        for k in new {
            let frame = k.frame.round() as i32;
            touched.push(frame);
            all.retain(|(f, _)| *f != frame);
            all.push((frame, *k));
        }
        all.sort_by_key(|(f, _)| *f);
        self.keys = all
            .iter()
            .map(|(frame, k)| Key::flat(*frame, k.value, k.curve))
            .collect();
        let shapes: Vec<Option<Shape>> = all.iter().map(|(_, k)| Some(k.shape)).collect();
        self.restore(&shapes);
        self.update(r, &touched);
    }

    /// Keys at frames, without changing anything.
    pub fn taken(&self, chosen: impl Fn(&Key) -> bool) -> Vec<Loose> {
        let all = 0..self.keys.len();
        all.filter(|i| chosen(&self.keys[*i]))
            .map(|i| self.loose(i))
            .collect()
    }

    pub fn remove(&mut self, out: impl Fn(&Key) -> bool, r: &Rules) {
        self.exchange(out, &[], r);
    }

    /// Set a value. A new key divides a curve made by hand without changing
    /// its shape when the value is that of the curve.
    pub fn set(&mut self, frame: i32, value: f64, curve: Option<Curve>, r: &Rules) {
        let value = rounded(value, r.digits);
        if let Some(i) = self.at(frame) {
            let k = &mut self.keys[i];
            let by = value - k.value;
            k.value = value;
            k.before.value += by;
            k.after.value += by;
            if let Some(c) = curve {
                k.curve = c;
            }
            self.update(r, &[frame]);
            return;
        }
        let next = self.keys.partition_point(|k| k.frame < frame);
        let inside = next > 0 && next < self.keys.len();
        let own = match inside {
            true => self.keys[next - 1].curve,
            false => r.curve,
        };
        let mut key = Key::flat(frame, value, curve.unwrap_or(own));
        let divided = inside && own == Curve::Bezier;
        let shapes: Vec<Option<Shape>> = (0..self.keys.len())
            .map(|i| Some(self.loose(i).shape))
            .collect();
        if divided {
            let (a, b) = (self.keys[next - 1], self.keys[next]);
            let (outer, inner) = divide(&a, &b, frame);
            let by = value - inner[0].1;
            let handle = |(x, y): (f64, f64), by: f64| Handle {
                frame: x as f32,
                value: y + by,
            };
            self.keys[next - 1].after = handle(outer[0], 0.0);
            self.keys[next].before = handle(outer[1], 0.0);
            key.before = handle(inner[1], by);
            key.after = handle(inner[2], by);
        }
        self.keys.insert(next, key);
        if !divided {
            let mut shapes = shapes;
            shapes.insert(next, None);
            self.restore(&shapes);
            for i in [next.checked_sub(1), Some(next)].into_iter().flatten() {
                if i + 1 < self.keys.len() && self.keys[i].curve == Curve::Bezier {
                    self.bend_at_thirds(i);
                }
            }
        }
        self.update(r, &[frame]);
    }

    /// Give a key handles of its own, as frames and values.
    pub fn bend(&mut self, frame: i32, before: Option<Handle>, after: Option<Handle>) {
        let Some(i) = self.at(frame) else { return };
        if let Some(h) = before {
            self.keys[i].before = h;
        }
        if let Some(h) = after {
            self.keys[i].after = h;
        }
    }

    pub fn change_curve(&mut self, chosen: impl Fn(&Key) -> bool, curve: Curve, r: &Rules) {
        let mut touched = Vec::new();
        let last = self.keys.len().saturating_sub(1);
        for k in &mut self.keys[..last] {
            if chosen(k) {
                k.curve = curve;
                touched.push(k.frame);
            }
        }
        self.update(r, &touched);
    }

    /// Keys of a box go to another box, `[frame, value]` each. A box that
    /// turns around mirrors them.
    pub fn stretch(&mut self, frames: [i32; 2], from: [[f64; 2]; 2], to: [[f64; 2]; 2], r: &Rules) {
        let chosen = |k: &Key| (frames[0]..=frames[1]).contains(&k.frame);
        let map = |axis: usize, v: f64| {
            let way = from[1][axis] - from[0][axis];
            let way = if way.abs() < 0.001 { 1.0 } else { way };
            to[0][axis] + (v - from[0][axis]) / way * (to[1][axis] - to[0][axis])
        };
        let mut keys: Vec<Key> = self.keys.iter().filter(|k| chosen(k)).copied().collect();
        let count = keys.len();
        let curves: Vec<Curve> = keys.iter().map(|k| k.curve).collect();
        let mirrored = (to[1][0] - to[0][0]) * (from[1][0] - from[0][0]) < 0.0;
        let mut places = Vec::new();
        for (j, k) in keys.iter_mut().enumerate() {
            let handle = |h: Handle| Handle {
                frame: map(0, f64::from(h.frame)) as f32,
                value: map(1, h.value),
            };
            let place = map(0, f64::from(k.frame));
            (k.before, k.after) = (handle(k.before), handle(k.after));
            k.value = map(1, k.value);
            if mirrored {
                (k.before, k.after) = (k.after, k.before);
                k.curve = curves[(j + count - 1) % count];
            }
            places.push(place);
            k.frame = place.round() as i32;
        }
        if mirrored {
            keys.reverse();
            places.reverse();
        }
        for j in 1..count {
            keys[j].frame = keys[j].frame.max(keys[j - 1].frame + 1);
        }
        // Handles go along with a frame that was rounded.
        for (k, place) in keys.iter_mut().zip(&places) {
            let by = (f64::from(k.frame) - place) as f32;
            k.before.frame += by;
            k.after.frame += by;
        }
        let touched: Vec<i32> = keys.iter().map(|k| k.frame).collect();
        self.keys
            .retain(|k| !chosen(k) && !touched.contains(&k.frame));
        self.keys.extend(keys);
        self.keys.sort_by_key(|k| k.frame);
        self.update(r, &touched);
    }

    // --- Making curves from values -------------------------------------------

    /// A key on every frame of a range, without changing the curve.
    pub fn bake(&mut self, frames: [i32; 2], curve: Curve, r: &Rules) {
        let [start, end] = frames;
        let value = |f: f64| self.value(f);
        let mut new: Vec<Key> = (start..=end)
            .map(|f| Key::flat(f, value(f64::from(f)), curve))
            .collect();
        for i in 1..new.len() {
            let f = f64::from(start) + i as f64 - 1.0;
            let s = [0.0, 1.0, 2.0, 3.0].map(|k| value(f + k / 3.0));
            if let Some(sudden) = sudden(&s, 0) {
                new[i - 1].curve = sudden;
            } else if curve == Curve::Bezier {
                let [p, q] = cubic(&s, 0, 3);
                new[i - 1].after = Handle {
                    frame: f as f32 + 1.0 / 3.0,
                    value: p,
                };
                new[i].before = Handle {
                    frame: f as f32 + 2.0 / 3.0,
                    value: q,
                };
            }
        }
        // The way behind the range stays what it was.
        if let Some(k) = new.last_mut() {
            let next = self.keys.partition_point(|k| k.frame <= end);
            if let Some(old) = next.checked_sub(1).map(|i| self.keys[i])
                && next < self.keys.len()
            {
                k.curve = old.curve;
            }
        }
        self.keys.retain(|k| !(start..=end).contains(&k.frame));
        self.keys.extend(new);
        self.keys.sort_by_key(|k| k.frame);
        self.update(r, &[]);
    }

    /// Fewer keys for the same curve, between two frames.
    pub fn simplify(&mut self, frames: [i32; 2], tolerance: f64, r: &Rules) {
        let [start, end] = frames;
        if end - start < 2 || self.keys.is_empty() {
            return;
        }
        let last = (end - start) as usize * 3;
        let samples: Vec<f64> = (0..=last)
            .map(|i| self.value(f64::from(start) + i as f64 / 3.0))
            .collect();
        let mut new = fit(&samples, start, tolerance);
        thin(&mut new, tolerance);
        let inside = |k: &Key| (start..=end).contains(&k.frame);
        let old: Vec<Key> = self.keys.iter().filter(|k| inside(k)).copied().collect();
        if new.len() >= old.len() && old.len() >= 2 {
            return;
        }
        // What is outside of the ends stays.
        if let (Some(a), Some(b)) = (old.first(), new.first_mut())
            && a.frame == b.frame
        {
            b.before = a.before;
        }
        if let (Some(a), Some(b)) = (old.last(), new.last_mut())
            && a.frame == b.frame
        {
            b.after = a.after;
            b.curve = a.curve;
        }
        self.keys.retain(|k| !inside(k));
        self.keys.extend(new);
        self.keys.sort_by_key(|k| k.frame);
        self.update(r, &[]);
    }
}

/// A handle that leaves the box of its way comes back along its direction.
fn pulled(key: [f32; 2], h: Handle, frames: [f32; 2], range: [f64; 2]) -> Handle {
    let inside =
        |x: f32, v: f64| (frames[0]..=frames[1]).contains(&x) && (range[0]..=range[1]).contains(&v);
    if inside(h.frame, h.value) {
        return h;
    }
    let limited = |x: f32, v: f64| Handle {
        frame: x.clamp(frames[0], frames[1]),
        value: v.clamp(range[0], range[1]),
    };
    let d = [h.frame - key[0], h.value as f32 - key[1]];
    if d[0].hypot(d[1]) < 0.001 {
        return limited(h.frame, h.value);
    }
    let [low, high] = range.map(|v| v as f32);
    let sides = [
        (d[0] > 1e-5, [frames[1], low], [0.0, high - low]),
        (d[0] < -1e-5, [frames[0], low], [0.0, high - low]),
        (d[1] > 1e-5, [frames[0], high], [frames[1] - frames[0], 0.0]),
        (d[1] < -1e-5, [frames[0], low], [frames[1] - frames[0], 0.0]),
    ];
    for (fits, q, e) in sides {
        if !fits {
            continue;
        }
        let s = (-q[0] * e[1] + key[0] * e[1] + (q[1] - key[1]) * e[0])
            * (1.0 / (d[1] * e[0] - d[0] * e[1]));
        if (1e-4..=1.0 + 1e-6).contains(&s) {
            return limited(d[0] * s + key[0], f64::from(d[1] * s + key[1]));
        }
    }
    limited(h.frame, h.value)
}

type At = (f64, f64);

/// Divide the way between two keys at a frame: the outer handles, and the
/// point with its two handles.
fn divide(a: &Key, b: &Key, frame: i32) -> ([At; 2], [At; 3]) {
    let start = f64::from(a.frame);
    let c: [At; 4] = [
        (start, a.value),
        (f64::from(a.after.frame), a.after.value),
        (f64::from(b.before.frame), b.before.value),
        (f64::from(b.frame), b.value),
    ];
    let mix = |p: At, q: At, s: f64| (p.0 + (q.0 - p.0) * s, p.1 + (q.1 - p.1) * s);
    let all = |s: f64| {
        let (e, f, g) = (mix(c[0], c[1], s), mix(c[1], c[2], s), mix(c[2], c[3], s));
        let (h, k) = (mix(e, f, s), mix(f, g, s));
        (e, h, mix(h, k, s), k, g)
    };
    let (mut low, mut high) = (0.0, 1.0);
    for _ in 0..50 {
        let s = (low + high) / 2.0;
        match all(s).2.0 < f64::from(frame) {
            true => low = s,
            false => high = s,
        }
    }
    let (e, h, p, k, g) = all((low + high) / 2.0);
    ([e, g], [p, h, k])
}

/// A curve through values, three for each frame. All its parts begin and end
/// on whole frames.
pub fn fit(s: &[f64], start: i32, tolerance: f64) -> Vec<Key> {
    let last = (s.len() - 1) / 3 * 3;
    let mut keys = Vec::new();
    let key = |i: usize, curve| Key::flat(start + (i / 3) as i32, s[i], curve);
    let mut handle: Option<Handle> = None;
    let mut put = |mut k: Key, next: Option<[Handle; 2]>| {
        if let Some(h) = handle.take() {
            k.before = h;
        }
        if let Some([after, before]) = next {
            k.after = after;
            handle = Some(before);
        }
        keys.push(k);
    };
    let mut i = 0;
    while i < last {
        let (end, curve) = piece(s, i, last, tolerance);
        if curve != Curve::Bezier {
            put(key(i, curve), None);
            i = end;
            continue;
        }
        // Halved until every part is close enough.
        let mut parts = vec![(i, end)];
        while let Some((b, e)) = parts.pop() {
            let values = cubic(s, b, e);
            let y = |t: f64| {
                let u = 1.0 - t;
                let [p, q] = values;
                u * u * u * s[b] + 3.0 * u * u * t * p + 3.0 * u * t * t * q + t * t * t * s[e]
            };
            let off = |p: usize| (s[p] - y((p - b) as f64 / (e - b) as f64)).abs();
            let worst = (b..=e).step_by(3).map(off).fold(0.0, f64::max);
            let middle = (b + (e - b) / 2) / 3 * 3;
            if worst < tolerance || middle == b {
                let frame = |i: usize| start as f32 + i as f32 / 3.0;
                let way = (frame(e) - frame(b)) / 3.0;
                let handles = [(frame(b) + way, values[0]), (frame(e) - way, values[1])];
                let handles = handles.map(|(frame, value)| Handle { frame, value });
                put(key(b, Curve::Bezier), Some(handles));
            } else {
                parts.push((middle, e));
                parts.push((b, middle));
            }
        }
        i = end;
    }
    put(key(last, Curve::Bezier), None);
    keys
}

/// Whether the values of a frame change at one of its ends.
fn sudden(s: &[f64], i: usize) -> Option<Curve> {
    let (a, b) = (s[i], s[i + 3]);
    match a != b {
        true if s[i + 1] == a && s[i + 2] == a => Some(Curve::Step),
        true if s[i + 1] == b && s[i + 2] == b => Some(Curve::InverseStep),
        _ => None,
    }
}

/// How far one kind of curve goes on from a frame.
fn piece(s: &[f64], i: usize, last: usize, tolerance: f64) -> (usize, Curve) {
    let step = |i| sudden(s, i);
    if let Some(curve) = step(i) {
        return (i + 3, curve);
    }
    let way = |i: usize| (s[i + 3] - s[i]).partial_cmp(&0.0);
    let mut end = i + 3;
    while end < last && step(end).is_none() && way(end) == way(i) {
        end += 3;
    }
    let line = |j: usize| s[i] + (s[end] - s[i]) * (j - i) as f64 / (end - i) as f64;
    let straight = (i..=end).all(|j| (s[j] - line(j)).abs() <= tolerance);
    let curve = match straight {
        true => Curve::Linear,
        false => Curve::Bezier,
    };
    (end, curve)
}

/// Values of the handles of a cubic curve through four points.
fn cubic(s: &[f64], b: usize, e: usize) -> [f64; 2] {
    let third = (e - b) / 3;
    let (p, q) = (s[b + third], s[b + 2 * third]);
    [
        (-5.0 * s[b] + 18.0 * p - 9.0 * q + 2.0 * s[e]) / 6.0,
        (2.0 * s[b] - 9.0 * p + 18.0 * q - 5.0 * s[e]) / 6.0,
    ]
}

/// Drop keys on straight ways.
fn thin(keys: &mut Vec<Key>, tolerance: f64) {
    for _ in 0..2 {
        let n = keys.len();
        if n < 3 {
            return;
        }
        let mut gone = vec![false; n];
        let mut kept = 0;
        for i in 1..n - 1 {
            let (a, k, b) = (keys[kept], keys[i], keys[i + 1]);
            let turn = (k.value - keys[i - 1].value) * (b.value - k.value) < 0.0;
            let size = (k.value - a.value)
                .abs()
                .max((b.value - k.value).abs())
                .max(0.001);
            let line = |f: i32| {
                let way = f64::from(b.frame - a.frame);
                a.value + (b.value - a.value) * f64::from(f - a.frame) / way
            };
            let off = |f: i32| (value_at(keys, 0.0, f64::from(f)) - line(f)).abs();
            let worst = (a.frame + 1..b.frame).map(off).fold(0.0, f64::max);
            // The kinds of both ways must be the same for one to be enough.
            let same = a.curve == k.curve && k.curve == Curve::Linear;
            if !turn && same && worst <= tolerance * size {
                gone[i] = true;
            } else {
                kept = i;
            }
        }
        if !gone.contains(&true) {
            return;
        }
        let mut gone = gone.into_iter();
        keys.retain(|_| !gone.next().unwrap_or(false));
    }
}

/// Only the keys where values turn or come to rest: few, but not exact.
pub fn extremes(values: &[f64]) -> Vec<usize> {
    let n = values.len();
    let mut keep = vec![0];
    let mut up = true;
    for i in 2..n {
        let (v, u, t) = (values[i], values[i - 1], values[i - 2]);
        let level = (v == u) != (u == t);
        let turn = if up { v < u } else { v > u };
        if level || turn {
            keep.push(i - 1);
        }
        up = v > u;
    }
    if n > 1 {
        keep.push(n - 1);
    }
    keep
}

#[cfg(test)]
mod tests {
    use super::*;
    use l2d_project::Project;
    use l2d_project::animation::TrackKind;

    const RULES: Rules = Rules {
        range: [-30.0, 30.0],
        thirds: false,
        legacy: false,
        digits: 3,
        curve: Curve::Smooth,
    };

    fn of(keys: &[(i32, f64, Curve)]) -> Sequence {
        let mut s = Sequence::default();
        for (frame, value, curve) in keys {
            s.set(*frame, *value, Some(*curve), &RULES);
        }
        s
    }

    fn difference(a: &Sequence, b: &Sequence, frames: [i32; 2]) -> f64 {
        let at = frames[0] * 4..=frames[1] * 4;
        let off = |i: i32| {
            let f = f64::from(i) / 4.0;
            (a.value(f) - b.value(f)).abs()
        };
        at.map(off).fold(0.0, f64::max)
    }

    #[test]
    fn numbers_are_rounded_in_decimal() {
        for (v, want) in [
            (1.0005, 1.0),
            (1.0015, 1.002),
            (-2.5005, -2.5),
            (0.12349, 0.123),
            (7.0, 7.0),
        ] {
            assert_eq!(rounded(v, 3), want, "{v}");
        }
        assert_eq!(rounded(0.125, 2), 0.12);
    }

    /// All handles of the samples come out of the keys alone.
    #[test]
    fn handles_are_those_of_the_reference() {
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../re-cache/samples");
        for (file, most) in [
            ("proj/ren_en/ren_t01.can3", 1e-9),
            ("simple/simple_t01.can3", 1e-9),
        ] {
            let Ok(data) = std::fs::read(format!("{folder}/{file}")) else {
                continue;
            };
            let animation = Project::read(&data).unwrap().animation().unwrap();
            let mut count = 0;
            for scene in &animation.scenes {
                let all = scene.tracks.iter().filter_map(|t| match &t.kind {
                    TrackKind::Model(m) => Some(m),
                    _ => None,
                });
                for a in all.flat_map(|m| m.parameters.iter().chain(&m.parts)) {
                    let rules = Rules {
                        range: a.range,
                        thirds: scene.restricted,
                        ..RULES
                    };
                    let mut s = Sequence {
                        keys: a
                            .keys
                            .iter()
                            .map(|k| Key::flat(k.frame, k.value, k.curve))
                            .collect(),
                    };
                    s.update(&rules, &[]);
                    for (i, (k, want)) in s.keys.iter().zip(&a.keys).enumerate() {
                        assert_eq!(k.value, want.value);
                        let mut same = |x: Handle, y: Handle| {
                            count += 1;
                            assert_eq!(x.frame, y.frame, "{} at {}", a.id, k.frame);
                            let off = (x.value - y.value).abs();
                            assert!(off < most, "{} at {}: {off}", a.id, k.frame);
                        };
                        if i > 0 {
                            same(k.before, want.before);
                        }
                        if i + 1 < a.keys.len() {
                            same(k.after, want.after);
                        }
                    }
                }
            }
            assert!(count > 10, "{file}: {count}");
        }
    }

    #[test]
    fn a_new_key_divides_a_curve_made_by_hand() {
        let mut s = of(&[(0, 0.0, Curve::Bezier), (30, 20.0, Curve::Bezier)]);
        let handle = |frame, value| Some(Handle { frame, value });
        s.bend(0, None, handle(2.0, 14.0));
        s.bend(30, handle(25.0, -5.0), None);
        s.update(&RULES, &[]);
        let old = s.clone();
        for f in [7, 19, 3] {
            let v = s.value(f64::from(f));
            s.set(f, v, None, &RULES);
        }
        assert_eq!(s.keys.len(), 5);
        // Values of keys have three decimals.
        assert!(difference(&s, &old, [0, 30]) < 2e-3);
        s.remove(|k| k.frame == 7, &RULES);
        assert_eq!(s.keys.len(), 4);
        assert_eq!(s.keys[1].curve, Curve::Bezier);
    }

    #[test]
    fn moved_and_mirrored_keys_keep_their_shape() {
        let s = of(&[
            (0, 0.0, Curve::Linear),
            (10, 10.0, Curve::Bezier),
            (20, -4.0, Curve::Smooth),
            (40, 5.0, Curve::Step),
            (50, 1.0, Curve::Smooth),
        ]);
        let mut moved = s.clone();
        let mut keys = moved.taken(|_| true);
        keys.iter_mut().for_each(|k| k.move_by(7.0, 1.0, 2.0));
        moved.exchange(|_| true, &keys, &RULES);
        let mut twice = s.clone();
        let at = |a: f64, b: f64| [[a, 0.0], [b, 1.0]];
        twice.stretch([0, 50], at(0.0, 50.0), at(50.0, 0.0), &RULES);
        for i in 0..=200 {
            let f = f64::from(i) / 4.0;
            assert!(
                (moved.value(f + 7.0) - s.value(f) - 2.0).abs() < 1e-4,
                "{f}"
            );
        }
        // Smooth and straight ways are the same backwards.
        for f in 10..=40 {
            let f = f64::from(f);
            assert!((twice.value(50.0 - f) - s.value(f)).abs() < 1e-4, "{f}");
        }
        let mut wide = s.clone();
        wide.stretch([0, 50], at(0.0, 50.0), at(10.0, 110.0), &RULES);
        let frames: Vec<i32> = wide.keys.iter().map(|k| k.frame).collect();
        assert_eq!(frames, [10, 30, 50, 90, 110]);
    }

    #[test]
    fn curves_through_values() {
        let swing = |f: f64| 30.0 * (f / 9.0).sin() * (-f / 40.0).exp();
        let samples: Vec<f64> = (0..=96 * 3).map(|i| swing(f64::from(i) / 3.0)).collect();
        let s = Sequence {
            keys: fit(&samples, 0, 0.005),
        };
        assert!((10..=22).contains(&s.keys.len()), "{}", s.keys.len());
        for f in 0..=96 {
            let off = (s.value(f64::from(f)) - swing(f64::from(f))).abs();
            assert!(off < 0.006, "{f}: {off}");
        }

        let old = of(&[
            (0, 0.0, Curve::Smooth),
            (12, 20.0, Curve::Smooth),
            (30, -15.0, Curve::Linear),
            (60, 5.0, Curve::Smooth),
        ]);
        let mut s = old.clone();
        s.bake([0, 60], Curve::Bezier, &RULES);
        assert_eq!(s.keys.len(), 61);
        assert!(difference(&s, &old, [0, 60]) < 2e-3);
        s.simplify([0, 60], 0.05, &RULES);
        assert!(s.keys.len() <= 8, "{}", s.keys.len());
        assert!(difference(&s, &old, [0, 60]) < 0.1);
        let steps = of(&[
            (0, 0.0, Curve::Step),
            (5, 3.0, Curve::Step),
            (9, 1.0, Curve::Smooth),
        ]);
        let mut s = steps.clone();
        s.bake([0, 9], Curve::Bezier, &RULES);
        s.simplify([0, 9], 0.05, &RULES);
        assert!(difference(&s, &steps, [0, 4]) < 1e-3);
        assert_eq!(s.value(4.9), 0.0);
    }

    #[test]
    fn extremes_of_a_wave() {
        let v: Vec<f64> = (0..=40).map(|i| (f64::from(i) / 5.0).sin()).collect();
        assert_eq!(extremes(&v), [0, 8, 24, 39, 40]);
    }
}
