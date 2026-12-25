//! Swinging forms for warp deformers, for hair and cloth: at the ends of a
//! parameter the far side of the lattice swings out on a bow, the near side
//! stays. Rules: `docs/reverse-engineering/19-animation-editing.md`, 4.1.

use crate::{Editor, Error, Keys, fail};

type P = [f64; 2];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Side {
    #[default]
    Top,
    Right,
    Bottom,
    Left,
}

/// How far one end of the parameter swings.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Swing {
    /// Percent of the length of the warp: to the side, and towards the root.
    pub reach: [f32; 2],
    /// Above 0 the far side gets wider, below 0 narrower.
    pub widen: f32,
    /// 1 bends evenly, more only near the tip.
    pub decay: f64,
}

impl Default for Swing {
    fn default() -> Self {
        Swing {
            reach: [8.0, 6.0],
            widen: 0.0,
            decay: 3.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Sway {
    /// At the lowest and at the highest key.
    pub ends: [Swing; 2],
    /// The side that stays.
    pub root: Side,
    pub flip: bool,
}

impl Editor {
    /// Make the forms of a warp deformer at three keys of a parameter. Keys
    /// are added when there are none. Returns the keys.
    pub fn sway(&mut self, warp: &str, parameter: &str, s: &Sway) -> Result<[f32; 3], Error> {
        let n = self.thing(warp)?;
        if self.tag(n) != "CWarpDeformerSource" {
            return fail(format!("{warp} is no warp deformer"));
        }
        let p = self.parameter(parameter)?;
        let guid = self.guid(p, "guid").to_owned();
        let blend = self.is_blend(p);
        for e in s.ends {
            let known = e.reach.iter().all(|v| v.is_finite()) && e.widen.is_finite();
            if !known || e.decay.is_nan() || e.decay <= 0.0 {
                return fail("a swing needs numbers, and a decay above 0");
            }
        }
        let read = |e: &Self| -> Vec<f32> {
            if !blend {
                let b = e.binding(n, &guid);
                return b.map(|b| e.keys_of(b)).unwrap_or_default();
            }
            let all = e.blend_targets(n).into_iter();
            let mine = all.filter(|t| e.guid(*t, "parameterGuid") == guid);
            let mut keys: Vec<f32> = mine.filter_map(|t| e.number(t, "keyValue").ok()).collect();
            if !keys.is_empty() {
                keys.push(0.0);
            }
            keys.sort_by(f32::total_cmp);
            keys.dedup();
            keys
        };
        if read(self).is_empty() {
            let how = match blend {
                true => {
                    let ends = [self.number(p, "minValue")?, self.number(p, "maxValue")?];
                    Keys::At(ends.to_vec())
                }
                false => Keys::Three,
            };
            self.add_keys(warp, parameter, &how)?;
        }
        let keys = <[f32; 3]>::try_from(read(self)).map_err(|k| {
            Error(format!(
                "{warp} has keys at {k:?} of {parameter}; swinging needs three"
            ))
        })?;
        if blend && keys[1] != 0.0 {
            return fail(format!("{warp} needs keys on both sides of 0"));
        }

        let size: [usize; 2] = [self.number(n, "col")?, self.number(n, "row")?];
        let defaults = self.defaults()?;
        // What is above stays at its defaults, also when it moves with the
        // same parameter: the swing comes on top of that movement.
        let parent = self.parent_deformer(n);
        let space = parent.map(|d| self.space(d, &defaults)).transpose()?;
        for (i, key) in [(0, keys[0]), (1, keys[2])] {
            let at = [(parameter.to_owned(), key)];
            for (mut values, form) in self.forms_at(n, &at)? {
                values.insert(guid.clone(), keys[1]);
                let mut rest = match blend {
                    true => self.posed(n, &defaults)?,
                    false => self.posed(n, &values)?,
                }
                .positions;
                if let Some(s) = &space {
                    s.to_canvas(&mut rest);
                }
                let rest = rest.as_chunks::<2>().0.iter();
                let rest: Vec<P> = rest.map(|p| p.map(f64::from)).collect();
                let points = swing(&rest, size, &s.ends[i], s.root, s.flip != (i == 0));
                let mut points: Vec<f32> = points.iter().flatten().map(|v| *v as f32).collect();
                if let Some(s) = &space {
                    s.from_canvas(&mut points);
                }
                self.put_points(form, &points);
            }
        }
        Ok(keys)
    }
}

/// A lattice of `cols` by `rows` cells with its far side swung out.
fn swing(rest: &[P], [cols, rows]: [usize; 2], s: &Swing, root: Side, mirror: bool) -> Vec<P> {
    let (wide, high) = (cols + 1, rows + 1);
    let corner = |c: usize, r: usize| rest[r * wide + c];
    let [tl, tr, bl, br] = [
        corner(0, 0),
        corner(cols, 0),
        corner(0, rows),
        corner(cols, rows),
    ];
    let away = |a: P, b: P| [b[0] - a[0], b[1] - a[1]];
    let size = |v: P| v[0].hypot(v[1]);
    let across = matches!(root, Side::Left | Side::Right);
    let (mut w, mut h) = (size(away(tl, tr)), size(away(tr, br)));
    // Points along the side that stays, and rows of points away from it.
    let (mut along, mut out) = (wide, high);
    if across {
        (w, h) = (h, w);
        (along, out) = (out, along);
    }

    let x = (h * f64::from(s.reach[0]) / 100.0).max(5.0);
    let y = -(h * f64::from(s.reach[1]) / 100.0);
    let radius = x.hypot(y);
    let start = -0.15 * y;
    let place = |j: usize| j as f64 / (along - 1) as f64;
    let mut ys: Vec<f64> = (0..along)
        .map(|j| start + place(j).powf(1.3) * (y - start))
        .collect();
    let mut xs: Vec<f64> = ys
        .iter()
        .map(|y| (radius * radius - y * y).sqrt())
        .collect();
    let cell = w / (along - 1) as f64;
    for j in (1..along).rev() {
        xs[j - 1] = xs[j - 1].min(cell + xs[j]);
    }
    let wider = match f64::from(s.widen) {
        e if e >= 0.0 => w * (1.0 + e / 10.0),
        e => w / (1.0 - e / 10.0),
    };
    for (j, x) in xs.iter_mut().enumerate() {
        *x += (2.0 * place(j) - 1.0) * (wider - w) / 2.0;
    }
    let edge = match root {
        Side::Top => away(tl, tr),
        Side::Right => away(tr, br),
        Side::Bottom => away(br, bl),
        Side::Left => away(bl, tl),
    };
    let angle = edge[1].atan2(edge[0]);
    let (sin, cos) = if mirror { -angle } else { angle }.sin_cos();
    for (x, y) in xs.iter_mut().zip(&mut ys) {
        (*x, *y) = (*x * cos - *y * sin, *x * sin + *y * cos);
    }
    if mirror {
        xs.reverse();
        ys.reverse();
        xs.iter_mut().for_each(|x| *x = -*x);
    }

    let mut ways: Vec<P> = Vec::with_capacity(rest.len());
    for r in 0..high {
        for c in 0..wide {
            let (i, j) = match root {
                Side::Top => (r, c),
                Side::Right => (cols - c, r),
                Side::Bottom => (rows - r, cols - c),
                Side::Left => (c, rows - r),
            };
            let k = (i as f64 / (out - 1) as f64).powf(s.decay);
            ways.push([xs[j] * k, ys[j] * k]);
        }
    }
    let (a, b) = (away(tl, tr), away(tr, br));
    if a[0] * b[1] - a[1] * b[0] < 0.0 {
        // Seen from behind.
        for row in ways.chunks_mut(wide) {
            row.reverse();
            row.iter_mut().for_each(|p| *p = [-p[0], -p[1]]);
        }
    }
    let mut points: Vec<P> = rest
        .iter()
        .zip(&ways)
        .map(|(p, d)| [p[0] + d[0], p[1] + d[1]])
        .collect();
    settle(&mut points, wide, high);
    points
}

/// Keep neighbours from changing sides.
fn settle(points: &mut [P], wide: usize, high: usize) {
    let mut group = |at: [usize; 4], axis: usize| {
        let [a, b, c, d] = at.map(|i| points[i]);
        let side = |p: P| (d[0] - a[0]) * (p[1] - a[1]) - (d[1] - a[1]) * (p[0] - a[0]);
        if side(b) * side(c) >= 0.0 {
            return;
        }
        let other = 1 - axis;
        let long = d[other] - a[other];
        if long == 0.0 {
            return;
        }
        for i in [at[1], at[2]] {
            let t = (points[i][other] - a[other]) / long;
            points[i][axis] = a[axis] + t * (d[axis] - a[axis]);
        }
    };
    for r in 0..high {
        for c in 0..wide.saturating_sub(3) {
            group([0, 1, 2, 3].map(|k| r * wide + c + k), 1);
        }
    }
    for c in 0..wide {
        for r in 0..high.saturating_sub(3) {
            group([0, 1, 2, 3].map(|k| (r + k) * wide + c), 0);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    /// The sample has warps whose forms were made this way, with the settings.
    /// Some of them were changed by hand afterwards.
    #[test]
    fn swings_are_those_of_the_reference() {
        let samples = concat!(env!("CARGO_MANIFEST_DIR"), "/../../re-cache/samples/proj/");
        let Ok(data) = std::fs::read(format!("{samples}ren_en/ren_t01.cmo3")) else {
            eprintln!("no sample, skipped");
            return;
        };
        let e = Editor::open(&data).unwrap();
        let ids: HashMap<String, String> = {
            let all = e.table("parameterSourceSet", "_sources").into_iter();
            all.map(|p| (e.guid(p, "guid").to_owned(), e.id(p).to_owned()))
                .collect()
        };
        let mut gaps = Vec::new();
        for n in e.things() {
            let Some(x) = e.extension(n, "CAutoYureConfigExtension") else {
                continue;
            };
            let warp = e.id(n).to_owned();
            for entry in e.items(x, "paramToConfigMap") {
                let guid = e.guid(entry, "key").to_owned();
                let config = e.need(entry, "value").unwrap();
                let swing = |name: &str| {
                    let s = e.need(config, name).unwrap();
                    Swing {
                        reach: ["scalePercentX", "scalePercentY"].map(|f| e.number(s, f).unwrap()),
                        widen: e.number(s, "expandScale").unwrap(),
                        decay: e.number(s, "decayLevel").unwrap(),
                    }
                };
                let sway = Sway {
                    ends: [swing("leftYureConfig"), swing("rightYureConfig")],
                    root: match e.constant(config, "rootDirection") {
                        "RIGHT" => Side::Right,
                        "BOTTOM" => Side::Bottom,
                        "LEFT" => Side::Left,
                        _ => Side::Top,
                    },
                    flip: e.flag(config, "isFlip"),
                };
                let Some(b) = e.binding(n, &guid) else {
                    continue;
                };
                let keys = e.keys_of(b);
                let look = |e: &Editor| -> Vec<Vec<f32>> {
                    let defaults = e.defaults().unwrap();
                    let at = [keys[0], keys[2]].map(|k| {
                        let mut values = defaults.clone();
                        values.insert(guid.clone(), k);
                        let mut points = e.posed(n, &values).unwrap().positions;
                        if let Some(d) = e.parent_deformer(n) {
                            e.space(d, &defaults).unwrap().to_canvas(&mut points);
                        }
                        points
                    });
                    at.to_vec()
                };
                let old = look(&e);
                // The others stay as they are.
                let mut e = Editor::open(&data).unwrap();
                e.sway(&warp, &ids[&guid], &sway).unwrap();
                let new = look(&e);
                let pairs = old.iter().flatten().zip(new.iter().flatten());
                gaps.push(pairs.map(|(a, b)| (a - b).abs()).fold(0.0, f32::max));
            }
        }
        let equal = gaps.iter().filter(|g| **g < 0.05).count();
        assert!(gaps.len() >= 11 && equal >= 5, "{gaps:?}");
    }
}
