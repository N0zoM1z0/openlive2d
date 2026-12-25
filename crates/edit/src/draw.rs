//! Drawing pictures onto a texture atlas, step by step like the reference and
//! the library it draws with: whole numbers, fixed point steps, a sharp edge.

use l2d_project::affine::Affine;
use l2d_project::texture::Picture;

/// a * b / 255
fn mul(a: u32, b: u32) -> u32 {
    ((u64::from(a) * 0x10101 * u64::from(b) + 0x80_0000) >> 24) as u32
}

/// c / a in units of 255
fn div(a: u32, c: u32) -> u32 {
    if c >= a {
        return 255;
    }
    let step = ((255u64 << 24) + u64::from(a) / 2) / u64::from(a);
    ((0x80_0000 + u64::from(c) * step) >> 24) as u32
}

/// Give nearly transparent pixels the color of the last one before them, for
/// three pixels; others become gray.
pub(crate) fn extend(p: &mut Picture) {
    fn line(pixels: &mut [[u8; 4]], places: impl Iterator<Item = usize>, first: bool) {
        let (mut last, mut run) = (None, 0);
        for i in places {
            let p = &mut pixels[i];
            if p[3] > 3 {
                last = Some([p[0], p[1], p[2]]);
                run = 0;
                continue;
            }
            match last.filter(|_| run < 3) {
                Some([r, g, b]) => {
                    *p = [r, g, b, p[3]];
                    run += usize::from(p[3] == 0);
                }
                None if first => *p = [128, 128, 128, 0],
                None => {}
            }
        }
    }
    let (w, h) = (p.width, p.height);
    for y in 0..h {
        line(&mut p.pixels, y * w..(y + 1) * w, true);
        line(&mut p.pixels, (y * w..(y + 1) * w).rev(), false);
    }
    for x in 0..w {
        line(&mut p.pixels, (0..h).map(|y| y * w + x), false);
        line(&mut p.pixels, (0..h).rev().map(|y| y * w + x), false);
    }
}

/// Smaller by whole numbers, with two empty pixels around.
fn reduced(p: &Picture, kx: usize, ky: usize) -> Picture {
    let (w, h) = (p.width.div_ceil(kx), p.height.div_ceil(ky));
    let mut out = Picture {
        width: w + 4,
        height: h + 4,
        pixels: vec![[0; 4]; (w + 4) * (h + 4)],
    };
    for y in 0..h {
        for x in 0..w {
            let mut sum = [0u32; 4];
            for row in y * ky..((y + 1) * ky).min(p.height) {
                for &[r, g, b, a] in &p.pixels[row * p.width..][x * kx..((x + 1) * kx).min(p.width)]
                {
                    let a = u32::from(a);
                    for (s, c) in sum.iter_mut().zip([r, g, b]) {
                        *s += u32::from(c) * a / 255;
                    }
                    sum[3] += a;
                }
            }
            let [r, g, b, a] = sum;
            if a > 0 {
                let c = [r * 255 / a, g * 255 / a, b * 255 / a, a / (kx * ky) as u32];
                out.pixels[(y + 2) * out.width + x + 2] = c.map(|v| v as u8);
            }
        }
    }
    out
}

/// The same size, with two empty pixels around.
fn bordered(p: &Picture) -> Picture {
    let mut inner = p.clone();
    extend(&mut inner);
    let mut out = Picture {
        width: p.width + 4,
        height: p.height + 4,
        pixels: vec![[255, 255, 255, 0]; (p.width + 4) * (p.height + 4)],
    };
    for (i, &[r, g, b, a]) in inner.pixels.iter().enumerate().filter(|(_, p)| p[3] > 0) {
        let (x, y) = (i % p.width + 2, i / p.width + 2);
        let c = match a {
            255 => [r, g, b],
            // There and back again, which loses a little.
            _ => [r, g, b].map(|c| div(a.into(), mul(a.into(), c.into())) as u8),
        };
        out.pixels[y * out.width + x] = [c[0], c[1], c[2], a];
    }
    extend(&mut out);
    out
}

/// Weights of the four pixels around a place, in units of 256.
struct Cubic([i64; 513]);

impl Cubic {
    fn new() -> Self {
        let a = -0.5f64;
        let mut t = [0i64; 513];
        for (i, v) in t.iter_mut().enumerate().take(384) {
            let x = i as f64 / 256.0;
            *v = if i < 256 {
                (256.0 * (((a + 2.0) * x - (a + 3.0)) * x * x + 1.0)) as i64
            } else {
                (256.0 * (((a * x - 5.0 * a) * x + 8.0 * a) * x - 4.0 * a)) as i64
            };
        }
        t[384] = (256 - 2 * t[128]) / 2;
        for i in 385..513 {
            t[i] = 256 - (t[512 - i] + t[i - 256] + t[768 - i]);
        }
        Cubic(t)
    }

    fn weights(&self, f: usize) -> [i64; 4] {
        [self.0[256 + f], self.0[f], self.0[256 - f], self.0[512 - f]]
    }
}

pub(crate) struct Sheet {
    pub picture: Picture,
    cubic: Cubic,
}

impl Sheet {
    pub fn new(width: usize, height: usize) -> Self {
        Sheet {
            picture: Picture {
                width,
                height,
                pixels: vec![[0; 4]; width * height],
            },
            cubic: Cubic::new(),
        }
    }

    pub fn finish(mut self) -> Picture {
        extend(&mut self.picture);
        self.picture
    }

    /// Draw a picture where `place` puts its pixels.
    pub fn draw(&mut self, p: &Picture, place: &Affine) {
        let m = place;
        let sx = m.m00.hypot(m.m10);
        if sx == 0.0 || p.width == 0 || p.height == 0 {
            return;
        }
        let sy = ((m.m00 * m.m11 - m.m01 * m.m10) / sx).abs();
        if sy == 0.0 {
            return;
        }
        let (mut from, kx, ky) = if sx.min(sy) > 0.45 {
            (bordered(p), 1, 1)
        } else {
            let times = |s: f64| {
                let mut k = 1;
                while s < 0.45 / k as f64 {
                    k *= 2;
                }
                k
            };
            let (kx, ky) = (times(sx), times(sy));
            (reduced(p, kx, ky), kx, ky)
        };
        extend(&mut from);
        let shift = Affine {
            m02: -2.0,
            m12: -2.0,
            ..Affine::IDENTITY
        };
        let m = m.after(&Affine::scale(kx as f64, ky as f64)).after(&shift);
        let Some(back) = m.inverse() else { return };

        let (fw, fh) = (from.width as f64, from.height as f64);
        let corners = [[0.0, 0.0], [fw, 0.0], [0.0, fh], [fw, fh]].map(|c| m.apply_f64(c));
        let range = |k: usize, full: usize| {
            let low = corners.iter().map(|c| c[k]).fold(f64::MAX, f64::min);
            let high = corners.iter().map(|c| c[k]).fold(f64::MIN, f64::max);
            low.floor().max(0.0) as usize..(high.ceil().max(0.0) as usize).min(full)
        };
        let (columns, rows) = (range(0, self.picture.width), range(1, self.picture.height));
        // A whole number of pixels to the side is a plain copy.
        let near = |a: f64, b: f64| (a - b).abs() < 1e-4;
        let plain = m.m00 == 1.0 && m.m11 == 1.0 && m.m01 == 0.0 && m.m10 == 0.0;
        let plain = plain && near(m.m02, m.m02.round()) && near(m.m12, m.m12.round());

        let fixed = |v: f64| (v * 4_294_967_296.0).floor() as i64;
        let start = [columns.start as f64 + 0.5, rows.start as f64 + 0.5];
        let first = back.apply_f64(start).map(fixed);
        let steps = [back.m00, back.m01, back.m10, back.m11].map(fixed);
        let (w, h) = (from.width as i64, from.height as i64);
        for y in rows.clone() {
            for x in columns.clone() {
                let source = if plain {
                    let sx = x as i64 - m.m02.round() as i64;
                    let sy = y as i64 - m.m12.round() as i64;
                    if !(0..w).contains(&sx) || !(0..h).contains(&sy) {
                        continue;
                    }
                    from.pixels[(sy * w + sx) as usize].map(u32::from)
                } else {
                    let (i, j) = ((x - columns.start) as i64, (y - rows.start) as i64);
                    let sx = first[0] + i * steps[0] + j * steps[1];
                    let sy = first[1] + i * steps[2] + j * steps[3];
                    if !(0..w).contains(&(sx >> 32)) || !(0..h).contains(&(sy >> 32)) {
                        continue;
                    }
                    self.sample(&from, sx - (1 << 31), sy - (1 << 31))
                };
                self.cover(y * self.picture.width + x, source);
            }
        }
    }

    /// Color with cubic weights, alpha between the four nearest pixels.
    fn sample(&self, from: &Picture, sx: i64, sy: i64) -> [u32; 4] {
        let (x, y) = (sx >> 32, sy >> 32);
        let (fx, fy) = ((sx >> 24) & 255, (sy >> 24) & 255);
        let at = |dx: i64, dy: i64| {
            let x = (x + dx).clamp(0, from.width as i64 - 1) as usize;
            let y = (y + dy).clamp(0, from.height as i64 - 1) as usize;
            from.pixels[y * from.width + x].map(i64::from)
        };
        let (wx, wy) = (
            self.cubic.weights(fx as usize),
            self.cubic.weights(fy as usize),
        );
        let mut sum = [1i64 << 15; 3];
        for (j, wy) in wy.iter().enumerate() {
            for (i, wx) in wx.iter().enumerate() {
                let p = at(i as i64 - 1, j as i64 - 1);
                for (s, c) in sum.iter_mut().zip(p) {
                    *s += c * wx * wy;
                }
            }
        }
        let [r, g, b] = sum.map(|s| (s >> 16).clamp(0, 255) as u32);
        let between = |a: i64, b: i64, f: i64| a * 256 + (b - a) * f;
        let upper = between(at(0, 0)[3], at(1, 0)[3], fx);
        let lower = between(at(0, 1)[3], at(1, 1)[3], fx);
        let a = (between(upper, lower, fy) + 0x8000) >> 16;
        [r, g, b, a as u32]
    }

    fn cover(&mut self, i: usize, [r, g, b, s]: [u32; 4]) {
        let to = &mut self.picture.pixels[i];
        match s {
            0 => {}
            255 => *to = [r, g, b, 255].map(|v| v as u8),
            _ => {
                let below = to.map(u32::from);
                let d = mul(255 - s, below[3]);
                let all = s + d;
                for (k, c) in [r, g, b].into_iter().enumerate() {
                    let v = mul(s, c) + mul(d, below[k]);
                    let v = if all < 255 { div(all, v) } else { v.min(255) };
                    to[k] = v as u8;
                }
                to[3] = all.min(255) as u8;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_that_is_only_moved_stays_as_it_is() {
        let p = Picture {
            width: 5,
            height: 4,
            pixels: (0..20).map(|i| [i * 9, 200 - i, 7, 255]).collect(),
        };
        let mut sheet = Sheet::new(16, 16);
        let place = Affine {
            m02: 6.0,
            m12: 3.0,
            ..Affine::IDENTITY
        };
        sheet.draw(&p, &place);
        let out = sheet.finish();
        for y in 0..4 {
            for x in 0..5 {
                assert_eq!(out.pixels[(y + 3) * 16 + x + 6], p.pixels[y * 5 + x]);
            }
        }
        // Colors go on around it, but nothing can be seen there.
        assert_eq!(out.pixels[3 * 16 + 5], [0, 200, 7, 0]);
    }

    #[test]
    fn a_plain_color_stays_plain_at_any_size() {
        for (scale, turn) in [(0.7, 0.0), (0.2, 0.5), (1.6, 1.0)] {
            let p = Picture {
                width: 60,
                height: 40,
                pixels: vec![[10, 120, 230, 255]; 2400],
            };
            let (sin, cos) = f64::sin_cos(turn);
            let place = Affine {
                m00: cos * scale,
                m01: -sin * scale,
                m02: 60.0,
                m10: sin * scale,
                m11: cos * scale,
                m12: 20.0,
            };
            let mut sheet = Sheet::new(160, 140);
            sheet.draw(&p, &place);
            let seen: Vec<[u8; 4]> = sheet
                .finish()
                .pixels
                .into_iter()
                .filter(|p| p[3] > 0)
                .collect();
            let area = seen.iter().map(|p| f64::from(p[3]) / 255.0).sum::<f64>();
            assert!((area - 2400.0 * scale * scale).abs() < 40.0, "{area}");
            // The border mixes with what lies around the picture, like in the
            // reference; the rest has to stay as it is.
            let mut full = seen.iter().filter(|p| p[3] == 255);
            assert!(full.clone().count() > 40);
            let off = |p: &&[u8; 4]| {
                let mut all = p.iter().zip([10u8, 120, 230]);
                all.any(|(a, b)| a.abs_diff(b) > 1)
            };
            let other = full.find(off);
            assert_eq!(other, None, "{scale} {turn}");
        }
    }
}
