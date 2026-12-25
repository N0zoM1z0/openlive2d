//! Draws an evaluated model into a picture, on the CPU.
//!
//! The formulas follow the reference's shaders, see
//! `docs/reverse-engineering/06-rendering.md`.

mod blend;
mod gaps;
mod quad;
mod raster;
mod sketch;

use std::collections::HashMap;
use std::io::{BufRead, Seek, Write};
use std::rc::Rc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use l2d_eval::{Frame, Rgb};
use l2d_moc3::{Count, Moc3, Sec};

pub use blend::{Alpha, Color, Mode};
pub use gaps::{Gap, gaps};
use quad::Quad;
use raster::Triangle;
pub use raster::{Image, Rect, Texture};
pub use sketch::Ink;

/// Which part of the canvas to draw, and how large.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct View {
    /// Left, top, width and height in canvas pixels.
    pub area: [f32; 4],
    /// Picture pixels per canvas pixel.
    pub scale: f32,
    /// Draw this many times larger in both directions, then reduce. Rounded
    /// down to 1, 2, 4 or 8.
    pub samples: usize,
}

impl View {
    /// The whole canvas, `width` pixels wide.
    pub fn canvas(moc: &Moc3, width: usize) -> View {
        let c = &moc.canvas;
        View {
            area: [0.0, 0.0, c.width, c.height],
            scale: width as f32 / c.width,
            samples: 2,
        }
    }

    /// The visible meshes of some frames with a small margin, `width` pixels
    /// wide; the whole canvas if nothing is visible.
    pub fn figure<'a>(
        moc: &Moc3,
        frames: impl IntoIterator<Item = &'a Frame>,
        width: usize,
    ) -> View {
        let c = &moc.canvas;
        let mut lo = [f32::INFINITY; 2];
        let mut hi = [f32::NEG_INFINITY; 2];
        let drawables = frames.into_iter().flat_map(|f| &f.drawables);
        for p in drawables
            .filter(|d| d.visible)
            .flat_map(|d| d.positions.chunks_exact(2))
        {
            let p = canvas_point(moc, p);
            for i in 0..2 {
                lo[i] = lo[i].min(p[i]);
                hi[i] = hi[i].max(p[i]);
            }
        }
        // Meshes outside the canvas are often helpers.
        let lo = [lo[0].max(0.0), lo[1].max(0.0)];
        let hi = [hi[0].min(c.width), hi[1].min(c.height)];
        let size = [hi[0] - lo[0], hi[1] - lo[1]];
        if !(size[0] > 0.0 && size[1] > 0.0) {
            return View::canvas(moc, width);
        }
        let margin = 0.03 * size[0].max(size[1]);
        View {
            area: [
                lo[0] - margin,
                lo[1] - margin,
                size[0] + 2.0 * margin,
                size[1] + 2.0 * margin,
            ],
            scale: width as f32 / (size[0] + 2.0 * margin),
            samples: 2,
        }
    }
}

/// From model units (y up) to canvas pixels (y down).
fn canvas_point(moc: &Moc3, p: &[f32]) -> [f32; 2] {
    let c = &moc.canvas;
    [
        p[0] * c.pixels_per_unit + c.origin_x,
        c.origin_y - p[1] * c.pixels_per_unit,
    ]
}

#[derive(Debug)]
pub enum Error {
    /// A mesh uses a texture that was not given.
    Texture(usize),
    /// The picture would have this size.
    Size(f32, f32),
    Png(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Texture(i) => write!(f, "texture {i} is missing"),
            Error::Size(w, h) => write!(f, "cannot draw a picture of {w} x {h} pixels"),
            Error::Png(e) => write!(f, "PNG: {e}"),
        }
    }
}

impl std::error::Error for Error {}

const MAX_SIDE: f32 = 16384.0;

/// Rows of a picture that are drawn at once, few enough for the caches.
const BAND: usize = 32;

static THREADS: AtomicUsize = AtomicUsize::new(1);

/// How many threads draw a picture; one, if nothing is said. It looks the same
/// with any number.
pub fn set_threads(count: usize) {
    THREADS.store(count.max(1), Ordering::Relaxed);
}

/// What [`set_threads`] said.
pub fn threads() -> usize {
    THREADS.load(Ordering::Relaxed)
}

/// Fill a picture band by band. `draw` gets the pixels of a band, `samples`
/// times as many in both directions, and gives nothing for an empty one.
fn in_bands(image: &mut Image, samples: usize, draw: impl Fn(Rect) -> Option<Image> + Sync) {
    let width = image.width;
    let bands = image.height.div_ceil(BAND);
    let rest = Mutex::new(image.data.chunks_mut(width * BAND).enumerate());
    let work = || {
        loop {
            let next = rest.lock().expect("no thread panicked").next();
            let Some((i, out)) = next else { return };
            let y0 = i * BAND * samples;
            let drawn = draw(Rect {
                x0: 0,
                y0,
                x1: width * samples,
                y1: y0 + out.len() / width * samples,
            });
            let Some(mut drawn) = drawn else { continue };
            for _ in 0..samples.trailing_zeros() {
                drawn = drawn.half();
            }
            out.copy_from_slice(&drawn.data);
        }
    };
    let threads = threads().min(bands);
    std::thread::scope(|s| {
        for _ in 1..threads {
            s.spawn(work);
        }
        work();
    });
}

/// Coverage of a group of mask meshes, 0 to 255.
struct Mask {
    area: Rect,
    data: Vec<u8>,
}

impl Mask {
    fn at(&self, x: usize, y: usize) -> f32 {
        let a = &self.area;
        if x < a.x0 || x >= a.x1 || y < a.y0 || y >= a.y1 {
            return 0.0;
        }
        f32::from(self.data[(y - a.y0) * (a.x1 - a.x0) + x - a.x0]) / 255.0
    }
}

/// What changes the pixels of a mesh or an offscreen on their way.
struct Paint {
    mode: Mode,
    opacity: f32,
    multiply: Rgb,
    screen: Rgb,
    mask: Option<Rc<Mask>>,
    inverted: bool,
}

impl Paint {
    /// What multiply and screen colors make of a color. Alpha stays.
    #[inline(always)]
    fn tint(&self, c: Quad, alpha: f32) -> Quad {
        let part = |c: Rgb, a: f32| Quad::new([c[0], c[1], c[2], a]);
        let (v, screen) = (c * part(self.multiply, 1.0), part(self.screen, 0.0));
        v + screen * alpha - v * screen
    }

    /// The same as [`Paint::put`] for the usual mode.
    #[inline(always)]
    fn put_normal(&self, c: Quad, x: usize, y: usize, dst: &mut [u8; 4]) {
        if c.is_zero() {
            return;
        }
        let alpha = c.array()[3];
        let mut light = self.tint(c, alpha);
        let mut share = self.opacity;
        if let Some(m) = &self.mask {
            let m = m.at(x, y);
            share *= if self.inverted { 1.0 - m } else { m };
            light = light.min(Quad::all(alpha));
        }
        if share > 0.0 {
            let light = light * share;
            let rest = 1.0 - alpha * share;
            *dst = match rest == 0.0 {
                true => light.bytes(),
                false => {
                    let below = Quad::from_bytes(*dst).array().map(|v| v / 255.0);
                    (light + Quad::new(below) * rest).bytes()
                }
            };
        }
    }

    /// Put a premultiplied color on a pixel. Glowing pictures are lighter than
    /// their alpha, so there may be light where alpha is 0.
    fn put(&self, c: Quad, x: usize, y: usize, dst: &mut [u8; 4]) {
        if c.is_zero() {
            // The newer modes read colors by dividing by alpha: light on a
            // pixel without alpha is lost, even below nothing.
            if dst[3] == 0 && !self.mode.is_simple() {
                *dst = [0; 4];
            }
            return;
        }
        let [r, g, b, a] = self.tint(c, c.array()[3]).array();
        let mut light: Rgb = [r, g, b];
        let mut share = self.opacity;
        if let Some(m) = &self.mask {
            let m = m.at(x, y);
            share *= if self.inverted { 1.0 - m } else { m };
            if self.mode.is_simple() {
                // Masks cut the glow off, but only here.
                light = light.map(|v| v.min(a));
            }
        }
        if share > 0.0 {
            let d = dst.map(|v| f32::from(v) / 255.0);
            *dst = blend::put(self.mode, light, a, share, d).map(|v| (v * 255.0 + 0.5) as u8);
        }
    }
}

/// What is drawn, the same for all bands.
struct Painter<'a> {
    moc: &'a Moc3,
    frame: &'a Frame,
    textures: &'a [Texture],
    /// Mesh vertices in picture pixels, y down.
    points: Vec<Vec<[f32; 2]>>,
    /// Pixels that each mesh can touch.
    areas: Vec<Rect>,
    /// Meshes, and then offscreens, from the lowest to the topmost.
    sequence: Vec<usize>,
}

/// Some rows of the picture.
struct Band<'a> {
    all: &'a Painter<'a>,
    bounds: Rect,
    masks: HashMap<&'a [i32], Rc<Mask>>,
}

struct Layer {
    /// The offscreen this layer belongs to; `None` for the picture itself.
    offscreen: Option<usize>,
    image: Image,
    /// Pixels that may have been drawn.
    touched: Rect,
}

/// `[a, b, c, d, e, f]`: `x' = a x + c y + e`, `y' = b x + d y + f`.
pub type Matrix = [f32; 6];

fn times(m: &Matrix, scale: f32) -> Matrix {
    m.map(|v| v * scale)
}

fn apply(m: &Matrix, [x, y]: [f32; 2]) -> [f32; 2] {
    [m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5]]
}

/// 1, 2, 4 or 8, if the picture is not too large.
fn samples_for(wanted: usize, [w, h]: [f32; 2]) -> Result<usize, Error> {
    let samples = [8, 4, 2].into_iter().find(|&s| wanted >= s).unwrap_or(1);
    let most = MAX_SIDE / samples as f32;
    match w >= 1.0 && h >= 1.0 && w <= most && h <= most {
        true => Ok(samples),
        false => Err(Error::Size(w, h)),
    }
}

/// Draw a frame. The background is transparent.
pub fn render(
    moc: &Moc3,
    frame: &Frame,
    textures: &[Texture],
    view: &View,
) -> Result<Image, Error> {
    let [x, y, w, h] = view.area;
    let s = view.scale;
    let matrix = [s, 0.0, 0.0, s, -x * s, -y * s];
    let size = [(w * s).round(), (h * s).round()];
    samples_for(view.samples, size)?;
    let size = size.map(|v| v as usize);
    render_at(moc, frame, textures, &matrix, size, view.samples)
}

/// Draw a picture somewhere in another one of the given size. `matrix` leads
/// from its pixels to those of the new one.
pub fn place(
    picture: &Texture,
    matrix: &Matrix,
    size: [usize; 2],
    samples: usize,
) -> Result<Image, Error> {
    let samples = samples_for(samples, size.map(|v| v as f32))?;
    let matrix = times(matrix, samples as f32);
    let (w, h) = (picture.width() as f32, picture.height() as f32);
    let triangles = [[[0, 0], [1, 0], [1, 1]], [[0, 0], [1, 1], [0, 1]]].map(|corners| {
        let uv = corners.map(|c| c.map(|v| v as f32));
        Triangle {
            points: uv.map(|[u, v]| apply(&matrix, [u * w, v * h])),
            uv,
        }
    });
    let mut image = Image::new(size[0], size[1]);
    in_bands(&mut image, samples, |band| {
        let mut out = Image::new(band.x1, band.y1 - band.y0);
        for triangle in &triangles {
            let sampler = picture.sampler(&triangle.footprint(picture));
            triangle.fill(&band, |x, y, u, v| {
                out.data[(y - band.y0) * band.x1 + x] = sampler.at(u, v).bytes();
            });
        }
        Some(out)
    });
    Ok(image)
}

/// Draw a frame somewhere in a picture of the given size. `matrix` leads from
/// the canvas of the model to the picture, both in pixels with y down.
pub fn render_at(
    moc: &Moc3,
    frame: &Frame,
    textures: &[Texture],
    matrix: &Matrix,
    size: [usize; 2],
    samples: usize,
) -> Result<Image, Error> {
    let samples = samples_for(samples, size.map(|v| v as f32))?;
    for &t in moc.i32(Sec::MeshTexture) {
        if t as usize >= textures.len() {
            return Err(Error::Texture(t as usize));
        }
    }
    let matrix = times(matrix, samples as f32);
    let place = |p: &[f32]| apply(&matrix, canvas_point(moc, p));
    let points: Vec<Vec<[f32; 2]>> = frame
        .drawables
        .iter()
        .map(|d| d.positions.chunks_exact(2).map(place).collect())
        .collect();
    let [width, height] = size.map(|v| v * samples);
    let whole = Rect {
        x0: 0,
        y0: 0,
        x1: width,
        y1: height,
    };
    let mut sequence: Vec<usize> = (0..frame.render_orders.len()).collect();
    sequence.sort_by_key(|&i| frame.render_orders[i]);
    let painter = Painter {
        moc,
        frame,
        textures,
        areas: points.iter().map(|p| Rect::around(p, &whole)).collect(),
        points,
        sequence,
    };
    let mut image = Image::new(size[0], size[1]);
    in_bands(&mut image, samples, |bounds| {
        let band = Band {
            all: &painter,
            bounds,
            masks: HashMap::new(),
        };
        band.paint()
    });
    Ok(image)
}

impl Band<'_> {
    fn layer(&self, offscreen: Option<usize>) -> Layer {
        Layer {
            offscreen,
            image: Image::new(self.bounds.x1, self.bounds.y1 - self.bounds.y0),
            touched: Rect {
                x0: usize::MAX,
                y0: usize::MAX,
                x1: 0,
                y1: 0,
            },
        }
    }

    /// The offscreen that a part draws into, if any.
    fn offscreen_of(&self, mut part: i32) -> Option<usize> {
        while let Ok(p) = usize::try_from(part) {
            match self.all.moc.i32(Sec::PartOffscreen).get(p) {
                Some(&o) if o >= 0 => return Some(o as usize),
                _ => part = self.all.moc.i32(Sec::PartParent)[p],
            }
        }
        None
    }

    fn paint(mut self) -> Option<Image> {
        let all = self.all;
        let moc = all.moc;
        let meshes = moc.count(Count::Meshes);
        // Nothing to do where nothing lies.
        let here = |i: &usize| all.frame.drawables[*i].visible && !self.area(*i).is_empty();
        if !(0..meshes).any(|i| here(&i)) {
            return None;
        }
        let mut layers = vec![self.layer(None)];
        for &item in &all.sequence {
            let parent = if item < meshes {
                self.offscreen_of(moc.i32(Sec::MeshPart)[item])
            } else {
                let owner = moc.i32(Sec::OffscreenOwner)[item - meshes] as usize;
                self.offscreen_of(moc.i32(Sec::PartParent)[owner])
            };
            while layers.len() > 1 && layers.last().expect("not empty").offscreen != parent {
                self.close(&mut layers);
            }
            if item >= meshes {
                layers.push(self.layer(Some(item - meshes)));
            } else if all.frame.drawables[item].visible {
                self.mesh(item, layers.last_mut().expect("not empty"));
            }
        }
        while layers.len() > 1 {
            self.close(&mut layers);
        }
        Some(layers.remove(0).image)
    }

    /// Pixels of this band that a mesh can touch.
    fn area(&self, i: usize) -> Rect {
        self.all.areas[i].intersect(&self.bounds)
    }

    fn mesh(&mut self, i: usize, layer: &mut Layer) {
        let moc = self.all.moc;
        let d = &self.all.frame.drawables[i];
        let flags = moc.u8(Sec::MeshFlags)[i];
        let mode = match moc.i32(Sec::MeshBlendMode).get(i) {
            Some(&m) => Mode::from_stored(m),
            None => Mode::from_flags(flags),
        };
        let area = self.area(i);
        if area.is_empty() {
            return;
        }
        let paint = Paint {
            mode,
            opacity: d.opacity,
            multiply: d.multiply,
            screen: d.screen,
            mask: self.mask(moc.i32(Sec::MeshMaskBegin)[i], moc.i32(Sec::MeshMaskLen)[i]),
            inverted: flags & 8 != 0,
        };
        let (width, top) = (self.bounds.x1, self.bounds.y0);
        let image = &mut layer.image.data;
        if paint.mode == Mode::NORMAL {
            self.triangles(i, false, |c, x, y| {
                paint.put_normal(c, x, y, &mut image[(y - top) * width + x]);
            });
        } else if paint.mode.is_simple() {
            self.triangles(i, false, |c, x, y| {
                paint.put(c, x, y, &mut image[(y - top) * width + x]);
            });
        } else {
            // Where a mesh covers itself, only the first triangle counts.
            let columns = area.x1 - area.x0;
            let mut seen = vec![false; columns * (area.y1 - area.y0)];
            self.triangles(i, true, |c, x, y| {
                let seen = &mut seen[(y - area.y0) * columns + x - area.x0];
                if !std::mem::replace(seen, true) {
                    paint.put(c, x, y, &mut image[(y - top) * width + x]);
                }
            });
        }
        layer.touch(area);
    }

    /// Visit the pixels of a mesh with the colors of its texture, or only where
    /// there may be some.
    #[inline(always)]
    fn triangles(&self, i: usize, blank: bool, mut visit: impl FnMut(Quad, usize, usize)) {
        let moc = self.all.moc;
        let points = &self.all.points[i];
        let texture = &self.all.textures[moc.i32(Sec::MeshTexture)[i] as usize];
        let both_sides = moc.u8(Sec::MeshFlags)[i] & 4 != 0;
        let begin = moc.i32(Sec::MeshIndexBegin)[i] as usize;
        let len = moc.i32(Sec::MeshIndexLen)[i] as usize;
        let uv = &moc.f32(Sec::Uv)[moc.i32(Sec::MeshUvBegin)[i] as usize..];
        let (above, below) = (self.bounds.y0 as f32 - 1.0, self.bounds.y1 as f32 + 1.0);
        for t in moc.i16(Sec::Index)[begin..begin + len].chunks_exact(3) {
            let v = [t[0], t[1], t[2]].map(|v| v as u16 as usize);
            let points = v.map(|v| points[v]);
            if points.iter().all(|p| p[1] < above) || points.iter().all(|p| p[1] > below) {
                continue;
            }
            let t = Triangle {
                points,
                uv: v.map(|v| [uv[2 * v], uv[2 * v + 1]]),
            };
            if !both_sides && !t.is_front() {
                continue;
            }
            let footprint = t.footprint(texture);
            if !texture.is_blank(&t.uv, &footprint) {
                let sampler = texture.sampler(&footprint);
                t.fill(&self.bounds, |x, y, u, v| visit(sampler.at(u, v), x, y));
            } else if blank {
                t.fill(&self.bounds, |x, y, _, _| visit(Quad::all(0.0), x, y));
            }
        }
    }

    /// The common area of mask meshes. Meshes often share their masks.
    fn mask(&mut self, begin: i32, len: i32) -> Option<Rc<Mask>> {
        let moc = self.all.moc;
        let list = &moc.i32(Sec::Mask)[begin as usize..(begin + len) as usize];
        if list.is_empty() {
            return None;
        }
        if let Some(m) = self.masks.get(list) {
            return Some(m.clone());
        }
        let meshes = || list.iter().filter_map(|&m| usize::try_from(m).ok());
        let all: Vec<[f32; 2]> = meshes()
            .flat_map(|m| self.all.points[m].iter().copied())
            .collect();
        let area = Rect::around(&all, &self.bounds);
        let area = if area.is_empty() {
            Rect {
                x0: 0,
                y0: 0,
                x1: 0,
                y1: 0,
            }
        } else {
            area
        };
        let width = area.x1 - area.x0;
        let mut data = vec![0u8; width * (area.y1 - area.y0)];
        if !data.is_empty() {
            for m in meshes() {
                self.triangles(m, false, |c, x, y| {
                    let p = &mut data[(y - area.y0) * width + x - area.x0];
                    let old = f32::from(*p);
                    *p = (old + (255.0 - old) * c.array()[3] + 0.5) as u8;
                });
            }
        }
        let mask = Rc::new(Mask { area, data });
        self.masks.insert(list, mask.clone());
        Some(mask)
    }

    /// Draw the topmost layer into the one below it.
    fn close(&mut self, layers: &mut Vec<Layer>) {
        let top = layers.pop().expect("there is a layer to close");
        let below = layers.last_mut().expect("the picture itself stays");
        let i = top.offscreen.expect("only offscreens are closed");
        if top.touched.is_empty() {
            return;
        }
        let (moc, o) = (self.all.moc, &self.all.frame.offscreens[i]);
        let paint = Paint {
            mode: Mode::from_stored(moc.i32(Sec::OffscreenBlendMode)[i]),
            opacity: o.opacity,
            multiply: o.multiply,
            screen: o.screen,
            mask: self.mask(
                moc.i32(Sec::OffscreenMaskBegin)[i],
                moc.i32(Sec::OffscreenMaskLen)[i],
            ),
            inverted: moc.u8(Sec::OffscreenFlags)[i] & 8 != 0,
        };
        if !paint.mode.is_simple() {
            below.touch(top.touched);
        }
        let r = match paint.mode.is_simple() {
            true => top.touched,
            false => below.touched,
        };
        for y in r.y0..r.y1 {
            for x in r.x0..r.x1 {
                let at = (y - self.bounds.y0) * self.bounds.x1 + x;
                let c = top.image.data[at].map(|v| f32::from(v) / 255.0);
                paint.put(Quad::new(c), x, y, &mut below.image.data[at]);
            }
        }
        below.touch(r);
    }
}

impl Layer {
    fn touch(&mut self, r: Rect) {
        let t = &mut self.touched;
        *t = Rect {
            x0: t.x0.min(r.x0),
            y0: t.y0.min(r.y0),
            x1: t.x1.max(r.x1),
            y1: t.y1.max(r.y1),
        };
    }
}

impl Image {
    /// From pixels whose colors are not multiplied with alpha yet.
    pub fn from_straight(width: usize, height: usize, mut data: Vec<[u8; 4]>) -> Image {
        for [r, g, b, a] in &mut data {
            for c in [r, g, b] {
                *c = ((u16::from(*c) * u16::from(*a) + 127) / 255) as u8;
            }
        }
        Image {
            width,
            height,
            data,
        }
    }

    /// Read a PNG of any kind.
    pub fn read_png(data: impl BufRead + Seek) -> Result<Image, Error> {
        let bad = |e: png::DecodingError| Error::Png(e.to_string());
        let mut d = png::Decoder::new(data);
        d.set_transformations(
            png::Transformations::normalize_to_color8() | png::Transformations::ALPHA,
        );
        let mut r = d.read_info().map_err(bad)?;
        let mut buffer = vec![0; r.output_buffer_size()];
        let info = r.next_frame(&mut buffer).map_err(bad)?;
        buffer.truncate(info.buffer_size());
        let data = match info.color_type {
            png::ColorType::GrayscaleAlpha => {
                let pixels = buffer.as_chunks::<2>().0.iter();
                pixels.map(|&[v, a]| [v, v, v, a]).collect()
            }
            _ => buffer.as_chunks::<4>().0.to_vec(),
        };
        Ok(Self::from_straight(
            info.width as usize,
            info.height as usize,
            data,
        ))
    }

    pub fn write_png(&self, to: impl Write) -> Result<(), Error> {
        let bad = |e: png::EncodingError| Error::Png(e.to_string());
        let mut e = png::Encoder::new(to, self.width as u32, self.height as u32);
        e.set_color(png::ColorType::Rgba);
        e.set_depth(png::BitDepth::Eight);
        e.write_header()
            .and_then(|mut w| w.write_image_data(&self.straight()))
            .map_err(bad)
    }

    /// RGBA bytes with colors that are not multiplied by alpha.
    pub fn straight(&self) -> Vec<u8> {
        let straight = |c: u8, a: u8| {
            if a == 0 {
                0
            } else {
                ((u32::from(c) * 255 + u32::from(a) / 2) / u32::from(a)).min(255) as u8
            }
        };
        self.data
            .iter()
            .flat_map(|&[r, g, b, a]| [straight(r, a), straight(g, a), straight(b, a), a])
            .collect()
    }

    /// Make the whole picture more transparent.
    pub fn fade(mut self, opacity: f32) -> Image {
        if opacity < 1.0 {
            let o = opacity.max(0.0);
            for p in &mut self.data {
                *p = p.map(|v| (f32::from(v) * o + 0.5) as u8);
            }
        }
        self
    }

    /// Put a picture of the same size on this one.
    pub fn cover(&mut self, top: &Image, opacity: f32) {
        assert_eq!((self.width, self.height), (top.width, top.height));
        let o = (opacity.clamp(0.0, 1.0) * 256.0 + 0.5) as u32;
        for (below, p) in self.data.iter_mut().zip(&top.data) {
            if p[3] == 0 || o == 0 {
                continue;
            }
            let p = p.map(|v| (u32::from(v) * o + 128) >> 8);
            let rest = 255 - p[3];
            for (b, p) in below.iter_mut().zip(p) {
                *b = (p + (u32::from(*b) * rest + 127) / 255).min(255) as u8;
            }
        }
    }

    /// Copy a picture into this one, as far as it fits.
    pub fn paste(&mut self, from: &Image, x: usize, y: usize) {
        let w = from.width.min(self.width.saturating_sub(x));
        for row in 0..from.height.min(self.height.saturating_sub(y)) {
            let to = (y + row) * self.width + x;
            self.data[to..to + w]
                .copy_from_slice(&from.data[row * from.width..row * from.width + w]);
        }
    }

    /// Put the picture on a plain color.
    pub fn on(mut self, background: [u8; 3]) -> Image {
        for p in &mut self.data {
            let rest = 255 - u16::from(p[3]);
            for i in 0..3 {
                p[i] = (u16::from(p[i]) + (u16::from(background[i]) * rest + 127) / 255).min(255)
                    as u8;
            }
            p[3] = 255;
        }
        self
    }
}
