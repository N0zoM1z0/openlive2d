//! Pendulums: which parameters swing them and which ones they move. Rules and
//! presets: `docs/reverse-engineering/17-glue-paths-physics.md`, part 4.

use l2d_project::model::Motion;
use l2d_xml::{Node, java_f32};
use serde_json::Value;

use crate::templates::escape;
use crate::{Editor, Error, fail, next_free};

/// A parameter that moves a pendulum.
#[derive(Debug, Clone, PartialEq)]
pub struct Input {
    pub parameter: String,
    pub kind: Motion,
    /// In percent of all inputs of the kind.
    pub weight: f32,
    pub reflect: bool,
}

/// A parameter that a pendulum moves, by the angle between two vertices.
#[derive(Debug, Clone, PartialEq)]
pub struct Output {
    pub parameter: String,
    /// 1 is the first vertex that moves. Without it the next one.
    pub vertex: Option<i32>,
    pub kind: Motion,
    pub scale: f32,
    /// In percent.
    pub weight: f32,
    pub reflect: bool,
}

/// One weight of a pendulum.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Vertex {
    /// How easily it is moved, 0 to 1.
    pub mobility: f32,
    /// Higher is slower.
    pub delay: f32,
    /// Higher comes to rest sooner.
    pub acceleration: f32,
    /// Distance to the one above.
    pub length: f32,
}

/// What to change; the rest stays.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Pendulum {
    pub name: Option<String>,
    pub inputs: Option<Vec<Input>>,
    pub outputs: Option<Vec<Output>>,
    /// Without the fixed point at the top.
    pub vertices: Option<Vec<Vertex>>,
    /// Minimum, middle and maximum that inputs are normalized to.
    pub position: Option<[f32; 3]>,
    pub angle: Option<[f32; 3]>,
    /// Place in the list, which is the order of the simulation.
    pub index: Option<usize>,
}

const X: Motion = Motion::X;
const ANGLE: Motion = Motion::Angle;

type Preset<T> = (&'static str, &'static [T]);

pub const INPUT_PRESETS: [Preset<(&str, Motion, f32)>; 3] = [
    (
        "head",
        &[
            ("ParamAngleX", X, 60.0),
            ("ParamAngleZ", ANGLE, 60.0),
            ("ParamBodyAngleX", X, 40.0),
            ("ParamBodyAngleZ", ANGLE, 40.0),
        ],
    ),
    (
        "body",
        &[
            ("ParamBodyAngleX", X, 100.0),
            ("ParamBodyAngleZ", ANGLE, 100.0),
        ],
    ),
    (
        "bust",
        &[("ParamBodyAngleX", X, 70.0), ("ParamBodyAngleZ", X, 30.0)],
    ),
];

const TEN: [f32; 4] = [0.85, 0.85, 1.2, 10.0];
const TWENTY: [f32; 4] = [0.95, 0.85, 1.2, 10.0];

/// Mobility, delay, acceleration and length of each vertex.
pub const PENDULUM_PRESETS: [Preset<[f32; 4]>; 10] = [
    ("short hair", &[[0.95, 0.9, 1.5, 3.0]]),
    ("long hair", &[[0.95, 0.8, 1.5, 15.0]]),
    (
        "double hair",
        &[[0.9, 0.8, 1.5, 10.0], [0.8, 0.8, 1.5, 8.0]],
    ),
    (
        "triple hair",
        &[
            [0.85, 0.9, 1.0, 10.0],
            [0.9, 0.9, 1.0, 10.0],
            [0.9, 0.9, 0.8, 8.0],
        ],
    ),
    ("light clothes", &[[0.9, 0.6, 1.5, 10.0]]),
    ("heavy clothes", &[[0.95, 0.8, 1.5, 10.0]]),
    ("small bust", &[[0.8, 0.9, 1.5, 3.0]]),
    ("big bust", &[[0.9, 0.8, 1.5, 5.0]]),
    ("10 vertices", &[TEN; 10]),
    (
        "20 vertices",
        &[
            TEN, TEN, TEN, TEN, TEN, TEN, TEN, TEN, TEN, TEN, TWENTY, TWENTY, TWENTY, TWENTY,
            TWENTY, TWENTY, TWENTY, TWENTY, TWENTY, TWENTY,
        ],
    ),
];

fn preset<T>(all: &'static [Preset<T>], name: &str) -> Result<&'static [T], Error> {
    let found = all.iter().find(|(n, _)| *n == name);
    found.map(|(_, p)| *p).ok_or_else(|| {
        let names: Vec<&str> = all.iter().map(|(n, _)| *n).collect();
        Error(format!(
            "there is no preset {name:?}; there are {}",
            names.join(", ")
        ))
    })
}

pub fn pendulum_preset(name: &str) -> Result<Vec<Vertex>, Error> {
    let vertex = |[mobility, delay, acceleration, length]: &[f32; 4]| Vertex {
        mobility: *mobility,
        delay: *delay,
        acceleration: *acceleration,
        length: *length,
    };
    Ok(preset(&PENDULUM_PRESETS, name)?
        .iter()
        .map(vertex)
        .collect())
}

fn within(what: &str, v: f32, low: f32, high: f32) -> Result<(), Error> {
    match (low..=high).contains(&v) {
        true => Ok(()),
        false => fail(format!("{what} lies between {low} and {high}, not at {v}")),
    }
}

fn class_of(kind: Motion) -> &'static str {
    match kind {
        Motion::X => "SRC_TO_X",
        Motion::Y => "SRC_TO_Y",
        Motion::Angle => "SRC_TO_G_ANGLE",
    }
}

const RANGES: [(&str, [&str; 3], f32); 2] = [
    (
        "position",
        [
            "normalizedPositionValueMin",
            "normalizedPositionDefaultValue",
            "normalizedPositionValueMax",
        ],
        100.0,
    ),
    (
        "angle",
        [
            "normalizedAngleValueMin",
            "normalizedAngleDefaultValue",
            "normalizedAngleValueMax",
        ],
        180.0,
    ),
];

impl Editor {
    /// The inputs of a preset, without parameters the project does not have.
    /// Both styles of ids are found.
    pub fn input_preset(&self, name: &str) -> Result<Vec<Input>, Error> {
        let mut out = Vec::new();
        for (id, kind, weight) in preset(&INPUT_PRESETS, name)? {
            let old = crate::canvas::in_capitals(id, false);
            let known = [*id, old.as_str()].map(str::to_owned);
            let mut known = known.into_iter().filter(|i| self.parameter(i).is_ok());
            if let Some(parameter) = known.next() {
                out.push(Input {
                    parameter,
                    kind: *kind,
                    weight: *weight,
                    reflect: false,
                });
            }
        }
        if out.is_empty() {
            return fail(format!("the project has no parameter of the preset {name}"));
        }
        Ok(out)
    }

    fn physics_set(&self) -> Result<Node, Error> {
        self.need(self.model, "physicsSettingsSourceSet")
    }

    fn pendulums(&self) -> Vec<Node> {
        self.table("physicsSettingsSourceSet", "_sourceCubismPhysics")
    }

    fn pendulum(&self, name: &str) -> Result<Node, Error> {
        let all = self.pendulums();
        let named = |n: &&Node| self.text(**n, "name") == Some(name);
        match all.iter().filter(named).collect::<Vec<_>>().as_slice() {
            [one] => Ok(**one),
            [] => {
                let names = all.iter().filter_map(|n| self.text(*n, "name"));
                let names: Vec<&str> = names.collect();
                fail(format!(
                    "there is no pendulum {name:?}; there are {names:?}"
                ))
            }
            _ => fail(format!("there are several pendulums {name:?}")),
        }
    }

    fn free_pendulum_id(&self, wanted: &str) -> String {
        let mut used = self.used_ids();
        used.extend(self.pendulums().iter().map(|n| self.id(*n).to_owned()));
        next_free(wanted, &used)
    }

    fn check_pendulum_name(&self, name: &str, own: Option<Node>) -> Result<(), Error> {
        if name.trim().is_empty() {
            return fail("a pendulum needs a name");
        }
        let mut others = self.pendulums().into_iter().filter(|n| Some(*n) != own);
        if others.any(|n| self.text(n, "name") == Some(name)) {
            return fail(format!("there is a pendulum {name:?} already"));
        }
        Ok(())
    }

    /// A pendulum hanging from a fixed point, with nothing to move yet.
    fn empty_pendulum(&mut self, name: &str, id: &str) -> Result<Node, Error> {
        let guid = self.new_guid("CPhysicsSettingsGuid");
        let text = format!(
            r#"<CPhysicsSettingsSource><s xs.n="name">{}</s><CPhysicsSettingsGuid xs.n="guid" xs.ref="guid" />
<CPhysicsSettingId xs.n="id" idstr="{id}" /><carray_list xs.n="inputs" count="0" /><carray_list xs.n="outputs" count="0" />
<carray_list xs.n="vertices" count="0" />
<f xs.n="normalizedPositionValueMax">10.0</f><f xs.n="normalizedPositionValueMin">-10.0</f><f xs.n="normalizedPositionDefaultValue">0.0</f>
<f xs.n="normalizedAngleValueMax">10.0</f><f xs.n="normalizedAngleValueMin">-10.0</f><f xs.n="normalizedAngleDefaultValue">0.0</f>
</CPhysicsSettingsSource>"#,
            escape(name)
        );
        self.build(&text, &[("guid", guid)])
    }

    /// Lists of entries. Their values were checked before.
    fn fill_pendulum(&mut self, n: Node, p: &Pendulum) -> Result<(), Error> {
        const NOWHERE: &str = r#"<GVector2 xs.n="translationScale"><f xs.n="x">0.0</f><f xs.n="y">0.0</f></GVector2>"#;
        if let Some(inputs) = &p.inputs {
            let mut list = Vec::new();
            for i in inputs {
                let parameter = self.need(self.parameter(&i.parameter)?, "guid")?;
                let guid = self.new_guid("CPhysicsDataGuid");
                let text = format!(
                    r#"<CPhysicsInput><CPhysicsDataGuid xs.n="guid" xs.ref="guid" /><CParameterGuid xs.n="source" xs.ref="parameter" />
<f xs.n="angleScale">0.0</f>{NOWHERE}<f xs.n="weight">{}</f><CPhysicsSourceType xs.n="type" v="{}" /><b xs.n="isReverse">{}</b></CPhysicsInput>"#,
                    java_f32(i.weight),
                    class_of(i.kind),
                    i.reflect
                );
                list.push(self.build(&text, &[("guid", guid), ("parameter", parameter)])?);
            }
            self.set_list(n, "inputs", list)?;
        }
        if let Some(vertices) = &p.vertices {
            let top = Vertex {
                mobility: 1.0,
                delay: 1.0,
                acceleration: 1.0,
                length: 0.0,
            };
            // The fixed point stays. Its numbers mean nothing.
            let mut list: Vec<Node> = self.items(n, "vertices").into_iter().take(1).collect();
            let new = [top];
            let new = new.iter().take(1 - list.len()).chain(vertices);
            let mut y = 0.0f32;
            for v in new {
                y += v.length;
                let guid = self.new_guid("CPhysicsDataGuid");
                let [mobility, delay, acceleration, length, y] =
                    [v.mobility, v.delay, v.acceleration, v.length, y].map(java_f32);
                let text = format!(
                    r#"<CPhysicsVertex><CPhysicsDataGuid xs.n="guid" xs.ref="guid" />
<GVector2 xs.n="position"><f xs.n="x">0.0</f><f xs.n="y">{y}</f></GVector2><f xs.n="mobility">{mobility}</f><f xs.n="delay">{delay}</f>
<f xs.n="acceleration">{acceleration}</f><f xs.n="radius">{length}</f></CPhysicsVertex>"#
                );
                list.push(self.build(&text, &[("guid", guid)])?);
            }
            self.set_list(n, "vertices", list)?;
        }
        let vertices = self.items(n, "vertices").len() as i32;
        if let Some(outputs) = &p.outputs {
            let mut list = Vec::new();
            let mut last = 0;
            for o in outputs {
                let parameter = self.need(self.parameter(&o.parameter)?, "guid")?;
                let guid = self.new_guid("CPhysicsDataGuid");
                let vertex = o.vertex.unwrap_or((last + 1).min(vertices - 1));
                last = last.max(vertex);
                let [x, y, angle] = match o.kind {
                    Motion::X => [o.scale, 0.0, 0.0],
                    Motion::Y => [0.0, o.scale, 0.0],
                    Motion::Angle => [0.0, 0.0, o.scale],
                }
                .map(java_f32);
                let text = format!(
                    r#"<CPhysicsOutput><CPhysicsDataGuid xs.n="guid" xs.ref="guid" /><CParameterGuid xs.n="destination" xs.ref="parameter" />
<i xs.n="vertexIndex">{vertex}</i><GVector2 xs.n="translationScale"><f xs.n="x">{x}</f><f xs.n="y">{y}</f></GVector2>
<f xs.n="angleScale">{angle}</f><f xs.n="weight">{}</f><CPhysicsSourceType xs.n="type" v="{}" /><b xs.n="isReverse">{}</b></CPhysicsOutput>"#,
                    java_f32(o.weight),
                    class_of(o.kind),
                    o.reflect
                );
                list.push(self.build(&text, &[("guid", guid), ("parameter", parameter)])?);
            }
            self.set_list(n, "outputs", list)?;
        }
        for ((_, names, _), range) in RANGES.iter().zip([p.position, p.angle]) {
            for (name, v) in names.iter().zip(range.into_iter().flatten()) {
                self.set_f32(n, name, v);
            }
        }
        if let Some(name) = &p.name {
            self.set_text(n, "name", "s", name);
        }
        for o in self.items(n, "outputs") {
            let vertex: i32 = self.number(o, "vertexIndex")?;
            if !(1..vertices).contains(&vertex) {
                let name = self.text(n, "name").unwrap_or_default();
                return fail(format!(
                    "an output of {name:?} is about the vertex {vertex}; there are 1 to {}",
                    vertices - 1
                ));
            }
        }
        if let Some(index) = p.index {
            let set = self.physics_set()?;
            let mut all = self.pendulums();
            all.retain(|x| *x != n);
            all.insert(index.min(all.len()), n);
            self.set_list(set, "_sourceCubismPhysics", all)?;
        }
        Ok(())
    }

    /// The limits of the reference's input fields.
    fn check_pendulum(p: &Pendulum) -> Result<(), Error> {
        for i in p.inputs.iter().flatten() {
            within("the weight of an input", i.weight, 0.0, 100.0)?;
        }
        for o in p.outputs.iter().flatten() {
            within("the weight of an output", o.weight, 0.0, 100.0)?;
            within("the scale of an output", o.scale, 0.0, 999.999)?;
        }
        for v in p.vertices.iter().flatten() {
            within("mobility", v.mobility, 0.01, 1.0)?;
            within("delay", v.delay, 0.01, 10.0)?;
            within("acceleration", v.acceleration, 0.01, 10.0)?;
            within("length", v.length, 0.1, 100.0)?;
        }
        for ((what, _, most), range) in RANGES.iter().zip([p.position, p.angle]) {
            let Some([low, middle, high]) = range else {
                continue;
            };
            within(what, low, -most, *most)?;
            within(what, high, -most, *most)?;
            if !(low <= middle && middle <= high) {
                return fail(format!("{what}: minimum, middle and maximum have to go up"));
            }
        }
        Ok(())
    }

    /// A pendulum as it is, without parameters that are gone.
    pub fn read_pendulum(&self, name: &str) -> Result<Pendulum, Error> {
        let n = self.pendulum(name)?;
        let parameter = |n: Node, field: &str| {
            let p = self.parameter_by_guid(self.guid(n, field));
            p.map(|p| self.id(p).to_owned())
        };
        let kind = |n: Node| match self.constant(n, "type") {
            "SRC_TO_X" => Motion::X,
            "SRC_TO_Y" => Motion::Y,
            _ => Motion::Angle,
        };
        let mut inputs = Vec::new();
        for i in self.items(n, "inputs") {
            if let Some(parameter) = parameter(i, "source") {
                inputs.push(Input {
                    parameter,
                    kind: kind(i),
                    weight: self.number(i, "weight")?,
                    reflect: self.flag(i, "isReverse"),
                });
            }
        }
        let mut outputs = Vec::new();
        for o in self.items(n, "outputs") {
            if let Some(parameter) = parameter(o, "destination") {
                let kind = kind(o);
                let shift = self.need(o, "translationScale")?;
                outputs.push(Output {
                    parameter,
                    vertex: Some(self.number(o, "vertexIndex")?),
                    kind,
                    scale: match kind {
                        Motion::X => self.number(shift, "x")?,
                        Motion::Y => self.number(shift, "y")?,
                        Motion::Angle => self.number(o, "angleScale")?,
                    },
                    weight: self.number(o, "weight")?,
                    reflect: self.flag(o, "isReverse"),
                });
            }
        }
        let mut vertices = Vec::new();
        for v in self.items(n, "vertices").into_iter().skip(1) {
            vertices.push(Vertex {
                mobility: self.number(v, "mobility")?,
                delay: self.number(v, "delay")?,
                acceleration: self.number(v, "acceleration")?,
                length: self.number(v, "radius")?,
            });
        }
        let mut ranges = [[0.0; 3]; 2];
        for ((_, names, _), range) in RANGES.iter().zip(&mut ranges) {
            for (name, v) in names.iter().zip(range) {
                *v = self.number(n, name)?;
            }
        }
        Ok(Pendulum {
            name: Some(name.to_owned()),
            inputs: Some(inputs),
            outputs: Some(outputs),
            vertices: Some(vertices),
            position: Some(ranges[0]),
            angle: Some(ranges[1]),
            index: self.pendulums().iter().position(|x| *x == n),
        })
    }

    pub fn pendulum_names(&self) -> Vec<String> {
        let names = self.pendulums().into_iter();
        names
            .map(|n| self.text(n, "name").unwrap_or_default().to_owned())
            .collect()
    }

    /// A new pendulum at the end of the list; it returns the id.
    pub fn create_pendulum(&mut self, name: &str, p: &Pendulum) -> Result<String, Error> {
        self.check_pendulum_name(name, None)?;
        Self::check_pendulum(p)?;
        let id = format!("PhysicsSetting{}", self.pendulums().len() + 1);
        let id = self.free_pendulum_id(&id);
        let n = self.empty_pendulum(name, &id)?;
        let set = self.physics_set()?;
        self.append(set, "_sourceCubismPhysics", n)?;
        let fresh = Pendulum {
            vertices: p.vertices.clone().or(Some(Vec::new())),
            ..p.clone()
        };
        self.fill_pendulum(n, &fresh)?;
        Ok(id)
    }

    pub fn change_pendulum(&mut self, name: &str, p: &Pendulum) -> Result<(), Error> {
        let n = self.pendulum(name)?;
        if let Some(new) = &p.name {
            self.check_pendulum_name(new, Some(n))?;
        }
        Self::check_pendulum(p)?;
        self.fill_pendulum(n, p)
    }

    pub fn delete_pendulums(&mut self, names: &[String]) -> Result<(), Error> {
        let gone: Vec<Node> = names
            .iter()
            .map(|n| self.pendulum(n))
            .collect::<Result<_, _>>()?;
        let set = self.physics_set()?;
        self.retain(set, "_sourceCubismPhysics", |_, n| !gone.contains(&n));
        let selected = self.guid(set, "selectedCubismPhysics").to_owned();
        if gone.iter().any(|n| self.guid(*n, "guid") == selected) {
            let null = self.o.null();
            self.o.set_field(set, "selectedCubismPhysics", null);
        }
        Ok(())
    }

    /// Steps per second of the simulation; nothing for as many as there are
    /// pictures.
    pub fn set_physics_rate(&mut self, fps: Option<i32>) -> Result<(), Error> {
        let set = self.physics_set()?;
        match fps {
            Some(fps) => {
                within("the rate of the physics", fps as f32, 10.0, 120.0)?;
                self.set_i32(set, "settingFPS", fps);
            }
            None => {
                let null = self.o.null();
                self.o.set_field(set, "settingFPS", null);
            }
        }
        Ok(())
    }

    /// Replace all pendulums by those of a physics3.json file. Returns what
    /// was left out.
    pub fn import_physics(&mut self, file: &Value) -> Result<Vec<String>, Error> {
        if file["Version"].as_i64() != Some(3) {
            return fail("this is no physics3.json of version 3");
        }
        let bad = |what: &str| Error(format!("the file has no {what}"));
        let number = |v: &Value, what: &str| -> Result<f32, Error> {
            let v = v.as_f64().map(|v| v as f32).filter(|v| v.is_finite());
            v.ok_or_else(|| bad(what))
        };
        let kind = |v: &Value| match v["Type"].as_str() {
            Some("X") => Some(Motion::X),
            Some("Y") => Some(Motion::Y),
            Some("Angle") => Some(Motion::Angle),
            _ => None,
        };
        let list = |v: &Value| v.as_array().cloned().unwrap_or_default();
        let mut notes = Vec::new();
        let set = self.physics_set()?;
        self.set_list(set, "_sourceCubismPhysics", Vec::new())?;
        let null = self.o.null();
        self.o.set_field(set, "selectedCubismPhysics", null);
        let names = list(&file["Meta"]["PhysicsDictionary"]);
        for (i, s) in list(&file["PhysicsSettings"]).iter().enumerate() {
            let named = names.iter().find(|n| n["Id"] == s["Id"]);
            let name = named.and_then(|n| n["Name"].as_str());
            let name = name.or(s["Id"].as_str()).filter(|n| !n.trim().is_empty());
            let mut name = name.map_or_else(|| format!("Physics {}", i + 1), str::to_owned);
            let first = name.clone();
            let mut n = 2;
            while self.check_pendulum_name(&name, None).is_err() {
                name = format!("{first}({n})");
                n += 1;
            }
            let mut p = Pendulum::default();
            let mut inputs = Vec::new();
            for v in list(&s["Input"]) {
                let id = v["Source"]["Id"].as_str().unwrap_or_default();
                match (kind(&v), self.parameter(id)) {
                    (Some(kind), Ok(_)) => inputs.push(Input {
                        parameter: id.to_owned(),
                        kind,
                        weight: number(&v["Weight"], "Weight")?,
                        reflect: v["Reflect"].as_bool().unwrap_or(false),
                    }),
                    _ => notes.push(format!("{name}: the input {id:?} is not possible here")),
                }
            }
            let vertices = list(&s["Vertices"]);
            if vertices.is_empty() {
                return Err(bad("Vertices"));
            }
            let mut moving = Vec::new();
            for v in &vertices[1..] {
                moving.push(Vertex {
                    mobility: number(&v["Mobility"], "Mobility")?,
                    delay: number(&v["Delay"], "Delay")?,
                    acceleration: number(&v["Acceleration"], "Acceleration")?,
                    length: number(&v["Radius"], "Radius")?,
                });
            }
            let mut outputs = Vec::new();
            for v in list(&s["Output"]) {
                let id = v["Destination"]["Id"].as_str().unwrap_or_default();
                let vertex = v["VertexIndex"].as_i64().unwrap_or(0) as i32;
                let exists = (1..vertices.len() as i32).contains(&vertex);
                match (kind(&v), self.parameter(id)) {
                    (Some(kind), Ok(_)) if exists => {
                        if kind != Motion::Angle {
                            notes.push(format!(
                                "{name}: the output {id:?} is about a position; the reference \
                                 makes it an angle when it opens the project"
                            ));
                        }
                        outputs.push(Output {
                            parameter: id.to_owned(),
                            vertex: Some(vertex),
                            kind,
                            scale: number(&v["Scale"], "Scale")?,
                            weight: number(&v["Weight"], "Weight")?,
                            reflect: v["Reflect"].as_bool().unwrap_or(false),
                        });
                    }
                    _ => notes.push(format!("{name}: the output {id:?} is not possible here")),
                }
            }
            let range = |of: &str| -> Result<Option<[f32; 3]>, Error> {
                let v = &s["Normalization"][of];
                Ok(Some([
                    number(&v["Minimum"], "Normalization")?,
                    number(&v["Default"], "Normalization")?,
                    number(&v["Maximum"], "Normalization")?,
                ]))
            };
            p.position = range("Position")?;
            p.angle = range("Angle")?;
            p.inputs = Some(inputs);
            p.outputs = Some(outputs);
            p.vertices = Some(moving);
            let id = self.free_pendulum_id(&format!("PhysicsSetting{}", i + 1));
            let n = self.empty_pendulum(&name, &id)?;
            self.append(set, "_sourceCubismPhysics", n)?;
            self.fill_pendulum(n, &p)?;
            for (field, key) in [
                ("mobility", "Mobility"),
                ("delay", "Delay"),
                ("acceleration", "Acceleration"),
                ("radius", "Radius"),
            ] {
                let top = self.items(n, "vertices")[0];
                self.set_f32(top, field, number(&vertices[0][key], key)?);
            }
        }
        let fps = file["Meta"]["Fps"].as_f64().map(|v| v as i32);
        match fps {
            Some(fps) => self.set_i32(set, "settingFPS", fps),
            None => self.set_physics_rate(None)?,
        }
        let forces = &file["Meta"]["EffectiveForces"];
        let still = |v: &Value| v.as_f64().unwrap_or(0.0) == 0.0;
        let usual = still(&forces["Wind"]["X"])
            && still(&forces["Wind"]["Y"])
            && still(&forces["Gravity"]["X"])
            && forces["Gravity"]["Y"].as_f64().unwrap_or(-1.0) == -1.0;
        if !usual {
            notes.push("projects have no place for wind or another gravity".into());
        }
        Ok(notes)
    }
}
