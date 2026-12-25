//! Places for pictures on a texture atlas, the way the reference finds them.

use l2d_project::affine::Affine;

pub(crate) struct Item {
    /// Size of the whole picture; larger ones are placed first.
    pub size: [f64; 2],
    /// What has to fit, in pixels of the picture: left, top, width, height.
    pub area: [f32; 4],
}

pub(crate) struct Rules {
    pub width: f64,
    pub height: f64,
    pub margin: f64,
    /// Without it the scale is chosen so that everything fits.
    pub scale: Option<f64>,
    pub rotate: bool,
}

/// Cells of this size are marked as taken.
const CELL: f64 = 8.0;

struct Sheet<'a> {
    items: &'a [Item],
    margin: [f64; 2],
    /// Cells of placed pictures with their margins: left, top, right, bottom.
    taken: Vec<[usize; 4]>,
    /// Width and height that are in use, with the free border.
    used: [f64; 2],
    places: Vec<Option<Affine>>,
    /// Boxes of placed pictures: left, top, right, bottom.
    boxes: Vec<[f64; 4]>,
}

impl Sheet<'_> {
    fn put(&mut self, i: usize, [x, y, w, h]: [f64; 4], turned: bool) {
        let [ax, ay, _, ah] = self.items[i].area.map(f64::from);
        let [mx, my] = self.margin;
        let place = if turned {
            Affine {
                m00: 0.0,
                m01: -1.0,
                m02: mx + x + ah + ay,
                m10: 1.0,
                m11: 0.0,
                m12: my + y - ax,
            }
        } else {
            Affine {
                m02: mx + x - ax,
                m12: my + y - ay,
                ..Affine::IDENTITY
            }
        };
        // The box is taken a little larger, in whole pixels.
        let [l, t, aw, ah] = self.items[i].area;
        let (l0, t0) = (f64::from(l).floor(), f64::from(t).floor());
        let r0 = f64::from(l + aw).ceil() + 0.5;
        let b0 = f64::from(t + ah).ceil() + 0.5;
        let corners = [[l0, t0], [r0, t0], [l0, b0], [r0, b0]].map(|p| place.apply_f64(p));
        let side = |k: usize, f: fn(f64, f64) -> f64, start: f64| {
            corners.iter().fold(start, |a, p| f(a, p[k]))
        };
        self.boxes.push([
            side(0, f64::min, f64::MAX),
            side(1, f64::min, f64::MAX),
            side(0, f64::max, f64::MIN),
            side(1, f64::max, f64::MIN),
        ]);
        self.places[i] = Some(place);

        let cell = |v: f64| ((v / CELL * 1024.0 + 0.5).floor() / 1024.0).ceil().max(0.0) as usize;
        self.taken
            .push([cell(x), cell(y), cell(x + w), cell(y + h)]);
        self.used = [self.used[0].max(x + w), self.used[1].max(y + h)];
    }

    /// A gap between the pictures that are there already.
    fn gap(&self, w: f64, h: f64) -> Option<[f64; 2]> {
        let mut y = CELL;
        while y < self.used[1] - h {
            let mut x = CELL;
            while x < self.used[0] - w {
                let (row, column) = ((y / CELL) as usize, (x / CELL) as usize);
                let marked =
                    |c: &&[usize; 4]| (c[0]..c[2]).contains(&column) && (c[1]..c[3]).contains(&row);
                let hit = |b: &&[f64; 4]| b[2] > x && b[3] > y && b[0] < x + w && b[1] < y + h;
                // What is in the way here is so up to its right end.
                if let Some(c) = self.taken.iter().find(marked) {
                    x = c[2] as f64 * CELL;
                } else if let Some(b) = self.boxes.iter().find(hit) {
                    x = ((b[2] / CELL).ceil() * CELL).max(x + CELL);
                } else {
                    return Some([x, y]);
                }
            }
            y += CELL;
        }
        None
    }
}

/// From pixels of each picture to pixels of the atlas; nothing for pictures
/// that do not fit. Also returns the scale.
pub(crate) fn layout(items: &[Item], r: &Rules) -> (Vec<Option<Affine>>, f64) {
    let area = |i: &Item| i.size[0] * i.size[1];
    let mut order: Vec<usize> = (0..items.len()).collect();
    order.sort_by(|a, b| area(&items[*b]).total_cmp(&area(&items[*a])));
    let side = items.iter().map(area).sum::<f64>().sqrt();
    let margin = |full: f64| (r.margin * 2.0 * side / full).trunc();
    let most = [r.width, r.height].map(|v| r.scale.map_or(f64::INFINITY, |s| v / s));
    let mut sheet = Sheet {
        items,
        margin: [margin(r.width), margin(r.height)],
        taken: Vec::new(),
        used: [CELL; 2],
        places: vec![None; items.len()],
        boxes: Vec::new(),
    };
    let shape = |used: [f64; 2]| used[0] / f64::from(used[1] as f32);
    let wanted = f64::from(r.width as f32 / r.height as f32);
    for i in order {
        let [_, _, w, h] = items[i].area.map(f64::from);
        let (mut w, mut h) = (w + 2.0 * sheet.margin[0], h + 2.0 * sheet.margin[1]);
        if let Some([x, y]) = sheet.gap(w, h) {
            sheet.put(i, [x, y, w, h], false);
            continue;
        }
        let used = sheet.used;
        // Below or to the right, whatever keeps the shape of the atlas.
        let below = shape(used) > wanted;
        let turned = r.rotate && if below { w * 1.3 < h } else { h * 1.3 < w };
        if turned {
            (w, h) = (h, w);
        }
        let (at, end) = if below {
            ([CELL, used[1]], [CELL + w, used[1] + h])
        } else {
            ([used[0], CELL], [used[0] + w, CELL + h])
        };
        if end[0] <= most[0] && end[1] <= most[1] {
            sheet.put(i, [at[0], at[1], w, h], turned);
        }
    }
    let used = sheet.used.map(|v| v + CELL);
    let scale = r.scale.unwrap_or_else(|| {
        let full = if shape(used) > wanted {
            r.width / used[0]
        } else {
            r.height / used[1]
        };
        full.min(1.0)
    });
    let scaled = |p: Affine| Affine::scale(scale, scale).after(&p);
    let places = sheet.places.into_iter().map(|p| p.map(scaled));
    (places.collect(), scale)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn items(sizes: &[(f32, f32)]) -> Vec<Item> {
        let one = |&(w, h): &(f32, f32)| Item {
            size: [f64::from(w), f64::from(h)],
            area: [0.0, 0.0, w, h],
        };
        sizes.iter().map(one).collect()
    }

    #[test]
    fn pictures_do_not_overlap_and_stay_inside() {
        let mut seed = 99u32;
        let mut random = |n: u32| {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            (seed >> 16) % n
        };
        for count in [1, 3, 20, 70] {
            let sizes: Vec<(f32, f32)> = (0..count)
                .map(|_| (4.0 + random(300) as f32, 4.0 + random(300) as f32))
                .collect();
            for (width, height) in [(1024.0, 1024.0), (2048.0, 512.0)] {
                let rules = Rules {
                    width,
                    height,
                    margin: 3.0,
                    scale: None,
                    rotate: true,
                };
                let (places, scale) = layout(&items(&sizes), &rules);
                let boxes: Vec<[f64; 4]> = places
                    .iter()
                    .zip(&sizes)
                    .map(|(p, (w, h))| {
                        let p = p.expect("everything fits");
                        let [a, b] =
                            [[0.0, 0.0], [f64::from(*w), f64::from(*h)]].map(|q| p.apply_f64(q));
                        [
                            a[0].min(b[0]),
                            a[1].min(b[1]),
                            a[0].max(b[0]),
                            a[1].max(b[1]),
                        ]
                    })
                    .collect();
                assert!(scale > 0.0 && scale <= 1.0);
                for (i, a) in boxes.iter().enumerate() {
                    assert!(
                        a[0] >= 0.0 && a[1] >= 0.0 && a[2] <= width && a[3] <= height,
                        "{a:?}"
                    );
                    for b in &boxes[..i] {
                        assert!(a[0] >= b[2] || b[0] >= a[2] || a[1] >= b[3] || b[1] >= a[3]);
                    }
                }
            }
        }
    }

    #[test]
    fn a_fixed_scale_leaves_out_what_does_not_fit() {
        let rules = Rules {
            width: 256.0,
            height: 256.0,
            margin: 0.0,
            scale: Some(1.0),
            rotate: false,
        };
        let (places, scale) = layout(
            &items(&[(200.0, 200.0), (180.0, 180.0), (20.0, 20.0)]),
            &rules,
        );
        assert_eq!(scale, 1.0);
        assert!(places[0].is_some() && places[1].is_none() && places[2].is_some());
    }
}
