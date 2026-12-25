//! physics3.json: pendulums that follow parameters and move others.

use crate::json::{list, need, need_text, number, parse};
use crate::math::{Vec2, angle_between, cos, mix, sin, turn};
use crate::{Error, State};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Axis {
    X,
    Y,
    Angle,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Input {
    pub parameter: String,
    pub axis: Axis,
    /// Percent.
    pub weight: f32,
    pub reflect: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Output {
    pub parameter: String,
    /// The point that moves the parameter; the first point never does.
    pub vertex: usize,
    pub axis: Axis,
    pub scale: f32,
    /// Percent.
    pub weight: f32,
    pub reflect: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Range {
    pub minimum: f32,
    pub default: f32,
    pub maximum: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Vertex {
    pub mobility: f32,
    pub delay: f32,
    pub acceleration: f32,
    pub radius: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Setting {
    pub id: String,
    pub inputs: Vec<Input>,
    pub outputs: Vec<Output>,
    pub vertices: Vec<Vertex>,
    pub position: Range,
    pub angle: Range,
}

/// A physics3.json file.
#[derive(Debug, Clone, PartialEq)]
pub struct PhysicsFile {
    /// Steps per second; without it every frame is one step.
    pub fps: Option<f32>,
    pub settings: Vec<Setting>,
}

fn axis(v: &serde_json::Value, what: &str) -> Result<Axis, Error> {
    match v["Type"].as_str() {
        Some("X") => Ok(Axis::X),
        Some("Y") => Ok(Axis::Y),
        Some("Angle") => Ok(Axis::Angle),
        _ => Err(Error(format!("{what}: unknown type"))),
    }
}

impl PhysicsFile {
    /// Ids of all parameters that it moves.
    pub fn outputs(&self) -> Vec<String> {
        let mut all: Vec<String> = Vec::new();
        for o in self.settings.iter().flat_map(|s| &s.outputs) {
            if !all.contains(&o.parameter) {
                all.push(o.parameter.clone());
            }
        }
        all
    }

    pub fn read(data: &[u8]) -> Result<PhysicsFile, Error> {
        let v = parse(data, "physics")?;
        let settings = list(&v["PhysicsSettings"]).iter().map(|s| {
            let id = need_text(s, "Id", "physics setting")?;
            let range = |key: &str| {
                let r = &s["Normalization"][key];
                Ok::<_, Error>(Range {
                    minimum: need(r, "Minimum", &id)?,
                    default: need(r, "Default", &id)?,
                    maximum: need(r, "Maximum", &id)?,
                })
            };
            let input = |i: &serde_json::Value| {
                Ok(Input {
                    parameter: need_text(&i["Source"], "Id", &id)?,
                    axis: axis(i, &id)?,
                    weight: need(i, "Weight", &id)?,
                    reflect: i["Reflect"].as_bool().unwrap_or(false),
                })
            };
            let output = |o: &serde_json::Value| {
                Ok(Output {
                    parameter: need_text(&o["Destination"], "Id", &id)?,
                    vertex: need(o, "VertexIndex", &id)? as usize,
                    axis: axis(o, &id)?,
                    scale: need(o, "Scale", &id)?,
                    weight: need(o, "Weight", &id)?,
                    reflect: o["Reflect"].as_bool().unwrap_or(false),
                })
            };
            let vertex = |p: &serde_json::Value| {
                Ok(Vertex {
                    mobility: need(p, "Mobility", &id)?,
                    delay: need(p, "Delay", &id)?,
                    acceleration: need(p, "Acceleration", &id)?,
                    radius: need(p, "Radius", &id)?,
                })
            };
            Ok(Setting {
                inputs: list(&s["Input"])
                    .iter()
                    .map(input)
                    .collect::<Result<_, Error>>()?,
                outputs: list(&s["Output"])
                    .iter()
                    .map(output)
                    .collect::<Result<_, Error>>()?,
                vertices: list(&s["Vertices"])
                    .iter()
                    .map(vertex)
                    .collect::<Result<_, Error>>()?,
                position: range("Position")?,
                angle: range("Angle")?,
                id,
            })
        });
        Ok(PhysicsFile {
            fps: number(&v["Meta"]["Fps"]).filter(|&f| f > 0.0),
            settings: settings.collect::<Result<_, Error>>()?,
        })
    }
}

#[derive(Debug, Clone, Copy)]
struct Point {
    position: Vec2,
    velocity: Vec2,
    gravity: Vec2,
}

#[derive(Debug, Clone)]
struct Pendulum {
    setting: Setting,
    /// Places of the parameters; none when the model does not have one.
    inputs: Vec<Option<usize>>,
    outputs: Vec<Option<usize>>,
    points: Vec<Point>,
    now: Vec<f32>,
    /// Largest results since somebody asked.
    reach: Vec<f32>,
    before: Vec<f32>,
}

/// Moves the pendulums of a model.
#[derive(Debug, Clone)]
pub struct Physics {
    fps: Option<f32>,
    pendulums: Vec<Pendulum>,
    /// Time not yet used up by whole steps.
    rest: f32,
    /// Parameters as the last step saw them.
    seen: Vec<f32>,
    stepped: bool,
}

const AIR_RESISTANCE: f32 = 5.0;
/// Longer pauses are skipped.
const LONGEST: f32 = 5.0;

/// A parameter value on the scale the setting uses.
fn normalize(value: f32, [min, max, _]: [f32; 3], to: &Range, reflect: bool) -> f32 {
    let (lo, hi) = (min.min(max), min.max(max));
    let value = value.min(hi).max(lo);
    let (to_lo, to_hi) = (to.minimum.min(to.maximum), to.minimum.max(to.maximum));
    let middle = lo + (hi - lo).abs() / 2.0;
    let from_middle = value - middle;
    let part = |to: f32, end: f32| {
        if end == 0.0 {
            0.0
        } else {
            from_middle * (to / end)
        }
    };
    let v = if from_middle > 0.0 {
        part(to_hi - to.default, hi - middle) + to.default
    } else if from_middle < 0.0 {
        part(to_lo - to.default, lo - middle) + to.default
    } else {
        to.default
    };
    if reflect { v } else { -v }
}

/// Bring a result to a parameter.
fn put(old: f32, result: f32, [min, max, _]: [f32; 3], o: &Output) -> f32 {
    // The reference scales only angles; it takes 0 for the other two.
    let v = match o.axis {
        Axis::Angle => result * o.scale,
        _ => 0.0,
    };
    let v = if v < min {
        min
    } else if v > max {
        max
    } else {
        v
    };
    let weight = o.weight / 100.0;
    if weight >= 1.0 {
        v
    } else {
        mix(old, v, weight)
    }
}

impl Pendulum {
    fn new(setting: &Setting, state: &State) -> Self {
        let mut y = 0.0;
        let point = |v: &Vertex| {
            y += v.radius;
            Point {
                position: [0.0, y],
                velocity: [0.0; 2],
                gravity: [0.0, 1.0],
            }
        };
        let mut points: Vec<Point> = setting.vertices.iter().map(point).collect();
        // The radius of the first point has no meaning.
        let first = setting.vertices.first().map_or(0.0, |v| v.radius);
        points.iter_mut().for_each(|p| p.position[1] -= first);
        let place = |id: &String| state.known_parameter(id);
        Pendulum {
            inputs: setting.inputs.iter().map(|i| place(&i.parameter)).collect(),
            outputs: setting
                .outputs
                .iter()
                .map(|o| place(&o.parameter))
                .collect(),
            points,
            now: vec![0.0; setting.outputs.len()],
            reach: vec![0.0; setting.outputs.len()],
            before: vec![0.0; setting.outputs.len()],
            setting: setting.clone(),
        }
    }

    fn step(&mut self, state: &State, values: &mut [f32], dt: f32) {
        let s = &self.setting;
        let (mut shift, mut angle): (Vec2, f32) = ([0.0; 2], 0.0);
        for (i, place) in s.inputs.iter().zip(&self.inputs) {
            let Some(place) = *place else { continue };
            let weight = i.weight / 100.0;
            let to = if i.axis == Axis::Angle {
                &s.angle
            } else {
                &s.position
            };
            let v = normalize(values[place], state.range(place), to, i.reflect) * weight;
            match i.axis {
                Axis::X => shift[0] += v,
                Axis::Y => shift[1] += v,
                Axis::Angle => angle += v,
            }
        }
        let shift = turn(shift, radians(-angle));
        self.swing(shift, angle, dt);
        for (n, (o, place)) in self.setting.outputs.iter().zip(&self.outputs).enumerate() {
            if o.vertex < 1 || o.vertex >= self.points.len() {
                continue;
            }
            let at = |i: usize| self.points[i].position;
            let away = |a: Vec2, b: Vec2| [a[0] - b[0], a[1] - b[1]];
            let string = away(at(o.vertex), at(o.vertex - 1));
            let result = match o.axis {
                Axis::X => string[0],
                Axis::Y => string[1],
                Axis::Angle => {
                    let rest = if o.vertex >= 2 {
                        away(at(o.vertex - 1), at(o.vertex - 2))
                    } else {
                        [0.0, 1.0]
                    };
                    angle_between(rest, string)
                }
            };
            self.now[n] = if o.reflect { -result } else { result };
            self.reach[n] = self.reach[n].max(result.abs());
            if let Some(p) = *place {
                values[p] = put(values[p], self.now[n], state.range(p), o);
            }
        }
    }

    fn swing(&mut self, shift: Vec2, angle: f32, dt: f32) {
        let Some(first) = self.points.first_mut() else {
            return;
        };
        first.position = shift;
        let threshold = 0.001 * self.setting.position.maximum;
        let gravity = unit([sin(radians(angle)), cos(radians(angle))]);
        for i in 1..self.points.len() {
            let anchor = self.points[i - 1].position;
            let v = &self.setting.vertices[i];
            let p = &mut self.points[i];
            let old = p.position;
            let force = gravity.map(|g| g * v.acceleration);
            let delay = v.delay * dt * 30.0;
            let string = [old[0] - anchor[0], old[1] - anchor[1]];
            let string = turn(string, angle_between(p.gravity, gravity) / AIR_RESISTANCE);
            let to: [f32; 2] = std::array::from_fn(|k| {
                let hanging = anchor[k] + string[k];
                hanging + p.velocity[k] * delay + force[k] * delay * delay
            });
            let direction = unit([to[0] - anchor[0], to[1] - anchor[1]]);
            p.position = std::array::from_fn(|k| anchor[k] + direction[k] * v.radius);
            if p.position[0].abs() < threshold {
                p.position[0] = 0.0;
            }
            if delay != 0.0 {
                p.velocity = std::array::from_fn(|k| (p.position[k] - old[k]) / delay * v.mobility);
            }
            p.gravity = gravity;
        }
    }
}

fn radians(degrees: f32) -> f32 {
    degrees / 180.0 * std::f32::consts::PI
}

/// Length 1; a vector without length stays, the reference would divide by 0.
fn unit(v: Vec2) -> Vec2 {
    let length = f64::from(v[0] * v[0] + v[1] * v[1]).sqrt() as f32;
    if length == 0.0 {
        return v;
    }
    [v[0] / length, v[1] / length]
}

impl Physics {
    pub fn new(file: &PhysicsFile, state: &State) -> Self {
        let pendulums = file.settings.iter().map(|s| Pendulum::new(s, state));
        Physics {
            fps: file.fps,
            pendulums: pendulums.collect(),
            rest: 0.0,
            seen: Vec::new(),
            stepped: false,
        }
    }

    /// How far each output went at most since the last call, without its scale:
    /// a list for every setting.
    pub fn take_reach(&mut self) -> Vec<Vec<f32>> {
        let all = self.pendulums.iter_mut();
        all.map(|p| {
            let none = vec![0.0; p.reach.len()];
            std::mem::replace(&mut p.reach, none)
        })
        .collect()
    }

    pub fn advance(&mut self, state: &mut State, dt: f32) {
        if dt.is_nan() || dt <= 0.0 {
            return;
        }
        self.rest += dt;
        if self.rest > LONGEST {
            self.rest = 0.0;
        }
        let count = state.parameter_count();
        if self.seen.is_empty() {
            self.seen = state.parameters[..count].to_vec();
        }
        let step = self.fps.map_or(dt, |f| 1.0 / f);
        while self.rest >= step {
            // Between two frames the inputs move evenly.
            let part = step / self.rest;
            for (seen, &now) in self.seen.iter_mut().zip(&state.parameters) {
                *seen = mix(*seen, now, part);
            }
            // Later pendulums see what earlier ones did in this step.
            let mut values = self.seen.clone();
            for p in &mut self.pendulums {
                p.before.copy_from_slice(&p.now);
                p.step(state, &mut values, step);
            }
            self.stepped = true;
            self.rest -= step;
        }
        if !self.stepped {
            return;
        }
        // Show the time between the last two steps.
        let part = self.rest / step;
        for p in &self.pendulums {
            for (n, (o, place)) in p.setting.outputs.iter().zip(&p.outputs).enumerate() {
                if let Some(i) = *place {
                    let result = mix(p.before[n], p.now[n], part);
                    state.parameters[i] = put(state.parameters[i], result, state.range(i), o);
                }
            }
        }
    }
}
