//! `motion3.json` from the scenes of an animation project.

use serde_json::{Map, Number, Value, json};

use crate::animation::{Attribute, Curve, ModelTrack, Scene, Track, TrackKind};
use crate::{Error, Guid};

/// Which curves go into the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Keep {
    All,
    /// With keys of different values.
    Moving,
    /// With keys.
    Keyed,
    /// Not hidden from the timeline.
    Visible,
    /// Not frozen.
    Thawed,
    None,
}

impl Keep {
    pub const NAMES: [(&'static str, Keep); 6] = [
        ("all", Keep::All),
        ("moving", Keep::Moving),
        ("keyed", Keep::Keyed),
        ("visible", Keep::Visible),
        ("thawed", Keep::Thawed),
        ("none", Keep::None),
    ];
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Settings {
    pub parameters: Keep,
    pub parts: Keep,
    /// Opacity, eye blinking and lip sync of the whole model.
    pub opacity: Keep,
    pub eye_blink: Keep,
    pub lip_sync: Keep,
    /// Only the part of the timeline that is worked on.
    pub workspace: bool,
    pub events: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            parameters: Keep::Keyed,
            parts: Keep::Keyed,
            opacity: Keep::Keyed,
            eye_blink: Keep::Keyed,
            lip_sync: Keep::Keyed,
            workspace: true,
            events: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Motion {
    pub value: Value,
    pub curves: usize,
    /// What a person should know.
    pub notes: Vec<String>,
}

/// The names that attributes of a model track carry before the id.
const PARAMETER: &str = "live2dParam_";
const PART: &str = "live2DPartsOpacity_";

pub fn motion3(scene: &Scene, track: &Track, s: &Settings) -> Result<Motion, Error> {
    let TrackKind::Model(model) = &track.kind else {
        return Err(Error::Export(format!("track {} is no model", track.name)));
    };
    let [start, end] = if s.workspace {
        scene.workspace
    } else {
        [0, scene.duration]
    };
    if start >= end {
        return Err(Error::Export(format!("scene {} is empty", scene.name)));
    }
    let mut w = Writer {
        start,
        end,
        fps: scene.fps,
        digits: 3,
        segments: 0,
        points: 0,
        outside: 0,
    };
    let ModelTrack {
        parameters,
        parts,
        eye_blink,
        lip_sync,
        controllers,
        forms,
    } = &**model;
    let keep = |keep: Keep, a: &&Attribute| match keep {
        Keep::All => true,
        Keep::Moving => !a.keys.is_empty() && a.extent[0] != a.extent[1],
        Keep::Keyed => !a.keys.is_empty(),
        Keep::Visible => !a.shy,
        Keep::Thawed => !(a.frozen && scene.frozen),
        Keep::None => false,
    };

    // The number of decimals of the head is that of the last curve, so the
    // order of these steps matters. The order in the file is another one.
    let mut own = Vec::new();
    for a in parameters.iter().filter(|a| keep(s.parameters, a)) {
        if a.id.contains('@') {
            return Err(Error::Export(format!(
                "parameter {} has a name that motions cannot hold",
                a.name
            )));
        }
        own.push(w.curve(a, "Parameter", a.id.trim_start_matches(PARAMETER), 3));
    }
    for a in parts.iter().filter(|a| keep(s.parts, a)) {
        own.push(w.curve(a, "PartOpacity", a.id.trim_start_matches(PART), 2));
    }
    let mut curves = Vec::new();
    for (list, how, id, digits) in [
        (track.opacity(), s.opacity, "Opacity", 2),
        (
            eye_blink.as_ref().map(|e| &e.main),
            s.eye_blink,
            "EyeBlink",
            3,
        ),
        (lip_sync.as_ref().map(|e| &e.main), s.lip_sync, "LipSync", 3),
    ] {
        for a in list.into_iter().filter(|a| keep(how, a)) {
            curves.push(w.curve(a, "Model", id, digits));
        }
    }
    curves.append(&mut own);

    let events: Vec<_> = track.events.iter().filter(|_| s.events).collect();
    let mut meta = Map::new();
    meta.insert("Duration".into(), w.time(f64::from(end - start)));
    meta.insert("Fps".into(), scene.fps.into());
    for (name, fade) in [
        ("FadeInTime", scene.fade_in),
        ("FadeOutTime", scene.fade_out),
    ] {
        if let Some(ms) = fade {
            meta.insert(name.into(), seconds(ms));
        }
    }
    meta.insert("Loop".into(), true.into());
    meta.insert("AreBeziersRestricted".into(), scene.restricted.into());
    meta.insert("CurveCount".into(), curves.len().into());
    meta.insert("TotalSegmentCount".into(), w.segments.into());
    meta.insert("TotalPointCount".into(), w.points.into());
    meta.insert("UserDataCount".into(), events.len().into());
    let size: usize = events.iter().map(|(_, text)| text.len()).sum();
    meta.insert("TotalUserDataSize".into(), size.into());

    let mut value = json!({ "Version": 3, "Meta": meta });
    if !events.is_empty() {
        value["UserData"] = events
            .iter()
            .map(|(frame, text)| json!({ "Time": w.time(f64::from(**frame - start)), "Value": text }))
            .collect();
    }
    let count = curves.len();
    value["Curves"] = curves.into();
    let mut notes = Vec::new();
    let mut turns = scene.turns.iter().filter(|t| t.track == track.guid);
    let has = |g: &Guid| controllers.get(g).is_some_and(|c| c.target.is_some());
    if turns.any(|t| t.enabled && t.controllers.iter().any(has)) {
        notes.push("controllers are not in motions; bake_controllers makes keys of them".into());
    }
    if forms.active && forms.all.iter().any(|f| !f.keys.is_empty()) {
        notes.push("forms are not in motions, only in pictures and videos of the scene".into());
    }
    if w.outside > 0 {
        notes.push(format!(
            "{} curves have keys outside of the exported time; they are cut",
            w.outside
        ));
    }
    Ok(Motion {
        value,
        curves: count,
        notes,
    })
}

fn seconds(ms: i32) -> Value {
    (f64::from(ms) / 1000.0).into()
}

/// A number with at most `digits` decimals.
pub fn number(v: f64, digits: usize) -> Value {
    let rounded = format!("{v:.digits$}");
    let short = match rounded.contains('.') {
        true => rounded.trim_end_matches('0').trim_end_matches('.'),
        false => &rounded,
    };
    if let Ok(whole) = short.parse::<i64>() {
        return whole.into();
    }
    let v = short.parse().ok().and_then(Number::from_f64);
    v.map_or(Value::Null, Value::Number)
}

struct Writer {
    start: i32,
    end: i32,
    fps: f64,
    digits: usize,
    segments: usize,
    points: usize,
    /// Curves with keys outside of the range.
    outside: usize,
}

impl Writer {
    fn value(&self, v: f64) -> Value {
        number(v, self.digits)
    }

    /// Frames after the start as seconds.
    fn time(&self, frames: f64) -> Value {
        number(frames / self.fps, self.digits)
    }

    fn at(&self, frame: i32) -> Value {
        self.time(f64::from(frame - self.start))
    }

    fn at_handle(&self, frame: f32) -> Value {
        self.time(f64::from(frame - self.start as f32))
    }

    fn curve(&mut self, a: &Attribute, target: &str, id: &str, digits: usize) -> Value {
        self.digits = digits;
        let outside = |k: i32| k > self.end || k < self.start;
        self.outside += usize::from(a.keys.iter().any(|k| outside(k.frame)));
        let mut out = Map::new();
        out.insert("Target".into(), target.into());
        out.insert("Id".into(), id.into());
        if let Some(ms) = a.fade_in {
            out.insert("FadeInTime".into(), seconds(ms));
        }
        if let Some(ms) = a.fade_out {
            out.insert("FadeOutTime".into(), seconds(ms));
        }
        out.insert("Segments".into(), self.line(a).into());
        out.into()
    }

    fn line(&mut self, a: &Attribute) -> Vec<Value> {
        let mut line = Vec::new();
        match a.keys.as_slice() {
            [] => self.constant(a.base, &mut line),
            [only] => self.constant(only.value, &mut line),
            [.., last] if last.frame <= self.start => self.constant(last.value, &mut line),
            [first, ..] if first.frame >= self.end => self.constant(first.value, &mut line),
            _ => self.moving(a, &mut line),
        }
        line
    }

    fn constant(&mut self, v: f64, line: &mut Vec<Value>) {
        self.point(0.into(), v, line);
        self.segment(0, self.at(self.end), v, line);
    }

    fn point(&mut self, time: Value, v: f64, line: &mut Vec<Value>) {
        self.points += 1;
        line.extend([time, self.value(v)]);
    }

    /// A straight line (0), a step (2) or an inverse step (3).
    fn segment(&mut self, kind: i32, time: Value, v: f64, line: &mut Vec<Value>) {
        self.segments += 1;
        line.push(kind.into());
        self.point(time, v, line);
    }

    fn moving(&mut self, a: &Attribute, line: &mut Vec<Value>) {
        let (start, end) = (self.start, self.end);
        let last = a.keys.len() - 1;
        for (i, pair) in a.keys.windows(2).enumerate() {
            let [from, to] = pair else { unreachable!() };
            if to.frame <= start {
                continue;
            }
            // Beziers are cut where the time ends, other curves are not cut
            // at the start: they begin with the value of the key before it.
            let cubic = matches!(from.curve, Curve::Bezier | Curve::Smooth);
            let cut = from.frame < start || to.frame > end;
            let to_frame = to.frame.min(end);
            let part = (cubic && cut).then(|| {
                cut_cubic(
                    [
                        [from.frame as f32, from.value as f32],
                        [from.after.frame, from.after.value as f32],
                        [to.before.frame, to.before.value as f32],
                        [to.frame as f32, to.value as f32],
                    ],
                    from.frame.max(start) as f32,
                    to_frame as f32,
                )
            });

            if line.is_empty() {
                let first = match &part {
                    Some(p) if from.frame < start => f64::from(p[0][1]),
                    _ => from.value,
                };
                self.point(0.into(), first, line);
                if from.frame > start {
                    self.segment(0, self.at(from.frame), from.value, line);
                }
            }
            if cubic {
                self.segments += 1;
                line.push(1.into());
                if let Some([_, c1, c2, p]) = part {
                    for c in [c1, c2] {
                        self.point(self.at_handle(c[0]), f64::from(c[1]), line);
                    }
                    self.point(self.at(to_frame), f64::from(p[1]), line);
                } else {
                    for c in [from.after, to.before] {
                        self.point(self.at_handle(c.frame), c.value, line);
                    }
                    self.point(self.at(to_frame), to.value, line);
                }
            } else {
                let kind = match from.curve {
                    Curve::Step => 2,
                    Curve::InverseStep => 3,
                    _ => 0,
                };
                let v = match from.curve {
                    // Past the end a step has not happened yet.
                    Curve::Step if to.frame > end && from.frame >= start => from.value,
                    Curve::InverseStep if to.frame > end => to.value,
                    _ => a.value(f64::from(to_frame)),
                };
                self.segment(kind, self.at(to_frame), v, line);
            }
            if to.frame >= end {
                break;
            }
            if i + 1 == last {
                self.segment(0, self.at(end), to.value, line);
            }
        }
    }
}

/// The part of a cubic curve between two times, in single precision like the
/// reference does it.
fn cut_cubic(p: [[f32; 2]; 4], from: f32, to: f32) -> [[f32; 2]; 4] {
    let x = [p[0][0], p[1][0], p[2][0], p[3][0]];
    let (a, b) = (solve(x, from), solve(x, to));
    let (na, nb) = (1.0 - a, 1.0 - b);
    let mut out = [[0.0; 2]; 4];
    for k in 0..2 {
        let [p0, p1, p2, p3] = [p[0][k], p[1][k], p[2][k], p[3][k]];
        let on = |t: f32, n: f32| {
            n * n * n * p0 + 3.0 * t * n * n * p1 + 3.0 * t * t * n * p2 + t * t * t * p3
        };
        // Twice at `t`, once at the other end.
        let handle = |t: f32, n: f32, u: f32, m: f32| {
            n * n * (m * p0 + u * p1) + 2.0 * n * t * (m * p1 + u * p2) + t * t * (m * p2 + u * p3)
        };
        out[0][k] = on(a, na);
        out[1][k] = handle(a, na, b, nb);
        out[2][k] = handle(b, nb, a, na);
        out[3][k] = on(b, nb);
    }
    out
}

/// Where a cubic curve reaches `x`.
fn solve(mut p: [f32; 4], x: f32) -> f32 {
    const PRECISION: f32 = 1e-6;
    let (mut low, mut high) = (0.0f32, 1.0f32);
    for _ in 0..20 {
        if x < p[0] + PRECISION {
            return low;
        }
        if p[3] - PRECISION < x {
            return high;
        }
        let middle = (p[1] + p[2]) * 0.5;
        let left = (p[0] + p[1]) * 0.5;
        let right = (p[3] + p[2]) * 0.5;
        let (inner_left, inner_right) = ((left + middle) * 0.5, (right + middle) * 0.5);
        let at = (inner_left + inner_right) * 0.5;
        let half = (low + high) * 0.5;
        if x < at {
            high = half;
            if at - PRECISION < x {
                return high;
            }
            p = [p[0], left, inner_left, at];
        } else {
            low = half;
            if x < at + PRECISION {
                return low;
            }
            p = [at, inner_right, right, p[3]];
        }
    }
    (low + high) * 0.5
}
