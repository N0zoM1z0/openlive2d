//! Textures and triangles.

use crate::quad::Quad;

/// An RGBA picture, premultiplied, rows from the top.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
    pub width: usize,
    pub height: usize,
    pub data: Vec<[u8; 4]>,
}

impl Image {
    pub fn new(width: usize, height: usize) -> Self {
        Image {
            width,
            height,
            data: vec![[0; 4]; width * height],
        }
    }

    /// The picture at half the size, each pixel the mean of up to four.
    pub fn half(&self) -> Image {
        let (w, h) = ((self.width / 2).max(1), (self.height / 2).max(1));
        let mut out = Image::new(w, h);
        for (y, row) in out.data.chunks_exact_mut(w).enumerate() {
            let rows = [2 * y, 2 * y + 1].map(|y| {
                let y = y.min(self.height - 1);
                &self.data[y * self.width..][..self.width]
            });
            if self.width == 1 {
                let [a, b] = rows.map(|r| r[0]);
                row[0] = mean([a, a, b, b]);
                continue;
            }
            let [above, below] = rows.map(|r| r.as_chunks::<2>().0);
            for ((to, a), b) in row.iter_mut().zip(above).zip(below) {
                *to = mean([a[0], a[1], b[0], b[1]]);
            }
        }
        out
    }
}

/// The mean of four pixels, two channels at a time.
fn mean(pixels: [[u8; 4]; 4]) -> [u8; 4] {
    const EVERY_OTHER: u32 = 0x00FF_00FF;
    let (mut even, mut odd) = (0x0002_0002, 0x0002_0002);
    for p in pixels.map(u32::from_le_bytes) {
        even += p & EVERY_OTHER;
        odd += p >> 8 & EVERY_OTHER;
    }
    (even >> 2 & EVERY_OTHER | (odd >> 2 & EVERY_OTHER) << 8).to_le_bytes()
}

/// Round down. The one of the standard library is a call on old processors.
fn floor(v: f32) -> i32 {
    let whole = v as i32;
    whole - i32::from(v < whole as f32)
}

const BLOCK: usize = 16;

/// A picture with its smaller copies.
pub struct Texture {
    levels: Vec<Image>,
    /// For squares of [`BLOCK`] pixels: nothing is drawn there.
    blank: Vec<bool>,
    /// There is nothing beyond the sides.
    ends: bool,
}

impl Texture {
    pub fn new(image: Image) -> Self {
        let mut levels = vec![image];
        while levels.last().is_some_and(|l| l.width > 1 || l.height > 1) {
            let next = levels.last().expect("not empty").half();
            levels.push(next);
        }
        let first = &levels[0];
        let columns = first.width.div_ceil(BLOCK);
        let mut blank = vec![true; columns * first.height.div_ceil(BLOCK)];
        for (y, row) in first.data.chunks_exact(first.width.max(1)).enumerate() {
            let blank = &mut blank[y / BLOCK * columns..][..columns];
            for (blank, part) in blank.iter_mut().zip(row.chunks(BLOCK)) {
                *blank &= part.iter().all(|p| *p == [0; 4]);
            }
        }
        Texture {
            levels,
            blank,
            ends: false,
        }
    }

    /// The picture of a layer: it ends at its sides, where textures of players
    /// go on with their last pixels.
    pub fn layer(image: Image) -> Self {
        Texture {
            ends: true,
            ..Self::new(image)
        }
    }

    pub fn width(&self) -> usize {
        self.levels[0].width
    }

    pub fn height(&self) -> usize {
        self.levels[0].height
    }

    /// Premultiplied colors, 0 to 1, for pixels that see this much.
    pub fn sampler(&self, footprint: &Footprint) -> Sampler<'_> {
        let level = footprint.level.clamp(0.0, (self.levels.len() - 1) as f32);
        let (i, t) = (level as usize, level.fract());
        Sampler {
            level: &self.levels[i],
            next: (t > 0.01).then(|| (&self.levels[i + 1], t)),
            footprint: *footprint,
            ends: self.ends,
        }
    }

    /// Whether a triangle shows nothing at all. It may say no when in doubt.
    pub fn is_blank(&self, uv: &[[f32; 2]; 3], footprint: &Footprint) -> bool {
        let first = &self.levels[0];
        let f = footprint;
        // What a probe sees around its place: pixels of the next smaller copy,
        // which are a little off where sizes are odd.
        let around = (f.level.floor() + 1.0).exp2() * 4.0 + 2.0;
        let blocks = |c: usize, size: usize| {
            let size = size as f32;
            let side = around + f.step[c].abs() * size * f.probes as f32;
            let [a, b, d] = [uv[0][c], uv[1][c], uv[2][c]];
            let low = (a.min(b).min(d) * size - side).clamp(0.0, size - 1.0);
            let high = (a.max(b).max(d) * size + side).clamp(0.0, size - 1.0);
            low as usize / BLOCK..=high as usize / BLOCK
        };
        if uv.iter().flatten().any(|v| !v.is_finite()) {
            return false;
        }
        let columns = first.width.div_ceil(BLOCK);
        let wide = blocks(0, first.width);
        blocks(1, first.height).all(|y| self.blank[y * columns..][wide.clone()].iter().all(|b| *b))
    }
}

/// Takes the colors of a texture for one triangle.
pub struct Sampler<'a> {
    level: &'a Image,
    /// The next smaller copy and its share.
    next: Option<(&'a Image, f32)>,
    footprint: Footprint,
    ends: bool,
}

impl Sampler<'_> {
    #[inline(always)]
    pub fn at(&self, u: f32, v: f32) -> Quad {
        let f = &self.footprint;
        if f.probes < 2 {
            return self.probe(u, v);
        }
        let mut sum = Quad::all(0.0);
        for i in 0..f.probes {
            let k = i as f32 - (f.probes - 1) as f32 * 0.5;
            sum = sum + self.probe(u + f.step[0] * k, v + f.step[1] * k);
        }
        Quad::new(sum.array().map(|s| s / f.probes as f32))
    }

    #[inline(always)]
    fn probe(&self, u: f32, v: f32) -> Quad {
        let a = bilinear(self.level, u, v);
        let c = match self.next {
            Some((next, t)) => {
                let b = bilinear(next, u, v);
                a + (b - a) * t
            }
            None => a,
        };
        let mut all = 1.0 / 255.0;
        if self.ends {
            let l = self.level;
            for (at, size) in [(u, l.width as f32), (v, l.height as f32)] {
                all *= (at.min(1.0 - at) * size + 0.5).clamp(0.0, 1.0);
            }
        }
        c * all
    }
}

/// The mean of the four pixels around a place, 0 to 255.
#[inline(always)]
fn bilinear(l: &Image, u: f32, v: f32) -> Quad {
    let (x, y) = (u * l.width as f32 - 0.5, v * l.height as f32 - 0.5);
    let (x0, y0) = (floor(x), floor(y));
    let (right, low) = (l.width as i32 - 1, l.height as i32 - 1);
    let column = |i: i32| i.clamp(0, right) as usize;
    let row = |i: i32| i.clamp(0, low) as usize * l.width;
    let (xa, xb) = (column(x0), column(x0.saturating_add(1)));
    let (ya, yb) = (row(y0), row(y0.saturating_add(1)));
    let [a, b, c, d] = [
        l.data[ya + xa],
        l.data[ya + xb],
        l.data[yb + xa],
        l.data[yb + xb],
    ];
    if [a, b, c, d].map(u32::from_ne_bytes) == [0; 4] {
        return Quad::all(0.0);
    }
    let (fx, fy) = (x - x0 as f32, y - y0 as f32);
    let share = |p: [u8; 4], w: f32| Quad::from_bytes(p) * w;
    share(a, (1.0 - fx) * (1.0 - fy))
        + share(b, fx * (1.0 - fy))
        + share(c, (1.0 - fx) * fy)
        + share(d, fx * fy)
}

/// The area of the texture that a pixel sees: an ellipse, taken as some round
/// probes in a row.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Footprint {
    /// Halvings of the texture's size at which a probe is one pixel.
    level: f32,
    probes: usize,
    /// From one probe to the next, in texture coordinates.
    step: [f32; 2],
}

/// More probes than this are not taken, as in graphics hardware.
const PROBES: f32 = 16.0;

impl Footprint {
    /// From the changes of u and v along x and y, and the size of the texture.
    fn new(d: [[f32; 2]; 2], size: [f32; 2]) -> Footprint {
        // A circle of one pixel becomes an ellipse whose axes come from the
        // singular values of the matrix [[a, b], [c, e]].
        let [a, b] = d[0].map(|v| v * size[0]);
        let [c, e] = d[1].map(|v| v * size[1]);
        let (xx, yy, xy) = (a * a + b * b, c * c + e * e, a * c + b * e);
        let root = ((xx - yy) * (xx - yy) * 0.25 + xy * xy).sqrt();
        let middle = (xx + yy) * 0.5;
        let long = (middle + root).sqrt();
        let short = (middle - root).max(0.0).sqrt();
        if long.is_nan() || long <= 1.0 {
            return Footprint::default();
        }
        let ratio = (long / short.max(1.0)).min(PROBES);
        // Slightly longer than wide is still round enough for one probe.
        let probes = (ratio - 0.2).ceil().max(1.0);
        // The direction of the long axis.
        let angle = 0.5 * (2.0 * xy).atan2(xx - yy);
        let step = long / probes;
        Footprint {
            level: short.max(long / PROBES).log2().max(0.0),
            probes: probes as usize,
            step: [angle.cos() * step / size[0], angle.sin() * step / size[1]],
        }
    }
}

/// Pixels x0..x1, y0..y1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub x0: usize,
    pub y0: usize,
    pub x1: usize,
    pub y1: usize,
}

impl Rect {
    pub fn is_empty(&self) -> bool {
        self.x0 >= self.x1 || self.y0 >= self.y1
    }

    pub fn intersect(&self, o: &Rect) -> Rect {
        Rect {
            x0: self.x0.max(o.x0),
            y0: self.y0.max(o.y0),
            x1: self.x1.min(o.x1),
            y1: self.y1.min(o.y1),
        }
    }

    /// The pixels a mesh can touch, within the bounds.
    pub fn around(points: &[[f32; 2]], bounds: &Rect) -> Rect {
        let mut lo = [f32::INFINITY; 2];
        let mut hi = [f32::NEG_INFINITY; 2];
        for p in points {
            for i in 0..2 {
                lo[i] = lo[i].min(p[i]);
                hi[i] = hi[i].max(p[i]);
            }
        }
        // Casts from float limit to the target's range; NaN becomes 0.
        let r = Rect {
            x0: lo[0].floor() as usize,
            y0: lo[1].floor() as usize,
            x1: hi[0].ceil() as usize,
            y1: hi[1].ceil() as usize,
        };
        r.intersect(bounds)
    }
}

/// Steps per pixel of the vertex grid.
const SUB: f32 = 256.0;
/// Coordinates beyond this are not drawn: products must fit 64 bits.
const LIMIT: f32 = 1e6;

pub struct Triangle {
    /// Pixel positions, y down.
    pub points: [[f32; 2]; 3],
    pub uv: [[f32; 2]; 3],
}

impl Triangle {
    /// Visit every pixel whose center is inside, with its texture coordinates.
    /// Pixels on a shared edge belong to exactly one of the two triangles.
    #[inline(always)]
    pub fn fill(&self, clip: &Rect, mut visit: impl FnMut(usize, usize, f32, f32)) {
        if self
            .points
            .iter()
            .flatten()
            .any(|v| v.is_nan() || v.abs() >= LIMIT)
        {
            return;
        }
        let mut p = self.points.map(|p| p.map(|v| (v * SUB).round() as i64));
        let mut uv = self.uv;
        let area = |p: &[[i64; 2]; 3]| {
            (p[1][0] - p[0][0]) * (p[2][1] - p[0][1]) - (p[1][1] - p[0][1]) * (p[2][0] - p[0][0])
        };
        let mut a = area(&p);
        if a == 0 {
            return;
        }
        if a < 0 {
            p.swap(1, 2);
            uv.swap(1, 2);
            a = -a;
        }
        let sub = SUB as i64;
        let pixel = |v: i64| v.div_euclid(sub).max(0) as usize;
        let min = |i: usize| p[0][i].min(p[1][i]).min(p[2][i]);
        let max = |i: usize| p[0][i].max(p[1][i]).max(p[2][i]);
        let r = Rect {
            x0: pixel(min(0)),
            y0: pixel(min(1)),
            x1: pixel(max(0)) + 1,
            y1: pixel(max(1)) + 1,
        }
        .intersect(clip);
        if r.is_empty() || max(0) < 0 || max(1) < 0 {
            return;
        }
        // Edge i is opposite to vertex i; its value is positive inside.
        let edge = |i: usize, x: i64, y: i64| {
            let (s, e) = (p[(i + 1) % 3], p[(i + 2) % 3]);
            let (dx, dy) = (e[0] - s[0], e[1] - s[1]);
            // With y down, the top and left edges own their pixels.
            let owns = dy < 0 || (dy == 0 && dx > 0);
            let value = dx * (y - s[1]) - dy * (x - s[0]);
            (value - i64::from(!owns), -dy * sub)
        };
        let inv = 1.0 / a as f64;
        for y in r.y0..r.y1 {
            let (cx, cy) = (r.x0 as i64 * sub + sub / 2, y as i64 * sub + sub / 2);
            let e = [0, 1, 2].map(|i| edge(i, cx, cy));
            // Columns where all three values are at least 0.
            let (mut from, mut to) = (0i64, (r.x1 - r.x0) as i64);
            for (v, step) in e {
                match step.signum() {
                    0 if v < 0 => to = 0,
                    0 => {}
                    1 => {
                        from =
                            from.max((-v).div_euclid(step) + i64::from((-v).rem_euclid(step) != 0))
                    }
                    _ => to = to.min(v.div_euclid(-step) + 1),
                }
            }
            if from >= to {
                continue;
            }
            let at = |i: usize, k: i64| ((e[i].0 + e[i].1 * k) as f64 * inv) as f32;
            let coord = |c: usize, k: i64| {
                let (w1, w2) = (at(1, k), at(2, k));
                uv[0][c] + (uv[1][c] - uv[0][c]) * w1 + (uv[2][c] - uv[0][c]) * w2
            };
            let (mut u, mut v) = (coord(0, from), coord(1, from));
            let n = (to - from) as f32;
            let (du, dv) = ((coord(0, to) - u) / n, (coord(1, to) - v) / n);
            for k in from..to {
                visit(r.x0 + k as usize, y, u, v);
                u += du;
                v += dv;
            }
        }
    }

    /// How the texture lies on the screen.
    pub fn footprint(&self, t: &Texture) -> Footprint {
        let (p, uv) = (&self.points, &self.uv);
        let side = |i: usize| [p[i][0] - p[0][0], p[i][1] - p[0][1]];
        let (a, b) = (side(1), side(2));
        let det = a[0] * b[1] - a[1] * b[0];
        if det == 0.0 {
            return Footprint::default();
        }
        // Texture coordinates per pixel to the right and down.
        let step = |c: usize| {
            let (u, v) = (uv[1][c] - uv[0][c], uv[2][c] - uv[0][c]);
            [(u * b[1] - v * a[1]) / det, (v * a[0] - u * b[0]) / det]
        };
        Footprint::new([step(0), step(1)], [t.width() as f32, t.height() as f32])
    }

    /// Whether the front shows, for a picture with y down.
    pub fn is_front(&self) -> bool {
        let p = &self.points;
        (p[1][0] - p[0][0]) * (p[2][1] - p[0][1]) - (p[1][1] - p[0][1]) * (p[2][0] - p[0][0]) > 0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blank_triangles_show_nothing() {
        // Little is drawn in a picture of odd size.
        let (w, h) = (237, 181);
        let mut image = Image::new(w, h);
        for y in 90..99 {
            image.data[y * w + 120..y * w + 131].fill([255; 4]);
        }
        let texture = Texture::new(image);
        let mut blank = 0;
        for i in 0..900 {
            let [x, y] = [i * 37 % 101, i * 53 % 103].map(|v| v as f32 / 110.0);
            let side = [0.02, 0.05, 0.1][i % 3];
            let zoom = [0.1, 0.5, 2.0][i / 3 % 3];
            let flat = [1.0, 0.2][i / 9 % 2];
            let uv = [[x, y], [x + side, y], [x, y + side]];
            let points = uv.map(|[u, v]| [u * w as f32 * zoom, v * h as f32 * zoom * flat]);
            let footprint = Triangle { points, uv }.footprint(&texture);
            if !texture.is_blank(&uv, &footprint) {
                continue;
            }
            blank += 1;
            let sampler = texture.sampler(&footprint);
            for (a, b) in (0..=20).flat_map(|a| (0..=20 - a).map(move |b| (a, b))) {
                let [u, v] = [(x, a), (y, b)].map(|(from, k)| from + side * k as f32 / 20.0);
                assert!(sampler.at(u, v).is_zero(), "{uv:?} {zoom} {flat}");
            }
        }
        assert!((300..900).contains(&blank), "{blank}");
    }

    #[test]
    fn neighbours_share_no_pixel_and_leave_no_gap() {
        // A fan around an inner point covers the square exactly once.
        let ring = [
            [0.0, 0.0],
            [7.0, 0.0],
            [16.0, 0.0],
            [16.0, 9.0],
            [16.0, 16.0],
            [3.0, 16.0],
            [0.0, 16.0],
        ];
        for center in [[8.0, 8.0], [7.5, 3.5], [3.25, 12.7], [8.5, 8.5]] {
            let mut hits = vec![0; 256];
            for i in 0..ring.len() {
                let points = [center, ring[i], ring[(i + 1) % ring.len()]];
                Triangle {
                    points,
                    uv: points.map(|p| p.map(|v| v / 16.0)),
                }
                .fill(
                    &Rect {
                        x0: 0,
                        y0: 0,
                        x1: 16,
                        y1: 16,
                    },
                    |x, y, u, v| {
                        hits[y * 16 + x] += 1;
                        assert!((u * 16.0 - x as f32 - 0.5).abs() < 0.01, "{x} {u}");
                        assert!((v * 16.0 - y as f32 - 0.5).abs() < 0.01, "{y} {v}");
                    },
                );
            }
            assert!(hits.iter().all(|&h| h == 1), "{center:?} {hits:?}");
        }
    }

    #[test]
    fn triangles_are_cut_at_the_border() {
        let points = [[-50.0, -40.0], [90.0, -10.0], [10.0, 200.0]];
        let mut n = 0;
        let clip = Rect {
            x0: 2,
            y0: 3,
            x1: 9,
            y1: 8,
        };
        Triangle { points, uv: points }.fill(&clip, |x, y, _, _| {
            assert!((2..9).contains(&x) && (3..8).contains(&y));
            n += 1;
        });
        assert_eq!(n, 35);
        let bad = [[f32::NAN, 0.0], [1.0, 0.0], [0.0, 1.0]];
        Triangle {
            points: bad,
            uv: bad,
        }
        .fill(&clip, |_, _, _, _| panic!("drawn"));
    }

    #[test]
    fn smaller_levels_are_means() {
        let mut i = Image::new(2, 2);
        i.data = vec![[0; 4], [100; 4], [200; 4], [100; 4]];
        let t = Texture::new(i);
        assert_eq!(t.levels[1].data, [[100; 4]]);
        let plain = Footprint::default();
        assert!((t.sampler(&plain).at(0.5, 0.5).array()[0] - 100.0 / 255.0).abs() < 1e-6);
        assert!((t.sampler(&plain).at(0.25, 0.25).array()[0]).abs() < 1e-6);
    }
}
