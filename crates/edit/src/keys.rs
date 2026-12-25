//! Keys: which parameter values an object has forms for.

use l2d_xml::{Node, Object, java_f32};

use crate::{Editor, Error, fail};

/// Forms that are nothing but these numbers can be mixed.
const FORMS: [&str; 6] = [
    "CArtPathForm",
    "CArtMeshForm",
    "CWarpDeformerForm",
    "CRotationDeformerForm",
    "CPartForm",
    "CGlueForm",
];
pub(crate) const NUMBERS: [&str; 6] = [
    "opacity",
    "originX",
    "originY",
    "scale",
    "angle",
    "intensity",
];
pub(crate) const COLORS: [&str; 2] = ["multiplyColor", "screenColor"];
pub(crate) const SWITCHES: [&str; 2] = ["isReflectX", "isReflectY"];

/// Which keys to add, like the buttons of the reference.
#[derive(Debug, Clone, PartialEq)]
pub enum Keys {
    /// At the ends of the range.
    Two,
    /// At the ends and in the middle of the range.
    Three,
    At(Vec<f32>),
}

/// One combination of keys.
pub(crate) struct Cell {
    node: Node,
    /// A binding with the number of its key, in the order they are stored.
    pub at: Vec<(Node, usize)>,
    pub form: Node,
}

/// What the keys of an object depend on.
struct Parameter {
    node: Node,
    guid: String,
    min: f32,
    max: f32,
    snap: f32,
    repeat: bool,
    blend: bool,
}

impl Editor {
    fn parameter_info(&self, id: &str) -> Result<Parameter, Error> {
        let node = self.parameter(id)?;
        Ok(Parameter {
            node,
            guid: self.guid(node, "guid").to_owned(),
            min: self.number(node, "minValue")?,
            max: self.number(node, "maxValue")?,
            snap: self.number(node, "snapEpsilon")?,
            repeat: self.flag(node, "isRepeat"),
            blend: self.is_blend(node),
        })
    }

    pub(crate) fn is_blend(&self, parameter: Node) -> bool {
        self.constant(parameter, "paramType") == "MORPH_TARGET"
    }

    // --- Reading the grid ------------------------------------------------------

    pub(crate) fn grid(&self, object: Node) -> Result<Node, Error> {
        self.need(object, "keyformGridSource")
    }

    pub(crate) fn binding(&self, object: Node, parameter: &str) -> Option<Node> {
        let grid = self.get(object, "keyformGridSource")?;
        let mut all = self.items(grid, "keyformBindings").into_iter();
        all.find(|b| self.guid(*b, "parameterGuid") == parameter)
    }

    pub(crate) fn keys_of(&self, binding: Node) -> Vec<f32> {
        let keys = self.items(binding, "keys").into_iter();
        keys.filter_map(|k| self.o[k].text.trim().parse().ok())
            .collect()
    }

    fn set_keys(&mut self, binding: Node, keys: &[f32]) -> Result<(), Error> {
        let items = keys.iter().map(|k| self.o.value("f", java_f32(*k)));
        let items = items.collect();
        self.set_list(binding, "keys", items)
    }

    pub(crate) fn cells(&self, object: Node) -> Result<Vec<Cell>, Error> {
        let grid = self.grid(object)?;
        let cells = self.items(grid, "keyformsOnGrid").into_iter();
        cells
            .map(|node| {
                let access = self.need(node, "accessKey")?;
                let at = self.items(access, "_keyOnParameterList").into_iter();
                let at = at.map(|k| Ok((self.need(k, "binding")?, self.number(k, "keyIndex")?)));
                Ok(Cell {
                    node,
                    at: at.collect::<Result<_, Error>>()?,
                    form: self.need(node, "keyformGuid")?,
                })
            })
            .collect()
    }

    /// Store the cells: sorted, the first binding running fastest.
    fn set_cells(&mut self, object: Node, mut cells: Vec<Cell>) -> Result<(), Error> {
        let grid = self.grid(object)?;
        let mut stride = 1;
        let mut strides = Vec::new();
        for b in self.items(grid, "keyformBindings") {
            strides.push((b, stride));
            stride *= self.items(b, "keys").len().max(1);
        }
        let rank = |c: &Cell| -> usize {
            let one = |(b, i): &(Node, usize)| {
                let s = strides.iter().find(|(n, _)| n == b);
                s.map_or(0, |(_, s)| i * s)
            };
            c.at.iter().map(one).sum()
        };
        cells.sort_by_key(rank);
        for c in &cells {
            let access = self.need(c.node, "accessKey")?;
            let old = self.items(access, "_keyOnParameterList");
            let mut items = Vec::new();
            for (i, (binding, key)) in c.at.iter().enumerate() {
                // Keep what is there, so that nothing changes without need.
                let entry = match old.get(i) {
                    Some(e) if self.get(*e, "binding") == Some(*binding) => *e,
                    _ => {
                        let e = self.o.add(Object::new("KeyOnParameter"));
                        self.o.set_field(e, "binding", *binding);
                        e
                    }
                };
                self.set_i32(entry, "keyIndex", *key as i32);
                items.push(entry);
            }
            self.set_list(access, "_keyOnParameterList", items)?;
            self.o.set_field(c.node, "keyformGuid", c.form);
        }
        let nodes = cells.iter().map(|c| c.node).collect();
        self.set_list(grid, "keyformsOnGrid", nodes)
    }

    fn new_cell(&mut self, at: Vec<(Node, usize)>, form: Node) -> Cell {
        let node = self.o.add(Object::new("KeyformOnGrid"));
        let access = self.o.add(Object::new("KeyformGridAccessKey"));
        let list = self.o.add(Object::new("array_list"));
        self.o.set_items(list, Vec::new());
        self.o.set_field(access, "_keyOnParameterList", list);
        self.o.set_field(node, "accessKey", access);
        self.o.set_field(node, "keyformGuid", form);
        Cell { node, at, form }
    }

    pub(crate) fn form(&self, object: Node, guid: Node) -> Result<Node, Error> {
        let uuid = self.o[guid].attr("uuid").unwrap_or_default();
        let mut forms = self.items(object, "keyforms").into_iter();
        forms
            .find(|f| self.guid(*f, "guid") == uuid)
            .ok_or_else(|| Error(format!("{} has lost a form", self.id(object))))
    }

    /// The form at a combination of keys, by the numbers of the keys.
    pub(crate) fn form_at(&self, object: Node, at: &[(Node, usize)]) -> Result<Node, Error> {
        let cells = self.cells(object)?;
        let same = |c: &&Cell| at.iter().all(|want| c.at.contains(want));
        let cell = cells.iter().find(same);
        let cell = cell.ok_or_else(|| Error(format!("{} has no such key", self.id(object))))?;
        self.form(object, cell.form)
    }

    /// The form at the default values, or as near as there are keys. Blend
    /// shapes start from it.
    pub(crate) fn base_form(&self, object: Node) -> Result<Node, Error> {
        let mut at = Vec::new();
        for b in self.items(self.grid(object)?, "keyformBindings") {
            let guid = self.guid(b, "parameterGuid").to_owned();
            let default: f32 = match self.parameter_by_guid(&guid) {
                Some(p) => self.number(p, "defaultValue")?,
                None => 0.0,
            };
            let distance = |k: f32| (k - default).abs();
            let mut nearest = 0;
            let keys = self.keys_of(b);
            for (i, k) in keys.iter().enumerate() {
                if distance(*k) < distance(keys[nearest]) {
                    nearest = i;
                }
            }
            at.push((b, nearest));
        }
        self.form_at(object, &at)
    }

    pub(crate) fn parameter_by_guid(&self, guid: &str) -> Option<Node> {
        let all = self.table("parameterSourceSet", "_sources").into_iter();
        all.into_iter().find(|p| self.guid(*p, "guid") == guid)
    }

    // --- Mixing forms ----------------------------------------------------------

    /// A new form of the object with the weighted sum of others.
    pub(crate) fn mix(&mut self, object: Node, parts: &[(Node, f32)]) -> Result<Node, Error> {
        let targets = self.blend_targets(object);
        let of_blend = |f: &Node| {
            let guid = self.guid(*f, "guid");
            targets.iter().any(|t| self.guid(*t, "keyformGuid") == guid)
        };
        let mut plain = self.items(object, "keyforms");
        plain.retain(|f| !of_blend(f));
        let Some(&template) = plain.get(plain.len() / 2) else {
            return fail(format!("{} has no form", self.id(object)));
        };
        let class = self.o[template].tag.clone();
        if !FORMS.contains(&&*class) {
            return fail(format!("forms of the class {class} cannot be mixed yet"));
        }

        let form = self.copy(template);
        let guid = self.new_guid("CFormGuid");
        self.o.set_field(form, "guid", guid);
        for name in ["isAnimatedForm", "isLocalAnimatedForm"] {
            if self.has(form, name) {
                self.set_flag(form, name, false);
            }
        }
        for name in NUMBERS {
            if !self.has(template, name) {
                continue;
            }
            let mut sum = 0.0;
            for (f, w) in parts {
                sum += self.number::<f32>(*f, name)? * w;
            }
            self.set_f32(form, name, sum);
        }
        if self.has(template, "drawOrder") {
            let mut sum = 0.0f32;
            for (f, w) in parts {
                sum += self.number::<i32>(*f, "drawOrder")? as f32 * w;
            }
            let nudge = match sum {
                s if s > 0.0 => 0.001,
                s if s < 0.0 => -0.001,
                _ => 0.0,
            };
            self.set_i32(form, "drawOrder", (sum + nudge) as i32);
        }
        for name in COLORS {
            let Some(color) = self.get(form, name) else {
                continue;
            };
            for channel in ["red", "green", "blue", "alpha"] {
                let mut sum = 0.0;
                for (f, w) in parts {
                    sum += self.number::<f32>(self.need(*f, name)?, channel)? * w;
                }
                self.set_f32(color, channel, sum);
            }
        }
        for name in SWITCHES {
            if !self.has(template, name) {
                continue;
            }
            let any = parts.iter().any(|(f, _)| self.flag(*f, name));
            self.set_flag(form, name, any);
        }
        if class.as_ref() == "CArtPathForm" {
            self.mix_line_points(form, parts)?;
        }
        if self.get(template, "positions").is_some() {
            let mut sum = Vec::new();
            for (f, w) in parts {
                let p = self.floats(self.need(*f, "positions")?);
                sum.resize(p.len().max(sum.len()), 0.0f32);
                sum.iter_mut().zip(p).for_each(|(s, p)| *s += p * w);
            }
            self.put_points(form, &sum);
        }
        Ok(form)
    }

    // --- Adding ----------------------------------------------------------------

    /// Add keys to an object. Forms that are needed lie between the present
    /// ones. Returns the keys that were not there before.
    pub fn add_keys(
        &mut self,
        object: &str,
        parameter: &str,
        keys: &Keys,
    ) -> Result<Vec<f32>, Error> {
        let thing = self.thing(object)?;
        let p = self.parameter_info(parameter)?;
        let mut values = match keys {
            Keys::Two => vec![p.min, p.max],
            Keys::Three => vec![p.min, (p.min + p.max) / 2.0, p.max],
            Keys::At(v) => v.clone(),
        };
        if let Some(v) = values.iter().find(|v| !(p.min..=p.max).contains(v)) {
            let (min, max) = (p.min, p.max);
            return fail(format!("{v} is outside of {parameter}, {min} to {max}"));
        }
        if p.blend {
            // The key at zero is the resting form.
            values.retain(|v| v.abs() > p.snap || matches!(keys, Keys::At(_)));
        } else if p.repeat && self.binding(thing, &p.guid).is_none() {
            // Something that goes around needs both ends.
            values.splice(0..0, [p.min, p.max]);
        }
        let mut added = Vec::new();
        for v in values {
            let new = match p.blend {
                true => self.add_blend_key(thing, &p, v)?,
                false => self.add_grid_key(thing, &p, v)?,
            };
            if new {
                added.push(v);
            }
        }
        Ok(added)
    }

    /// Where an object is not drawn because its keys end before the parameter does:
    /// from its first to its last key, if that is not the whole range.
    pub fn seen_between(&self, object: &str, parameter: &str) -> Result<Option<[f32; 2]>, Error> {
        let thing = self.thing(object)?;
        let p = self.parameter_info(parameter)?;
        let Some(binding) = self.binding(thing, &p.guid).filter(|_| !p.blend) else {
            return Ok(None);
        };
        let keys = self.keys_of(binding);
        let first = keys.iter().copied().fold(f32::INFINITY, f32::min);
        let last = keys.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        let short = first - p.min > p.snap || p.max - last > p.snap;
        Ok(short.then_some([first, last]))
    }

    fn add_grid_key(&mut self, object: Node, p: &Parameter, v: f32) -> Result<bool, Error> {
        let Some(binding) = self.binding(object, &p.guid) else {
            self.add_binding(object, p, v)?;
            return Ok(true);
        };
        let keys = self.keys_of(binding);
        if keys.contains(&v) {
            return Ok(false);
        }
        if let Some(k) = keys.iter().find(|k| (**k - v).abs() <= p.snap) {
            return fail(format!("{v} is too close to the key {k}"));
        }

        // All combinations of the other keys, the first binding slowest.
        let grid = self.grid(object)?;
        let mut combinations = vec![Vec::new()];
        for b in self.items(grid, "keyformBindings") {
            if b != binding {
                let count = self.items(b, "keys").len();
                let with = |c: &Vec<(Node, usize)>| {
                    let c = c.clone();
                    (0..count).map(move |i| [c.clone(), vec![(b, i)]].concat())
                };
                combinations = combinations.iter().flat_map(with).collect();
            }
        }
        let range = p.repeat.then_some(p.max - p.min);
        let around = neighbours(&keys, v, p.snap, range);
        let mut made = Vec::new();
        for at in combinations {
            let mut parts = Vec::new();
            for (i, w) in &around {
                let at = [at.clone(), vec![(binding, *i)]].concat();
                parts.push((self.form_at(object, &at)?, *w));
            }
            made.push((at, self.mix(object, &parts)?));
        }

        let place = keys.iter().position(|k| *k > v).unwrap_or(keys.len());
        let mut cells = self.cells(object)?;
        for (b, i) in cells.iter_mut().flat_map(|c| &mut c.at) {
            if *b == binding && *i >= place {
                *i += 1;
            }
        }
        let mut keys = keys;
        keys.insert(place, v);
        self.set_keys(binding, &keys)?;
        for (mut at, form) in made {
            self.append(object, "keyforms", form)?;
            at.push((binding, place));
            let guid = self.need(form, "guid")?;
            let cell = self.new_cell(at, guid);
            cells.push(cell);
        }
        self.set_cells(object, cells)?;
        Ok(true)
    }

    /// Give an object without keys all of them at once. Each combination gets a
    /// copy of its form, the first parameter running fastest, and `set` puts
    /// into it what belongs there.
    pub(crate) fn set_table(
        &mut self,
        object: Node,
        keys: &[(Node, Vec<f32>)],
        mut set: impl FnMut(&mut Self, Node, usize) -> Result<(), Error>,
    ) -> Result<(), Error> {
        let base = *self
            .items(object, "keyforms")
            .first()
            .ok_or_else(|| Error(format!("{} has no form", self.id(object))))?;
        let grid = self.grid(object)?;
        let mut table = vec![Vec::new()];
        for (parameter, keys) in keys {
            let binding = self.new_binding(grid, *parameter, keys)?;
            // Later parameters run slower.
            table = (0..keys.len())
                .flat_map(|i| {
                    let with = |at: &Vec<(Node, usize)>| [at.clone(), vec![(binding, i)]].concat();
                    table.iter().map(with).collect::<Vec<_>>()
                })
                .collect();
        }
        let (mut forms, mut cells) = (Vec::new(), Vec::new());
        for (i, at) in table.into_iter().enumerate() {
            let form = self.copy(base);
            let guid = self.new_guid("CFormGuid");
            self.o.set_field(form, "guid", guid);
            set(self, form, i)?;
            forms.push(form);
            cells.push(self.new_cell(at, guid));
        }
        self.set_list(object, "keyforms", forms)?;
        self.set_cells(object, cells)
    }

    /// A parameter that an object has no keys for yet.
    fn new_binding(&mut self, grid: Node, parameter: Node, keys: &[f32]) -> Result<Node, Error> {
        let binding = self.o.add(Object::new("KeyformBindingSource"));
        let guid = self.need(parameter, "guid")?;
        self.o.set_field(binding, "_gridSource", grid);
        self.o.set_field(binding, "parameterGuid", guid);
        let list = self.o.add(Object::new("array_list"));
        self.o.set_items(list, Vec::new());
        self.o.set_field(binding, "keys", list);
        self.set_keys(binding, keys)?;
        self.set_constant(binding, "interpolationType", "InterpolationType", "LINEAR");
        self.set_constant(
            binding,
            "extendedInterpolationType",
            "ExtendedInterpolationType",
            "LINEAR",
        );
        self.set_i32(binding, "insertPointCount", 1);
        self.set_f32(binding, "extendedInterpolationScale", 1.0);
        self.set_text(binding, "description", "s", "");
        self.append(grid, "keyformBindings", binding)?;
        Ok(binding)
    }

    /// The first key of a parameter: the present forms belong to it.
    fn add_binding(&mut self, object: Node, p: &Parameter, v: f32) -> Result<(), Error> {
        let grid = self.grid(object)?;
        let mut cells = self.cells(object)?;
        let binding = self.new_binding(grid, p.node, &[v])?;
        cells.iter_mut().for_each(|c| c.at.push((binding, 0)));
        self.set_cells(object, cells)
    }

    // --- Removing --------------------------------------------------------------

    /// Remove one key with its forms. The last key of a parameter only cuts the
    /// connection; its forms stay.
    pub fn remove_key(&mut self, object: &str, parameter: &str, v: f32) -> Result<(), Error> {
        let thing = self.thing(object)?;
        let p = self.parameter_info(parameter)?;
        let none = || Error(format!("{object} has no key at {v} of {parameter}"));
        if p.blend {
            let targets = self.blend_targets(thing);
            let mut own = targets.iter().filter(|t| {
                self.guid(**t, "parameterGuid") == p.guid
                    && self.number::<f32>(**t, "keyValue") == Ok(v)
            });
            let target = *own.next().ok_or_else(none)?;
            return self.remove_blend_target(thing, target);
        }
        let binding = self.binding(thing, &p.guid).ok_or_else(none)?;
        let keys = self.keys_of(binding);
        let at = keys.iter().position(|k| *k == v).ok_or_else(none)?;
        if p.repeat && keys.len() > 1 && (v == p.min || v == p.max) {
            return fail(format!(
                "{parameter} repeats and needs its keys at the ends"
            ));
        }
        self.remove_grid_key(thing, binding, at)
    }

    fn remove_grid_key(&mut self, object: Node, binding: Node, at: usize) -> Result<(), Error> {
        let mut keys = self.keys_of(binding);
        let mut cells = self.cells(object)?;
        if keys.len() == 1 {
            let grid = self.grid(object)?;
            self.retain(grid, "keyformBindings", |_, b| b != binding);
            cells
                .iter_mut()
                .for_each(|c| c.at.retain(|(b, _)| *b != binding));
            return self.set_cells(object, cells);
        }
        keys.remove(at);
        self.set_keys(binding, &keys)?;
        let (gone, mut left): (Vec<Cell>, Vec<Cell>) = cells
            .into_iter()
            .partition(|c| c.at.contains(&(binding, at)));
        for (b, i) in left.iter_mut().flat_map(|c| &mut c.at) {
            if *b == binding && *i > at {
                *i -= 1;
            }
        }
        let uuid = |e: &Self, n: Node| e.o[n].attr("uuid").map(str::to_owned);
        let used: Vec<_> = left.iter().map(|c| uuid(self, c.form)).collect();
        let lost: Vec<_> = gone.iter().map(|c| uuid(self, c.form)).collect();
        self.set_cells(object, left)?;
        self.retain(object, "keyforms", |e, f| {
            let guid = Some(e.guid(f, "guid").to_owned());
            used.contains(&guid) || !lost.contains(&guid)
        });
        Ok(())
    }

    /// Cut an object off a parameter. What it looks like at the value stays.
    pub fn remove_all_keys(
        &mut self,
        object: &str,
        parameter: &str,
        value: Option<f32>,
    ) -> Result<(), Error> {
        let thing = self.thing(object)?;
        let p = self.parameter_info(parameter)?;
        let value = match value {
            Some(v) => v,
            None => self.number(p.node, "defaultValue")?,
        };
        self.cut_off(thing, &p, value)
    }

    fn cut_off(&mut self, object: Node, p: &Parameter, value: f32) -> Result<(), Error> {
        for t in self.blend_targets(object) {
            if self.guid(t, "parameterGuid") == p.guid {
                self.remove_blend_target(object, t)?;
            }
        }
        let Some(binding) = self.binding(object, &p.guid) else {
            return Ok(());
        };
        self.set_constant(
            binding,
            "extendedInterpolationType",
            "ExtendedInterpolationType",
            "LINEAR",
        );
        self.set_i32(binding, "insertPointCount", 1);
        self.set_f32(binding, "extendedInterpolationScale", 1.0);
        let near = |keys: &[f32], v: f32| keys.iter().position(|k| (k - v).abs() <= p.snap);
        let value = value.clamp(p.min, p.max);
        if near(&self.keys_of(binding), value).is_none() {
            self.add_grid_key(object, p, value)?;
        }
        loop {
            let keys = self.keys_of(binding);
            let stays = near(&keys, value).unwrap_or(0);
            let other = (0..keys.len()).find(|i| *i != stays);
            self.remove_grid_key(object, binding, other.unwrap_or(stays))?;
            if other.is_none() {
                return Ok(());
            }
        }
    }

    /// The same for every object, before a parameter goes.
    pub(crate) fn cut_off_all(&mut self, parameter: &str) -> Result<(), Error> {
        let p = self.parameter_info(parameter)?;
        let value = self.number(p.node, "defaultValue")?;
        for object in self.things() {
            let used = self.binding(object, &p.guid).is_some()
                || self
                    .blend_targets(object)
                    .iter()
                    .any(|t| self.guid(*t, "parameterGuid") == p.guid);
            if used {
                self.cut_off(object, &p, value)?;
            }
            self.remove_limits(object, |e, limit| {
                e.guid(limit, "morphTargetParameterGuid") == p.guid
                    || e.guid(limit, "constraintParameterGuid") == p.guid
            });
        }
        Ok(())
    }

    // --- Curves ------------------------------------------------------------------

    /// Connect the keys of a parameter by a curve: `LINEAR`, `ELLIPSE` or
    /// `SNS_CURVE`, with some more keys between two of them. The curve itself
    /// is computed when the project is opened or exported.
    pub fn set_curve(
        &mut self,
        object: &str,
        parameter: &str,
        kind: &str,
        count: i32,
        scale: f32,
    ) -> Result<(), Error> {
        let thing = self.thing(object)?;
        let p = self.parameter_info(parameter)?;
        if p.blend {
            return fail("curves of blend shapes cannot be set yet");
        }
        let binding = self.binding(thing, &p.guid);
        let binding =
            binding.ok_or_else(|| Error(format!("{object} has no keys on {parameter}")))?;
        if kind != "LINEAR" {
            if self.keys_of(binding).len() < 3 {
                return fail("a curve needs at least 3 keys");
            }
            if !(1..=20).contains(&count) || !(0.1..=360.0).contains(&scale) {
                return fail("a curve has 1 to 20 keys between two, and a scale of 0.1 or more");
            }
            let extensions = self.items(thing, "_extensions");
            let known = |e: &&Node| &*self.o[**e].tag == "CExtendedInterpolationExtension";
            if !extensions.iter().any(|e| known(&e)) {
                let owner = self.o[thing].tag.clone();
                let text = format!(
                    r#"<CExtendedInterpolationExtension><ACExtension xs.n="super">
<CExtensionGuid xs.n="guid" uuid="{}" note="(no debug info)" /><{owner} xs.n="_owner" xs.ref="owner" /></ACExtension>
<null xs.n="extendedKeyformGridSource" /><carray_list xs.n="normalExtendedKeyforms" count="0" />
<ExtendedKeyFormMorphTargetSet xs.n="_extendedKeyformMorphTargetSet"><carray_list xs.n="_morphTargets" count="0" />
<hash_map xs.n="extendedInterpolationSettings" count="0" keyType="string" /></ExtendedKeyFormMorphTargetSet>
<carray_list xs.n="morphTargetExtendedKeyforms" count="0" /></CExtendedInterpolationExtension>"#,
                    crate::random_uuid()
                );
                let extension = self.build(&text, &[("owner", thing)])?;
                self.append(thing, "_extensions", extension)?;
            }
        }
        let class = "ExtendedInterpolationType";
        self.set_constant(binding, "extendedInterpolationType", class, kind);
        let (count, scale) = if kind == "LINEAR" {
            (1, 1.0)
        } else {
            (count, scale)
        };
        self.set_i32(binding, "insertPointCount", count);
        self.set_f32(binding, "extendedInterpolationScale", scale);
        Ok(())
    }

    // --- Moving ----------------------------------------------------------------

    /// Give keys other values. The forms go with their keys.
    pub fn change_keys(
        &mut self,
        object: &str,
        parameter: &str,
        changes: &[(f32, f32)],
    ) -> Result<(), Error> {
        let thing = self.thing(object)?;
        let p = self.parameter_info(parameter)?;
        if p.blend {
            return fail("keys of blend shapes cannot be moved; add and remove them");
        }
        let binding = self.binding(thing, &p.guid);
        let binding =
            binding.ok_or_else(|| Error(format!("{object} has no keys on {parameter}")))?;
        let mut keys = self.keys_of(binding);
        for (old, new) in changes {
            let at = self.keys_of(binding).iter().position(|k| k == old);
            let at = at.ok_or_else(|| Error(format!("{object} has no key at {old}")))?;
            if !(p.min..=p.max).contains(new) {
                return fail(format!("{new} is outside of {parameter}"));
            }
            keys[at] = *new;
        }
        let mut order: Vec<usize> = (0..keys.len()).collect();
        order.sort_by(|a, b| keys[*a].total_cmp(&keys[*b]));
        let sorted: Vec<f32> = order.iter().map(|i| keys[*i]).collect();
        if let Some(w) = sorted.windows(2).find(|w| w[1] - w[0] <= p.snap) {
            return fail(format!("the keys {} and {} are too close", w[0], w[1]));
        }
        self.set_keys(binding, &sorted)?;
        self.permute(thing, binding, &order)
    }

    /// The key at place `i` gets the forms of the key `order[i]`.
    fn permute(&mut self, object: Node, binding: Node, order: &[usize]) -> Result<(), Error> {
        let mut cells = self.cells(object)?;
        for (b, i) in cells.iter_mut().flat_map(|c| &mut c.at) {
            if *b == binding {
                *i = order.iter().position(|o| o == i).unwrap_or(*i);
            }
        }
        // The reference leaves the cells in place and hands out the forms.
        let forms = |cells: &[Cell]| {
            let list = cells.iter().map(|c| (c.at.clone(), c.form));
            list.collect::<Vec<_>>()
        };
        let moved = forms(&cells);
        let mut cells = self.cells(object)?;
        for c in &mut cells {
            let same = |at: &Vec<(Node, usize)>| at.iter().all(|a| c.at.contains(a));
            if let Some((_, form)) = moved.iter().find(|(at, _)| same(at)) {
                c.form = *form;
            }
        }
        self.set_cells(object, cells)
    }

    /// Mirror the keys around their middle, so that the object does at one end
    /// what it did at the other.
    pub fn reverse_keys(&mut self, object: &str, parameter: &str) -> Result<(), Error> {
        let thing = self.thing(object)?;
        let p = self.parameter_info(parameter)?;
        let mut any = false;
        for t in self.blend_targets(thing) {
            if self.guid(t, "parameterGuid") == p.guid {
                let v: f32 = self.number(t, "keyValue")?;
                self.set_f32(t, "keyValue", -v);
                any = true;
            }
        }
        if let Some(binding) = self.binding(thing, &p.guid) {
            let keys = self.keys_of(binding);
            if let (Some(low), Some(high)) = (keys.first(), keys.last()) {
                let keys: Vec<f32> = keys.iter().rev().map(|k| low + (high - k)).collect();
                self.set_keys(binding, &keys)?;
                let order: Vec<usize> = (0..keys.len()).rev().collect();
                self.permute(thing, binding, &order)?;
            }
            any = true;
        }
        if !any {
            return fail(format!("{object} has no keys on {parameter}"));
        }
        Ok(())
    }

    /// Let another parameter do what this one did.
    pub fn move_keys(&mut self, object: &str, from: &str, to: &str) -> Result<(), Error> {
        let thing = self.thing(object)?;
        let (a, b) = (self.parameter_info(from)?, self.parameter_info(to)?);
        if a.blend != b.blend {
            return fail(format!("{from} and {to} are of different types"));
        }
        let targets = self.blend_targets(thing);
        let on = |e: &Self, t: &Node, guid: &str| e.guid(*t, "parameterGuid") == guid;
        if self.binding(thing, &b.guid).is_some() || targets.iter().any(|t| on(self, t, &b.guid)) {
            return fail(format!("{object} already has keys on {to}"));
        }
        let new = self.need(b.node, "guid")?;
        let mut moved: Vec<Node> = targets;
        moved.retain(|t| on(self, t, &a.guid));
        moved.extend(self.binding(thing, &a.guid));
        if moved.is_empty() {
            return fail(format!("{object} has no keys on {from}"));
        }
        for n in moved {
            self.o.set_field(n, "parameterGuid", new);
        }
        for limit in self.limits(thing) {
            if self.guid(limit, "morphTargetParameterGuid") == a.guid {
                self.o.set_field(limit, "morphTargetParameterGuid", new);
            }
        }
        Ok(())
    }

    // --- Blend shapes ----------------------------------------------------------

    pub(crate) fn blend_targets(&self, object: Node) -> Vec<Node> {
        let set = self.get(object, "keyformMorphTargetSet");
        set.map(|s| self.items(s, "_morphTargets"))
            .unwrap_or_default()
    }

    /// Let another parameter scale the blend shapes that an object has on a
    /// parameter. `weights` are pairs of a value of `by` and a factor from 0
    /// to 1; none take the limit away.
    pub fn limit_blend_shape(
        &mut self,
        object: &str,
        parameter: &str,
        by: &str,
        weights: &[[f32; 2]],
    ) -> Result<(), Error> {
        let n = self.thing(object)?;
        let (p, q) = (self.parameter(parameter)?, self.parameter(by)?);
        if p == q {
            return fail(format!("{parameter} cannot limit itself"));
        }
        let (blend, limiter) = (self.need(p, "guid")?, self.need(q, "guid")?);
        let guids = [self.uuid(blend).to_owned(), self.uuid(limiter).to_owned()];
        let mut targets = self.blend_targets(n).into_iter();
        if !targets.any(|t| self.guid(t, "parameterGuid") == guids[0]) {
            return fail(format!("{object} has no blend shape on {parameter}"));
        }
        let mut weights = weights.to_vec();
        weights.sort_by(|a, b| a[0].total_cmp(&b[0]));
        if weights
            .iter()
            .any(|[v, w]| !v.is_finite() || !(0.0..=1.0).contains(w))
        {
            return fail("a limit is a list of [value, weight] with weights from 0 to 1");
        }
        if weights.windows(2).any(|w| w[1][0] - w[0][0] <= 0.001) {
            return fail("two weights of a limit are at the same value");
        }
        self.remove_limits(n, |e, l| {
            e.guid(l, "morphTargetParameterGuid") == guids[0]
                && e.guid(l, "constraintParameterGuid") == guids[1]
        });
        let set = self.need(n, "keyformMorphTargetSet")?;
        let set = self.need(set, "blendWeightConstraintSet")?;
        for [value, weight] in weights {
            let l = self.o.add(Object::new("MorphTargetBlendWeightConstraint"));
            self.o.set_field(l, "morphTargetParameterGuid", blend);
            self.o.set_field(l, "constraintParameterGuid", limiter);
            self.set_f32(l, "constraintParameterValue", value);
            self.set_f32(l, "blendWeight", weight);
            self.append(set, "_constraints", l)?;
        }
        Ok(())
    }

    pub(crate) fn limits(&self, object: Node) -> Vec<Node> {
        let set = self.get(object, "keyformMorphTargetSet");
        let set = set.and_then(|s| self.get(s, "blendWeightConstraintSet"));
        set.map(|s| self.items(s, "_constraints"))
            .unwrap_or_default()
    }

    fn remove_limits(&mut self, object: Node, gone: impl Fn(&Self, Node) -> bool) {
        let set = self.get(object, "keyformMorphTargetSet");
        if let Some(set) = set.and_then(|s| self.get(s, "blendWeightConstraintSet")) {
            self.retain(set, "_constraints", |e, l| !gone(e, l));
        }
    }

    fn add_blend_key(&mut self, object: Node, p: &Parameter, v: f32) -> Result<bool, Error> {
        let Some(set) = self.get(object, "keyformMorphTargetSet") else {
            return fail("the project is from a version without blend shapes");
        };
        let mut around = vec![(0.0, self.base_form(object)?)];
        for t in self.blend_targets(object) {
            if self.guid(t, "parameterGuid") == p.guid {
                let form = self.form(object, self.need(t, "keyformGuid")?)?;
                around.push((self.number(t, "keyValue")?, form));
            }
        }
        if around.iter().any(|(k, _)| *k == v) {
            return Ok(false);
        }
        if let Some((k, _)) = around.iter().find(|(k, _)| (k - v).abs() <= p.snap) {
            return fail(format!("{v} is too close to the key {k}"));
        }
        around.sort_by(|a, b| a.0.total_cmp(&b.0));
        let keys: Vec<f32> = around.iter().map(|(k, _)| *k).collect();
        let parts: Vec<(Node, f32)> = neighbours(&keys, v, p.snap, None)
            .into_iter()
            .map(|(i, w)| (around[i].1, w))
            .collect();
        let form = self.mix(object, &parts)?;
        let name = self.text(p.node, "name").unwrap_or_default();
        let name = format!("MorphTarget: {name}");
        self.set_text(form, "name", "s", name.clone());
        self.set_text(form, "notes", "s", name);
        self.append(object, "keyforms", form)?;

        let t = self.o.add(Object::new("KeyFormMorphTarget"));
        let parameter = self.need(p.node, "guid")?;
        self.o.set_field(t, "parameterGuid", parameter);
        self.set_f32(t, "keyValue", v);
        let guid = self.need(form, "guid")?;
        self.o.set_field(t, "keyformGuid", guid);
        self.o.set_field(t, "owner", object);
        let map = self.o.add(Object::new("MorphTargetEditBaseParameterMap"));
        let null = self.o.null();
        self.o.set_field(map, "baseParameterMap", null);
        self.o.set_field(t, "editBaseParameterMap", map);
        self.append(set, "_morphTargets", t)?;
        Ok(true)
    }

    fn remove_blend_target(&mut self, object: Node, target: Node) -> Result<(), Error> {
        let set = self.need(object, "keyformMorphTargetSet")?;
        let form = self.guid(target, "keyformGuid").to_owned();
        let parameter = self.guid(target, "parameterGuid").to_owned();
        self.retain(set, "_morphTargets", |_, t| t != target);
        self.retain(object, "keyforms", |e, f| e.guid(f, "guid") != form);
        let left = self.blend_targets(object);
        if !left
            .iter()
            .any(|t| self.guid(*t, "parameterGuid") == parameter)
        {
            self.remove_limits(object, |e, l| {
                e.guid(l, "morphTargetParameterGuid") == parameter
            });
        }
        Ok(())
    }
}

/// Which keys a value lies between, with their weights. Outside of the keys
/// the nearest one counts alone; a value that goes around in `range` lies
/// between the last and the first key there.
pub(crate) fn neighbours(keys: &[f32], v: f32, snap: f32, range: Option<f32>) -> Vec<(usize, f32)> {
    let mut all: Vec<(f32, usize)> = keys.iter().copied().zip(0..).collect();
    if let Some(range) = range {
        let shifted = |by: f32| keys.iter().map(move |k| k + by).zip(0..);
        all = shifted(-range)
            .chain(shifted(0.0))
            .chain(shifted(range))
            .collect();
    }
    let below = all.iter().rposition(|(k, _)| *k < v + snap);
    let Some(below) = below else {
        return all.first().map(|(_, i)| (*i, 1.0)).into_iter().collect();
    };
    let (a, i) = all[below];
    match all.get(below + 1) {
        Some((b, j)) if a + snap * 1.5 <= v => {
            let t = (v - a) / (b - a);
            vec![(i, 1.0 - t), (*j, t)]
        }
        _ => vec![(i, 1.0)],
    }
}

#[cfg(test)]
mod tests {
    use super::neighbours;

    #[test]
    fn values_lie_between_keys() {
        let keys = [-10.0, 0.0, 10.0];
        assert_eq!(neighbours(&keys, 5.0, 0.001, None), [(1, 0.5), (2, 0.5)]);
        assert_eq!(neighbours(&keys, -20.0, 0.001, None), [(0, 1.0)]);
        assert_eq!(neighbours(&keys, 20.0, 0.001, None), [(2, 1.0)]);
        assert_eq!(neighbours(&keys, 0.001, 0.001, None), [(1, 1.0)]);
        // Around the end of 0 to 360: a quarter of the way from 300 to 420.
        let keys = [60.0, 300.0];
        let around = neighbours(&keys, 330.0, 0.001, Some(360.0));
        assert_eq!(around, [(1, 0.75), (0, 0.25)]);
    }
}
