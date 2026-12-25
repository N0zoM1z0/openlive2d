//! From a project to the moc3 file of the finished model.
//!
//! Notes: `docs/reverse-engineering/08-moc3-export.md`.

use std::collections::HashSet;

use l2d_moc3::{Array, Canvas, Kind, Moc3, SECTIONS, Sec};

use crate::Error;
use crate::curves;
use crate::model::{
    Atlas, Binding, Compose, Deformer, Form, Grid, Mesh, Model, Object, ROOT_DEFORMER, Shape, index,
};
use crate::read::Guid;

/// Form positions start at a multiple of this many floats.
const POSITION_ALIGN: usize = 16;

#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    /// moc3 version, 1 to 6.
    pub version: u8,
    pub pixels_per_unit: f32,
    /// Canvas position that becomes (0, 0).
    pub origin: [f32; 2],
    pub hidden_parts: bool,
    pub hidden_meshes: bool,
    pub sketches: bool,
    /// Use the pictures of layers for meshes that are on no atlas. Players
    /// cannot do much with so many textures; this is for looking at a project.
    pub images: bool,
}

impl Settings {
    /// What the project remembers of its last export, or what the editor
    /// would offer for a new one.
    pub fn of(model: &Model) -> Self {
        let (width, height) = (model.width as f32, model.height as f32);
        match &model.export {
            Some(e) => Settings {
                version: e.version,
                pixels_per_unit: e.pixels_per_unit.max(1.0),
                origin: [width * e.origin[0], height * e.origin[1]],
                hidden_parts: e.hidden_parts,
                hidden_meshes: e.hidden_meshes,
                sketches: e.sketches,
                images: false,
            },
            None => Settings {
                version: l2d_moc3::LATEST_VERSION,
                pixels_per_unit: width.min(height).max(1.0),
                origin: [width * 0.5, height * 0.5],
                hidden_parts: false,
                hidden_meshes: false,
                sketches: false,
                images: false,
            },
        }
    }
}

pub struct Exported {
    pub moc: Moc3,
    /// What went into the file, in its order, without the root part.
    pub model: Model,
    /// The atlases behind the texture numbers.
    pub textures: Vec<Atlas>,
    /// What was left out, for people.
    pub notes: Vec<String>,
}

pub fn moc3(model: &Model, settings: &Settings) -> Result<Exported, Error> {
    let mut notes = Vec::new();
    let (model, top) = prepare(model, settings, &mut notes)?;
    let textures: Vec<Atlas> = model
        .atlases
        .iter()
        .filter(|a| {
            model
                .meshes
                .iter()
                .any(|m| m.own.placement.as_ref().is_some_and(|p| p.atlas == a.guid))
        })
        .cloned()
        .collect();
    losses(&model, settings.version, &mut notes);
    let moc = Writer::new(&model, &top, settings, &textures).run()?;
    Ok(Exported {
        moc,
        model,
        textures,
        notes,
    })
}

fn fail<T>(message: String) -> Result<T, Error> {
    Err(Error::Export(message))
}

/// Tell what the chosen format version cannot hold.
fn losses(m: &Model, version: u8, notes: &mut Vec<String>) {
    let mut note = |since: u8, count: usize, what: &str| {
        if version < since && count > 0 {
            notes.push(format!(
                "moc3 version {version} has no {what}: {count} objects lose them"
            ));
        }
    };
    let warps = |quads: bool| {
        m.deformers
            .iter()
            .filter(move |d| matches!(d.own, Deformer::Warp { quad, .. } if quad || !quads))
    };
    note(
        2,
        warps(true).count(),
        "quad interpolation of warp deformers",
    );
    note(
        3,
        m.meshes.iter().filter(|o| o.own.compose.invert).count(),
        "inverted masks",
    );

    let colored = |f: &Form| f.multiply != [1.0; 3] || f.screen != [0.0; 3];
    let colors = m
        .meshes
        .iter()
        .filter(|o| o.forms.iter().any(colored))
        .count()
        + m.deformers
            .iter()
            .filter(|o| o.forms.iter().any(colored))
            .count();
    note(4, colors, "multiply and screen colors");

    let early = m.meshes.iter().filter(|o| !o.blends.is_empty()).count()
        + warps(false).filter(|o| !o.blends.is_empty()).count();
    note(4, early, "blend shapes of meshes and warp deformers");
    let all = m.deformers.iter().filter(|o| !o.blends.is_empty()).count()
        + m.meshes.iter().filter(|o| !o.blends.is_empty()).count();
    let late = all - early
        + m.parts
            .iter()
            .filter(|o| o.own.group && !o.blends.is_empty())
            .count()
        + m.glues.iter().filter(|o| !o.blends.is_empty()).count();
    note(
        5,
        late,
        "blend shapes of parts, rotation deformers and glues",
    );

    note(
        6,
        m.parts.iter().filter(|o| o.own.offscreen).count(),
        "offscreen drawing of parts",
    );
    let modern = |c: &Compose| {
        !matches!(c.color.as_str(), "NORMAL" | "ADD" | "MULTIPLY") || c.alpha != "OVER"
    };
    note(
        6,
        m.meshes.iter().filter(|o| modern(&o.own.compose)).count(),
        "blend modes besides normal, additive and multiplying",
    );
}

// --- Preparation -------------------------------------------------------------

/// The model as it goes into the file, and what the root part contains; the
/// root part itself is not in the file.
fn prepare(
    model: &Model,
    s: &Settings,
    notes: &mut Vec<String>,
) -> Result<(Model, Vec<Guid>), Error> {
    let mut m = model.clone();
    if s.images {
        for mesh in &mut m.meshes {
            if mesh.own.placement.is_none() {
                mesh.own.placement = mesh.own.image.clone();
            }
        }
        m.atlases.extend(model.images.iter().cloned());
    }
    m.meshes
        .iter_mut()
        .for_each(|o| curves::bake(o, &m.parameters));
    m.deformers
        .iter_mut()
        .for_each(|o| curves::bake(o, &m.parameters));
    m.parts
        .iter_mut()
        .for_each(|o| curves::bake(o, &m.parameters));
    m.glues
        .iter_mut()
        .for_each(|o| curves::bake(o, &m.parameters));
    if !m.lines.is_empty() {
        notes.push(format!("{} lines are left out", m.lines.len()));
    }
    if !m.aliases.is_empty() {
        notes.push(format!("{} aliases are left out", m.aliases.len()));
    }
    for part in m.parts.iter_mut().filter(|p| !p.own.group) {
        let guid: Guid = format!("{}/order", part.guid).into();
        part.grid = Grid {
            bindings: Vec::new(),
            forms: vec![guid.clone()],
        };
        part.forms = vec![Form {
            guid,
            order: part.own.default_order,
            opacity: 1.0,
            multiply: [1.0; 3],
            screen: [0.0; 3],
            shape: Shape::Part,
        }];
    }
    check_repeats(&m)?;
    to_units(&mut m, s);

    let loose: HashSet<Guid> = m
        .meshes
        .iter()
        .filter(|o| o.own.placement.is_none())
        .map(|o| {
            notes.push(format!(
                "mesh {} is left out: it is not on a texture atlas",
                o.id
            ));
            o.guid.clone()
        })
        .collect();
    remove(&mut m, loose)?;
    if !s.hidden_parts {
        let hidden = guids(m.parts.iter().filter(|p| !p.visible));
        remove(&mut m, hidden)?;
    }
    if !s.hidden_meshes {
        let hidden = guids(m.meshes.iter().filter(|o| !o.visible));
        remove(&mut m, hidden)?;
    }
    if !s.sketches {
        let sketches = guids(m.parts.iter().filter(|p| p.own.sketch));
        remove(&mut m, sketches)?;
    }
    place_on_atlas(&mut m)?;
    let top = sort(&mut m);
    Ok((m, top))
}

fn guids<'a, K: 'a>(objects: impl Iterator<Item = &'a Object<K>>) -> HashSet<Guid> {
    objects.map(|o| o.guid.clone()).collect()
}

/// Grids over a repeating parameter need keys at both ends.
fn check_repeats(m: &Model) -> Result<(), Error> {
    let check = |id: &str, grid: &Grid| {
        for b in &grid.bindings {
            if let Some(p) = m.parameters.iter().find(|p| p.guid == b.parameter)
                && p.repeat
                && !(b.keys.contains(&p.min) && b.keys.contains(&p.max))
            {
                return Err(Error::Unprepared(format!(
                    "{id} needs keys at both ends of the repeating parameter {}",
                    p.id
                )));
            }
        }
        Ok(())
    };
    m.meshes.iter().try_for_each(|o| check(&o.id, &o.grid))?;
    m.deformers.iter().try_for_each(|o| check(&o.id, &o.grid))?;
    m.parts.iter().try_for_each(|o| check(&o.id, &o.grid))?;
    m.glues.iter().try_for_each(|o| check(&o.id, &o.grid))
}

/// Rotation deformers without another one above them.
pub(crate) fn topmost(m: &Model) -> Vec<bool> {
    let above: Vec<Option<usize>> = {
        let at = index(m.deformers.iter().map(|d| &d.guid));
        let above = |d: &Object<Deformer>| d.deformer.as_ref().and_then(|g| at.get(g).copied());
        m.deformers.iter().map(above).collect()
    };
    let turns = |d: &Object<Deformer>| matches!(d.own, Deformer::Rotation { .. });
    (0..m.deformers.len())
        .map(|i| {
            let mut next = above[i];
            let mut steps = 0;
            while let Some(d) = next.filter(|_| steps <= above.len()) {
                if turns(&m.deformers[d]) {
                    return false;
                }
                next = above[d];
                steps += 1;
            }
            turns(&m.deformers[i])
        })
        .collect()
}

/// Canvas pixels become units around the origin. Only what hangs on the root
/// has canvas coordinates; the scale of a rotation deformer is inherited, so
/// the topmost ones get it.
fn to_units(m: &mut Model, s: &Settings) {
    let unit = 1.0 / s.pixels_per_unit;
    let place = |x: f32, y: f32| {
        let at = |v: f32, origin: f32| (f64::from(v) - f64::from(origin)) as f32 * unit;
        [at(x, s.origin[0]), at(y, s.origin[1])]
    };
    let move_form = |form: &mut Form| match &mut form.shape {
        Shape::Points(points) => {
            for p in points.chunks_exact_mut(2) {
                p.copy_from_slice(&place(p[0], p[1]));
            }
        }
        Shape::Rotation { x, y, .. } => [*x, *y] = place(*x, *y),
        Shape::Part | Shape::Glue(_) => {}
    };
    for mesh in m.meshes.iter_mut().filter(|o| o.on_root()) {
        mesh.forms.iter_mut().for_each(move_form);
    }
    let topmost = topmost(m);
    for (d, topmost) in m.deformers.iter_mut().zip(topmost) {
        if d.on_root() {
            d.forms.iter_mut().for_each(move_form);
        }
        if topmost {
            for form in &mut d.forms {
                if let Shape::Rotation { scale, .. } = &mut form.shape {
                    *scale *= unit;
                }
            }
        }
    }
}

/// Remove objects, with everything inside of parts and the glues of meshes.
fn remove(m: &mut Model, mut gone: HashSet<Guid>) -> Result<(), Error> {
    loop {
        let below: Vec<Guid> = m
            .parts
            .iter()
            .filter(|p| gone.contains(&p.guid))
            .flat_map(|p| &p.own.children)
            .filter(|c| !gone.contains(*c))
            .cloned()
            .collect();
        if below.is_empty() {
            break;
        }
        gone.extend(below);
    }
    if gone.is_empty() {
        return Ok(());
    }
    m.parts.retain(|o| !gone.contains(&o.guid));
    m.meshes.retain(|o| !gone.contains(&o.guid));
    m.glues
        .retain(|o| !gone.contains(&o.guid) && !o.own.meshes.iter().any(|g| gone.contains(g)));
    m.deformers.retain(|o| !gone.contains(&o.guid));
    let orphan = |id: &str, deformer: &Option<Guid>| match deformer {
        Some(d) if gone.contains(d) => Err(Error::Unprepared(format!(
            "{id} is moved by a deformer that is not exported"
        ))),
        _ => Ok(()),
    };
    m.meshes
        .iter()
        .try_for_each(|o| orphan(&o.id, &o.deformer))?;
    m.deformers
        .iter()
        .try_for_each(|o| orphan(&o.id, &o.deformer))
}

/// Texture coordinates on the atlas, whatever texture the editor showed.
fn place_on_atlas(m: &mut Model) -> Result<(), Error> {
    for mesh in &mut m.meshes {
        let Some(p) = &mesh.own.placement else {
            continue;
        };
        let Some(atlas) = m.atlases.iter().find(|a| a.guid == p.atlas) else {
            return fail(format!("the texture atlas of {} does not exist", mesh.id));
        };
        let (Some(to_atlas), Some(extra)) = (p.to_canvas.inverse(), p.extra.inverse()) else {
            return fail(format!("{} is flat on its texture atlas", mesh.id));
        };
        let size =
            crate::affine::Affine::scale(1.0 / atlas.width as f64, 1.0 / atlas.height as f64);
        let t = size.after(&to_atlas).after(&extra);
        mesh.own.uvs = mesh
            .own
            .positions
            .chunks_exact(2)
            .flat_map(|p| t.apply(p[0], p[1]))
            .collect();
    }
    Ok(())
}

/// The order of the finished file.
fn sort(m: &mut Model) -> Vec<Guid> {
    fn pick<T: Clone>(items: &[T], order: &[usize]) -> Vec<T> {
        order.iter().map(|&i| items[i].clone()).collect()
    }
    let parts = m.part_order();
    let parameters = m.parameter_order();

    fn below(all: &[Object<Deformer>], parent: &Guid, depth: usize, out: &mut Vec<usize>) {
        let children: Vec<usize> = (0..all.len())
            .filter(|&i| all[i].deformer.as_ref() == Some(parent))
            .collect();
        out.extend(&children);
        if depth < all.len() {
            for i in children {
                below(all, &all[i].guid, depth + 1, out);
            }
        }
    }
    let mut deformers = Vec::new();
    below(&m.deformers, &ROOT_DEFORMER.into(), 0, &mut deformers);

    let mut glues = Vec::new();
    walk(m, &m.root_part, &mut |guid| {
        glues.extend(m.glues.iter().position(|g| g.guid == *guid));
    });

    let root = m.root_part.clone();
    let mut top = Vec::new();
    m.parts = pick(&m.parts, &parts);
    m.parts.retain_mut(|p| {
        if p.guid == root {
            top = std::mem::take(&mut p.own.children);
        }
        p.guid != root
    });
    m.parameters = pick(&m.parameters, &parameters);
    m.deformers = pick(&m.deformers, &deformers);
    m.glues = pick(&m.glues, &glues);
    top
}

/// Visit everything inside of a part that is no part itself.
fn walk(m: &Model, part: &Guid, visit: &mut impl FnMut(&Guid)) {
    let Some(p) = m.parts.iter().find(|p| p.guid == *part) else {
        return;
    };
    for child in &p.own.children {
        if m.parts.iter().any(|p| p.guid == *child) {
            walk(m, child, visit);
        } else {
            visit(child);
        }
    }
}

// --- Writing -----------------------------------------------------------------

/// Sections while they grow. All versions' sections are filled; the ones a
/// version does not have are dropped at the end.
struct Out(Vec<Array>);

impl Out {
    fn new() -> Self {
        Out(SECTIONS
            .iter()
            .map(|s| match s.2 {
                Kind::Counts | Kind::Canvas | Kind::Pointers => Array::Pointers(0),
                Kind::Ids => Array::Ids(Vec::new()),
                Kind::I32 => Array::I32(Vec::new()),
                Kind::F32 => Array::F32(Vec::new()),
                Kind::I16 => Array::I16(Vec::new()),
                Kind::U8 => Array::U8(Vec::new()),
            })
            .collect())
    }

    fn len(&self, sec: Sec) -> usize {
        self.0[sec as usize].len()
    }

    fn ints(&mut self, sec: Sec) -> &mut Vec<i32> {
        match &mut self.0[sec as usize] {
            Array::I32(v) => v,
            _ => unreachable!("{sec:?} has no integers"),
        }
    }

    fn floats(&mut self, sec: Sec) -> &mut Vec<f32> {
        match &mut self.0[sec as usize] {
            Array::F32(v) => v,
            _ => unreachable!("{sec:?} has no floats"),
        }
    }

    fn i(&mut self, sec: Sec, v: impl TryInto<i32>) {
        let v = v.try_into().unwrap_or(i32::MAX);
        self.ints(sec).push(v);
    }

    fn f(&mut self, sec: Sec, v: f32) {
        self.floats(sec).push(v);
    }

    fn id(&mut self, sec: Sec, v: &str) {
        match &mut self.0[sec as usize] {
            Array::Ids(ids) => ids.push(v.to_owned()),
            _ => unreachable!("{sec:?} has no ids"),
        }
    }

    fn byte(&mut self, sec: Sec, v: u8) {
        match &mut self.0[sec as usize] {
            Array::U8(bytes) => bytes.push(v),
            _ => unreachable!("{sec:?} has no bytes"),
        }
    }

    fn shorts(&mut self, sec: Sec, v: impl Iterator<Item = i16>) {
        match &mut self.0[sec as usize] {
            Array::I16(shorts) => shorts.extend(v),
            _ => unreachable!("{sec:?} has no shorts"),
        }
    }

    fn finish(mut self, version: u8, canvas: Canvas) -> Result<Moc3, Error> {
        let mut moc = Moc3::new(version, canvas)?;
        for (i, &(sec, _, kind, count)) in SECTIONS.iter().enumerate().skip(2) {
            if !moc.has(sec) {
                break;
            }
            let array = if kind == Kind::Pointers {
                let like = SECTIONS.iter().position(|s| {
                    s.3 == count && !matches!(s.2, Kind::Pointers | Kind::Counts | Kind::Canvas)
                });
                Array::Pointers(like.map_or(0, |i| self.0[i].len()))
            } else {
                std::mem::replace(&mut self.0[i], Array::Pointers(0))
            };
            self.0[i] = array.clone();
            moc.set(sec, array);
        }
        Ok(moc)
    }
}

/// Keys of a blend parameter on one object, sorted, with zero among them.
struct BlendRow {
    binding: Binding,
    forms: Vec<Guid>,
}

struct Writer<'a> {
    m: &'a Model,
    top: &'a [Guid],
    s: &'a Settings,
    textures: &'a [Atlas],
    out: Out,
}

fn number(list: &[Guid], guid: &Guid) -> i32 {
    list.iter().position(|g| g == guid).map_or(-1, |i| i as i32)
}

/// Position in a list, after adding what is not in it yet.
fn enter<T: PartialEq>(list: &mut Vec<T>, item: T) {
    if !list.contains(&item) {
        list.push(item);
    }
}

impl<'a> Writer<'a> {
    fn new(m: &'a Model, top: &'a [Guid], s: &'a Settings, textures: &'a [Atlas]) -> Self {
        Writer {
            m,
            top,
            s,
            textures,
            out: Out::new(),
        }
    }

    fn run(mut self) -> Result<Moc3, Error> {
        let (bindings, grids) = self.grids();
        self.write_grids(&bindings, &grids);
        self.parameters(&bindings);
        self.parts(&grids)?;
        self.deformers(&grids)?;
        self.meshes(&grids)?;
        self.glues(&grids)?;
        self.order_groups();
        if self.s.version >= 4 {
            self.blend_shapes()?;
        }
        self.parameter_keys();
        let canvas = Canvas {
            pixels_per_unit: self.s.pixels_per_unit,
            origin_x: self.s.origin[0],
            origin_y: self.s.origin[1],
            width: self.m.width as f32,
            height: self.m.height as f32,
            flags: 0,
        };
        self.out.finish(self.s.version, canvas)
    }

    fn parameter(&self, guid: &Guid) -> i32 {
        self.m
            .parameters
            .iter()
            .position(|p| p.guid == *guid)
            .map_or(-1, |i| i as i32)
    }

    // Grids

    /// Different bindings sorted by parameter, and different grids. Grid 0 is
    /// the empty one.
    fn grids(&self) -> (Vec<Binding>, Vec<Vec<Binding>>) {
        let m = self.m;
        let mut bindings = Vec::new();
        let mut grids = vec![Vec::new()];
        let all = m
            .meshes
            .iter()
            .map(|o| &o.grid)
            .chain(m.deformers.iter().map(|o| &o.grid))
            .chain(m.glues.iter().map(|o| &o.grid))
            .chain(m.parts.iter().map(|o| &o.grid));
        for grid in all {
            for b in &grid.bindings {
                enter(&mut bindings, b.clone());
            }
            enter(&mut grids, grid.bindings.clone());
        }
        bindings.sort_by_key(|b| self.parameter(&b.parameter));
        (bindings, grids)
    }

    fn write_grids(&mut self, bindings: &[Binding], grids: &[Vec<Binding>]) {
        for b in bindings {
            let begin = self.out.len(Sec::Key);
            self.out.i(Sec::BindingKeyBegin, begin);
            self.out.i(Sec::BindingKeyLen, b.keys.len());
            self.out.floats(Sec::Key).extend(&b.keys);
        }
        for g in grids {
            let begin = self.out.len(Sec::BindingIndex);
            self.out.i(Sec::GridBegin, begin);
            self.out.i(Sec::GridLen, g.len());
            for b in g {
                let at = bindings.iter().position(|x| x == b).unwrap_or(0);
                self.out.i(Sec::BindingIndex, at);
            }
        }
    }

    fn parameters(&mut self, bindings: &[Binding]) {
        for p in &self.m.parameters {
            let out = &mut self.out;
            out.id(Sec::ParameterId, &p.id);
            out.f(Sec::ParameterMax, p.max);
            out.f(Sec::ParameterMin, p.min);
            out.f(Sec::ParameterDefault, p.default);
            out.i(Sec::ParameterRepeat, p.repeat);
            out.i(Sec::ParameterDecimals, p.decimals);
            out.i(Sec::ParameterKind, p.blend);
            let (begin, len) = if p.blend {
                (0, 0)
            } else {
                run_of(bindings, |b| b.parameter == p.guid)
            };
            out.i(Sec::ParameterBindingBegin, begin);
            out.i(Sec::ParameterBindingLen, len);
        }
    }

    /// The keys of every parameter, of grids and blend shapes together.
    fn parameter_keys(&mut self) {
        for i in 0..self.m.parameters.len() {
            let mut keys = Vec::new();
            for (list, len, key_begin, key_len) in [
                (
                    Sec::ParameterBindingBegin,
                    Sec::ParameterBindingLen,
                    Sec::BindingKeyBegin,
                    Sec::BindingKeyLen,
                ),
                (
                    Sec::ParameterBlendBegin,
                    Sec::ParameterBlendLen,
                    Sec::BlendBindingKeyBegin,
                    Sec::BlendBindingKeyLen,
                ),
            ] {
                let get = |out: &mut Out, sec, i: usize| out.ints(sec).get(i).copied().unwrap_or(0);
                let begin = get(&mut self.out, list, i);
                for b in begin..begin + get(&mut self.out, len, i) {
                    let from = get(&mut self.out, key_begin, b as usize) as usize;
                    let len = get(&mut self.out, key_len, b as usize) as usize;
                    keys.extend_from_slice(&self.out.floats(Sec::Key)[from..from + len]);
                }
            }
            keys.sort_by(f32::total_cmp);
            keys.dedup();
            let begin = self.out.len(Sec::Key);
            self.out.i(Sec::ParameterKeyBegin, begin);
            self.out.i(Sec::ParameterKeyLen, keys.len());
            self.out.floats(Sec::Key).extend(keys);
        }
    }

    // Objects

    fn part(&self, parent: &Option<Guid>) -> i32 {
        parent.as_ref().map_or(-1, |g| {
            self.m
                .parts
                .iter()
                .position(|p| p.guid == *g)
                .map_or(-1, |i| i as i32)
        })
    }

    fn deformer(&self, deformer: &Option<Guid>) -> i32 {
        deformer.as_ref().map_or(-1, |g| {
            self.m
                .deformers
                .iter()
                .position(|p| p.guid == *g)
                .map_or(-1, |i| i as i32)
        })
    }

    fn masks(&mut self, c: &Compose, begin: Sec, len: Sec) {
        let at = self.out.len(Sec::Mask);
        self.out.i(begin, at);
        if c.invert && self.s.version < 3 {
            self.out.i(len, 0);
            return;
        }
        for mask in &c.masks {
            let mesh = self.m.meshes.iter().position(|m| m.guid == *mask);
            self.out.i(Sec::Mask, mesh.map_or(-1, |i| i as i32));
        }
        self.out.i(len, c.masks.len());
    }

    fn color(&mut self, form: &Form) -> usize {
        let at = self.out.len(Sec::MultiplyR);
        for (sec, v) in [
            (Sec::MultiplyR, form.multiply[0]),
            (Sec::MultiplyG, form.multiply[1]),
            (Sec::MultiplyB, form.multiply[2]),
            (Sec::ScreenR, form.screen[0]),
            (Sec::ScreenG, form.screen[1]),
            (Sec::ScreenB, form.screen[2]),
        ] {
            self.out.f(sec, v);
        }
        at
    }

    fn positions(&mut self, form: &Form, id: &str, points: usize) -> Result<usize, Error> {
        let Shape::Points(p) = &form.shape else {
            return fail(format!("{id} has a form of another kind"));
        };
        if p.len() != points * 2 {
            return fail(format!(
                "{id} has a form with {} instead of {points} points",
                p.len() / 2
            ));
        }
        let positions = self.out.floats(Sec::Position);
        let at = positions.len();
        positions.extend(p);
        positions.resize(positions.len().next_multiple_of(POSITION_ALIGN), 0.0);
        Ok(at)
    }

    fn parts(&mut self, grids: &[Vec<Binding>]) -> Result<(), Error> {
        for (i, p) in self.m.parts.iter().enumerate() {
            let parent = self.part(&p.parent);
            let begin = self.out.len(Sec::PartFormOrder);
            let forms = grid_forms(p)?;
            let out = &mut self.out;
            out.id(Sec::PartId, &p.id);
            out.i(Sec::PartGrid, grid_number(grids, &p.grid));
            out.i(Sec::PartVisible, p.visible);
            out.i(Sec::PartEnabled, true);
            out.i(Sec::PartParent, parent);
            out.i(Sec::PartFormBegin, begin);
            out.i(Sec::PartFormLen, forms.len());
            if p.own.offscreen {
                let c = &p.own.compose;
                let at = out.len(Sec::OffscreenOwner);
                out.i(Sec::PartOffscreen, at);
                out.i(Sec::OffscreenOwner, i);
                let flags = mesh_flags(c, false, self.s.version);
                out.byte(Sec::OffscreenFlags, flags);
                out.i(Sec::OffscreenBlendMode, blend_mode(c)?);
                self.masks(c, Sec::OffscreenMaskBegin, Sec::OffscreenMaskLen);
            } else {
                out.i(Sec::PartOffscreen, -1);
            }
            for form in forms {
                self.out.f(Sec::PartFormOrder, form.order as f32);
                if p.own.offscreen && self.s.version >= 6 {
                    let at = self.offscreen_form(form);
                    self.out.i(Sec::PartFormOffscreen, at);
                } else {
                    self.out.i(Sec::PartFormOffscreen, -1);
                }
            }
        }
        Ok(())
    }

    fn offscreen_form(&mut self, form: &Form) -> usize {
        let at = self.out.len(Sec::OffscreenFormOpacity);
        let color = self.color(form);
        self.out.f(Sec::OffscreenFormOpacity, form.opacity);
        self.out.i(Sec::OffscreenFormMultiply, color);
        self.out.i(Sec::OffscreenFormScreen, color);
        at
    }

    fn deformers(&mut self, grids: &[Vec<Binding>]) -> Result<(), Error> {
        for d in &self.m.deformers {
            let (part, parent) = (self.part(&d.parent), self.deformer(&d.deformer));
            let grid = grid_number(grids, &d.grid);
            let forms = grid_forms(d)?;
            let color = self.out.len(Sec::MultiplyR);
            let out = &mut self.out;
            out.id(Sec::DeformerId, &d.id);
            out.i(Sec::DeformerGrid, grid);
            out.i(Sec::DeformerVisible, d.visible);
            out.i(Sec::DeformerEnabled, true);
            out.i(Sec::DeformerPart, part);
            out.i(Sec::DeformerParent, parent);
            match d.own {
                Deformer::Warp { rows, cols, quad } => {
                    let index = out.len(Sec::WarpGrid);
                    let begin = out.len(Sec::WarpFormOpacity);
                    out.i(Sec::DeformerKind, 0);
                    out.i(Sec::DeformerIndex, index);
                    out.i(Sec::WarpGrid, grid);
                    out.i(Sec::WarpFormBegin, begin);
                    out.i(Sec::WarpFormLen, forms.len());
                    out.i(Sec::WarpPointLen, (rows + 1) * (cols + 1));
                    out.i(Sec::WarpRows, rows);
                    out.i(Sec::WarpCols, cols);
                    out.i(Sec::WarpQuad, quad);
                    out.i(Sec::WarpColorBegin, color);
                }
                Deformer::Rotation { base_angle } => {
                    let index = out.len(Sec::RotationGrid);
                    let begin = out.len(Sec::RotationFormOpacity);
                    out.i(Sec::DeformerKind, 1);
                    out.i(Sec::DeformerIndex, index);
                    out.i(Sec::RotationGrid, grid);
                    out.i(Sec::RotationFormBegin, begin);
                    out.i(Sec::RotationFormLen, forms.len());
                    out.f(Sec::RotationBaseAngle, base_angle);
                    out.i(Sec::RotationColorBegin, color);
                }
            }
            for form in forms {
                self.deformer_form(d, form, true)?;
            }
        }
        Ok(())
    }

    fn deformer_form(
        &mut self,
        d: &Object<Deformer>,
        form: &Form,
        colors: bool,
    ) -> Result<(), Error> {
        let (opacity, multiply, screen) = match d.own {
            Deformer::Warp { rows, cols, .. } => {
                let points = ((rows + 1) * (cols + 1)).max(0) as usize;
                let at = self.positions(form, &d.id, points)?;
                self.out.i(Sec::WarpFormPosition, at);
                (
                    Sec::WarpFormOpacity,
                    Sec::WarpFormMultiply,
                    Sec::WarpFormScreen,
                )
            }
            Deformer::Rotation { .. } => {
                let Shape::Rotation {
                    angle,
                    x,
                    y,
                    scale,
                    reflect_x,
                    reflect_y,
                } = form.shape
                else {
                    return fail(format!("{} has a form of another kind", d.id));
                };
                let out = &mut self.out;
                out.f(Sec::RotationFormAngle, angle);
                out.f(Sec::RotationFormX, x);
                out.f(Sec::RotationFormY, y);
                out.f(Sec::RotationFormScale, scale);
                out.i(Sec::RotationFormReflectX, reflect_x);
                out.i(Sec::RotationFormReflectY, reflect_y);
                (
                    Sec::RotationFormOpacity,
                    Sec::RotationFormMultiply,
                    Sec::RotationFormScreen,
                )
            }
        };
        self.out.f(opacity, form.opacity);
        if colors {
            let at = self.color(form);
            self.out.i(multiply, at);
            self.out.i(screen, at);
        }
        Ok(())
    }

    fn meshes(&mut self, grids: &[Vec<Binding>]) -> Result<(), Error> {
        let textures: Vec<Guid> = self.textures.iter().map(|t| t.guid.clone()).collect();
        for o in &self.m.meshes {
            let Mesh {
                uvs,
                indices,
                culling,
                compose,
                placement,
                ..
            } = &o.own;
            let (part, parent) = (self.part(&o.parent), self.deformer(&o.deformer));
            let forms = grid_forms(o)?;
            let texture = placement
                .as_ref()
                .map_or(-1, |p| number(&textures, &p.atlas));
            let blend = blend_mode(compose)?;
            let flags = mesh_flags(compose, *culling, self.s.version);
            let begin = self.out.len(Sec::MeshFormOpacity);
            let color = self.out.len(Sec::MultiplyR);
            let uv = self.out.len(Sec::Uv);
            let index = self.out.len(Sec::Index);
            let out = &mut self.out;
            out.id(Sec::MeshId, &o.id);
            out.i(Sec::MeshGrid, grid_number(grids, &o.grid));
            out.i(Sec::MeshVisible, o.visible);
            out.i(Sec::MeshEnabled, true);
            out.i(Sec::MeshPart, part);
            out.i(Sec::MeshDeformer, parent);
            out.i(Sec::MeshTexture, texture);
            out.byte(Sec::MeshFlags, flags);
            out.i(Sec::MeshBlendMode, blend);
            out.i(Sec::MeshVertexLen, uvs.len() / 2);
            out.i(Sec::MeshUvBegin, uv);
            out.floats(Sec::Uv).extend(uvs);
            out.i(Sec::MeshIndexBegin, index);
            out.i(Sec::MeshIndexLen, indices.len());
            out.shorts(Sec::Index, indices.iter().map(|&i| i as i16));
            out.i(Sec::MeshFormBegin, begin);
            out.i(Sec::MeshFormLen, forms.len());
            out.i(Sec::MeshColorBegin, color);
            self.masks(compose, Sec::MeshMaskBegin, Sec::MeshMaskLen);
            for form in forms {
                self.mesh_form(o, form, true)?;
            }
        }
        Ok(())
    }

    fn mesh_form(&mut self, o: &Object<Mesh>, form: &Form, colors: bool) -> Result<(), Error> {
        let at = self.positions(form, &o.id, o.own.uvs.len() / 2)?;
        self.out.i(Sec::MeshFormPosition, at);
        self.out.f(Sec::MeshFormOrder, form.order as f32);
        self.out.f(Sec::MeshFormOpacity, form.opacity);
        if colors {
            let at = self.color(form);
            self.out.i(Sec::MeshFormMultiply, at);
            self.out.i(Sec::MeshFormScreen, at);
        }
        Ok(())
    }

    fn glues(&mut self, grids: &[Vec<Binding>]) -> Result<(), Error> {
        for g in &self.m.glues {
            let mut meshes = [0; 2];
            for (n, guid) in meshes.iter_mut().zip(&g.own.meshes) {
                let Some(i) = self.m.meshes.iter().position(|m| m.guid == *guid) else {
                    return fail(format!("{} glues a mesh that does not exist", g.id));
                };
                *n = i;
            }
            let forms = grid_forms(g)?;
            let begin = self.out.len(Sec::GlueFormIntensity);
            let vertex = self.out.len(Sec::GlueVertex);
            let out = &mut self.out;
            out.id(Sec::GlueId, &g.id);
            out.i(Sec::GlueGrid, grid_number(grids, &g.grid));
            out.i(Sec::GlueFormBegin, begin);
            out.i(Sec::GlueFormLen, forms.len());
            out.i(Sec::GlueMeshA, meshes[0]);
            out.i(Sec::GlueMeshB, meshes[1]);
            // Pairs with a vertex that was deleted do not count.
            let mut pairs = 0;
            for (ids, weights) in g
                .own
                .vertex_ids
                .chunks_exact(2)
                .zip(g.own.weights.chunks_exact(2))
            {
                let at = |side: usize| {
                    let mesh = &self.m.meshes[meshes[side]].own;
                    mesh.vertex_ids.iter().position(|&v| v == ids[side])
                };
                if let (Some(a), Some(b)) = (at(0), at(1)) {
                    out.shorts(Sec::GlueVertex, [a as i16, b as i16].into_iter());
                    out.floats(Sec::GlueWeight).extend(weights);
                    pairs += 1;
                }
            }
            out.i(Sec::GlueVertexBegin, vertex);
            out.i(Sec::GlueVertexLen, pairs * 2);
            for form in forms {
                self.glue_form(g, form)?;
            }
        }
        Ok(())
    }

    fn glue_form<K>(&mut self, g: &Object<K>, form: &Form) -> Result<(), Error> {
        let Shape::Glue(intensity) = form.shape else {
            return fail(format!("{} has a form of another kind", g.id));
        };
        self.out.f(Sec::GlueFormIntensity, intensity);
        Ok(())
    }
}

/// First match and number of matches; they follow each other.
fn run_of<T>(list: &[T], matches: impl Fn(&T) -> bool) -> (i32, i32) {
    let begin = list.iter().position(&matches).map_or(-1, |i| i as i32);
    (begin, list.iter().filter(|x| matches(x)).count() as i32)
}

fn grid_number(grids: &[Vec<Binding>], grid: &Grid) -> usize {
    grids.iter().position(|g| *g == grid.bindings).unwrap_or(0)
}

fn grid_forms<K>(o: &Object<K>) -> Result<Vec<&Form>, Error> {
    let cells: usize = o.grid.bindings.iter().map(|b| b.keys.len()).product();
    if cells != o.grid.forms.len() {
        return fail(format!(
            "{} has {} forms on a grid of {cells}",
            o.id,
            o.grid.forms.len()
        ));
    }
    o.grid
        .forms
        .iter()
        .map(|g| match o.form(g) {
            Some(f) => Ok(f),
            None => fail(format!("{} has no form for a cell of its grid", o.id)),
        })
        .collect()
}

fn mesh_flags(c: &Compose, culling: bool, version: u8) -> u8 {
    let blend = match c.color.as_str() {
        "ADD" => 1,
        "MULTIPLY" => 2,
        _ => 0,
    };
    let sides = if culling { 0 } else { 4 };
    let invert = if c.invert && version >= 3 { 8 } else { 0 };
    blend | sides | invert
}

/// Names of the blend modes in the order of their numbers.
pub const COLOR_MODES: [&str; 18] = [
    "NORMAL",
    "ADD",
    "MULTIPLY",
    "ADD_R2_TSL",
    "ADD_R2",
    "DARKEN",
    "MULTIPLY_R2",
    "COLORBURN_TSL",
    "LINEARBURN_TSL",
    "LIGHTEN",
    "SCREEN",
    "COLORDODGE_TSL",
    "OVERLAY",
    "SOFTLIGHT",
    "HARDLIGHT",
    "LINEARLIGHT_TSL",
    "HSL_HUE",
    "HSL_COLOR",
];
pub const ALPHA_MODES: [&str; 5] = ["OVER", "ATOP", "OUT", "CONJOINT", "DISJOINT"];

fn blend_mode(c: &Compose) -> Result<i32, Error> {
    let number = |names: &[&str], name: &str| match names.iter().position(|n| *n == name) {
        Some(i) => Ok(i as i32),
        None => fail(format!("unknown blend mode {name}")),
    };
    Ok(number(&COLOR_MODES, &c.color)? | number(&ALPHA_MODES, &c.alpha)? << 8)
}

// --- Draw order --------------------------------------------------------------

enum Item {
    Mesh(usize),
    Group(Node),
}

/// A part that sorts what it contains, or the root.
struct Node {
    part: Option<usize>,
    items: Vec<Item>,
}

impl Writer<'_> {
    fn order_node(&self, part: Option<usize>, children: &[Guid]) -> Node {
        let mut node = Node {
            part,
            items: Vec::new(),
        };
        self.order_items(children, &mut node.items);
        node.items.reverse();
        node
    }

    /// Parts that are no groups only pass their content on.
    fn order_items(&self, children: &[Guid], items: &mut Vec<Item>) {
        for child in children {
            if let Some(i) = self.m.parts.iter().position(|p| p.guid == *child) {
                let part = &self.m.parts[i].own;
                if part.group {
                    items.push(Item::Group(self.order_node(Some(i), &part.children)));
                } else {
                    self.order_items(&part.children, items);
                }
            } else if let Some(i) = self.m.meshes.iter().position(|m| m.guid == *child) {
                items.push(Item::Mesh(i));
            }
        }
    }

    fn order_groups(&mut self) {
        let root = self.order_node(None, self.top);
        let mut nodes = vec![&root];
        fn list<'n>(node: &'n Node, nodes: &mut Vec<&'n Node>) {
            let groups = node.items.iter().filter_map(|i| match i {
                Item::Group(n) => Some(n),
                Item::Mesh(_) => None,
            });
            nodes.extend(groups.clone());
            groups.for_each(|n| list(n, nodes));
        }
        list(&root, &mut nodes);

        for node in &nodes {
            let (mut min, mut max) = (i32::MAX, -i32::MAX);
            for item in &node.items {
                let (low, high) = match item {
                    Item::Mesh(i) => self.order_range(&self.m.meshes[*i]),
                    Item::Group(n) => match n.part {
                        Some(i) => self.order_range(&self.m.parts[i]),
                        None => continue,
                    },
                };
                min = min.min(low);
                max = max.max(high);
            }
            let total = self.order_total(node);
            let begin = self.out.len(Sec::OrderItemKind);
            let out = &mut self.out;
            out.i(Sec::OrderGroupBegin, begin);
            out.i(Sec::OrderGroupLen, node.items.len());
            out.i(Sec::OrderGroupTotal, total);
            out.i(Sec::OrderGroupMax, max);
            out.i(Sec::OrderGroupMin, min);
            for item in &node.items {
                let (kind, index, group) = match item {
                    Item::Mesh(i) => (0, *i as i32, -1),
                    Item::Group(n) => {
                        let group = nodes.iter().position(|x| std::ptr::eq(*x, n));
                        (
                            1,
                            n.part.map_or(-1, |i| i as i32),
                            group.map_or(-1, |i| i as i32),
                        )
                    }
                };
                out.i(Sec::OrderItemKind, kind);
                out.i(Sec::OrderItemIndex, index);
                out.i(Sec::OrderItemGroup, group);
            }
        }
    }

    /// Draw calls below a group; from version 6 an offscreen counts as one.
    fn order_total(&self, node: &Node) -> i32 {
        node.items
            .iter()
            .map(|item| match item {
                Item::Mesh(_) => 1,
                Item::Group(n) => {
                    let offscreen = self.s.version >= 6
                        && n.part.is_some_and(|i| self.m.parts[i].own.offscreen);
                    self.order_total(n) + i32::from(offscreen)
                }
            })
            .sum()
    }

    /// The draw orders an object can take.
    fn order_range<K>(&self, o: &Object<K>) -> (i32, i32) {
        let range = |orders: &mut dyn Iterator<Item = i32>| {
            orders.fold((i32::MAX, -i32::MAX), |(a, b), v| (a.min(v), b.max(v)))
        };
        let blended = |f: &Form| o.blends.iter().any(|b| b.form == f.guid);
        if self.s.version < 5 {
            return range(&mut o.forms.iter().map(|f| f.order));
        }
        let (mut low, mut high) =
            range(&mut o.forms.iter().filter(|f| !blended(f)).map(|f| f.order));
        let Some(base) = (!o.blends.is_empty()).then(|| self.base_form(o)).flatten() else {
            return (low, high);
        };
        let mut parameters = Vec::new();
        o.blends
            .iter()
            .for_each(|b| enter(&mut parameters, &b.parameter));
        for p in parameters {
            let forms = o.blends.iter().filter(|b| b.parameter == *p);
            let (a, b) = range(&mut forms.filter_map(|b| o.form(&b.form)).map(|f| f.order));
            low += (a - base.order).min(0);
            high += (b - base.order).max(0);
        }
        (low.max(0), high.min(1000))
    }

    // --- Blend shapes ----------------------------------------------------------

    /// The form at the default values, which blend shapes are relative to.
    fn base_form<'o, K>(&self, o: &'o Object<K>) -> Option<&'o Form> {
        let (mut cell, mut stride) = (0, 1);
        for b in &o.grid.bindings {
            let p = self.m.parameters.iter().find(|p| p.guid == b.parameter)?;
            let distance = |k: &f32| (k - p.default).abs();
            let mut nearest = 0;
            for (i, k) in b.keys.iter().enumerate() {
                if distance(k) < distance(&b.keys[nearest]) {
                    nearest = i;
                }
            }
            cell += nearest * stride;
            stride *= b.keys.len();
        }
        o.form(o.grid.forms.get(cell)?)
    }

    fn blend_rows<K>(&self, o: &Object<K>) -> Result<Vec<BlendRow>, Error> {
        let mut parameters = Vec::new();
        o.blends
            .iter()
            .for_each(|b| enter(&mut parameters, b.parameter.clone()));
        let mut rows = Vec::new();
        for parameter in parameters {
            let Some(base) = self.base_form(o) else {
                return fail(format!("{} has blend shapes but no form", o.id));
            };
            let mut keys: Vec<(f32, Guid)> = Vec::new();
            let own = o.blends.iter().filter(|b| b.parameter == parameter);
            let all = own.map(|b| (b.key, b.form.clone()));
            for (key, form) in all.chain([(0.0, base.guid.clone())]) {
                if !keys.iter().any(|(k, _)| *k == key) {
                    keys.push((key, form));
                }
            }
            keys.sort_by(|a, b| a.0.total_cmp(&b.0));
            let (keys, forms) = keys.into_iter().unzip();
            rows.push(BlendRow {
                binding: Binding { parameter, keys },
                forms,
            });
        }
        rows.sort_by_key(|r| self.parameter(&r.binding.parameter));
        Ok(rows)
    }

    /// The limits of one object: for every blend parameter the numbers in the
    /// common list.
    fn limit_curves<K>(&self, o: &Object<K>) -> Vec<(Guid, Vec<LimitCurve>)> {
        let mut out: Vec<(Guid, Vec<LimitCurve>)> = Vec::new();
        for l in &o.limits {
            let own = match out.iter().position(|(p, _)| *p == l.parameter) {
                Some(i) => i,
                None => {
                    out.push((l.parameter.clone(), Vec::new()));
                    out.len() - 1
                }
            };
            let curves = &mut out[own].1;
            let curve = match curves.iter().position(|c| c.limiter == l.limiter) {
                Some(i) => i,
                None => {
                    curves.push(LimitCurve {
                        limiter: l.limiter.clone(),
                        points: Vec::new(),
                    });
                    curves.len() - 1
                }
            };
            curves[curve].points.push((l.value, l.weight));
        }
        for (_, curves) in &mut out {
            for c in &mut *curves {
                c.points.sort_by(|a, b| a.0.total_cmp(&b.0));
            }
            curves.sort_by_key(|c| self.parameter(&c.limiter));
        }
        out
    }

    fn blend_shapes(&mut self) -> Result<(), Error> {
        let m = self.m;
        let late = self.s.version >= 5;
        let is_warp = |d: &&Object<Deformer>| matches!(d.own, Deformer::Warp { .. });
        let warps: Vec<&Object<Deformer>> = m.deformers.iter().filter(is_warp).collect();
        let rotations: Vec<_> = m.deformers.iter().filter(|d| !is_warp(d)).collect();
        // Versions before 5 only know blend shapes of warps and meshes, parts
        // only have them as groups.
        let parts: Vec<_> = m.parts.iter().filter(|p| late && p.own.group).collect();
        let rotations = if late { rotations } else { Vec::new() };
        let glues: &[_] = if late { &m.glues } else { &[] };

        let mut blend = Blend::default();
        for o in &warps {
            blend.add(self, o)?;
        }
        for o in &m.meshes {
            blend.add(self, o)?;
        }
        for o in &parts {
            blend.add(self, o)?;
        }
        for o in &rotations {
            blend.add(self, o)?;
        }
        for o in glues {
            blend.add(self, o)?;
        }
        blend.bindings.sort_by_key(|b| self.parameter(&b.parameter));
        blend.limits.sort_by_key(|l| self.parameter(&l.limiter));

        for b in &blend.bindings {
            let begin = self.out.len(Sec::Key);
            let zero = b.keys.iter().position(|k| *k == 0.0);
            self.out.i(Sec::BlendBindingKeyBegin, begin);
            self.out.i(Sec::BlendBindingKeyLen, b.keys.len());
            self.out
                .i(Sec::BlendBindingBaseKey, zero.map_or(-1, |i| i as i32));
            self.out.floats(Sec::Key).extend(&b.keys);
        }
        for l in &blend.limits {
            let begin = self.out.len(Sec::LimitKey);
            let limiter = self.parameter(&l.limiter);
            self.out.i(Sec::LimitParameter, limiter);
            self.out.i(Sec::LimitKeyBegin, begin);
            self.out.i(Sec::LimitKeyLen, l.points.len());
            for (key, weight) in &l.points {
                self.out.f(Sec::LimitKey, *key);
                self.out.f(Sec::LimitWeight, *weight);
            }
        }

        let sections = [
            Sec::BlendWarpTarget,
            Sec::BlendWarpGridBegin,
            Sec::BlendWarpGridLen,
        ];
        for (i, o) in warps.iter().enumerate() {
            self.blend_object(&blend, i, o, sections, Sec::WarpFormOpacity, |w, f| {
                w.deformer_form(o, f, late)
            })?;
        }
        let sections = [
            Sec::BlendMeshTarget,
            Sec::BlendMeshGridBegin,
            Sec::BlendMeshGridLen,
        ];
        for (i, o) in m.meshes.iter().enumerate() {
            self.blend_object(&blend, i, o, sections, Sec::MeshFormOpacity, |w, f| {
                w.mesh_form(o, f, late)
            })?;
        }
        let sections = [
            Sec::BlendPartTarget,
            Sec::BlendPartGridBegin,
            Sec::BlendPartGridLen,
        ];
        let mut part_forms = Vec::new();
        for o in &parts {
            let i = m.parts.iter().position(|p| p.guid == o.guid).unwrap_or(0);
            part_forms.push(self.out.len(Sec::PartFormOrder));
            self.blend_object(&blend, i, o, sections, Sec::PartFormOrder, |w, f| {
                w.out.f(Sec::PartFormOrder, f.order as f32);
                w.out.i(Sec::PartFormOffscreen, -1);
                Ok(())
            })?;
        }
        let sections = [
            Sec::BlendRotationTarget,
            Sec::BlendRotationGridBegin,
            Sec::BlendRotationGridLen,
        ];
        for (i, o) in rotations.iter().enumerate() {
            self.blend_object(&blend, i, o, sections, Sec::RotationFormOpacity, |w, f| {
                w.deformer_form(o, f, true)
            })?;
        }
        let sections = [
            Sec::BlendGlueTarget,
            Sec::BlendGlueGridBegin,
            Sec::BlendGlueGridLen,
        ];
        for (i, o) in glues.iter().enumerate() {
            self.blend_object(&blend, i, o, sections, Sec::GlueFormIntensity, |w, f| {
                w.glue_form(o, f)
            })?;
        }
        if self.s.version >= 6 {
            let sections = [
                Sec::BlendOffscreenTarget,
                Sec::BlendOffscreenGridBegin,
                Sec::BlendOffscreenGridLen,
            ];
            let offscreens = m.parts.iter().filter(|p| p.own.offscreen);
            for (i, o) in offscreens.enumerate() {
                let Some(at) = parts.iter().position(|p| p.guid == o.guid) else {
                    continue;
                };
                let mut part_form = part_forms[at];
                let forms = Sec::OffscreenFormOpacity;
                self.blend_object(&blend, i, o, sections, forms, |w, f| {
                    let form = w.offscreen_form(f);
                    w.out.ints(Sec::PartFormOffscreen)[part_form] = form as i32;
                    part_form += 1;
                    Ok(())
                })?;
            }
        }
        for p in &m.parameters {
            let (begin, len) = if p.blend {
                run_of(&blend.bindings, |b| b.parameter == p.guid)
            } else {
                (0, 0)
            };
            self.out.i(Sec::ParameterBlendBegin, begin);
            self.out.i(Sec::ParameterBlendLen, len);
        }
        Ok(())
    }

    /// The blend shapes of one object. `forms` is a section with one value per
    /// form; `write` stores a form.
    fn blend_object<K>(
        &mut self,
        blend: &Blend,
        target: usize,
        o: &Object<K>,
        [target_sec, begin_sec, len_sec]: [Sec; 3],
        forms: Sec,
        mut write: impl FnMut(&mut Self, &Form) -> Result<(), Error>,
    ) -> Result<(), Error> {
        let rows = self.blend_rows(o)?;
        let Some(base) = self.base_form(o).filter(|_| !rows.is_empty()) else {
            return Ok(());
        };
        let limits = self.limit_curves(o);
        let begin = self.out.len(Sec::BlendGridBinding);
        self.out.i(target_sec, target);
        self.out.i(begin_sec, begin);
        self.out.i(len_sec, rows.len());
        for row in rows {
            let binding = blend.bindings.iter().position(|b| *b == row.binding);
            let (form, limit) = (self.out.len(forms), self.out.len(Sec::LimitIndex));
            self.out
                .i(Sec::BlendGridBinding, binding.map_or(-1, |i| i as i32));
            self.out.i(Sec::BlendGridFormBegin, form);
            self.out.i(Sec::BlendGridFormLen, row.forms.len());
            let curves = limits
                .iter()
                .find(|(p, _)| *p == row.binding.parameter)
                .map_or(&[][..], |(_, c)| c);
            for c in curves {
                let at = blend.limits.iter().position(|l| l == c);
                self.out.i(Sec::LimitIndex, at.map_or(-1, |i| i as i32));
            }
            self.out.i(Sec::BlendGridLimitBegin, limit);
            self.out.i(Sec::BlendGridLimitLen, curves.len());
            for guid in &row.forms {
                let Some(form) = o.form(guid) else {
                    return fail(format!("{} has no form for a blend shape key", o.id));
                };
                write(self, &difference(form, base))?;
            }
        }
        Ok(())
    }
}

/// How far a second parameter lets a blend shape act.
#[derive(Debug, Clone, PartialEq)]
struct LimitCurve {
    limiter: Guid,
    points: Vec<(f32, f32)>,
}

/// Bindings and limits of all blend shapes, each one once.
#[derive(Default)]
struct Blend {
    bindings: Vec<Binding>,
    limits: Vec<LimitCurve>,
}

impl Blend {
    fn add<K>(&mut self, w: &Writer<'_>, o: &Object<K>) -> Result<(), Error> {
        for row in w.blend_rows(o)? {
            enter(&mut self.bindings, row.binding);
        }
        for (_, curves) in w.limit_curves(o) {
            for c in curves {
                enter(&mut self.limits, c);
            }
        }
        Ok(())
    }
}

/// What a blend shape adds to the form at rest.
fn difference(form: &Form, base: &Form) -> Form {
    let minus = |a: [f32; 3], b: [f32; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let shape = match (&form.shape, &base.shape) {
        (Shape::Points(a), Shape::Points(b)) => {
            Shape::Points(a.iter().zip(b).map(|(a, b)| a - b).collect())
        }
        (
            Shape::Rotation {
                angle,
                x,
                y,
                scale,
                reflect_x,
                reflect_y,
            },
            Shape::Rotation {
                angle: base_angle,
                x: base_x,
                y: base_y,
                scale: base_scale,
                reflect_x: base_reflect_x,
                reflect_y: base_reflect_y,
            },
        ) => Shape::Rotation {
            angle: angle - base_angle,
            x: x - base_x,
            y: y - base_y,
            scale: scale - base_scale,
            reflect_x: *reflect_x || *base_reflect_x,
            reflect_y: *reflect_y || *base_reflect_y,
        },
        (Shape::Glue(a), Shape::Glue(b)) => Shape::Glue(a - b),
        (other, _) => other.clone(),
    };
    Form {
        guid: form.guid.clone(),
        order: form.order - base.order,
        opacity: form.opacity - base.opacity,
        multiply: minus(form.multiply, base.multiply),
        screen: minus(form.screen, base.screen),
        shape,
    }
}
