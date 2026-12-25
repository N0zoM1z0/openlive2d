//! Line art: lines with a width, made of a few points. Players do not know
//! them, so they become meshes with a picture before an export. Rules:
//! `docs/reverse-engineering/20-line-art.md`.

use std::collections::HashSet;

use l2d_mesh::stroke::{Curve, Sample, beside, sample};
use l2d_project::model::ROOT_DEFORMER;
use l2d_project::texture::Picture;
use l2d_psd::{Content, Document, Layer};
use l2d_xml::{Node, Object, java_f32};

use crate::brushes::Painter;
use crate::import::{Import, Made};
use crate::meshing::MeshData;
use crate::pose::Values;
use crate::templates::{LOOK, base, form_base};
use crate::{Editor, Error, fail};

type Point = [f32; 2];

pub(crate) const LINE: &str = "CArtPathSource";

/// A point of a line.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LinePoint {
    /// On the canvas.
    pub at: Point,
    /// In canvas pixels, from side to side.
    pub width: f32,
    pub opacity: f32,
    pub color: [f32; 3],
    /// How far the color replaces those of a brush. Without a brush the line
    /// is black under the color.
    pub tint: f32,
    /// The pieces next to it are straight.
    pub corner: bool,
}

impl Default for LinePoint {
    fn default() -> Self {
        LinePoint {
            at: [0.0; 2],
            width: 6.0,
            opacity: 1.0,
            color: [0.0; 3],
            tint: 1.0,
            corner: false,
        }
    }
}

/// What a line has besides its points.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LineChange {
    /// The last point is joined to the first one.
    pub closed: Option<bool>,
    pub curve: Option<Curve>,
    /// The id of a brush; empty for none.
    pub brush: Option<String>,
}

/// A change of some points of a line.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PointChange {
    /// Without it all points.
    pub points: Option<Vec<usize>>,
    pub at: Option<Point>,
    pub width: Option<f32>,
    pub opacity: Option<f32>,
    pub color: Option<[f32; 3]>,
    pub tint: Option<f32>,
    pub corner: Option<bool>,
}

const COLORS: [&str; 4] = ["colorRed", "colorGreen", "colorBlue", "colorAlpha"];
const VALUES: [&str; 6] = [
    "width",
    "opacity",
    "colorRed",
    "colorGreen",
    "colorBlue",
    "colorAlpha",
];

impl Editor {
    fn line(&self, id: &str) -> Result<Node, Error> {
        let n = self.thing(id)?;
        match self.tag(n) == LINE {
            true => Ok(n),
            false => fail(format!("{id} is no line")),
        }
    }

    pub(crate) fn lines(&self) -> Vec<Node> {
        let mut all = self.table("drawableSourceSet", "_sources");
        all.retain(|n| self.tag(*n) == LINE);
        all
    }

    fn new_line_point(&mut self, owner: Node, id: Node, p: &LinePoint) -> Result<Node, Error> {
        let zero = |name: &str| {
            format!(r#"<GVector2 xs.n="{name}"><f xs.n="x">0.0</f><f xs.n="y">0.0</f></GVector2>"#)
        };
        let f = |v: f32| java_f32(v);
        let text = format!(
            r#"<CArtPathPoint><CDrawableGuid xs.n="ownerGuid" xs.ref="owner" /><CArtPathPointGuid xs.n="ctrlPtId" xs.ref="id" />
<CSplineCurvePoint xs.n="curvePointPosition"><GVector2 xs.n="point"><f xs.n="x">{}</f><f xs.n="y">{}</f></GVector2>{}{}</CSplineCurvePoint>
<f xs.n="width">{}</f><f xs.n="opacity">{}</f><f xs.n="colorRed">{}</f><f xs.n="colorGreen">{}</f><f xs.n="colorBlue">{}</f>
<f xs.n="colorAlpha">{}</f><b xs.n="isCorner">{}</b></CArtPathPoint>"#,
            f(p.at[0]),
            f(p.at[1]),
            zero("startVelocity"),
            zero("endVelocity"),
            f(p.width / 2.0),
            f(p.opacity),
            f(p.color[0]),
            f(p.color[1]),
            f(p.color[2]),
            f(p.tint),
            p.corner,
        );
        self.build(&text, &[("owner", owner), ("id", id)])
    }

    /// A new line in front of a part.
    pub fn create_line(
        &mut self,
        points: &[LinePoint],
        id: Option<&str>,
        name: Option<&str>,
        part: Option<&str>,
        deformer: Option<&str>,
        change: &LineChange,
    ) -> Result<String, Error> {
        if points.len() < 2 {
            return fail("a line has two points at least");
        }
        points.iter().try_for_each(check)?;
        let id = self.choose_id(id, "ArtPath")?;
        let part = self.part(part)?;
        let (form, guid) = (self.new_guid("CFormGuid"), self.new_guid("CDrawableGuid"));
        let owner = self.o.add(Object::new(LINE));
        let old = self.first_of("drawableSourceSet", LINE);
        let null = "00000000-0000-0000-0000-000000000000";
        let text = format!(
            r#"<CArtPathSource><ACDrawableSource xs.n="super">{}<CDrawableId xs.n="id" idstr="{id}" />
<CDrawableGuid xs.n="guid" xs.ref="guid" /><CDeformerGuid xs.n="targetDeformerGuid" uuid="{ROOT_DEFORMER}" note="ROOT" />
<carray_list xs.n="clipGuidList" count="0" /><b xs.n="invertClippingMask">false</b></ACDrawableSource>
<CArtPathBrushGuid xs.n="brushGuid" uuid="{null}" note="(no debug info)" />
<carray_list xs.n="keyforms" count="1"><CArtPathForm><ACDrawableForm xs.n="super">{}<i xs.n="drawOrder">500</i>{LOOK}
<CoordType xs.n="coordType"><s xs.n="coordName">Canvas</s></CoordType></ACDrawableForm>
<carray_list xs.n="positions" count="0" /></CArtPathForm></carray_list><i xs.n="divNum">20</i>
<LineAlgorithm xs.n="lineAlgorithm" v="LCNS" /><LineAlignment xs.n="lineAlignment" v="CENTER" /><s xs.n="userData" />
<b xs.n="isClosed">false</b></CArtPathSource>"#,
            base(name.unwrap_or(&id)),
            form_base(LINE),
        );
        let n = self.settle(owner, &text, form, guid, old)?;
        let made = points.iter().map(|p| {
            let id = self.new_guid("CArtPathPointGuid");
            self.new_line_point(guid, id, p)
        });
        let made = made.collect::<Result<Vec<_>, _>>()?;
        self.set_list(self.items(n, "keyforms")[0], "positions", made)?;
        self.set_line(n, change)?;
        self.add_source("drawableSourceSet", n)?;
        self.put_in_part(n, part, 0)?;
        if deformer.is_some() {
            self.set_deformer(&id, deformer)?;
        }
        Ok(id)
    }

    /// A closed line that belongs to a mesh.
    pub fn outline_line(
        &mut self,
        mesh: &str,
        id: Option<&str>,
        points: &[LinePoint],
    ) -> Result<String, Error> {
        let n = self.thing(mesh)?;
        let (part, _) = self.place_of(n)?;
        let part = (part != self.root_part()?).then(|| self.id(part).to_owned());
        let deformer = self.parent_deformer(n).map(|d| self.id(d).to_owned());
        let name = self.text(n, "localName").unwrap_or(mesh);
        let name = format!("{name} outline");
        let closed = LineChange {
            closed: Some(true),
            ..LineChange::default()
        };
        self.create_line(
            points,
            id,
            Some(&name),
            part.as_deref(),
            deformer.as_deref(),
            &closed,
        )
    }

    pub fn line_ids(&self) -> Vec<String> {
        let lines = self.lines().into_iter();
        lines.map(|n| self.id(n).to_owned()).collect()
    }

    fn set_line(&mut self, n: Node, c: &LineChange) -> Result<(), Error> {
        if let Some(closed) = c.closed {
            self.set_flag(n, "isClosed", closed);
        }
        if let Some(curve) = c.curve {
            let name = match curve {
                Curve::Even => "LCNS",
                Curve::Local => "SNS",
            };
            self.set_constant(n, "lineAlgorithm", "LineAlgorithm", name);
        }
        if let Some(brush) = &c.brush {
            self.set_line_brush(n, brush)?;
        }
        Ok(())
    }

    pub fn change_line(
        &mut self,
        id: &str,
        change: &LineChange,
        at: &[(String, f32)],
        points: &[PointChange],
    ) -> Result<(), Error> {
        let n = self.line(id)?;
        self.set_line(n, change)?;
        for c in points {
            let forms = self.forms_at(n, at)?;
            // Corners are the same at all keys, or the line would jump.
            if let Some(corner) = c.corner {
                for f in self.items(n, "keyforms") {
                    for p in self.chosen_points(n, f, c)? {
                        self.set_flag(p, "isCorner", corner);
                    }
                }
            }
            for (_, f) in &forms {
                for p in self.chosen_points(n, *f, c)? {
                    if let Some(w) = c.width {
                        self.set_f32(p, "width", (w / 2.0).clamp(0.0, 2000.0));
                    }
                    if let Some(o) = c.opacity {
                        self.set_f32(p, "opacity", o.clamp(0.0, 1.0));
                    }
                    if let Some([r, g, b]) = c.color {
                        for (name, v) in COLORS.into_iter().zip([r, g, b, 1.0]) {
                            self.set_f32(p, name, v.clamp(0.0, 1.0));
                        }
                    }
                    if let Some(t) = c.tint {
                        self.set_f32(p, COLORS[3], t.clamp(0.0, 1.0));
                    }
                }
            }
            if let Some(to) = c.at {
                let Some([i]) = c.points.as_deref() else {
                    return fail("say which point goes there");
                };
                self.reshape(n, at, &mut |p| {
                    p[*i] = to;
                    Ok(())
                })?;
            }
        }
        Ok(())
    }

    fn chosen_points(&self, n: Node, form: Node, c: &PointChange) -> Result<Vec<Node>, Error> {
        let all = self.items(form, "positions");
        let Some(wanted) = &c.points else {
            return Ok(all);
        };
        let one = |i: &usize| all.get(*i).copied();
        let found: Option<Vec<Node>> = wanted.iter().map(one).collect();
        found.ok_or_else(|| Error(format!("{} has {} points", self.id(n), all.len())))
    }

    /// The points of a line at some values, on the canvas.
    pub fn line_points(&self, id: &str, pose: &[(String, f32)]) -> Result<Vec<LinePoint>, Error> {
        let n = self.line(id)?;
        let values = self.values_of(pose)?;
        let terms = self.terms(n, &values)?;
        self.mixed_points(n, &terms, &values)
    }

    /// The points of some forms, mixed and on the canvas.
    fn mixed_points(
        &self,
        n: Node,
        terms: &[(Node, f32)],
        values: &Values,
    ) -> Result<Vec<LinePoint>, Error> {
        let mut out: Vec<LinePoint> = Vec::new();
        let mut places: Vec<f32> = Vec::new();
        for (f, w) in terms {
            let points = self.items(*f, "positions");
            if out.is_empty() {
                let nothing = LinePoint {
                    width: 0.0,
                    opacity: 0.0,
                    tint: 0.0,
                    ..LinePoint::default()
                };
                out = vec![nothing; points.len()];
                places = vec![0.0; points.len() * 2];
            }
            let own = self.floats(self.need(*f, "positions")?);
            places.iter_mut().zip(own).for_each(|(s, p)| *s += p * w);
            for (o, p) in out.iter_mut().zip(points) {
                o.width += self.number::<f32>(p, "width")? * 2.0 * w;
                o.opacity += self.number::<f32>(p, "opacity")? * w;
                o.corner |= self.flag(p, "isCorner");
                o.tint += self.number::<f32>(p, COLORS[3])? * w;
                for (c, name) in o.color.iter_mut().zip(COLORS) {
                    *c += self.number::<f32>(p, name)? * w;
                }
            }
        }
        if let Some(d) = self.parent_deformer(n) {
            self.space(d, values)?.to_canvas(&mut places);
        }
        for (o, p) in out.iter_mut().zip(places.as_chunks::<2>().0) {
            o.at = *p;
            o.width = o.width.max(0.0);
            o.opacity = o.opacity.clamp(0.0, 1.0);
            o.tint = o.tint.clamp(0.0, 1.0);
        }
        Ok(out)
    }

    fn curve_of(&self, n: Node) -> (Curve, bool) {
        let curve = match self.constant(n, "lineAlgorithm") == "SNS" {
            true => Curve::Local,
            false => Curve::Even,
        };
        (curve, self.flag(n, "isClosed"))
    }

    /// Put another point on a line, before point `index`, without bending the
    /// line much. At other keys it lies at the same share of the way.
    pub fn add_line_point(&mut self, id: &str, index: usize, share: f32) -> Result<(), Error> {
        let n = self.line(id)?;
        let (curve, closed) = self.curve_of(n);
        let count = self.items(self.items(n, "keyforms")[0], "positions").len();
        let last = if closed { count } else { count - 1 };
        if !(1..=last).contains(&index) || !(0.0..=1.0).contains(&share) {
            return fail(format!(
                "a point can go before point 1 to {last}, at a share of the way from 0 to 1"
            ));
        }
        let guid = self.need(n, "guid")?;
        let identity = self.new_guid("CArtPathPointGuid");
        for f in self.items(n, "keyforms") {
            let mut list = self.items(f, "positions");
            let places = self.floats(self.need(f, "positions")?);
            let places = places.as_chunks::<2>().0;
            let corners: Vec<bool> = list.iter().map(|p| self.flag(*p, "isCorner")).collect();
            let mut parts = vec![1; count];
            parts[index - 1] = 64;
            let line = sample(places, &corners, closed, curve, &parts);
            // The last piece of a closed line ends where the first one begins.
            let ring = line[index - 1..].iter().chain(&line[..1]);
            let piece: Vec<Point> = ring.take(65).map(|s| s.at).collect();
            let at = along(&piece, share);
            let (a, b) = (list[index - 1], list[index % count]);
            let mix = |name: &str| -> Result<f32, Error> {
                let (a, b): (f32, f32) = (self.number(a, name)?, self.number(b, name)?);
                Ok(a + (b - a) * share)
            };
            let p = LinePoint {
                at,
                width: mix("width")? * 2.0,
                opacity: mix("opacity")?,
                color: [mix(COLORS[0])?, mix(COLORS[1])?, mix(COLORS[2])?],
                tint: mix(COLORS[3])?,
                corner: self.flag(a, "isCorner") && self.flag(b, "isCorner"),
            };
            let new = self.new_line_point(guid, identity, &p)?;
            list.insert(index, new);
            self.set_list(f, "positions", list)?;
        }
        Ok(())
    }

    pub fn delete_line_points(&mut self, id: &str, points: &[usize]) -> Result<(), Error> {
        let n = self.line(id)?;
        let count = self.items(self.items(n, "keyforms")[0], "positions").len();
        let gone: HashSet<usize> = points.iter().copied().collect();
        if let Some(i) = gone.iter().find(|i| **i >= count) {
            return fail(format!("{id} has {count} points and no {i}"));
        }
        if count - gone.len() < 2 {
            return fail("a line has two points at least; delete the object instead");
        }
        for f in self.items(n, "keyforms") {
            let all = self.items(f, "positions").into_iter().enumerate();
            let left = all.filter(|(i, _)| !gone.contains(i)).map(|(_, p)| p);
            let left = left.collect();
            self.set_list(f, "positions", left)?;
        }
        Ok(())
    }

    // --- Lines as meshes ---------------------------------------------------------------

    /// Turn lines into meshes with a picture. They keep their ids, keys, place,
    /// masks and everything else, but colors and opacities along the line are
    /// those at the default values.
    pub fn lines_to_meshes(&mut self, ids: &[String]) -> Result<Vec<String>, Error> {
        let mut notes = Vec::new();
        for id in ids {
            let n = self.line(id)?;
            self.line_to_mesh(n, &mut notes)?;
        }
        Ok(notes)
    }

    /// The forms of an object with the values of the parameters there.
    fn forms_and_values(&self, n: Node) -> Result<Vec<(Values, Node)>, Error> {
        let mut out = self.cell_keys(n)?;
        for t in self.blend_targets(n) {
            let key: f32 = self.number(t, "keyValue")?;
            let form = self.form(n, self.need(t, "keyformGuid")?)?;
            let at = [(self.guid(t, "parameterGuid").to_owned(), key)];
            out.push((at.into(), form));
        }
        Ok(out)
    }

    fn line_to_mesh(&mut self, line: Node, notes: &mut Vec<String>) -> Result<(), Error> {
        let id = self.id(line).to_owned();
        let defaults = self.defaults()?;
        let (curve, closed) = self.curve_of(line);
        let brush = self.painter(line).unwrap_or_else(|e| {
            notes.push(format!("{id}: painted without its brush: {e}"));
            None
        });
        let wider = |mut points: Vec<LinePoint>| {
            if let Some(b) = &brush {
                points.iter_mut().for_each(|p| p.width *= b.width_factor);
            }
            points
        };
        let rest = wider(self.mixed_points(line, &self.terms(line, &defaults)?, &defaults)?);
        let closed = closed && rest.len() > 2;
        let parts = divisions(&rest, closed);
        let reach = brush.as_ref().map_or(1.0, Painter::reach);
        let band = Band::new(&rest, closed, curve, &parts, reach);
        let picture = match &brush {
            Some(b) => b.paint(&band, &rest, curve),
            None => band.picture(&rest),
        };
        let aligned = match self.constant(line, "lineAlignment") {
            "LEFT_CCW" => -1.0,
            "RIGHT_CCW" => 1.0,
            _ => 0.0,
        };
        // The picture may lie anywhere, best where the line begins.
        let corner = rest[0].at.map(|v| v.round());
        let flat: Vec<Point> = band
            .flat
            .iter()
            .map(|p| [p[0] + corner[0], p[1] + corner[1]])
            .collect();
        let name = self.text(line, "localName").unwrap_or(&id).to_owned();
        let mesh = self.picture_mesh(&name, picture, corner)?;
        let border = band.border().into_iter();
        let data = MeshData {
            points: flat,
            edges: border.map(|e| (e, 30)).collect(),
            uids: None,
        };
        self.set_mesh(mesh, &data)?;
        let template = self.items(mesh, "keyforms")[0];

        let forms = self.forms_and_values(line)?;
        let parent = self.parent_deformer(line);
        let mut keyforms = Vec::new();
        for f in self.items(line, "keyforms") {
            let Some((at, _)) = forms.iter().find(|(_, x)| *x == f) else {
                continue;
            };
            let mut values = defaults.clone();
            values.extend(at.clone());
            let points = wider(self.mixed_points(line, &[(f, 1.0)], &values)?);
            if points.len() != rest.len() {
                return fail(format!("{id} has forms with different numbers of points"));
            }
            let mut places = band.places(&points, curve, &parts, aligned).concat();
            if let Some(d) = parent {
                self.space(d, &values)?.from_canvas(&mut places);
            }
            let new = self.copy(template);
            for field in [
                "guid",
                "drawOrder",
                "opacity",
                "multiplyColor",
                "screenColor",
                "coordType",
            ] {
                if let Some(v) = self.get(f, field) {
                    self.o.set_field(new, field, v);
                }
            }
            self.o.set_field(new, "_source", mesh);
            self.put_points(new, &places);
            keyforms.push(new);
        }
        self.set_list(mesh, "keyforms", keyforms)?;

        // The mesh takes over everything else the line was.
        for field in [
            "localName",
            "isVisible",
            "isLocked",
            "parentGuid",
            "keyformGridSource",
            "keyformMorphTargetSet",
            "labelColor",
            "id",
            "guid",
            "targetDeformerGuid",
            "clipGuidList",
            "invertClippingMask",
            "userData",
        ] {
            if let Some(v) = self.get(line, field) {
                self.o.set_field(mesh, field, v);
            }
        }
        for x in self.items(line, "_extensions") {
            if self.tag(x) == "CExtendedInterpolationExtension" {
                self.append(mesh, "_extensions", x)?;
            }
        }
        for n in self.o.reachable() {
            for (_, c) in &mut self.o[n].children {
                if *c == line {
                    *c = mesh;
                }
            }
        }
        Ok(())
    }

    /// A mesh with a picture of its own, in no part yet.
    fn picture_mesh(&mut self, name: &str, picture: Picture, at: Point) -> Result<Node, Error> {
        let canvas = self.canvas()?.map(|v| v as usize);
        let layer = Layer {
            visible: true,
            ..Layer::new(
                name,
                Content::Picture(l2d_psd::Picture {
                    x: at[0] as i32,
                    y: at[1] as i32,
                    width: picture.width,
                    height: picture.height,
                    pixels: picture.pixels,
                }),
            )
        };
        let psd = Document {
            width: canvas[0],
            height: canvas[1],
            layers: vec![layer],
            ..Document::default()
        };
        let how = Import {
            name: name.to_owned(),
            file: format!("{name}.psd"),
            clipping: false,
        };
        let (mut s, root) = self.source()?;
        let made = self.layers(&mut s, root, &psd.layers, &mut Vec::new())?;
        self.layered_image(&s, root, &psd, &how)?;
        self.image_group(&s, &how)?;
        self.pending.clear();
        match made[..] {
            [Made::Mesh { node, .. }] => Ok(node),
            _ => fail("the line has no picture"),
        }
    }

    // --- From pictures -------------------------------------------------------------------

    /// Points for a line around what can be seen of a mesh; the last one is
    /// joined to the first.
    pub fn outline_points(&self, id: &str, tolerance: f32) -> Result<Vec<Point>, Error> {
        let n = self.thing(id)?;
        let border = trace(&self.seen_pixels(n)?);
        if border.len() < 16 {
            return fail("there is too little to draw a line around");
        }
        let border: Vec<Point> = border.iter().map(|p| p.map(|v| v as f32 + 0.5)).collect();
        self.to_shown(n, &simplify(&border, tolerance))
    }

    /// Mix what the points of a line have besides their places.
    pub(crate) fn mix_line_points(
        &mut self,
        form: Node,
        parts: &[(Node, f32)],
    ) -> Result<(), Error> {
        for (i, p) in self.items(form, "positions").into_iter().enumerate() {
            let mut sums = [0.0f32; 6];
            let mut corner = false;
            for (f, w) in parts {
                let Some(from) = self.items(*f, "positions").get(i).copied() else {
                    return fail("the forms have different numbers of points");
                };
                corner |= self.flag(from, "isCorner");
                for (s, name) in sums.iter_mut().zip(VALUES) {
                    *s += self.number::<f32>(from, name)? * w;
                }
            }
            for (s, name) in sums.into_iter().zip(VALUES) {
                self.set_f32(p, name, s.max(0.0));
            }
            self.set_flag(p, "isCorner", corner);
        }
        Ok(())
    }
}

fn check(p: &LinePoint) -> Result<(), Error> {
    let one = [&p.width, &p.opacity, &p.tint];
    let numbers = p.at.iter().chain(one).chain(&p.color);
    match numbers.clone().all(|v| v.is_finite()) && p.width >= 0.0 {
        true => Ok(()),
        false => fail("points need finite places and widths of 0 or more"),
    }
}

/// The place at a share of the length of a way.
fn along(way: &[Point], share: f32) -> Point {
    let pieces = way.windows(2).map(|w| distance(w[0], w[1]));
    let mut left = pieces.sum::<f32>() * share;
    for w in way.windows(2) {
        let l = distance(w[0], w[1]);
        if left <= l && l > 0.0 {
            let t = left / l;
            return std::array::from_fn(|c| w[0][c] + (w[1][c] - w[0][c]) * t);
        }
        left -= l;
    }
    way.last().copied().unwrap_or_default()
}

fn distance(a: Point, b: Point) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// Steps for each piece: enough for its length and its bend.
fn divisions(points: &[LinePoint], closed: bool) -> Vec<usize> {
    let n = points.len();
    let pieces = if closed { n } else { n - 1 };
    let steps = |i: usize| {
        let (a, b) = (points[i], points[(i + 1) % n]);
        if a.corner || b.corner {
            return 1;
        }
        ((distance(a.at, b.at) / 7.0).ceil() as usize).clamp(3, 20)
    };
    (0..pieces).map(steps).collect()
}

/// How much farther than the line its triangles reach, for soft edges.
pub(crate) const SOFT: f32 = 1.0;

/// A line as a straight band.
pub(crate) struct Band {
    line: Vec<Sample>,
    /// Lengths from the start of the picture, one for each column.
    columns: Vec<f32>,
    /// Points in the picture: columns of two or three.
    flat: Vec<Point>,
    rows: usize,
    /// Half the height of the picture.
    half: f32,
    /// Room for the round ends.
    caps: [f32; 2],
    /// How far the paint goes from the middle, in half widths.
    reach: f32,
    pub(crate) closed: bool,
}

/// What a line looks like at a column of its picture.
pub(crate) struct Spot {
    pub(crate) look: LinePoint,
    /// Counted in pieces of the line from its first point.
    pub(crate) place: f32,
    /// How far the column is beyond the end of the line.
    beyond: f32,
}

impl Band {
    fn new(points: &[LinePoint], closed: bool, curve: Curve, parts: &[usize], reach: f32) -> Band {
        let line = line_of(points, closed, curve, parts);
        let half = |s: &Sample| look(points, s).width / 2.0 * reach;
        let widths: Vec<f32> = line.iter().map(half).collect();
        let widest = widths.iter().copied().fold(0.0, f32::max) + SOFT;
        let ends = [widths[0], widths[widths.len() - 1]].map(|w| w + SOFT);
        let caps = if closed { [0.0; 2] } else { ends };
        let mut columns = Vec::new();
        let mut at = caps[0];
        if !closed {
            columns.push(0.0);
        }
        for (i, s) in line.iter().enumerate() {
            if i > 0 {
                // Points of a mesh must not lie on each other.
                at += distance(line[i - 1].at, s.at).max(0.25);
            }
            columns.push(at);
        }
        match closed {
            true => columns.push(at + distance(line[line.len() - 1].at, line[0].at).max(0.25)),
            false => columns.push(at + caps[1]),
        }
        let half = widest.ceil();
        let rows = if widest > 8.0 { 3 } else { 2 };
        let one = |x: &f32| {
            let up = [*x, 0.0];
            let down = [*x, 2.0 * half];
            let all = [up, down, [*x, half]];
            all.into_iter().take(rows)
        };
        let flat = columns.iter().flat_map(one).collect();
        Band {
            line,
            columns,
            flat,
            rows,
            half,
            caps,
            reach,
            closed,
        }
    }

    /// Pixels of the picture.
    pub(crate) fn size(&self) -> [usize; 2] {
        let wide = self.long().ceil().max(1.0) as usize;
        [wide, (2.0 * self.half) as usize]
    }

    pub(crate) fn long(&self) -> f32 {
        self.columns[self.columns.len() - 1]
    }

    /// Whether a place in the picture is not beyond the ends of the line.
    pub(crate) fn inside(&self, x: f32) -> bool {
        self.closed || (x >= self.caps[0] && x <= self.long() - self.caps[1])
    }

    /// How far above the line a height in the picture is, where the line has
    /// this half width.
    pub(crate) fn off(&self, y: f32, half: f32) -> f32 {
        (self.half - y) / self.half * (half * self.reach + SOFT)
    }

    /// How many pieces before a step of the line.
    fn place(&self, k: usize) -> f32 {
        self.line.get(k).map_or_else(
            || self.line[k - 1].piece as f32 + 1.0,
            |s| s.piece as f32 + s.share,
        )
    }

    /// The column of a place on the line.
    pub(crate) fn column_of(&self, place: f32) -> f32 {
        let first = usize::from(!self.closed);
        let last = if self.closed {
            self.line.len()
        } else {
            self.line.len() - 1
        };
        let k = (1..last).find(|k| self.place(*k) >= place).unwrap_or(last);
        let (a, b) = (self.place(k - 1), self.place(k));
        let t = ((place - a) / (b - a).max(1e-6)).clamp(0.0, 1.0);
        let (a, b) = (self.columns[first + k - 1], self.columns[first + k]);
        a + (b - a) * t
    }

    /// The line at some columns, which have to come from left to right.
    pub(crate) fn spots(&self, points: &[LinePoint], at: impl Iterator<Item = f32>) -> Vec<Spot> {
        let first = usize::from(!self.closed);
        let count = self.line.len();
        // The last step of a closed line leads back to the first one.
        let last = if self.closed { count } else { count - 1 };
        let looks: Vec<LinePoint> = self.line.iter().map(|s| look(points, s)).collect();
        let mut k = 0;
        at.map(|x| {
            let own = x.clamp(self.caps[0], self.long() - self.caps[1]);
            while k + 1 < last && self.columns[first + k + 1] < own {
                k += 1;
            }
            let (a, b) = (self.columns[first + k], self.columns[first + k + 1]);
            let t = ((own - a) / (b - a).max(1e-6)).clamp(0.0, 1.0);
            let (from, to) = (self.place(k), self.place(k + 1));
            Spot {
                look: mixed(&looks[k], &looks[(k + 1) % count], t),
                place: from + (to - from) * t,
                beyond: (x - own).abs(),
            }
        })
        .collect()
    }

    /// The outline of the band.
    fn border(&self) -> Vec<[usize; 2]> {
        let (n, r) = (self.columns.len(), self.rows);
        let mut out = vec![[0, 1], [(n - 1) * r, (n - 1) * r + 1]];
        for i in 1..n {
            let (a, b) = ((i - 1) * r, i * r);
            out.extend([[a, b], [a + 1, b + 1]]);
        }
        out
    }

    /// Where the points of the band are on the canvas.
    fn places(
        &self,
        points: &[LinePoint],
        curve: Curve,
        parts: &[usize],
        aligned: f32,
    ) -> Vec<Point> {
        let line = line_of(points, self.closed, curve, parts);
        let mut middle: Vec<Point> = line.iter().map(|s| s.at).collect();
        let mut reach: Vec<f32> = line.iter().map(|s| look(points, s).width / 2.0).collect();
        if aligned != 0.0 {
            // The points of the line are on one of its sides.
            let sides = beside(&middle, &reach, self.closed);
            let k = usize::from(aligned < 0.0);
            middle = sides.iter().map(|s| s[k]).collect();
        }
        reach.iter_mut().for_each(|w| *w = *w * self.reach + SOFT);
        if self.closed {
            let mut sides = beside(&middle, &reach, true);
            sides.push(sides[0]);
            middle.push(middle[0]);
            return self.order(&middle, &sides);
        }
        // Room for the ends, straight on.
        let n = middle.len();
        let on = |from: Point, to: Point, by: f32| -> Point {
            let l = distance(from, to).max(1e-6);
            std::array::from_fn(|c| to[c] + (to[c] - from[c]) / l * by)
        };
        let before = |i: usize| {
            middle
                .iter()
                .skip(i)
                .find(|p| distance(**p, middle[0]) > 1e-3)
        };
        let start = before(1).map_or(middle[0], |p| on(*p, middle[0], reach[0]));
        let mut back = middle.iter().rev().skip(1);
        let end = middle[n - 1];
        let inner = back.find(|p| distance(**p, end) > 1e-3);
        let end = inner.map_or(end, |p| on(*p, end, reach[n - 1]));
        middle.insert(0, start);
        middle.push(end);
        reach.insert(0, reach[0]);
        reach.push(reach[n]);
        let sides = beside(&middle, &reach, false);
        self.order(&middle, &sides)
    }

    fn order(&self, middle: &[Point], sides: &[[Point; 2]]) -> Vec<Point> {
        let all = middle.iter().zip(sides);
        all.flat_map(|(m, [a, b])| [*a, *b, *m].into_iter().take(self.rows))
            .collect()
    }

    /// The picture of the band, a pixel for each pixel of the line at rest.
    fn picture(&self, points: &[LinePoint]) -> Picture {
        let [width, height] = self.size();
        let mut pixels = Vec::with_capacity(width * height);
        let across = self.spots(points, (0..width).map(|x| x as f32 + 0.5));
        for y in 0..height {
            let y = (y as f32 + 0.5 - self.half).abs() / self.half;
            for Spot {
                look: p, beyond, ..
            } in &across
            {
                let w = p.width / 2.0;
                let d = (y * (w + SOFT)).hypot(*beyond);
                // Lines thinner than a pixel fade instead.
                let cover = (w + 0.5 - d).clamp(0.0, 1.0) * (p.width).min(1.0);
                let alpha = (p.opacity * cover * 255.0 + 0.5) as u8;
                let [r, g, b] = p.color.map(|c| (c * p.tint * 255.0 + 0.5) as u8);
                pixels.push([r, g, b, alpha]);
            }
        }
        Picture {
            width,
            height,
            pixels,
        }
    }
}

pub(crate) fn line_of(
    points: &[LinePoint],
    closed: bool,
    curve: Curve,
    parts: &[usize],
) -> Vec<Sample> {
    let places: Vec<Point> = points.iter().map(|p| p.at).collect();
    let corners: Vec<bool> = points.iter().map(|p| p.corner).collect();
    sample(&places, &corners, closed, curve, parts)
}

fn mixed(a: &LinePoint, b: &LinePoint, t: f32) -> LinePoint {
    let mix = |a: f32, b: f32| a + (b - a) * t;
    LinePoint {
        at: [mix(a.at[0], b.at[0]), mix(a.at[1], b.at[1])],
        width: mix(a.width, b.width),
        opacity: mix(a.opacity, b.opacity),
        color: std::array::from_fn(|i| mix(a.color[i], b.color[i])),
        tint: mix(a.tint, b.tint),
        corner: false,
    }
}

/// Width, opacity and color at a place of a line.
fn look(points: &[LinePoint], s: &Sample) -> LinePoint {
    let next = (s.piece + 1) % points.len();
    mixed(&points[s.piece], &points[next], s.share)
}

/// The same at a place counted in pieces.
pub(crate) fn look_at(points: &[LinePoint], place: f32) -> LinePoint {
    let piece = place as usize;
    let one = |i: usize| &points[i % points.len()];
    mixed(one(piece), one(piece + 1), place - piece as f32)
}

/// Walk around a set of pixels, once.
fn trace(inside: &HashSet<[i32; 2]>) -> Vec<[i32; 2]> {
    const WAYS: [[i32; 2]; 8] = [
        [1, 0],
        [1, 1],
        [0, 1],
        [-1, 1],
        [-1, 0],
        [-1, -1],
        [0, -1],
        [1, -1],
    ];
    let Some(start) = inside.iter().min_by_key(|p| (p[1], p[0])).copied() else {
        return Vec::new();
    };
    let (mut at, mut from) = (start, 4);
    let mut been = HashSet::new();
    let mut out = Vec::new();
    while been.insert((at, from)) {
        out.push(at);
        let next = (1..=8).find_map(|k| {
            let way = (from + k) % 8;
            let to = [at[0] + WAYS[way][0], at[1] + WAYS[way][1]];
            inside.contains(&to).then_some((to, way))
        });
        let Some((to, way)) = next else { break };
        (at, from) = (to, (way + 4) % 8);
    }
    if out.len() > 1 && out.last() == Some(&start) {
        out.pop();
    }
    out
}

/// Leave out points that are near the way between their neighbours; the ring
/// begins at its first point.
fn simplify(ring: &[Point], tolerance: f32) -> Vec<Point> {
    fn split(p: &[Point], a: usize, b: usize, t: f32, keep: &mut Vec<usize>) {
        let off = |i: usize| {
            let (u, v) = (p[a], p[b % p.len()]);
            let d = [v[0] - u[0], v[1] - u[1]];
            let l = d[0] * d[0] + d[1] * d[1];
            let w = [p[i][0] - u[0], p[i][1] - u[1]];
            let s = if l > 0.0 {
                ((w[0] * d[0] + w[1] * d[1]) / l).clamp(0.0, 1.0)
            } else {
                0.0
            };
            distance(p[i], [u[0] + d[0] * s, u[1] + d[1] * s])
        };
        let far = (a + 1..b).max_by(|i, j| off(*i).total_cmp(&off(*j)));
        if let Some(i) = far.filter(|i| off(*i) > t) {
            split(p, a, i, t, keep);
            keep.push(i);
            split(p, i, b, t, keep);
        }
    }
    let mut keep = vec![0];
    let half = ring.len() / 2;
    split(ring, 0, half, tolerance, &mut keep);
    keep.push(half);
    split(ring, half, ring.len(), tolerance, &mut keep);
    keep.into_iter().map(|i| ring[i]).collect()
}
