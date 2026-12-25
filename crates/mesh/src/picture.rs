//! The small copy of a picture, its connected parts, and distance maps.

/// Alpha of a picture at most 256 pixels long, with an empty border.
pub struct Small {
    pub width: usize,
    pub height: usize,
    pub alpha: Vec<u8>,
    /// Pixels of the copy per pixel of the picture.
    pub scale: f64,
    pub pad: usize,
}

impl Small {
    pub fn new(alpha: &[u8], width: usize, height: usize, margin: i32) -> Self {
        let wide = width >= height;
        let (long, short) = (width.max(height), width.min(height));
        let mut side = (long as f32 * 0.5) as usize;
        while side > 256 {
            side = (side as f32 * 0.8) as usize;
        }
        side = side.max(20);
        let scale = f64::from(side as f32 / long as f32);
        let other = (short as f32 * scale as f32) as usize;
        let pad = f64::from(margin as f32 * scale as f32).ceil() as usize;
        let (w, h) = if wide { (side, other) } else { (other, side) };
        let (w, h) = (w + 2 * pad, h + 2 * pad);
        // Each pixel takes the one of the picture below its middle, counted in
        // fixed point numbers.
        let axis = |full: usize, size: usize| -> Vec<(usize, usize)> {
            let step = 1.0 / scale;
            let shift = -(pad as f64) * step;
            let one = 4294967296.0;
            let first = (((pad as f64 + 0.5) * step + shift) * one).floor() as i64;
            let delta = (step * one).floor() as i64;
            let end = size.min(pad + (full as f64 * scale).ceil() as usize);
            (pad..end)
                .map(|x| (x, (first + (x - pad) as i64 * delta) >> 32))
                .filter_map(|(x, v)| Some((x, usize::try_from(v).ok()?)))
                .filter(|(_, v)| *v < full)
                .collect()
        };
        let columns = axis(width, w);
        let mut out = vec![0; w * h];
        for (y, from) in axis(height, h) {
            for (x, v) in &columns {
                out[y * w + x] = alpha[from * width + v];
            }
        }
        Small {
            width: w,
            height: h,
            alpha: out,
            scale,
            pad,
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Info {
    pub area: u32,
    pub alpha: u64,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    /// Too little to be seen.
    pub gone: bool,
}

pub struct Labels {
    pub label: Vec<u32>,
    /// By label; 0 is the background.
    pub info: Vec<Info>,
}

/// Parts with less alpha than this are dust.
const DUST: u64 = 800;

fn find(parent: &[u32], mut a: u32) -> u32 {
    while parent[a as usize] != a {
        a = parent[a as usize];
    }
    a
}

fn unite(parent: &mut [u32], a: u32, b: u32) {
    let (a, b) = (find(parent, a), find(parent, b));
    if a != b {
        parent[a.max(b) as usize] = a.min(b);
    }
}

/// Let labels grow into the background along a line.
fn grow(cells: &mut [u32], at: impl Fn(usize) -> usize, n: usize) {
    let mut before = cells[at(0)];
    let mut run = 0;
    for i in 1..n {
        let c = cells[at(i)];
        if run > 1 {
            run = 0;
            before = c;
        } else if c == 0 && before != 0 {
            cells[at(i)] = before;
        } else {
            before = c;
            run = 0;
        }
        run += 1;
    }
}

impl Labels {
    pub fn new(p: &Small, threshold: i32) -> Self {
        let (w, h) = (p.width, p.height);
        let solid = |i: usize| i32::from(p.alpha[i]) > threshold;
        let mut label = vec![0u32; w * h];
        let mut parent = vec![0u32];
        for y in 0..h {
            for x in 0..w {
                let i = y * w + x;
                if !solid(i) {
                    continue;
                }
                if label[i] == 0 {
                    label[i] = parent.len() as u32;
                    parent.push(label[i]);
                }
                for (dx, dy) in [(1, 1), (0, 1), (-1, 1), (1, 0)] {
                    let (x, y) = (x as i32 + dx, y + dy);
                    if x < 0 || x as usize >= w || y >= h || !solid(y * w + x as usize) {
                        continue;
                    }
                    let k = y * w + x as usize;
                    if label[k] == 0 {
                        label[k] = label[i];
                    } else if label[k] != label[i] {
                        unite(&mut parent, label[i], label[k]);
                    }
                }
            }
        }
        for y in 0..h {
            grow(&mut label, |i| y * w + i, w);
            grow(&mut label, |i| y * w + w - 1 - i, w);
        }
        for x in 0..w {
            grow(&mut label, |i| i * w + x, h);
            grow(&mut label, |i| (h - 1 - i) * w + x, h);
        }
        for y in 0..h {
            for x in 0..w {
                let a = label[y * w + x];
                let right = (x + 1 < w).then(|| label[y * w + x + 1]);
                let below = (y + 1 < h).then(|| label[(y + 1) * w + x]);
                for b in [right, below].into_iter().flatten() {
                    if a != 0 && b != 0 && a != b {
                        unite(&mut parent, a, b);
                    }
                }
            }
        }
        let roots: Vec<u32> = (0..parent.len() as u32)
            .filter(|i| find(&parent, *i) == *i)
            .collect();
        let mut info: Vec<Option<Info>> = vec![None; roots.len()];
        for y in 0..h {
            for x in 0..w {
                let i = y * w + x;
                let root = find(&parent, label[i]);
                let k = roots.binary_search(&root).unwrap_or(0);
                label[i] = k as u32;
                let (px, py) = (x as i32, y as i32);
                let q = info[k].get_or_insert(Info {
                    x: px,
                    y: py,
                    w: 1,
                    h: 1,
                    ..Info::default()
                });
                if q.area > 0 {
                    // The box is one off in places, like in the reference.
                    let (right, bottom) = (q.x + q.w, q.y + q.h);
                    if px < q.x {
                        q.w = right - px + 1;
                        q.x = px;
                    } else if px > right {
                        q.w = px - q.x + 1;
                    }
                    if py < q.y {
                        q.h = bottom - py + 1;
                        q.y = py;
                    } else if py > bottom {
                        q.h = py - q.y + 1;
                    }
                }
                q.area += 1;
                q.alpha += u64::from(p.alpha[i]);
            }
        }
        let missing = Info {
            gone: true,
            ..Info::default()
        };
        let mut info: Vec<Info> = info.into_iter().map(|i| i.unwrap_or(missing)).collect();
        for (k, q) in info.iter_mut().enumerate() {
            if q.area > 0 && q.alpha <= DUST {
                for y in q.y..q.y + q.h {
                    for x in q.x..q.x + q.w {
                        let i = y as usize * w + x as usize;
                        if (x as usize) < w && (y as usize) < h && label[i] == k as u32 {
                            label[i] = 0;
                        }
                    }
                }
                q.gone = true;
            }
        }
        Labels { label, info }
    }
}

/// City block distances to the nearest labelled pixel, or to the nearest one
/// without a label.
pub struct Distances {
    width: usize,
    height: usize,
    pub label: Vec<u32>,
    pub distance: Vec<u8>,
}

impl Distances {
    pub fn new(labels: &Labels, width: usize, height: usize, outside: bool) -> Self {
        let mut d = Distances {
            width,
            height,
            label: labels.label.clone(),
            distance: vec![255; width * height],
        };
        let step = |d: &mut Distances, i: usize, from: usize| {
            let next = u16::from(d.distance[from]) + 1;
            if next < u16::from(d.distance[i]) {
                d.distance[i] = next.min(250) as u8;
                if outside {
                    d.label[i] = d.label[from];
                }
            }
        };
        for y in 0..height {
            let row = y * width;
            for x in 1..width {
                if (d.label[row + x] != 0) == outside {
                    d.distance[row + x] = 0;
                }
            }
            for x in 1..width {
                step(&mut d, row + x, row + x - 1);
            }
            for x in (0..width.saturating_sub(1)).rev() {
                step(&mut d, row + x, row + x + 1);
            }
        }
        for x in 0..width {
            for y in 1..height {
                step(&mut d, y * width + x, (y - 1) * width + x);
            }
            for y in (0..height.saturating_sub(1)).rev() {
                step(&mut d, y * width + x, (y + 1) * width + x);
            }
        }
        d
    }

    /// Outside of the picture the nearest pixel counts.
    pub fn index(&self, x: i32, y: i32) -> usize {
        let x = x.clamp(0, self.width as i32 - 1) as usize;
        let y = y.clamp(0, self.height as i32 - 1) as usize;
        y * self.width + x
    }

    pub fn at(&self, p: [f64; 2]) -> f64 {
        let i = self.index((p[0] + 0.5) as i32, (p[1] + 0.5) as i32);
        f64::from(self.distance[i])
    }
}
