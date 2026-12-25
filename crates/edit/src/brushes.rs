//! Brushes of lines: a picture and how it lies along a line. Rules:
//! `docs/reverse-engineering/20-line-art.md` (1.6, 1.7, 4.4 to 4.8).

use l2d_mesh::stroke::Curve;
use l2d_project::texture::Picture;
use l2d_psd::{Content, Document, Layer};
use l2d_xml::{Node, Object, java_f32};

use crate::import::Import;
use crate::lines::{Band, LinePoint, Spot, line_of, look_at};
use crate::templates::escape;
use crate::{Editor, Error, fail, random_uuid};

/// How the picture of a brush lies along a line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrushKind {
    /// Its middle part again and again, forth and back.
    Repeat,
    /// The same, and the strips at both sides keep their width.
    Edges,
    /// Like `Edges`, with the ends of the picture at the ends of the line.
    Tips,
    /// Many small pictures, each turned another way.
    Stamps,
}

const KINDS: [(BrushKind, &str, &str); 4] = [
    (BrushKind::Repeat, "SIMPLE", "repeat"),
    (BrushKind::Edges, "UV_MANAGED", "edges"),
    (BrushKind::Tips, "TIP_USE", "tips"),
    (BrushKind::Stamps, "SPRITE", "stamps"),
];

impl BrushKind {
    pub fn name(self) -> &'static str {
        let mut all = KINDS.iter();
        all.find(|k| k.0 == self).map_or("", |k| k.2)
    }

    pub fn named(name: &str) -> Option<BrushKind> {
        KINDS.iter().find(|k| k.2 == name).map(|k| k.0)
    }
}

/// What can be said about a brush; what is not said stays as it is.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct BrushChange {
    pub name: Option<String>,
    pub kind: Option<BrushKind>,
    /// Places in the picture from its top (0) to its bottom (1): the upper
    /// side, the end of the upper strip, the middle, the lower strip, the
    /// lower side.
    pub across: Option<[f32; 5]>,
    /// Places from the left (0) to the right (1): the start of the first tip,
    /// where the repeated part begins and ends, the end of the last tip.
    pub along: Option<[f32; 4]>,
    /// Widths of the strips at both sides, in pixels.
    pub edges: Option<[f32; 2]>,
    /// How close stamps lie.
    pub density: Option<f32>,
    /// Larger numbers pick larger stamps for the same width.
    pub detail: Option<f32>,
    /// All widths of a line are multiplied by it.
    pub width_factor: Option<f32>,
}

/// A brush as it is in the project.
#[derive(Debug, Clone, PartialEq)]
pub struct BrushInfo {
    pub id: String,
    pub size: [usize; 2],
    /// Everything is there.
    pub settings: BrushChange,
    pub stamps: usize,
    pub lines: Vec<String>,
}

const ACROSS: [&str; 5] = ["up", "upInter", "center", "downInter", "down"];
const ALONG: [&str; 4] = ["inStart", "repeatStart", "repeatEnd", "outEnd"];
const EDGES: [&str; 2] = ["upFixedWidth", "downFixedWidth"];
pub(crate) const NO_BRUSH: &str = "00000000-0000-0000-0000-000000000000";

impl Editor {
    pub(crate) fn brushes(&self) -> Vec<Node> {
        let setting = self.get(self.model, "artPathBrushesSetting");
        setting.map_or_else(Vec::new, |s| self.items(s, "brushes"))
    }

    fn brush_of(&self, id: &str) -> Result<Node, Error> {
        let all = self.brushes();
        let found = all.iter().find(|b| self.id(**b) == id);
        found.copied().ok_or_else(|| {
            let ids: Vec<&str> = all.iter().map(|b| self.id(*b)).collect();
            Error(format!("there is no brush {id}, only [{}]", ids.join(", ")))
        })
    }

    /// Let a line use a brush, or none.
    pub(crate) fn set_line_brush(&mut self, line: Node, brush: &str) -> Result<(), Error> {
        let guid = if brush.is_empty() {
            let text = format!(r#"<CArtPathBrushGuid uuid="{NO_BRUSH}" note="(no debug info)" />"#);
            self.build(&text, &[])?
        } else {
            self.need(self.brush_of(brush)?, "guid")?
        };
        self.o.set_field(line, "brushGuid", guid);
        Ok(())
    }

    fn brush_settings(&self, b: Node) -> Result<BrushChange, Error> {
        let (uv, fixed) = (
            self.need(b, "textureUvData")?,
            self.need(b, "fixWidthData")?,
        );
        let stamps = self.need(b, "spriteData")?;
        let mut out = BrushChange {
            name: self.text(b, "name").map(str::to_owned),
            density: Some(self.number(stamps, "density")?),
            detail: Some(self.number(stamps, "useTextureMagnification")?),
            width_factor: Some(self.number(b, "widthCoefficient")?),
            ..BrushChange::default()
        };
        let kind = self.constant(b, "drawingCurveType");
        out.kind = KINDS.iter().find(|k| k.1 == kind).map(|k| k.0);
        if out.kind.is_none() {
            return fail(format!("{} is a brush of the kind {kind}", self.id(b)));
        }
        let mut across = [0.0; 5];
        for (v, name) in across.iter_mut().zip(ACROSS) {
            *v = self.number(uv, name)?;
        }
        let mut along = [0.0; 4];
        for (v, name) in along.iter_mut().zip(ALONG) {
            *v = self.number(uv, name)?;
        }
        let mut edges = [0.0; 2];
        for (v, name) in edges.iter_mut().zip(EDGES) {
            *v = self.number(fixed, name)?;
        }
        (out.across, out.along, out.edges) = (Some(across), Some(along), Some(edges));
        Ok(out)
    }

    fn set_brush(&mut self, b: Node, c: &BrushChange) -> Result<(), Error> {
        let shares = c.across.iter().flatten().chain(c.along.iter().flatten());
        if shares.into_iter().any(|v| !(0.0..=1.0).contains(v)) {
            return fail("places in the picture of a brush go from 0 to 1");
        }
        // The limits of the reference.
        for (what, v, most) in [
            ("density", c.density, 10.0),
            ("detail", c.detail, 100.0),
            ("width_factor", c.width_factor, 100.0),
            ("edges", c.edges.map(|e| e[0].max(e[1])), 99.0),
            ("edges", c.edges.map(|e| e[0].min(e[1])), 99.0),
        ] {
            if v.is_some_and(|v| !(0.0..=most).contains(&v)) {
                return fail(format!("{what} goes from 0 to {most}"));
            }
        }
        if let Some(name) = &c.name {
            self.set_text(b, "name", "s", name.clone());
        }
        if let Some(kind) = c.kind {
            let all = KINDS.iter().find(|k| k.0 == kind);
            let name = all.map_or("SIMPLE", |k| k.1);
            self.set_constant(b, "drawingCurveType", "CArtPathDrawingCurveType", name);
        }
        let uv = self.need(b, "textureUvData")?;
        let fixed = self.need(b, "fixWidthData")?;
        let stamps = self.need(b, "spriteData")?;
        for (name, v) in ACROSS.into_iter().zip(c.across.into_iter().flatten()) {
            self.set_f32(uv, name, v);
        }
        for (name, v) in ALONG.into_iter().zip(c.along.into_iter().flatten()) {
            self.set_f32(uv, name, v);
        }
        for (name, v) in EDGES.into_iter().zip(c.edges.into_iter().flatten()) {
            self.set_f32(fixed, name, v);
        }
        if let Some(v) = c.density {
            self.set_f32(stamps, "density", v);
        }
        if let Some(v) = c.detail {
            self.set_f32(stamps, "useTextureMagnification", v.max(0.01));
        }
        if let Some(v) = c.width_factor {
            self.set_f32(b, "widthCoefficient", v);
        }
        Ok(())
    }

    pub fn change_brush(&mut self, id: &str, c: &BrushChange) -> Result<(), Error> {
        let b = self.brush_of(id)?;
        self.set_brush(b, c)
    }

    pub fn show_brushes(&self) -> Result<Vec<BrushInfo>, Error> {
        let one = |b: Node| {
            let guid = self.guid(b, "guid");
            let lines = self.lines().into_iter();
            let used = lines.filter(|l| self.guid(*l, "brushGuid") == guid);
            let picture = self.brush_picture(b)?.0;
            Ok(BrushInfo {
                id: self.id(b).to_owned(),
                size: [picture.width, picture.height],
                settings: self.brush_settings(b)?,
                stamps: self.stamps_of(b)?.len(),
                lines: used.map(|l| self.id(l).to_owned()).collect(),
            })
        };
        self.brushes().into_iter().map(one).collect()
    }

    /// The picture of a brush, and what to add to a place on its canvas to
    /// find it there.
    fn brush_picture(&self, b: Node) -> Result<(Picture, [f32; 2]), Error> {
        let texture = self.need(b, "textureInput")?;
        let input = self.need(texture, "currentTextureInputData")?;
        let guid = self.guid(input, "_modelImageGuid");
        let mut all = self.model_images().into_iter();
        let Some(image) = all.find(|m| self.guid(*m, "guid") == guid) else {
            return fail(format!("the brush {} has no picture", self.id(b)));
        };
        let picture = self.picture(self.need(image, "_filteredImage")?)?;
        let place = self.affine(image, "_materialLocalToCanvasTransform")?;
        let [x, y] = place.apply_f64([0.0; 2]).map(|v| -v as f32);
        Ok((picture, [x, y]))
    }

    /// Sizes of the stamps and their boxes (left, top, right, bottom).
    fn stamps_of(&self, b: Node) -> Result<Vec<(f32, [f32; 4])>, Error> {
        let sprites = self.need(b, "spriteData")?;
        let texture = self.need(b, "textureInput")?;
        let sizes = self.floats(self.need(sprites, "atlasSizeInfo")?);
        let places = self.floats(self.need(texture, "positions")?);
        // Corners: right top, left top, right bottom, left bottom.
        let boxes = places
            .as_chunks::<8>()
            .0
            .iter()
            .map(|p| [p[2], p[1], p[0], p[5]]);
        match sizes.len() == places.len() / 8 {
            true => Ok(sizes.into_iter().zip(boxes).collect()),
            false => Ok(Vec::new()),
        }
    }

    /// What a line is painted with; nothing without a brush.
    pub(crate) fn painter(&self, line: Node) -> Result<Option<Painter>, Error> {
        let guid = self.guid(line, "brushGuid");
        let mut all = self.brushes().into_iter();
        let Some(b) = all.find(|b| self.guid(*b, "guid") == guid) else {
            return Ok(None);
        };
        let c = self.brush_settings(b)?;
        let (picture, [x, y]) = self.brush_picture(b)?;
        let mut stamps = self.stamps_of(b)?;
        for (_, s) in &mut stamps {
            *s = [s[0] + x, s[1] + y, s[2] + x, s[3] + y];
        }
        if stamps.is_empty() {
            let (w, h) = (picture.width as f32, picture.height as f32);
            stamps.push((w.max(h), [0.0, 0.0, w, h]));
        }
        Ok(Some(Painter {
            kind: c.kind.unwrap_or(BrushKind::Repeat),
            across: c.across.unwrap_or_default(),
            along: c.along.unwrap_or_default(),
            edges: c.edges.unwrap_or_default(),
            density: c.density.unwrap_or(4.0),
            detail: c.detail.unwrap_or(1.0),
            width_factor: c.width_factor.unwrap_or(1.0),
            steps: self.number::<usize>(line, "divNum")?.max(1),
            stamps,
            picture,
        }))
    }

    /// A brush from one picture that lies along the line, or from many that
    /// are stamped on it.
    pub fn create_brush(
        &mut self,
        mut pictures: Vec<Picture>,
        id: Option<&str>,
        change: &BrushChange,
    ) -> Result<String, Error> {
        if pictures.iter().any(|p| p.width * p.height == 0) {
            return fail("a brush needs pictures that are not empty");
        }
        let id = self.choose_id(id, "ArtPathBrush")?;
        let name = change.name.clone().unwrap_or_else(|| id.clone());
        let kind = match pictures.len() {
            0 => return fail("a brush needs a picture"),
            1 => BrushKind::Tips,
            _ => BrushKind::Stamps,
        };
        let (picture, sizes) = match pictures.len() {
            1 => (pictures.remove(0), Vec::new()),
            _ => in_a_row(pictures),
        };
        let (width, height) = (picture.width, picture.height);
        // Textures have sides that are multiples of 64.
        let full = |n: usize| n.next_multiple_of(64) as f32;
        let size = [full(width), full(height)];

        let (mut s, root) = self.source()?;
        let place = l2d_psd::Picture {
            x: 0,
            y: 0,
            width,
            height,
            pixels: picture.pixels,
        };
        let layer = Layer {
            visible: true,
            ..Layer::new(&name, Content::Group(Vec::new()))
        };
        let (node, resource, picture) = self.layer(&mut s, root, &layer, &place)?;
        let image = self.model_image(&mut s, &layer, &place, node, resource, &picture)?;
        let share = [width as f32 / size[0], height as f32 / size[1]];
        let texture = self.texture(&name, resource, share)?;
        let psd = Document {
            width,
            height,
            ..Document::default()
        };
        let how = Import {
            name: name.clone(),
            file: format!("{name}.png"),
            clipping: false,
        };
        self.layered_image(&s, root, &psd, &how)?;
        self.image_group(&s, &how)?;

        let mut places = Vec::new();
        let mut left = 0.0;
        for v in &sizes {
            let (right, side) = (left + *v as f32, *v as f32);
            places.extend([right, 0.0, left, 0.0, right, side, left, side]);
            left = right + GAP as f32;
        }
        let words = |v: Vec<String>| (v.len(), v.join(" "));
        let floats = |v: &[f32]| words(v.iter().map(|v| java_f32(*v)).collect());
        let shares: Vec<f32> = places
            .iter()
            .enumerate()
            .map(|(i, v)| v / size[i % 2])
            .collect();
        let ((n, places), (_, shares)) = (floats(&places), floats(&shares));
        let (count, sizes) = words(sizes.iter().map(usize::to_string).collect());
        let field = |(name, v): (&&str, &str)| format!(r#"<f xs.n="{name}">{v}</f>"#);
        let uv: String = ACROSS
            .iter()
            .chain(&ALONG)
            .zip([
                "0.0", "0.3", "0.5", "0.7", "1.0", "0.0", "0.1", "0.6", "1.0",
            ])
            .map(field)
            .collect();
        let fixed: String = EDGES.iter().zip(["1.0", "1.0"]).map(field).collect();
        let owner = self.o.add(Object::new("CArtPathBrush"));
        let input = self.o.add(Object::new("CTextureInput_ModelImage"));
        let names = [
            ("owner", owner),
            ("input", input),
            ("texture", texture),
            ("image", image),
            ("guid", self.new_guid("CArtPathBrushGuid")),
        ];
        let text = r#"<CTextureInput_ModelImage><ACTextureInput xs.n="super">
<CAffine xs.n="optionalTransformOnCanvas" m00="1.0" m01="0.0" m02="0.0" m10="0.0" m11="1.0" m12="0.0" />
<CArtPathBrush xs.n="_owner" xs.ref="owner" /></ACTextureInput>
<CModelImageGuid xs.n="_modelImageGuid" xs.ref="image" /></CTextureInput_ModelImage>"#;
        self.fill(input, text, &names)?;
        let text = format!(
            r#"<CArtPathBrush><s xs.n="name">{}</s><CArtPathBrushGuid xs.n="guid" xs.ref="guid" />
<CArtPathBrushId xs.n="id" idstr="{id}" /><CArtPathDrawingCurveType xs.n="drawingCurveType" v="SIMPLE" />
<TextureUvData xs.n="textureUvData">{uv}</TextureUvData><FixWidthData xs.n="fixWidthData">{fixed}</FixWidthData>
<SpriteData xs.n="spriteData"><f xs.n="density">4.0</f><int-array xs.n="atlasSizeInfo" count="{count}">{sizes}</int-array>
<float-array xs.n="atlasUvInfo" count="{n}">{shares}</float-array><f xs.n="useTextureMagnification">1.0</f></SpriteData>
<f xs.n="widthCoefficient">1.0</f><CArtPathBrush_TextureInput xs.n="textureInput"><GTexture2D xs.n="texture" xs.ref="texture" />
<float-array xs.n="positions" count="{n}">{places}</float-array>
<GEditableMesh2 xs.n="editableMesh" nextPointUid="0" useDelaunayTriangulation="true"><float-array xs.n="point" count="0" />
<byte-array xs.n="pointPriority" count="0" /><short-array xs.n="edge" count="0" /><byte-array xs.n="edgePriority" count="0" />
<int-array xs.n="pointUid" count="0" /><GEditableMeshGuid xs.n="meshGuid" uuid="{}" note="(no debug info)" />
<CoordType xs.n="coordType"><s xs.n="coordName">Basic Coord</s></CoordType></GEditableMesh2>
<TextureState xs.n="textureState" v="MODEL_IMAGE" /><ColorComposition xs.n="colorComposition" v="NORMAL" />
<carray_list xs.n="_textureInputs" count="1"><CTextureInput_ModelImage xs.ref="input" /></carray_list>
<CTextureInput_ModelImage xs.n="currentTextureInputData" xs.ref="input" /></CArtPathBrush_TextureInput></CArtPathBrush>"#,
            escape(&name),
            random_uuid(),
        );
        self.fill(owner, &text, &names)?;
        let kind = change.kind.or(Some(kind));
        self.set_brush(
            owner,
            &BrushChange {
                kind,
                ..change.clone()
            },
        )?;

        // Projects of older versions have no such lists.
        if self.get(self.model, "artPathBrushesSetting").is_none() {
            let text = r#"<CArtPathBrushSetting><carray_list xs.n="brushes" count="0" /></CArtPathBrushSetting>"#;
            let made = self.build(text, &[])?;
            self.o.set_field(self.model, "artPathBrushesSetting", made);
        }
        let setting = self.need(self.model, "artPathBrushesSetting")?;
        self.append(setting, "brushes", owner)?;
        let textures = self.need(self.model, "textureManager")?;
        let used = "artPathBrushUsingLayeredImageIds";
        if self.get(textures, used).is_none() {
            let list = self.build(r#"<carray_list count="0" />"#, &[])?;
            self.o.set_field(textures, used, list);
        }
        self.append(textures, used, s.guid)?;
        Ok(id)
    }
}

/// Pixels between two stamps.
const GAP: usize = 2;

/// Pictures as squares in one row, the smallest first, with their sides.
fn in_a_row(mut pictures: Vec<Picture>) -> (Picture, Vec<usize>) {
    let side = |p: &Picture| p.width.max(p.height);
    pictures.sort_by_key(side);
    let sizes: Vec<usize> = pictures.iter().map(side).collect();
    let height = sizes.last().copied().unwrap_or(0);
    let width = sizes.iter().map(|s| s + GAP).sum::<usize>();
    let mut out = Picture {
        width,
        height,
        pixels: vec![[0; 4]; width * height],
    };
    let mut left = 0;
    for (p, s) in pictures.iter().zip(&sizes) {
        // The shorter side is made longer, as in the reference.
        let scale = [p.width, p.height].map(|v| v as f32 / *s as f32);
        for y in 0..*s {
            for x in 0..*s {
                let at = [x, y].map(|v| v as f32 + 0.5);
                let c = texel(p, at[0] * scale[0], at[1] * scale[1]);
                out.pixels[y * width + left + x] = straight(c, [0.0; 3]);
            }
        }
        left += s + GAP;
    }
    (out, sizes)
}

type Pixel = [f32; 4];

/// A place in a picture, mixed from four pixels, premultiplied.
fn texel(p: &Picture, x: f32, y: f32) -> Pixel {
    let (x, y) = (x - 0.5, y - 0.5);
    let (x0, y0) = (x.floor(), y.floor());
    let (tx, ty) = (x - x0, y - y0);
    let mut out = [0.0; 4];
    for (dy, wy) in [(0.0, 1.0 - ty), (1.0, ty)] {
        for (dx, wx) in [(0.0, 1.0 - tx), (1.0, tx)] {
            let (x, y, w) = (x0 + dx, y0 + dy, wx * wy);
            if w <= 0.0 || x < 0.0 || y < 0.0 {
                continue;
            }
            let (x, y) = (x as usize, y as usize);
            if x >= p.width || y >= p.height {
                continue;
            }
            let [r, g, b, a] = p.pixels[y * p.width + x].map(|v| f32::from(v) / 255.0);
            for (o, v) in out.iter_mut().zip([r * a, g * a, b * a, a]) {
                *o += v * w;
            }
        }
    }
    out
}

/// A premultiplied color as it is in files; `else_color` where nothing is.
fn straight(c: Pixel, else_color: [f32; 3]) -> [u8; 4] {
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
    let a = byte(c[3]);
    let [r, g, b] = match a {
        0 => else_color,
        _ => [c[0], c[1], c[2]].map(|v| v / c[3]),
    };
    [byte(r), byte(g), byte(b), a]
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// The picture of a brush in the color of a line; `c` is premultiplied.
fn tinted(c: Pixel, look: &LinePoint, opacity: f32) -> Pixel {
    let one = |i: usize| (c[i] * (1.0 - look.tint) + look.color[i] * look.tint * c[3]) * opacity;
    [one(0), one(1), one(2), c[3] * opacity]
}

/// Paints the picture of a line with a brush.
pub(crate) struct Painter {
    kind: BrushKind,
    across: [f32; 5],
    along: [f32; 4],
    edges: [f32; 2],
    density: f32,
    detail: f32,
    pub(crate) width_factor: f32,
    /// Between two points of the line, `divNum` of the reference.
    steps: usize,
    stamps: Vec<(f32, [f32; 4])>,
    picture: Picture,
}

/// A stamp on a line.
struct Stamp {
    /// Counted in pieces of the line.
    place: f32,
    scale: f32,
    turn: f32,
}

impl Painter {
    /// How far the paint goes from the middle, in half widths.
    pub(crate) fn reach(&self) -> f32 {
        match self.kind {
            // Corners of squares.
            BrushKind::Stamps => std::f32::consts::SQRT_2,
            _ => 1.0,
        }
    }

    pub(crate) fn paint(&self, band: &Band, points: &[LinePoint], curve: Curve) -> Picture {
        let [width, height] = band.size();
        let halves = (0..=2 * width).map(|i| i as f32 / 2.0);
        let spots = band.spots(points, halves);
        let paint = match self.kind {
            BrushKind::Stamps => self.stamped(band, points, curve, &spots),
            _ => self.strip(band, points.len(), &spots),
        };
        let mut pixels = Vec::with_capacity(paint.len());
        for (i, c) in paint.into_iter().enumerate() {
            let look = &spots[2 * (i % width) + 1].look;
            pixels.push(straight(c, look.color));
        }
        Picture {
            width,
            height,
            pixels,
        }
    }

    /// Where in the picture the steps of the line are, from left to right.
    fn run(&self, pieces: usize, closed: bool) -> Vec<f32> {
        let [start, from, to, end] = self.along;
        let n = self.steps;
        let count = pieces * (n + 1) + 1;
        if self.kind != BrushKind::Tips || closed {
            let one = |k: usize| {
                let t = (k % n) as f32 / n as f32;
                match (k / n).is_multiple_of(2) {
                    true => mix(from, to, t),
                    false => mix(to, from, t),
                }
            };
            let mut out: Vec<f32> = (0..count).map(one).collect();
            if closed {
                // The last piece leads back to the first point.
                out[count - 1] = out[0];
            }
            return out;
        }
        let line = |a: f32, b: f32, n: usize| {
            (0..n).map(move |i| mix(a, b, i as f32 / (n - 1).max(1) as f32))
        };
        if pieces <= 2 {
            return line(start, end, count).collect();
        }
        let (up, down) = (n.div_ceil(2), n / 2);
        let mut out: Vec<f32> = line(start, from, n + 2).collect();
        for _ in 3..pieces {
            out.extend((1..=up).map(|i| mix(from, to, i as f32 / up as f32)));
            out.extend((1..=down).map(|i| mix(to, from, i as f32 / (down + 1) as f32)));
            out.push(from);
        }
        out.extend((1..=n).map(|i| mix(from, to, i as f32 / (n + 1) as f32)));
        out.extend(line(to, end, n + 2));
        out
    }

    /// Where in the picture something beside the line is, from top to bottom.
    fn height_of(&self, off: f32, half: f32) -> f32 {
        let v = self.across;
        let [mut a, mut b] = self.edges;
        if self.kind == BrushKind::Repeat {
            let to = if off >= 0.0 { v[0] } else { v[4] };
            return mix(v[2], to, (off.abs() / half.max(1e-6)).min(1.0));
        }
        if 2.0 * half < a + b {
            (a, b) = (half, half);
        }
        let rows = [half, half - a, 0.0, b - half, -half];
        for i in 0..4 {
            if off >= rows[i + 1] {
                let long = rows[i] - rows[i + 1];
                let t = if long > 0.0 {
                    (rows[i] - off) / long
                } else {
                    0.0
                };
                return mix(v[i], v[i + 1], t.clamp(0.0, 1.0));
            }
        }
        v[4]
    }

    /// The picture laid along the line.
    fn strip(&self, band: &Band, points: usize, spots: &[Spot]) -> Vec<Pixel> {
        let [width, height] = band.size();
        let (wide, high) = (self.picture.width as f32, self.picture.height as f32);
        let run = self.run(if band.closed { points } else { points - 1 }, band.closed);
        let along = |place: f32| {
            let k = (place * (self.steps + 1) as f32).clamp(0.0, (run.len() - 1) as f32);
            let i = (k as usize).min(run.len() - 2);
            mix(run[i], run[i + 1], k - i as f32) * wide
        };
        let mut out = vec![[0.0; 4]; width * height];
        for x in 0..width {
            let (a, m, b) = (&spots[2 * x], &spots[2 * x + 1], &spots[2 * x + 2]);
            let half = m.look.width / 2.0;
            let (from, to) = (along(a.place), along(b.place));
            let fine = ((to - from).abs().ceil() as usize).clamp(1, 8);
            for y in 0..height {
                let [top, bottom] = [y, y + 1].map(|y| band.off(y as f32, half));
                if bottom >= half || top <= -half {
                    continue;
                }
                let deep = (self.height_of(bottom, half) - self.height_of(top, half)).abs() * high;
                let rows = (deep.ceil() as usize).clamp(8, 32);
                let mut sum = [0.0; 4];
                for j in 0..rows {
                    let off = mix(top, bottom, (j as f32 + 0.5) / rows as f32);
                    if off.abs() > half {
                        continue;
                    }
                    let v = self.height_of(off, half) * high;
                    for i in 0..fine {
                        let t = (i as f32 + 0.5) / fine as f32;
                        if !band.inside(x as f32 + t) {
                            continue;
                        }
                        let c = texel(&self.picture, mix(from, to, t), v);
                        sum.iter_mut().zip(c).for_each(|(s, c)| *s += c);
                    }
                }
                let c = sum.map(|s| s / (rows * fine) as f32);
                out[y * width + x] = tinted(c, &m.look, m.look.opacity);
            }
        }
        out
    }

    /// Stamps between two places of a line, as close as their size asks for.
    fn between(
        &self,
        points: &[LinePoint],
        [a, b]: [([f32; 2], f32, f32); 2],
        number: usize,
        out: &mut Vec<Stamp>,
    ) {
        let half = |place: f32| look_at(points, place).width / 2.0;
        let both = half(a.1) + half(b.1);
        if both / 2.0 < 0.1 {
            return;
        }
        let size = 0.75 * both;
        let gap = (a.0[0] - b.0[0]).hypot(a.0[1] - b.0[1]) * self.density;
        let scale = if size < gap { 1.0 } else { gap / size };
        if scale < 0.2 {
            return;
        }
        let m = (
            [mix(a.0[0], b.0[0], 0.5), mix(a.0[1], b.0[1], 0.5)],
            mix(a.1, b.1, 0.5),
            mix(a.2, b.2, 0.5),
        );
        out.push(Stamp {
            place: m.1,
            scale,
            turn: turn(number, m.2),
        });
        self.between(points, [a, m], number, out);
        self.between(points, [m, b], number, out);
    }

    /// Small pictures all along the line, one on the other.
    fn stamped(
        &self,
        band: &Band,
        points: &[LinePoint],
        curve: Curve,
        spots: &[Spot],
    ) -> Vec<Pixel> {
        let pieces = if band.closed {
            points.len()
        } else {
            points.len() - 1
        };
        let steps = self.steps + 1;
        let line = line_of(points, band.closed, curve, &vec![steps; pieces]);
        let places = line.iter().map(|s| s.at).chain(
            // The last piece leads back to the first point.
            band.closed.then_some(line[0].at),
        );
        let places: Vec<([f32; 2], f32)> = places
            .enumerate()
            .map(|(k, at)| (at, k as f32 / steps as f32))
            .collect();
        let mut stamps = Vec::new();
        for (i, w) in places.windows(2).enumerate() {
            stamps.push(Stamp {
                place: w[0].1,
                scale: 1.0,
                turn: turn(i, 0.0),
            });
            let ends = [(w[0].0, w[0].1, 0.0), (w[1].0, w[1].1, 1.0)];
            self.between(points, ends, i, &mut stamps);
        }

        let [width, height] = band.size();
        let mut out = vec![[0.0; 4]; width * height];
        for s in &stamps {
            let look = look_at(points, s.place);
            let half = look.width / 2.0 * s.scale;
            if half < 0.05 {
                continue;
            }
            // The smallest picture that is not too small.
            let wanted = look.width / 2.0 * self.detail - 1e-4;
            let found = self.stamps.iter().find(|p| p.0 >= wanted);
            let Some((size, area)) = found.or(self.stamps.last()) else {
                continue;
            };
            let fine = ((size / (2.0 * half)).ceil() as usize).clamp(2, 6);
            let middle = band.column_of(s.place);
            let far = half * std::f32::consts::SQRT_2 + 1.0;
            // On a closed line a stamp at the seam is on both sides of it.
            let round = band.long();
            let shifts: &[f32] = if band.closed {
                &[-round, 0.0, round]
            } else {
                &[0.0]
            };
            let (sin, cos) = s.turn.sin_cos();
            for shift in shifts {
                let at = middle + shift;
                let first = (at - far).floor().max(0.0) as usize;
                let last = ((at + far).ceil().max(0.0) as usize).min(width);
                for x in first..last {
                    let own = spots[2 * x + 1].look.width / 2.0;
                    for y in 0..height {
                        let [top, bottom] = [y, y + 1].map(|y| band.off(y as f32, own));
                        if bottom > far || top < -far {
                            continue;
                        }
                        let mut sum = [0.0; 4];
                        for j in 0..fine {
                            let off = mix(top, bottom, (j as f32 + 0.5) / fine as f32);
                            for i in 0..fine {
                                let dx = x as f32 + (i as f32 + 0.5) / fine as f32 - at;
                                let u = (dx * cos - off * sin) / half;
                                let v = (-dx * sin - off * cos) / half;
                                if u.abs() > 1.0 || v.abs() > 1.0 {
                                    continue;
                                }
                                let c = texel(
                                    &self.picture,
                                    mix(area[0], area[2], (u + 1.0) / 2.0),
                                    mix(area[1], area[3], (v + 1.0) / 2.0),
                                );
                                sum.iter_mut().zip(c).for_each(|(s, c)| *s += c);
                            }
                        }
                        let c = sum.map(|v| v / (fine * fine) as f32);
                        let c = tinted(c, &look, look.opacity * s.scale);
                        let under = &mut out[y * width + x];
                        for (o, v) in under.iter_mut().zip(c) {
                            *o = v + *o * (1.0 - c[3]);
                        }
                    }
                }
            }
        }
        out
    }
}

/// How a stamp is turned: any fixed disorder does.
fn turn(number: usize, share: f32) -> f32 {
    let mut x = ((number as u64) << 16) + (share * 4096.0) as u64 + 1;
    for _ in 0..2 {
        x = (x ^ (x >> 31)).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    }
    ((x >> 32) % 360) as f32 * std::f32::consts::PI / 180.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::LineChange;

    fn plain(width: usize, height: usize, color: impl Fn(usize) -> [u8; 4]) -> Picture {
        let pixels = (0..width * height).map(|i| color(i % width)).collect();
        Picture {
            width,
            height,
            pixels,
        }
    }

    fn line(e: &mut Editor, brush: &str, at: &[[f32; 2]], tint: f32) -> String {
        let one = |at: &[f32; 2]| LinePoint {
            at: *at,
            width: 20.0,
            tint,
            color: [1.0, 1.0, 0.0],
            ..LinePoint::default()
        };
        let points: Vec<LinePoint> = at.iter().map(one).collect();
        let change = LineChange {
            brush: Some(brush.into()),
            ..LineChange::default()
        };
        e.create_line(&points, None, None, None, None, &change)
            .unwrap()
    }

    /// The picture of a line after it became a mesh, and the row in its middle.
    fn painted(e: &mut Editor, id: &str) -> (Picture, Vec<[u8; 4]>) {
        assert!(e.lines_to_meshes(&[id.to_owned()]).unwrap().is_empty());
        let (_, image, _) = e.image_of(e.thing(id).unwrap()).unwrap();
        let p = e.picture(e.need(image, "_filteredImage").unwrap()).unwrap();
        let row = p.pixels[p.height / 2 * p.width..][..p.width].to_vec();
        (p, row)
    }

    const FIVE: [[f32; 2]; 5] = [
        [50.0, 50.0],
        [150.0, 50.0],
        [250.0, 50.0],
        [350.0, 50.0],
        [450.0, 50.0],
    ];

    #[test]
    fn the_ends_of_a_picture_are_at_the_ends_of_a_line() {
        let mut e = Editor::new("brush", 500, 100).unwrap();
        let (red, green, blue) = ([255, 0, 0, 255], [0, 255, 0, 255], [0, 0, 255, 255]);
        let picture = plain(200, 40, |x| match x {
            0..20 => red,
            20..120 => green,
            _ => blue,
        });
        let id = e
            .create_brush(vec![picture], None, &BrushChange::default())
            .unwrap();
        let own = line(&mut e, &id, &FIVE, 0.0);
        let yellow = line(&mut e, &id, &FIVE, 1.0);

        // Everything is still there after a round trip.
        let mut e = Editor::open(&e.write()).unwrap();
        let all = e.show_brushes().unwrap();
        assert_eq!(all[0].settings.kind, Some(BrushKind::Tips));
        assert_eq!(all[0].settings.along, Some([0.0, 0.1, 0.6, 1.0]));
        assert_eq!((all[0].size, all[0].lines.len()), ([200, 40], 2));

        // The line begins after the room for a round end.
        let (_, row) = painted(&mut e, &own);
        for (x, want) in [(30, red), (150, green), (250, green), (390, blue)] {
            assert_eq!(row[11 + x], want, "at {x}");
        }
        assert_eq!((row[5][3], row[row.len() - 6][3]), (0, 0));
        let (_, row) = painted(&mut e, &yellow);
        assert_eq!(
            (row[41], row[401]),
            ([255, 255, 0, 255], [255, 255, 0, 255])
        );
    }

    #[test]
    fn strips_at_the_sides_keep_their_width() {
        let mut e = Editor::new("brush", 500, 100).unwrap();
        let pixels = (0..40 * 40).map(|i| match i / 40 {
            0..12 => [255, 0, 0, 255],
            _ => [0, 0, 255, 255],
        });
        let picture = Picture {
            width: 40,
            height: 40,
            pixels: pixels.collect(),
        };
        let change = BrushChange {
            kind: Some(BrushKind::Edges),
            edges: Some([4.0, 1.0]),
            ..BrushChange::default()
        };
        let id = e.create_brush(vec![picture], None, &change).unwrap();
        let id = line(&mut e, &id, &FIVE, 0.0);
        let (p, _) = painted(&mut e, &id);
        let column: Vec<[u8; 4]> = p
            .pixels
            .iter()
            .skip(200)
            .step_by(p.width)
            .copied()
            .collect();
        // The upper 0.3 of the picture is 4 pixels high.
        let red = column.iter().filter(|c| c[0] > 128 && c[3] > 128).count();
        let blue = column.iter().filter(|c| c[2] > 128 && c[3] > 128).count();
        assert_eq!((red, blue), (4, 16), "{column:?}");
    }

    #[test]
    fn stamps_cover_a_line() {
        let mut e = Editor::new("brush", 500, 100).unwrap();
        let pictures = vec![
            plain(24, 12, |_| [0, 200, 0, 255]),
            plain(8, 8, |_| [200, 0, 0, 255]),
        ];
        let id = e
            .create_brush(pictures, None, &BrushChange::default())
            .unwrap();
        let all = e.show_brushes().unwrap();
        assert_eq!((all[0].stamps, all[0].size), (2, [36, 24]));
        // Half the width is 10: the smallest picture that is large enough.
        let large = line(&mut e, &id, &FIVE, 0.0);
        let change = BrushChange {
            detail: Some(0.5),
            ..BrushChange::default()
        };
        let (_, row) = painted(&mut e, &large);
        let middle = &row[20..row.len() - 40];
        assert!(middle.iter().all(|c| *c == [0, 200, 0, 255]), "{middle:?}");
        e.change_brush(&id, &change).unwrap();
        let small = line(&mut e, &id, &FIVE, 0.0);
        let (_, row) = painted(&mut e, &small);
        assert_eq!(row[200], [200, 0, 0, 255]);
        assert!(e.change_brush("Nothing", &change).is_err());
    }

    #[test]
    fn a_line_from_another_project_leaves_its_brush_behind() {
        let mut from = Editor::new("from", 500, 100).unwrap();
        let brush = plain(20, 10, |_| [9, 9, 9, 255]);
        let brush = from.create_brush(vec![brush], Some("Pen"), &BrushChange::default());
        let id = line(&mut from, &brush.unwrap(), &FIVE, 0.0);
        let same = Editor::open(&from.write()).unwrap();
        let mut to = Editor::new("to", 500, 100).unwrap();
        let got = to
            .bring(same, std::slice::from_ref(&id), true, None)
            .unwrap();
        assert_eq!(got.notes, ["ArtPath lost its brush"]);
        assert!(to.painter(to.thing(&id).unwrap()).unwrap().is_none());
        // The project with the brush keeps it.
        let same = Editor::open(&from.write()).unwrap();
        let got = from.bring(same, &[id], true, None).unwrap();
        assert!(got.notes.is_empty(), "{:?}", got.notes);
        assert_eq!(from.show_brushes().unwrap()[0].lines.len(), 2);
    }
}
