//! Projects of the editor of Cubism 2: `.cmox`, and the older `.cmo` and `.mo`.
//! Format: `docs/reverse-engineering/22-cubism2-files.md`, part 5.

use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::str::FromStr;

use flate2::bufread::DeflateDecoder;
use l2d_xml::{Document, Element};

use crate::{Deformer, Error, Joint, Keys, Kind, Mesh, Model, NO_PARENT, Parameter, Part, fail};

const MAGIC: [u8; 4] = [0x94, 0x84, 0xf2, 0x97];
/// Before this version of the documents ids said MOUSE for the mouth.
const MOUTH: i32 = 1001;
/// Larger than the pictures of any old project.
const MOST: u64 = 1 << 30;

/// A project, as far as it matters for a conversion.
#[derive(Debug, Clone, PartialEq)]
pub struct Project {
    pub name: String,
    pub model: Model,
    /// Names and PNG files.
    pub textures: Vec<(String, Vec<u8>)>,
    /// What people call the objects, by their ids.
    pub names: HashMap<String, String>,
    /// Descriptions of parameters.
    pub descriptions: HashMap<String, String>,
    /// Parts that are only drafts.
    pub sketches: HashSet<String>,
    /// Meshes and deformers that are switched off or locked alone.
    pub hidden: HashSet<String>,
    pub locked: HashSet<String>,
    /// What was left out.
    pub notes: Vec<String>,
}

/// Is this a project of the old editor?
pub fn is_project(data: &[u8]) -> bool {
    data.starts_with(&MAGIC)
}

// --- The container -------------------------------------------------------------

/// The low bytes of Java's `Random`, seeded with a number.
fn noise(seed: u64) -> impl Iterator<Item = u8> {
    const FACTOR: u64 = 0x5_deec_e66d;
    let mut s = (seed ^ FACTOR) & ((1 << 48) - 1);
    std::iter::repeat_with(move || {
        s = s.wrapping_mul(FACTOR).wrapping_add(11) & ((1 << 48) - 1);
        (s >> 16) as u8
    })
}

fn unzip(z: &[u8]) -> Result<HashMap<String, Vec<u8>>, Error> {
    let bad = || Error("the project is a damaged archive".into());
    let short = |at: usize| -> Result<usize, Error> {
        let b = z.get(at..at + 2).ok_or_else(bad)?;
        Ok(usize::from(b[0]) | usize::from(b[1]) << 8)
    };
    let long = |at: usize| Ok::<usize, Error>(short(at)? | short(at + 2)? << 16);
    let ends = z.windows(4).rposition(|w| w == b"PK\x05\x06");
    let end = ends.ok_or_else(bad)?;
    let mut at = long(end + 16)?;
    let mut out = HashMap::new();
    for _ in 0..short(end + 10)? {
        if z.get(at..at + 4) != Some(b"PK\x01\x02") {
            return Err(bad());
        }
        let (packed, size) = (long(at + 20)?, long(at + 24)?);
        let [name, extra, comment] = [short(at + 28)?, short(at + 30)?, short(at + 32)?];
        let file = long(at + 42)?;
        let name = z.get(at + 46..at + 46 + name).ok_or_else(bad)?;
        let body = file + 30 + short(file + 26)? + short(file + 28)?;
        let body = z.get(body..body + packed).ok_or_else(bad)?;
        let data = match short(at + 10)? {
            0 => body.to_vec(),
            8 => {
                let mut data = Vec::new();
                let mut reader = DeflateDecoder::new(body).take(MOST);
                reader.read_to_end(&mut data).map_err(|_| bad())?;
                data
            }
            _ => return Err(bad()),
        };
        if data.len() != size {
            return Err(bad());
        }
        let name = String::from_utf8_lossy(name);
        at += 46 + name.len() + extra + comment;
        out.insert(name.into_owned(), data);
    }
    Ok(out)
}

/// The packed tree of a `.cmox`.
struct Packed<'a> {
    data: &'a [u8],
    at: usize,
}

/// Lists and texts that the tree names by number.
struct Tables {
    /// Already as text, by the codes of the tree: whole numbers, singles and
    /// doubles.
    lists: [Vec<String>; 3],
    texts: Vec<String>,
}

impl Packed<'_> {
    fn take<const N: usize>(&mut self) -> Result<[u8; N], Error> {
        let bytes = self.data.get(self.at..self.at + N);
        let bytes = bytes.ok_or_else(|| Error("the project ends too early".into()))?;
        self.at += N;
        Ok(bytes.try_into().expect("as many as asked for"))
    }

    fn i32(&mut self) -> Result<i32, Error> {
        Ok(i32::from_be_bytes(self.take()?))
    }

    fn number(&mut self) -> Result<usize, Error> {
        let mut v = 0usize;
        for _ in 0..5 {
            let [b] = self.take()?;
            v = v << 7 | usize::from(b & 127);
            if b < 128 {
                return Ok(v);
            }
        }
        fail("the project has a number that does not end")
    }

    fn text(&mut self) -> Result<String, Error> {
        let n = self.number()?;
        let bytes = self
            .at
            .checked_add(n)
            .and_then(|e| self.data.get(self.at..e));
        let bytes = bytes.ok_or_else(|| Error("the project ends too early".into()))?;
        self.at += n;
        Ok(String::from_utf8_lossy(bytes).into_owned())
    }

    fn list<const N: usize>(&mut self, show: impl Fn([u8; N]) -> String) -> Result<String, Error> {
        let n = self.number()?;
        let all = (0..n).map(|_| Ok(show(self.take()?)));
        Ok(all.collect::<Result<Vec<String>, Error>>()?.join(","))
    }

    fn table<T>(
        &mut self,
        mut one: impl FnMut(&mut Self) -> Result<T, Error>,
    ) -> Result<Vec<T>, Error> {
        let n = self.i32()?;
        let all = (0..n).map(|_| one(self)).collect::<Result<_, _>>()?;
        match self.i32()? {
            0x1234_5678 => Ok(all),
            _ => fail("the project has a table that does not end"),
        }
    }

    /// The rest of an element whose name comes next.
    fn element(&mut self, t: &Tables, depth: usize) -> Result<Element, Error> {
        let text = |n: usize| {
            let text = t.texts.get(n);
            text.ok_or_else(|| Error(format!("the project has no text {n}")))
        };
        if depth > 200 {
            return fail("the project is nested too deeply");
        }
        let mut out = Element::new(text(self.number()?)?);
        loop {
            match self.take()? {
                [1] => out.children.push(self.element(t, depth + 1)?),
                [2] => return Ok(out),
                [3] => {
                    let name = text(self.number()?)?;
                    out.set_attr(name, text(self.number()?)?);
                }
                [4] => out.text.push_str(text(self.number()?)?),
                [c @ 6..=8] => {
                    let list = t.lists[usize::from(c - 6)].get(self.number()?);
                    let list = list.ok_or_else(|| Error("the project lacks a list".into()))?;
                    out.text.push_str(list);
                }
                [c] => return fail(format!("the project has the unknown code {c}")),
            }
        }
    }
}

fn unpack(data: &[u8]) -> Result<Element, Error> {
    let mut p = Packed { data, at: 0 };
    if p.i32()? != 0x6273_2430 {
        return fail("the main file of the project is of an unknown kind");
    }
    let singles = p.table(|p| p.list(|b| f32::from_be_bytes(b).to_string()))?;
    let doubles = p.table(|p| p.list(|b| f64::from_be_bytes(b).to_string()))?;
    let wholes = p.table(|p| p.list(|b| i32::from_be_bytes(b).to_string()))?;
    let texts = p.table(Packed::text)?;
    let tables = Tables {
        lists: [wholes, singles, doubles],
        texts,
    };
    p.i32()?;
    match p.take()? {
        [1] => p.element(&tables, 0),
        _ => fail("the project has no tree"),
    }
}

// --- The objects -----------------------------------------------------------------

/// Objects that are used more than once stand where they are used first.
struct Reader<'a> {
    known: HashMap<&'a str, &'a Element>,
    mouse: bool,
}

impl<'a> Reader<'a> {
    fn of(&self, e: &'a Element) -> &'a Element {
        let id = (&*e.tag == "ref").then(|| e.attr("xid").or(e.attr("id")));
        let known = id.flatten().and_then(|id| self.known.get(id));
        known.copied().unwrap_or(e)
    }

    /// A field, also one of a base class. Null is as good as none.
    fn get(&self, e: &'a Element, name: &str) -> Option<&'a Element> {
        let mut at = e;
        loop {
            if let Some(f) = at.children.iter().find(|c| c.attr("n") == Some(name)) {
                return Some(self.of(f)).filter(|f| &*f.tag != "n");
            }
            at = at.children.iter().find(|c| &*c.tag == "super")?;
        }
    }

    fn need(&self, e: &'a Element, name: &str) -> Result<&'a Element, Error> {
        let missing = || Error(format!("the project has a {} without {name}", e.tag));
        self.get(e, name).ok_or_else(missing)
    }

    fn text(&self, e: &'a Element, name: &str) -> Option<&'a str> {
        self.get(e, name).map(|f| f.text.trim())
    }

    fn id(&self, e: &'a Element, name: &str) -> Result<String, Error> {
        let id = self.need(e, name)?.text.trim();
        Ok(match self.mouse {
            true => id.replace("MOUSE", "MOUTH"),
            false => id.to_owned(),
        })
    }

    fn parent(&self, e: &'a Element, name: &str) -> Option<String> {
        let id = self.id(e, name).ok()?;
        (id != NO_PARENT && !id.is_empty()).then_some(id)
    }

    fn number<T: FromStr>(&self, e: &'a Element, name: &str) -> Result<T, Error> {
        let v = self.need(e, name)?.text.trim();
        let bad = |_| Error(format!("{name} of a {} is {v:?}", e.tag));
        v.parse().map_err(bad)
    }

    /// Later versions of a class have more fields.
    fn or<T: FromStr>(&self, e: &'a Element, name: &str, other: T) -> Result<T, Error> {
        match self.get(e, name) {
            Some(_) => self.number(e, name),
            None => Ok(other),
        }
    }

    fn flag(&self, e: &'a Element, name: &str, other: bool) -> bool {
        self.text(e, name).map_or(other, |v| v == "true")
    }

    fn list(&self, e: &'a Element, name: &str) -> Vec<&'a Element> {
        let list = self.get(e, name).into_iter().flat_map(|l| &l.children);
        list.map(|c| self.of(c))
            .filter(|c| &*c.tag != "n")
            .collect()
    }

    fn numbers<T: FromStr>(&self, e: &'a Element, name: &str) -> Result<Vec<T>, Error> {
        numbers(&self.need(e, name)?.text)
    }

    /// Keys and forms of an object: ranges inside of ranges, the innermost of
    /// which runs fastest.
    fn forms(&self, e: &'a Element) -> Result<(Vec<Keys>, Vec<&'a Element>), Error> {
        let mut keys: Vec<Keys> = Vec::new();
        let mut level = self.list(e, "pivots");
        while level.first().is_some_and(|f| &*f.tag == "Range") {
            let parameter = self.id(level[0], "targetParamID")?;
            let bounds: Vec<f32> = self.numbers(level[0], "bounds")?;
            let mut next = Vec::new();
            for r in level {
                let inside = self.list(r, "pivots");
                let same = self.id(r, "targetParamID")? == parameter;
                if !same || inside.len() != bounds.len() {
                    return fail(format!("the keys on {parameter} differ between forms"));
                }
                next.extend(inside);
            }
            keys.insert(
                0,
                Keys {
                    parameter,
                    keys: bounds,
                },
            );
            level = next;
        }
        Ok((keys, level))
    }

    fn deformer(&self, e: &'a Element) -> Result<Deformer, Error> {
        let id = self.id(e, "createID")?;
        let (keys, forms) = self.forms(e)?;
        let mut opacities = Vec::new();
        for f in &forms {
            opacities.push(self.or(f, "opacity", 1.0)?);
        }
        let kind = if forms.iter().all(|f| &*f.tag == "BDAffineCreatorEnt") {
            let joint = |f: &&'a Element| {
                Ok(Joint {
                    origin: [self.number(f, "origin.x")?, self.number(f, "origin.y")?],
                    scale: self.number(f, "scaleX")?,
                    angle: self.number(f, "rotate")?,
                    reflect: ["reflectX", "reflectY"].map(|n| self.flag(f, n, false)),
                })
            };
            Kind::Rotation(forms.iter().map(joint).collect::<Result<_, Error>>()?)
        } else {
            let first = forms
                .first()
                .ok_or_else(|| Error(format!("{id} has no form")))?;
            let cells = ["transformCol", "transformRow"].map(|n| self.or(first, n, 8usize));
            let [columns, rows] = [cells[0].clone()?, cells[1].clone()?];
            if !(1..=1000).contains(&columns) || !(1..=1000).contains(&rows) {
                return fail(format!("{id} is a lattice of {columns} x {rows}"));
            }
            let lattice = |f: &&'a Element| {
                let grid = Grid::read(self, self.need(f, "grid")?)?;
                let points = (0..=rows).flat_map(|r| (0..=columns).map(move |c| (c, r)));
                let place = |(c, r)| grid.at(c as f64 / columns as f64, r as f64 / rows as f64);
                Ok(points.flat_map(place).map(|v| v as f32).collect())
            };
            Kind::Warp {
                columns,
                rows,
                forms: forms.iter().map(lattice).collect::<Result<_, Error>>()?,
            }
        };
        Ok(Deformer {
            parent: self.parent(e, "targetBaseID"),
            id,
            keys,
            opacities,
            kind,
        })
    }

    /// `None` for shapes that are no meshes.
    fn mesh(&self, e: &'a Element, textures: &[&'a Element]) -> Result<Option<Mesh>, Error> {
        let id = self.id(e, "drawDataID")?;
        let (keys, forms) = self.forms(e)?;
        let Some(first) = forms.first().filter(|f| &*f.tag == "DDMorph") else {
            return Ok(None);
        };
        let image = self.need(first, "srcTextureImage")?;
        let texture = textures.iter().position(|t| std::ptr::eq(*t, image));
        let texture = texture.ok_or_else(|| Error(format!("{id} has an unknown texture")))?;
        let source = self.need(first, "srcMapping")?;
        let mut uvs: Vec<f32> = self.numbers(source, "f_points")?;
        if first.attr("ver").and_then(|v| v.parse().ok()).unwrap_or(0) < 1002 {
            let image = self.need(image, "image")?;
            let size = [self.number(image, "width")?, self.number(image, "height")?];
            uvs.iter_mut()
                .zip(size.iter().cycle())
                .for_each(|(v, s): (_, &f32)| *v /= s);
        }
        let (mut orders, mut opacities, mut points) = (Vec::new(), Vec::new(), Vec::new());
        for f in &forms {
            orders.push(self.or(f, "drawOrder", 500)?);
            opacities.push(self.or(f, "opacity", 1.0)?);
            points.push(self.numbers(self.need(f, "dstMapping")?, "f_points")?);
        }
        let mut masks: Vec<&Element> = self.list(first, "clipDataIDList");
        if masks.is_empty() {
            masks.extend(self.get(first, "clipDataID"));
        }
        let masks = masks.iter().map(|m| m.text.trim().to_owned());
        let flags: i32 = self.or(first, "optionFlag", 0)?;
        Ok(Some(Mesh {
            parent: self.parent(e, "targetBaseDataID"),
            id,
            keys,
            orders,
            opacities,
            forms: points,
            masks: masks.filter(|m| !m.is_empty()).collect(),
            texture,
            uvs,
            indices: self.numbers(source, "i_polygons")?,
            composition: ((flags & 30) >> 1) as u8,
            culling: flags & 32 == 0,
        }))
    }
}

fn numbers<T: FromStr>(text: &str) -> Result<Vec<T>, Error> {
    let text = text.trim();
    if text.is_empty() || text == "~" {
        return Ok(Vec::new());
    }
    let all: Result<Vec<T>, _> = text.split(',').map(|v| v.trim().parse()).collect();
    all.map_err(|_| Error("the project has something else where numbers should be".into()))
}

// --- Warps -------------------------------------------------------------------------

type Point = [f64; 2];

/// A point of a Bezier grid with its handles up, down, left and right.
struct Knot {
    at: Point,
    handles: [Point; 4],
}

const UP: usize = 0;
const DOWN: usize = 1;
const LEFT: usize = 2;
const RIGHT: usize = 3;

/// Column by column.
struct Grid(Vec<Vec<Knot>>);

fn mix(a: Point, b: Point, t: f64) -> Point {
    [0, 1].map(|k| a[k] * (1.0 - t) + b[k] * t)
}

fn far(a: Point, b: Point) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

fn bezier(p: [Point; 4], t: f64) -> Point {
    let s = 1.0 - t;
    let w = [s * s * s, 3.0 * t * s * s, 3.0 * t * t * s, t * t * t];
    [0, 1].map(|k| (0..4).map(|i| w[i] * p[i][k]).sum())
}

impl Grid {
    fn read<'a>(r: &Reader<'a>, e: &'a Element) -> Result<Self, Error> {
        let point = |e: &Element, name: &str| -> Result<Option<Point>, Error> {
            let v = numbers(e.attr(name).unwrap_or_default())?;
            Ok(<Point>::try_from(v).ok())
        };
        let knot = |e: &'a Element| {
            let at = point(e, "an")?.ok_or_else(|| Error("a warp lacks a point".into()))?;
            let mut handles = [at; 4];
            for (h, name) in handles.iter_mut().zip(["cn", "cs", "cw", "ce"]) {
                *h = point(e, name)?.unwrap_or(at);
            }
            Ok(Knot { at, handles })
        };
        let columns = r.list(e, "pt").into_iter();
        let columns = columns.map(|c| c.children.iter().map(knot).collect());
        let columns: Vec<Vec<Knot>> = columns.collect::<Result<_, Error>>()?;
        let rows = columns.first().map_or(0, Vec::len);
        if columns.len() < 2 || rows < 2 || columns.iter().any(|c| c.len() != rows) {
            return fail("a warp has no grid");
        }
        Ok(Grid(columns))
    }

    /// A point of the surface, by its share of the width and the height.
    fn at(&self, u: f64, v: f64) -> Point {
        let cell = |x: f64, cells: usize| {
            let x = x * cells as f64;
            let i = (x as usize).min(cells - 1);
            (i, x - i as f64)
        };
        let ((i, s), (j, t)) = (cell(u, self.0.len() - 1), cell(v, self.0[0].len() - 1));
        let [nw, sw] = [&self.0[i][j], &self.0[i][j + 1]];
        let [ne, se] = [&self.0[i + 1][j], &self.0[i + 1][j + 1]];
        let side = |a: &Knot, b: &Knot| bezier([a.at, a.handles[DOWN], b.handles[UP], b.at], t);
        let (l, r) = (side(nw, sw), side(ne, se));
        // Handles between two rows, as long as the row is wide here.
        let width = far(nw.at, ne.at) * (1.0 - t) + far(sw.at, se.at) * t;
        let f = if width > 0.0 { far(l, r) / width } else { 1.0 };
        let handle = |a: &Knot, b: &Knot, way: usize, from: Point| {
            let out = |k: &Knot| [0, 1].map(|i| k.handles[way][i] - k.at[i]);
            let h = mix(out(a), out(b), t);
            [from[0] + f * h[0], from[1] + f * h[1]]
        };
        bezier([l, handle(nw, sw, RIGHT, l), handle(ne, se, LEFT, r), r], s)
    }
}

// --- The whole ------------------------------------------------------------------------

impl Project {
    pub fn read(data: &[u8]) -> Result<Self, Error> {
        let files = match data.strip_prefix(&MAGIC) {
            Some(rest) => {
                let mut rest = rest.to_vec();
                let noise = noise(rest.len() as u64);
                rest.iter_mut()
                    .step_by(3)
                    .zip(noise)
                    .for_each(|(b, n)| *b ^= n);
                unzip(&rest)?
            }
            None => unzip(data)?,
        };
        let root = match (files.get("main.b"), files.get("main.xml")) {
            (Some(b), _) => unpack(b)?,
            (None, Some(x)) => {
                let text = String::from_utf8_lossy(x);
                Document::parse(&text)
                    .map_err(|e| Error(e.to_string()))?
                    .root
            }
            _ => return fail("the archive holds no project of Cubism 2"),
        };
        let version = root.attr("version").and_then(|v| v.parse().ok());
        let mut r = Reader {
            known: HashMap::new(),
            mouse: version.unwrap_or(0) < MOUTH,
        };
        root.walk(&mut |e| {
            if &*e.tag != "ref"
                && let Some(id) = e.attr("xid").or(e.attr("id"))
            {
                r.known.insert(id, e);
            }
        });
        let main = root.children.iter().find(|e| &*e.tag == "Model");
        let main = main.ok_or_else(|| Error("the project holds no model".into()))?;
        r.project(main, &files)
    }
}

impl<'a> Reader<'a> {
    fn project(
        &self,
        main: &'a Element,
        files: &HashMap<String, Vec<u8>>,
    ) -> Result<Project, Error> {
        let mut notes = Vec::new();
        let mut names = HashMap::new();
        let mut name = |id: &str, name: Option<&str>| {
            if let Some(name) = name.filter(|n| !n.is_empty()) {
                names.insert(id.to_owned(), name.to_owned());
            }
        };
        let manager = self.get(main, "textureManager");
        let images = manager.map_or_else(Vec::new, |m| self.list(m, "textureList"));
        let mut textures = Vec::new();
        for (i, t) in images.iter().enumerate() {
            let path = self.get(t, "image").and_then(|i| self.text(i, "path"));
            let file = path.and_then(|p| files.get(p));
            let file = file.ok_or_else(|| Error(format!("the texture {i} has no picture")))?;
            let name = self.text(t, "textureName").filter(|n| !n.is_empty());
            let name = name.map_or_else(|| format!("texture_{i:02}"), str::to_owned);
            textures.push((name, file.clone()));
        }
        let mut parameters = Vec::new();
        let mut descriptions = HashMap::new();
        for p in self.list(self.need(main, "paramDefSet")?, "paramDefList") {
            let id = self.id(p, "id")?;
            if &*p.tag != "ParamDef" {
                notes.push(format!("the parameter {id} is a {}, not a number", p.tag));
                continue;
            }
            name(&id, self.text(p, "name"));
            if let Some(d) = self.text(p, "description").filter(|d| !d.is_empty()) {
                descriptions.insert(id.clone(), d.to_owned());
            }
            parameters.push(Parameter {
                id,
                min: self.number(p, "minValue")?,
                max: self.number(p, "maxValue")?,
                default: self.number(p, "defaultValue")?,
            });
        }
        let (mut hidden, mut locked) = (HashSet::new(), HashSet::new());
        let mut sketches = HashSet::new();
        let mut parts = Vec::new();
        for p in self.list(main, "partsList") {
            if &*p.tag != "PartsData" {
                continue;
            }
            let id = self.id(p, "partsID")?;
            name(&id, self.text(p, "localName"));
            if self.flag(p, "isSketch", false) {
                sketches.insert(id.clone());
            }
            for (field, set) in [("invisibleID", &mut hidden), ("lockedID", &mut locked)] {
                set.extend(self.list(p, field).iter().map(|i| i.text.trim().to_owned()));
            }
            let mut deformers = Vec::new();
            for d in self.list(p, "baseCreator") {
                let made = self.deformer(d)?;
                name(&made.id, self.text(d, "localName"));
                deformers.push(made);
            }
            let mut meshes = Vec::new();
            for m in self.list(p, "drawData") {
                match self.mesh(m, &images)? {
                    Some(made) => {
                        name(&made.id, self.text(m, "localName"));
                        meshes.push(made);
                    }
                    None => {
                        let id = self.id(m, "drawDataID")?;
                        notes.push(format!("{id} is left out, it is no mesh"));
                    }
                }
            }
            parts.push(Part {
                id,
                visible: self.flag(p, "partsVisible", true),
                locked: self.flag(p, "partsLocked", false),
                deformers,
                meshes,
            });
        }
        let canvas = self.get(main, "canvas");
        let side = |name: &str| canvas.map_or(Ok(400), |c| self.number(c, name));
        let model = Model {
            version: 11,
            width: side("width")?,
            height: side("height")?,
            parameters,
            parts,
        };
        model.check()?;
        Ok(Project {
            name: self.text(main, "name").unwrap_or_default().to_owned(),
            model,
            textures,
            names,
            descriptions,
            sketches,
            hidden,
            locked,
            notes,
        })
    }
}
