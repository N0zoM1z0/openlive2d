//! What opens when a model moves: two meshes that only touch, where the one
//! behind should go on under the other.
//!
//! Every place where two meshes meet in the default pose is followed to other
//! poses. Where the two get apart and something behind both of them shows, there
//! is a gap. The reference has nothing like it; the limits are our own.

use std::collections::{BTreeMap, BTreeSet};

use l2d_eval::{Frame, Model, Pose};
use l2d_moc3::{Count, Moc3, Sec};

use crate::raster::{Rect, Texture, Triangle};
use crate::{Error, Mode, View, canvas_point};

/// The longer side of the pictures that are compared.
const SIDE: f32 = 600.0;
/// In pixels of these pictures: as far as a mesh has to go on under another one,
const UNDER: i32 = 3;
/// the least width of a gap,
const WIDTH: f32 = 2.0;
/// and its least length.
const LENGTH: usize = 6;

/// A gap at the pose where it is largest.
#[derive(Debug, Clone, PartialEq)]
pub struct Gap {
    /// The two meshes, the one in front first.
    pub between: [usize; 2],
    /// The mesh behind them that shows, if any.
    pub shows: Option<usize>,
    /// The parameter that opens it, and its value; the rest is as given.
    pub at: (usize, f32),
    /// Other parameters that open it, too.
    pub also: Vec<usize>,
    /// In pixels of the canvas.
    pub width: f32,
    pub length: f32,
    pub place: [f32; 2],
}

/// Where a mesh can be seen, unless something covers it.
struct Shape {
    area: Rect,
    solid: Vec<bool>,
}

impl Shape {
    fn has(&self, x: i32, y: i32) -> bool {
        let r = &self.area;
        let (Ok(x), Ok(y)) = (usize::try_from(x), usize::try_from(y)) else {
            return false;
        };
        (r.x0..r.x1).contains(&x)
            && (r.y0..r.y1).contains(&y)
            && self.solid[(y - r.y0) * (r.x1 - r.x0) + x - r.x0]
    }
}

type Point = [f32; 2];

/// A place of a mesh: the corners of its triangle, and their shares.
type Spot = ([usize; 3], [f32; 3]);

struct Seam {
    front: Spot,
    back: Spot,
}

/// A model at a pose, as a small picture.
struct Shot {
    points: Vec<Vec<Point>>,
    order: Vec<i32>,
    visible: Vec<bool>,
}

struct Looking<'a> {
    moc: &'a Moc3,
    textures: &'a [Texture],
    view: View,
    size: [usize; 2],
    /// Meshes that hide what is behind them: no masks, no effects.
    plain: Vec<bool>,
}

fn corners(moc: &Moc3, mesh: usize) -> impl Iterator<Item = [usize; 3]> + '_ {
    let begin = moc.i32(Sec::MeshIndexBegin)[mesh] as usize;
    let len = moc.i32(Sec::MeshIndexLen)[mesh] as usize;
    let all = moc.i16(Sec::Index)[begin..begin + len].as_chunks::<3>().0;
    all.iter().map(|t| t.map(|v| v as u16 as usize))
}

/// Shares of the corners of a triangle at a place inside of it.
fn shares([a, b, c]: [Point; 3], p: Point) -> Option<[f32; 3]> {
    let cross = |o: Point, p: Point, q: Point| {
        (p[0] - o[0]) * (q[1] - o[1]) - (p[1] - o[1]) * (q[0] - o[0])
    };
    let whole = cross(a, b, c);
    if whole == 0.0 {
        return None;
    }
    let s = [cross(p, b, c), cross(p, c, a), cross(p, a, b)].map(|v| v / whole);
    s.iter().all(|v| *v >= -0.01).then_some(s)
}

fn place((corners, shares): &Spot, points: &[Point]) -> Point {
    let sum = |k: usize| (0..3).map(|i| points[corners[i]][k] * shares[i]).sum();
    [sum(0), sum(1)]
}

impl Looking<'_> {
    fn shot(&self, frame: &Frame) -> Shot {
        let v = &self.view;
        let point = |p: &[f32]| {
            let p = canvas_point(self.moc, p);
            [0, 1].map(|k| (p[k] - v.area[k]) * v.scale)
        };
        let all = &frame.drawables;
        Shot {
            points: all
                .iter()
                .map(|d| d.positions.chunks_exact(2).map(point).collect())
                .collect(),
            order: frame.render_orders.clone(),
            visible: all.iter().map(|d| d.visible && d.opacity >= 0.5).collect(),
        }
    }

    fn shape(&self, shot: &Shot, mesh: usize) -> Option<Shape> {
        if !self.plain[mesh] || !shot.visible[mesh] {
            return None;
        }
        let points = &shot.points[mesh];
        let whole = Rect {
            x0: 0,
            y0: 0,
            x1: self.size[0],
            y1: self.size[1],
        };
        let area = Rect::around(points, &whole);
        if area.is_empty() {
            return None;
        }
        let moc = self.moc;
        let texture = &self.textures[moc.i32(Sec::MeshTexture)[mesh] as usize];
        let uv = &moc.f32(Sec::Uv)[moc.i32(Sec::MeshUvBegin)[mesh] as usize..];
        let width = area.x1 - area.x0;
        let mut solid = vec![false; width * (area.y1 - area.y0)];
        for v in corners(moc, mesh) {
            let t = Triangle {
                points: v.map(|v| points[v]),
                uv: v.map(|v| [uv[2 * v], uv[2 * v + 1]]),
            };
            let footprint = t.footprint(texture);
            if texture.is_blank(&t.uv, &footprint) {
                continue;
            }
            let sampler = texture.sampler(&footprint);
            t.fill(&area, |x, y, u, v| {
                if sampler.at(u, v).bytes()[3] >= 128 {
                    solid[(y - area.y0) * width + x - area.x0] = true;
                }
            });
        }
        Some(Shape { area, solid })
    }

    /// The topmost mesh of every pixel, and the shapes of all.
    fn look(&self, shot: &Shot) -> (Vec<Option<usize>>, Vec<Option<Shape>>) {
        let shapes: Vec<_> = (0..shot.points.len())
            .map(|i| self.shape(shot, i))
            .collect();
        let mut sequence: Vec<usize> = (0..shapes.len()).collect();
        sequence.sort_by_key(|i| shot.order[*i]);
        let mut top = vec![None; self.size[0] * self.size[1]];
        for i in sequence {
            let Some(s) = &shapes[i] else { continue };
            let width = s.area.x1 - s.area.x0;
            for (n, _) in s.solid.iter().enumerate().filter(|(_, on)| **on) {
                let (x, y) = (s.area.x0 + n % width, s.area.y0 + n / width);
                top[y * self.size[0] + x] = Some(i);
            }
        }
        (top, shapes)
    }

    fn spot(&self, shot: &Shot, mesh: usize, p: Point) -> Option<Spot> {
        corners(self.moc, mesh).find_map(|c| {
            let s = shares(c.map(|v| shot.points[mesh][v]), p)?;
            Some((c, s))
        })
    }

    /// Places where one mesh ends at another one without going on under it.
    fn seams(&self, shot: &Shot) -> BTreeMap<[usize; 2], Vec<Seam>> {
        let (top, shapes) = self.look(shot);
        let [width, height] = self.size;
        let mut out: BTreeMap<[usize; 2], Vec<Seam>> = BTreeMap::new();
        for y in 0..height as i32 {
            for x in 0..width as i32 {
                for (dx, dy) in [(1, 0), (0, 1)] {
                    let (u, v) = (x + dx, y + dy);
                    if u >= width as i32 || v >= height as i32 {
                        continue;
                    }
                    let at = |x: i32, y: i32| top[y as usize * width + x as usize];
                    let (Some(p), Some(q)) = (at(x, y), at(u, v)) else {
                        continue;
                    };
                    if p == q {
                        continue;
                    }
                    // The pixels of the two, and the way from the back one on.
                    let first_in_front = shot.order[p] > shot.order[q];
                    let (front, back, f, b, way) = match first_in_front {
                        true => (p, q, [x, y], [u, v], [-dx, -dy]),
                        false => (q, p, [u, v], [x, y], [dx, dy]),
                    };
                    let deep = [0, 1].map(|k| b[k] + way[k] * UNDER);
                    if shapes[back]
                        .as_ref()
                        .is_some_and(|s| s.has(deep[0], deep[1]))
                    {
                        continue;
                    }
                    let middle = |p: [i32; 2]| p.map(|v| v as f32 + 0.5);
                    let spots = (
                        self.spot(shot, front, middle(f)),
                        self.spot(shot, back, middle(b)),
                    );
                    if let (Some(front_spot), Some(back_spot)) = spots {
                        out.entry([front, back]).or_default().push(Seam {
                            front: front_spot,
                            back: back_spot,
                        });
                    }
                }
            }
        }
        out.retain(|_, s| s.len() >= LENGTH);
        out
    }
}

/// How much of the way between two places shows something behind both meshes.
fn open(
    top: &[Option<usize>],
    size: [usize; 2],
    order: &[i32],
    pair: [usize; 2],
    [a, b]: [Point; 2],
) -> (f32, Option<usize>) {
    let lowest = order[pair[0]].min(order[pair[1]]);
    let far = (b[0] - a[0]).hypot(b[1] - a[1]);
    let steps = (far * 2.0).ceil().max(1.0);
    let (mut count, mut shown) = (0.0, BTreeMap::new());
    for i in 0..=steps as usize {
        let t = i as f32 / steps;
        let p = [0, 1].map(|k| (a[k] + (b[k] - a[k]) * t).floor());
        if p[0] < 0.0 || p[1] < 0.0 || p[0] >= size[0] as f32 || p[1] >= size[1] as f32 {
            continue;
        }
        let what = top[p[1] as usize * size[0] + p[0] as usize];
        if what.is_none_or(|m| order[m] < lowest) {
            count += far / steps;
            *shown.entry(what).or_insert(0) += 1;
        }
    }
    let most = shown.into_iter().max_by_key(|(_, n)| *n);
    (count, most.and_then(|(what, _)| what))
}

/// Gaps that open from a pose on, when single parameters go to their ends; the
/// largest first.
pub fn gaps(model: &Model, textures: &[Texture], pose: &Pose) -> Result<Vec<Gap>, Error> {
    let moc = model.moc();
    let count = moc.count(Count::Meshes);
    if let Some(t) = moc
        .i32(Sec::MeshTexture)
        .iter()
        .find(|t| **t as usize >= textures.len())
    {
        return Err(Error::Texture(*t as usize));
    }
    let rest = model.evaluate(pose);
    let mut view = View::figure(moc, [&rest], 100);
    // Parts that move need room.
    let more = 0.1 * view.area[2].max(view.area[3]);
    view.area = [
        view.area[0] - more,
        view.area[1] - more,
        view.area[2] + 2.0 * more,
        view.area[3] + 2.0 * more,
    ];
    view.scale = SIDE / view.area[2].max(view.area[3]);
    let plain = |i: usize| {
        let mode = match moc.i32(Sec::MeshBlendMode).get(i) {
            Some(&m) => Mode::from_stored(m),
            None => Mode::from_flags(moc.u8(Sec::MeshFlags)[i]),
        };
        mode == Mode::NORMAL && moc.i32(Sec::MeshMaskLen)[i] == 0
    };
    let looking = Looking {
        moc,
        textures,
        view,
        size: [2, 3].map(|k| (view.area[k] * view.scale).ceil().max(1.0) as usize),
        plain: (0..count).map(plain).collect(),
    };
    let seams = looking.seams(&looking.shot(&rest));
    let mut meshes: Vec<usize> = seams.keys().flatten().copied().collect();
    meshes.sort_unstable();
    meshes.dedup();
    let few = model.few(&meshes);
    let deformer = moc.i32(Sec::MeshDeformer);
    // For each pair the gaps with their areas.
    let mut found: BTreeMap<[usize; 2], Vec<(f32, Gap)>> = BTreeMap::new();
    let mut parting = BTreeSet::new();
    for parameter in few.parameters {
        let ends = [Sec::ParameterMin, Sec::ParameterMax].map(|s| moc.f32(s)[parameter]);
        for value in ends {
            if value == pose.parameters[parameter] {
                continue;
            }
            let mut moved = pose.clone();
            moved.parameters[parameter] = value;
            let shot = looking.shot(&model.evaluate(&moved));
            let mut seen = None;
            for (pair, seams) in &seams {
                if pair.iter().any(|m| !shot.visible[*m]) {
                    continue;
                }
                let apart = |s: &Seam| {
                    let ends = [
                        place(&s.front, &shot.points[pair[0]]),
                        place(&s.back, &shot.points[pair[1]]),
                    ];
                    let far = (ends[1][0] - ends[0][0]).hypot(ends[1][1] - ends[0][1]);
                    (far >= WIDTH + 1.0).then_some(ends)
                };
                let apart: Vec<[Point; 2]> = seams.iter().filter_map(apart).collect();
                if apart.len() < LENGTH {
                    continue;
                }
                let (top, _) = seen.get_or_insert_with(|| looking.look(&shot));
                let wide = apart.iter().map(|ends| {
                    let (w, shows) = open(top, looking.size, &shot.order, *pair, *ends);
                    (w, shows, ends)
                });
                let wide: Vec<_> = wide.filter(|(w, ..)| *w >= WIDTH).collect();
                let widest = wide.iter().max_by(|a, b| a.0.total_cmp(&b.0));
                let Some((width, _, [a, b])) = widest.filter(|_| wide.len() >= LENGTH) else {
                    continue;
                };
                // Two things that touch and part, like a hand and a skirt, are
                // soon farther from each other than they touched along.
                if *width > wide.len() as f32 {
                    parting.insert(*pair);
                    continue;
                }
                let mut counts = BTreeMap::new();
                for (_, shows, _) in &wide {
                    *counts.entry(*shows).or_insert(0) += 1;
                }
                let shows = counts.into_iter().max_by_key(|(_, n)| *n);
                let shows = shows.and_then(|(what, _)| what);
                // The inside of a mouth is meant to show between the lips.
                let group = deformer[pair[0]];
                if group >= 0
                    && group == deformer[pair[1]]
                    && shows.is_some_and(|m| deformer[m] == group)
                {
                    continue;
                }
                let v = &looking.view;
                let gap = Gap {
                    between: *pair,
                    shows,
                    at: (parameter, value),
                    also: Vec::new(),
                    width: width / v.scale,
                    length: wide.len() as f32 / v.scale,
                    place: [0, 1].map(|k| (a[k] + b[k]) / 2.0 / v.scale + v.area[k]),
                };
                let area = wide.iter().map(|w| w.0).sum();
                found.entry(*pair).or_default().push((area, gap));
            }
        }
    }
    found.retain(|pair, _| !parting.contains(pair));
    let mut out: Vec<(f32, Gap)> = Vec::new();
    for mut all in found.into_values() {
        all.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut all = all.into_iter();
        let Some((area, mut worst)) = all.next() else {
            continue;
        };
        for (_, g) in all {
            if g.at.0 != worst.at.0 && !worst.also.contains(&g.at.0) {
                worst.also.push(g.at.0);
            }
        }
        out.push((area, worst));
    }
    out.sort_by(|a, b| b.0.total_cmp(&a.0));
    Ok(out.into_iter().map(|(_, g)| g).collect())
}
