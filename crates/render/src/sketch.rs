//! Lines, dots and labels on finished pictures.

use crate::Image;

/// Red, green, blue and opacity, not multiplied.
pub type Ink = [u8; 4];

/// Letters of 5 x 7 pixels, one number for each row, the left pixel highest.
#[rustfmt::skip]
const LETTERS: [(char, [u8; 7]); 70] = [
    ('#', [0x0a, 0x0a, 0x1f, 0x0a, 0x1f, 0x0a, 0x0a]),
    (',', [0x00, 0x00, 0x00, 0x00, 0x0c, 0x04, 0x08]),
    ('-', [0x00, 0x00, 0x00, 0x0e, 0x00, 0x00, 0x00]),
    ('.', [0x00, 0x00, 0x00, 0x00, 0x00, 0x0c, 0x0c]),
    ('/', [0x01, 0x01, 0x02, 0x04, 0x08, 0x10, 0x10]),
    ('0', [0x0e, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0e]),
    ('1', [0x04, 0x0c, 0x04, 0x04, 0x04, 0x04, 0x0e]),
    ('2', [0x0e, 0x11, 0x01, 0x06, 0x08, 0x10, 0x1f]),
    ('3', [0x1e, 0x01, 0x01, 0x0e, 0x01, 0x01, 0x1e]),
    ('4', [0x02, 0x06, 0x0a, 0x12, 0x1f, 0x02, 0x02]),
    ('5', [0x1f, 0x10, 0x1e, 0x01, 0x01, 0x11, 0x0e]),
    ('6', [0x06, 0x08, 0x10, 0x1e, 0x11, 0x11, 0x0e]),
    ('7', [0x1f, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08]),
    ('8', [0x0e, 0x11, 0x11, 0x0e, 0x11, 0x11, 0x0e]),
    ('9', [0x0e, 0x11, 0x11, 0x0f, 0x01, 0x02, 0x0c]),
    (':', [0x00, 0x0c, 0x0c, 0x00, 0x0c, 0x0c, 0x00]),
    ('=', [0x00, 0x00, 0x1f, 0x00, 0x1f, 0x00, 0x00]),
    ('A', [0x0e, 0x11, 0x11, 0x1f, 0x11, 0x11, 0x11]),
    ('B', [0x1e, 0x11, 0x11, 0x1e, 0x11, 0x11, 0x1e]),
    ('C', [0x0e, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0e]),
    ('D', [0x1e, 0x11, 0x11, 0x11, 0x11, 0x11, 0x1e]),
    ('E', [0x1f, 0x10, 0x10, 0x1e, 0x10, 0x10, 0x1f]),
    ('F', [0x1f, 0x10, 0x10, 0x1e, 0x10, 0x10, 0x10]),
    ('G', [0x0e, 0x11, 0x10, 0x17, 0x11, 0x11, 0x0f]),
    ('H', [0x11, 0x11, 0x11, 0x1f, 0x11, 0x11, 0x11]),
    ('I', [0x0e, 0x04, 0x04, 0x04, 0x04, 0x04, 0x0e]),
    ('J', [0x07, 0x02, 0x02, 0x02, 0x02, 0x12, 0x0c]),
    ('K', [0x11, 0x12, 0x14, 0x18, 0x14, 0x12, 0x11]),
    ('L', [0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x1f]),
    ('M', [0x11, 0x1b, 0x15, 0x15, 0x11, 0x11, 0x11]),
    ('N', [0x11, 0x19, 0x15, 0x13, 0x11, 0x11, 0x11]),
    ('O', [0x0e, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0e]),
    ('P', [0x1e, 0x11, 0x11, 0x1e, 0x10, 0x10, 0x10]),
    ('Q', [0x0e, 0x11, 0x11, 0x11, 0x15, 0x12, 0x0d]),
    ('R', [0x1e, 0x11, 0x11, 0x1e, 0x14, 0x12, 0x11]),
    ('S', [0x0f, 0x10, 0x10, 0x0e, 0x01, 0x01, 0x1e]),
    ('T', [0x1f, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04]),
    ('U', [0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0e]),
    ('V', [0x11, 0x11, 0x11, 0x11, 0x11, 0x0a, 0x04]),
    ('W', [0x11, 0x11, 0x11, 0x15, 0x15, 0x15, 0x0a]),
    ('X', [0x11, 0x11, 0x0a, 0x04, 0x0a, 0x11, 0x11]),
    ('Y', [0x11, 0x11, 0x0a, 0x04, 0x04, 0x04, 0x04]),
    ('Z', [0x1f, 0x01, 0x02, 0x04, 0x08, 0x10, 0x1f]),
    ('_', [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x1f]),
    ('a', [0x00, 0x00, 0x0e, 0x01, 0x0f, 0x11, 0x0f]),
    ('b', [0x10, 0x10, 0x1e, 0x11, 0x11, 0x11, 0x1e]),
    ('c', [0x00, 0x00, 0x0f, 0x10, 0x10, 0x10, 0x0f]),
    ('d', [0x01, 0x01, 0x0f, 0x11, 0x11, 0x11, 0x0f]),
    ('e', [0x00, 0x00, 0x0e, 0x11, 0x1f, 0x10, 0x0e]),
    ('f', [0x06, 0x09, 0x08, 0x1c, 0x08, 0x08, 0x08]),
    ('g', [0x00, 0x00, 0x0f, 0x11, 0x0f, 0x01, 0x0e]),
    ('h', [0x10, 0x10, 0x1e, 0x11, 0x11, 0x11, 0x11]),
    ('i', [0x04, 0x00, 0x0c, 0x04, 0x04, 0x04, 0x0e]),
    ('j', [0x02, 0x00, 0x06, 0x02, 0x02, 0x12, 0x0c]),
    ('k', [0x10, 0x10, 0x12, 0x14, 0x18, 0x14, 0x12]),
    ('l', [0x0c, 0x04, 0x04, 0x04, 0x04, 0x04, 0x0e]),
    ('m', [0x00, 0x00, 0x1a, 0x15, 0x15, 0x15, 0x15]),
    ('n', [0x00, 0x00, 0x1e, 0x11, 0x11, 0x11, 0x11]),
    ('o', [0x00, 0x00, 0x0e, 0x11, 0x11, 0x11, 0x0e]),
    ('p', [0x00, 0x00, 0x1e, 0x11, 0x1e, 0x10, 0x10]),
    ('q', [0x00, 0x00, 0x0f, 0x11, 0x0f, 0x01, 0x01]),
    ('r', [0x00, 0x00, 0x16, 0x19, 0x10, 0x10, 0x10]),
    ('s', [0x00, 0x00, 0x0f, 0x10, 0x0e, 0x01, 0x1e]),
    ('t', [0x08, 0x08, 0x1c, 0x08, 0x08, 0x09, 0x06]),
    ('u', [0x00, 0x00, 0x11, 0x11, 0x11, 0x11, 0x0f]),
    ('v', [0x00, 0x00, 0x11, 0x11, 0x11, 0x0a, 0x04]),
    ('w', [0x00, 0x00, 0x11, 0x11, 0x15, 0x15, 0x0a]),
    ('x', [0x00, 0x00, 0x11, 0x0a, 0x04, 0x0a, 0x11]),
    ('y', [0x00, 0x00, 0x11, 0x11, 0x0f, 0x01, 0x0e]),
    ('z', [0x00, 0x00, 0x1f, 0x02, 0x04, 0x08, 0x1f]),
];

/// Pixels between the beginnings of two letters, and the height of a label.
const LETTER: [usize; 2] = [6, 9];

impl Image {
    /// Put some ink on a pixel, as much as `share` says.
    fn ink(&mut self, x: usize, y: usize, ink: Ink, share: f32) {
        let a = f32::from(ink[3]) / 255.0 * share;
        let p = &mut self.data[y * self.width + x];
        for i in 0..4 {
            let new = if i == 3 { 255.0 } else { f32::from(ink[i]) };
            p[i] = (new * a + f32::from(p[i]) * (1.0 - a) + 0.5) as u8;
        }
    }

    /// Go over the pixels near a box. `share` gets the middle of each.
    fn near(&mut self, [x0, y0, x1, y1]: [f32; 4], ink: Ink, share: impl Fn([f32; 2]) -> f32) {
        // Casts from float limit to the target's range; NaN becomes 0.
        let from = [x0, y0].map(|v| (v - 1.0).floor() as usize);
        let to = [
            ((x1 + 1.0).ceil() as usize).min(self.width),
            ((y1 + 1.0).ceil() as usize).min(self.height),
        ];
        for y in from[1]..to[1] {
            for x in from[0]..to[0] {
                let s = share([x as f32 + 0.5, y as f32 + 0.5]);
                if s > 0.0 {
                    self.ink(x, y, ink, s.min(1.0));
                }
            }
        }
    }

    /// A straight line with round ends.
    pub fn line(&mut self, a: [f32; 2], b: [f32; 2], width: f32, ink: Ink) {
        let half = width / 2.0;
        let d = [b[0] - a[0], b[1] - a[1]];
        let long = d[0] * d[0] + d[1] * d[1];
        // Long slanted lines have large boxes with little in them.
        let steps = ((long.sqrt() / 64.0).ceil() as usize).clamp(1, 1000);
        for i in 0..steps {
            let [t0, t1] = [i, i + 1].map(|i| i as f32 / steps as f32);
            let p = [a[0] + d[0] * t0, a[1] + d[1] * t0];
            let q = [a[0] + d[0] * t1, a[1] + d[1] * t1];
            let area = [
                p[0].min(q[0]) - half,
                p[1].min(q[1]) - half,
                p[0].max(q[0]) + half,
                p[1].max(q[1]) + half,
            ];
            self.near(area, ink, |c| {
                let v = [c[0] - a[0], c[1] - a[1]];
                let along = match long > 0.0 {
                    true => ((v[0] * d[0] + v[1] * d[1]) / long).clamp(0.0, 1.0),
                    false => 0.0,
                };
                // Each pixel belongs to one piece only.
                if (along < t0 && i > 0) || (along >= t1 && i + 1 < steps) {
                    return 0.0;
                }
                half + 0.5 - (v[0] - d[0] * along).hypot(v[1] - d[1] * along)
            });
        }
    }

    pub fn dot(&mut self, [x, y]: [f32; 2], radius: f32, ink: Ink) {
        let area = [x - radius, y - radius, x + radius, y + radius];
        self.near(area, ink, |c| radius + 0.5 - (c[0] - x).hypot(c[1] - y));
    }

    pub fn ring(&mut self, [x, y]: [f32; 2], radius: f32, width: f32, ink: Ink) {
        let out = radius + width / 2.0;
        self.near([x - out, y - out, x + out, y + out], ink, |c| {
            width / 2.0 + 0.5 - ((c[0] - x).hypot(c[1] - y) - radius).abs()
        });
    }

    /// Width and height of a label.
    pub fn label_size(text: &str, scale: usize) -> [usize; 2] {
        [
            (text.chars().count() * LETTER[0] + 1) * scale,
            LETTER[1] * scale,
        ]
    }

    /// A word on a plain ground, at its left top corner. It moves as far as
    /// needed to stay in the picture. Letters without a shape become boxes.
    pub fn label(&mut self, at: [f32; 2], text: &str, scale: usize, ink: Ink, ground: Ink) {
        let size = Self::label_size(text, scale);
        let most = [self.width, self.height];
        let [x0, y0] =
            [0, 1].map(|i| (at[i].max(0.0) as usize).min(most[i].saturating_sub(size[i])));
        for y in y0..(y0 + size[1]).min(most[1]) {
            for x in x0..(x0 + size[0]).min(most[0]) {
                self.ink(x, y, ground, 1.0);
            }
        }
        for (i, c) in text.chars().enumerate() {
            let known = LETTERS.iter().find(|(l, _)| *l == c);
            let rows = match known {
                Some((_, rows)) => *rows,
                None if c == ' ' => continue,
                None => [31, 17, 17, 17, 17, 17, 31],
            };
            for (r, row) in rows.iter().enumerate() {
                for k in (0..5).filter(|k| row >> (4 - k) & 1 == 1) {
                    for (dy, dx) in (0..scale * scale).map(|n| (n / scale, n % scale)) {
                        let x = x0 + (i * LETTER[0] + 1 + k) * scale + dx;
                        let y = y0 + (r + 1) * scale + dy;
                        if x < most[0] && y < most[1] {
                            self.ink(x, y, ink, 1.0);
                        }
                    }
                }
            }
        }
    }

    /// Give everything one color; the light and the dark stay a little.
    pub fn tinted(mut self, [r, g, b]: [u8; 3]) -> Image {
        for p in &mut self.data {
            let light = (u32::from(p[0]) * 3 + u32::from(p[1]) * 6 + u32::from(p[2])) / 10;
            let a = u32::from(p[3]);
            for (c, own) in p.iter_mut().zip([r, g, b]) {
                *c = ((light + 2 * u32::from(own) * a / 255) / 3) as u8;
            }
        }
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: Ink = [255, 0, 0, 255];

    #[test]
    fn lines_cover_what_they_should() {
        let mut i = Image::new(200, 20);
        i.line([10.0, 10.0], [190.0, 10.0], 4.0, RED);
        let at = |x: usize, y: usize| i.data[y * 200 + x];
        for x in 10..190 {
            assert_eq!(at(x, 8), RED, "{x}");
            assert_eq!(at(x, 11), RED);
            assert_eq!(at(x, 6), [0; 4]);
            assert_eq!(at(x, 13), [0; 4]);
        }
        assert_eq!(at(5, 10), [0; 4]);
        // Half covered lines are equally strong everywhere.
        let mut i = Image::new(200, 200);
        i.line([0.0, 0.0], [200.0, 200.0], 1.0, [255, 0, 0, 128]);
        let middle: Vec<u8> = (10..190).map(|k| i.data[k * 201][3]).collect();
        assert!(middle.iter().all(|a| *a == middle[0]), "{middle:?}");
    }

    #[test]
    fn labels_stay_inside() {
        let mut i = Image::new(20, 10);
        i.label([500.0, -5.0], "I", 1, RED, [0, 0, 0, 255]);
        // The label is 7 x 9 pixels at the right side.
        assert_eq!(i.data[12], [0; 4]);
        assert_eq!(i.data[13], [0, 0, 0, 255]);
        assert_eq!(i.data[20 + 16], RED);
        i.label([0.0, 0.0], "much too long for this", 3, RED, RED);
        Image::new(1, 1).line([f32::NAN, 0.0], [1e9, 1e9], 1.0, RED);
    }
}
