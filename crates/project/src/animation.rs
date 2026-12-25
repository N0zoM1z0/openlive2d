//! Typed view of animation projects (`.can3`).

use std::collections::BTreeMap;

use l2d_play::State;
use l2d_xml::{Document, Element};

use crate::controllers::{self, Controllers, Turn};
use crate::forms::{self, Forms};
use crate::read::{Reader, missing};
use crate::{Error, Guid};

/// How a curve runs from one key to the next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Curve {
    Linear,
    /// Keeps the value of the key on the left.
    Step,
    /// Takes the value of the key on the right at once.
    InverseStep,
    /// With handles set by a person.
    Bezier,
    /// With handles that the editor sets.
    Smooth,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Handle {
    /// In frames.
    pub frame: f32,
    pub value: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Key {
    pub frame: i32,
    pub value: f64,
    pub before: Handle,
    pub after: Handle,
    /// Of the way to the next key.
    pub curve: Curve,
}

impl Key {
    /// With handles that lie on the key.
    pub fn flat(frame: i32, value: f64, curve: Curve) -> Self {
        let handle = Handle {
            frame: frame as f32,
            value,
        };
        Key {
            frame,
            value,
            before: handle,
            after: handle,
            curve,
        }
    }
}

/// Something with a value that changes over time.
#[derive(Debug, Clone, PartialEq)]
pub struct Attribute {
    pub id: String,
    pub name: String,
    /// Hidden from the timeline.
    pub shy: bool,
    pub frozen: bool,
    /// The value without any key.
    pub base: f64,
    pub keys: Vec<Key>,
    /// Smallest and largest value of the keys, as the editor noted them.
    pub extent: [f64; 2],
    /// What values can be; without limits for repeating ones.
    pub range: [f64; 2],
    /// Own fade times in milliseconds; negative ones count as not set.
    pub fade_in: Option<i32>,
    pub fade_out: Option<i32>,
}

/// How close to a frame a cubic curve is searched.
const PRECISION: f64 = 0.01;

/// Curves of a model carry one of these before the id that the model has.
const PREFIXES: [&str; 4] = [
    "live2dParam_",
    "live2dParam:",
    "live2DPartsOpacity_",
    "live2DPartsOpacity:",
];

/// The id of a parameter or part without what the curve puts before it.
pub fn short_id(id: &str) -> &str {
    let mut rest = PREFIXES.iter().filter_map(|p| id.strip_prefix(p));
    rest.next().unwrap_or(id)
}

impl Curve {
    pub fn name(self) -> &'static str {
        match self {
            Curve::Linear => "linear",
            Curve::Step => "step",
            Curve::InverseStep => "inverse_step",
            Curve::Bezier => "bezier",
            Curve::Smooth => "smooth",
        }
    }
}

impl Attribute {
    pub fn value(&self, frame: f64) -> f64 {
        value_near(&self.keys, self.base, frame, PRECISION)
    }
}

/// The value of a curve, more exact than the reference needs it for playing.
pub fn value_at(keys: &[Key], base: f64, frame: f64) -> f64 {
    value_near(keys, base, frame, 1e-7)
}

fn value_near(keys: &[Key], base: f64, frame: f64, precision: f64) -> f64 {
    let (Some(first), Some(last)) = (keys.first(), keys.last()) else {
        return base;
    };
    if frame <= f64::from(first.frame) {
        return first.value;
    }
    let i = keys.partition_point(|k| f64::from(k.frame) <= frame);
    if i == keys.len() {
        return last.value;
    }
    let (a, b) = (&keys[i - 1], &keys[i]);
    let (start, end) = (f64::from(a.frame), f64::from(b.frame));
    match a.curve {
        Curve::Linear => a.value + (b.value - a.value) * ((frame - start) / (end - start)),
        Curve::Step => a.value,
        Curve::InverseStep if frame > start => b.value,
        Curve::InverseStep => a.value,
        Curve::Bezier | Curve::Smooth => {
            let x = [
                start,
                f64::from(a.after.frame),
                f64::from(b.before.frame),
                end,
            ];
            let t = solve(x, frame, precision);
            let u = 1.0 - t;
            u * u * u * a.value
                + 3.0 * (u * u) * t * a.after.value
                + 3.0 * u * (t * t) * b.before.value
                + t * t * t * b.value
        }
    }
}

/// Where a cubic curve reaches `x`, by halving it. The reference stops after
/// 20 times, when it is not close enough before.
fn solve(mut p: [f64; 4], x: f64, precision: f64) -> f64 {
    let (mut low, mut high) = (0.0, 1.0);
    let most = if precision < PRECISION { 60 } else { 20 };
    for _ in 0..most {
        if x < p[0] + precision {
            return low;
        }
        if p[3] - precision < x {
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
            if at - precision < x {
                return high;
            }
            p = [p[0], left, inner_left, at];
        } else {
            low = half;
            if x < at + precision {
                return low;
            }
            p = [at, inner_right, right, p[3]];
        }
    }
    (low + high) * 0.5
}

/// Something that moves parameters on top of their own curves.
#[derive(Debug, Clone, PartialEq)]
pub struct Effect {
    pub active: bool,
    /// How far blinking opens the eyes, or the loudness of the voice.
    pub main: Attribute,
    /// How much of the effect counts, in percent.
    pub level: Option<Attribute>,
    /// For the voice: `(loudness - base) * scale`.
    pub scale: f64,
    pub base: f64,
    /// Ids of the attributes that it moves.
    pub parameters: Vec<String>,
    pub invert: bool,
    /// From the value of the parameter, not from an end of its range.
    pub relative: bool,
}

/// A model in a scene.
#[derive(Debug, Clone, PartialEq)]
pub struct ModelTrack {
    pub parameters: Vec<Attribute>,
    pub parts: Vec<Attribute>,
    pub eye_blink: Option<Effect>,
    pub lip_sync: Option<Effect>,
    pub controllers: Controllers,
    pub forms: Forms,
}

impl ModelTrack {
    /// What the curves say, without controllers.
    pub fn pose(&self, state: &mut State, frame: f64) {
        for a in &self.parameters {
            if let Some(i) = state.known_parameter(short_id(&a.id)) {
                state.parameters[i] = self.parameter(a, frame) as f32;
            }
        }
        for a in &self.parts {
            let i = state.part(short_id(&a.id));
            state.parts[i] = a.value(frame) as f32;
        }
    }

    /// The value of a parameter with everything that moves it.
    pub fn parameter(&self, a: &Attribute, frame: f64) -> f64 {
        let own = a.value(frame);
        let [low, high] = a.range;
        let wide = high - low;
        let mix = |e: &Effect, to: f64| {
            let level = e.level.as_ref().map_or(1.0, |l| l.value(frame) * 0.01);
            (own + (to - own) * level).clamp(low, high)
        };
        let moves = |e: &&Effect| e.active && e.parameters.contains(&a.id);
        if let Some(e) = self.eye_blink.as_ref().filter(moves) {
            let closed = (1.0 - e.main.value(frame)) * wide;
            return mix(
                e,
                match (e.relative, e.invert) {
                    (true, false) => own - closed,
                    (true, true) => own + closed,
                    (false, false) => high - closed,
                    (false, true) => low + closed,
                },
            );
        }
        if let Some(e) = self.lip_sync.as_ref().filter(moves) {
            let open = ((e.main.value(frame) - e.base) * e.scale).clamp(0.0, 1.0);
            return mix(
                e,
                match (e.relative, e.invert) {
                    (true, false) => own + open * wide,
                    (true, true) => own - open * wide,
                    (false, false) => low + open * wide,
                    (false, true) => low + (1.0 - open) * wide,
                },
            );
        }
        own
    }
}

/// A point that moves on a smooth line through its keys.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PointCurve {
    pub base: [f64; 2],
    pub keys: Vec<(i32, [f64; 2])>,
}

impl PointCurve {
    pub fn value(&self, frame: f64) -> [f64; 2] {
        let keys = &self.keys;
        let (Some(first), Some(last)) = (keys.first(), keys.last()) else {
            return self.base;
        };
        if frame <= f64::from(first.0) {
            return first.1;
        }
        let i = keys.partition_point(|k| f64::from(k.0) <= frame);
        if i == keys.len() {
            return last.1;
        }
        let (a, b) = (keys[i - 1], keys[i]);
        let way = f64::from(b.0 - a.0);
        let t = (frame - f64::from(a.0)) / way;
        if keys.len() == 2 {
            return [0, 1].map(|k| a.1[k] + (b.1[k] - a.1[k]) * t);
        }
        let m = self.tangents();
        let u = 1.0 - t;
        [0, 1].map(|k| {
            let c = a.1[k] + m[i - 1][k] * way / 3.0;
            let d = b.1[k] - m[i][k] * way / 3.0;
            u * u * u * a.1[k] + 3.0 * u * u * t * c + 3.0 * u * t * t * d + t * t * t * b.1[k]
        })
    }

    /// Velocities at the keys, 3 or more of them. Rules:
    /// `docs/reverse-engineering/19-animation-editing.md`, 2.1.
    fn tangents(&self) -> Vec<[f64; 2]> {
        type V = [f64; 2];
        let p: Vec<V> = self.keys.iter().map(|k| k.1).collect();
        let n = p.len();
        let way = |i: usize| f64::from(self.keys[i + 1].0 - self.keys[i].0);
        let sub = |a: V, b: V| [a[0] - b[0], a[1] - b[1]];
        let length = |v: V| v[0].hypot(v[1]);
        let unit = |v: V| match length(v) {
            l if l > 0.0 => v.map(|x| x / l),
            _ => v,
        };
        // Half of three times the velocity between two keys, less the one at
        // the other end.
        let half = |i: usize, other: V| {
            let d = sub(p[i + 1], p[i]);
            [0, 1].map(|k| (3.0 * d[k] / way(i) - other[k]) / 2.0)
        };
        let mut m: Vec<V> = vec![[0.0; 2]; n];
        for i in 1..n - 1 {
            m[i] = unit(sub(unit(sub(p[i + 1], p[i])), unit(sub(p[i - 1], p[i]))));
        }
        m[0] = half(0, m[1]);
        m[n - 1] = half(n - 2, m[n - 2]);
        for _ in 0..3 {
            let old = m.clone();
            m[0] = half(0, old[1]);
            m[n - 1] = half(n - 2, old[n - 2]);
            for i in 1..n - 1 {
                let (a, b) = (half(i - 1, old[i - 1]), half(i, old[i + 1]));
                let (d0, d1) = (way(i - 1), way(i));
                m[i] = [0, 1].map(|k| (a[k] * d0 + b[k] * d1) / (d0 + d1));
                // Slower where a short way meets a long one.
                let s0 = length(sub(p[i], p[i - 1])).powi(2) / d0;
                let s1 = length(sub(p[i + 1], p[i])).powi(2) / d1;
                if s0 + s1 != 0.0 {
                    let by = 4.0 * s0 * s1 / (s0 + s1).powi(2);
                    m[i] = m[i].map(|v| v * by);
                }
            }
        }
        m
    }
}

/// Where something is drawn in its group.
#[derive(Debug, Clone, PartialEq)]
pub struct Placement {
    pub at: PointCurve,
    /// The point of the own picture that goes there.
    pub anchor: PointCurve,
    /// Percent.
    pub scale: [Attribute; 2],
    /// Degrees, clockwise.
    pub rotate: Attribute,
    pub shear: Attribute,
    pub opacity: Attribute,
    /// Frames that are held, by key.
    pub steps: Vec<(i32, i32)>,
}

impl Placement {
    /// The frame that is shown at a frame: motion can be made jerky.
    pub fn frame(&self, frame: f64) -> f64 {
        let i = self.steps.partition_point(|s| f64::from(s.0) <= frame);
        let Some((key, step)) = i.checked_sub(1).map(|i| self.steps[i]) else {
            return frame;
        };
        let (key, step) = (f64::from(key), f64::from(step));
        if step <= 0.0 {
            return key;
        }
        key + ((frame - key) / step).floor() * step
    }

    /// From the own picture to the group: `x' = a x + c y + e`,
    /// `y' = b x + d y + f`.
    pub fn matrix(&self, frame: f64) -> [f64; 6] {
        let f = self.frame(frame);
        let (at, anchor) = (self.at.value(f), self.anchor.value(f));
        let [sx, sy] = [0, 1].map(|i| self.scale[i].value(f) / 100.0);
        let (sin, cos) = self.rotate.value(f).to_radians().sin_cos();
        let shear = self.shear.value(f);
        let (a, b) = (cos * sx, sin * sx);
        let (c, d) = ((cos * shear - sin) * sy, (sin * shear + cos) * sy);
        [
            a,
            b,
            c,
            d,
            at[0] - a * anchor[0] - c * anchor[1],
            at[1] - b * anchor[0] - d * anchor[1],
        ]
    }
}

/// Another scene as a track. It counts in frames: with another rate it is
/// faster or slower than alone.
#[derive(Debug, Clone, PartialEq)]
pub struct Inner {
    pub scene: Guid,
    /// Only the part of its timeline that is worked on.
    pub work_area: bool,
    /// The frame where it begins.
    pub start: i32,
    pub repeat: bool,
    /// Which of its frames is shown when, instead of one after the other.
    pub remap: Option<Attribute>,
}

impl Inner {
    /// The frame of the inner scene at a frame of `track`, if there is one.
    pub fn frame(&self, scene: &Scene, track: &Track, frame: f64) -> Option<f64> {
        let [first, last] = match self.work_area {
            true => scene.workspace.map(f64::from),
            false => [0.0, f64::from(scene.duration)],
        };
        let mut at = frame;
        if self.repeat {
            let mut keys = self.remap.iter().flat_map(|r| &r.keys).map(|k| k.frame);
            let begin = keys.clone().next().unwrap_or(track.start);
            let end = match (&self.remap, keys.next_back()) {
                (Some(_), Some(k)) => k,
                (Some(_), None) => track.start + track.duration - 1,
                (None, _) => self.start + (last - first) as i32,
            };
            let long = f64::from((end - begin + 1).max(1));
            at = (at - f64::from(begin)) % long + f64::from(begin);
        }
        let shown = match &self.remap {
            Some(r) => r.value(at) - f64::from(scene.numbered_from),
            None => at - f64::from(self.start) + if self.work_area { first } else { 0.0 },
        };
        (first..=last).contains(&shown).then_some(shown)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum TrackKind {
    Model(Box<ModelTrack>),
    /// With the guids of its tracks; the first one is on top.
    Group(Vec<Guid>),
    Image,
    /// Pictures in a folder, one after the other.
    Pictures {
        /// Which one is shown; 0 is the first.
        number: Attribute,
        /// Only for people who draw by it; not part of the result.
        guide: bool,
    },
    Scene(Box<Inner>),
    Sound {
        /// The frame where the sound begins, which can be cut off.
        start: i32,
        /// In decibels.
        volume: f64,
    },
    /// Another class, by its name.
    Other(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Track {
    pub guid: Guid,
    pub name: String,
    pub parent: Option<Guid>,
    pub visible: bool,
    pub solo: bool,
    pub mute: bool,
    pub locked: bool,
    pub start: i32,
    pub duration: i32,
    /// The file that it shows, one of [`Animation::files`].
    pub file: Option<Guid>,
    pub placement: Option<Placement>,
    /// Texts at frames, for the program that plays the motion.
    pub events: BTreeMap<i32, String>,
    pub kind: TrackKind,
}

impl Track {
    pub fn opacity(&self) -> Option<&Attribute> {
        self.placement.as_ref().map(|p| &p.opacity)
    }

    /// The pose of a model in this track, without controllers.
    pub fn pose(&self, model: &l2d_eval::Model, frame: f64) -> l2d_eval::Pose {
        let mut state = State::new(model.moc());
        if let TrackKind::Model(m) = &self.kind {
            let held = self.placement.as_ref().map_or(frame, |p| p.frame(frame));
            m.pose(&mut state, held);
        }
        state.pose()
    }

    /// Whether the track has something to show at a frame.
    pub fn covers(&self, frame: f64) -> bool {
        let start = f64::from(self.start);
        (start..start + f64::from(self.duration)).contains(&frame)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Scene {
    pub guid: Guid,
    pub name: String,
    pub tag: String,
    pub width: i32,
    pub height: i32,
    /// In frames.
    pub duration: i32,
    pub fps: f64,
    /// The part of the timeline that is worked on.
    pub workspace: [i32; 2],
    /// What people see as the number of the first frame.
    pub numbered_from: i32,
    /// In milliseconds.
    pub fade_in: Option<i32>,
    pub fade_out: Option<i32>,
    /// Handles stay between their keys, so players can compute curves faster.
    pub restricted: bool,
    /// Marked for motion export.
    pub export: bool,
    pub frozen: bool,
    pub loops: bool,
    /// Keys are repeated before and behind the scene.
    pub loop_keys: bool,
    /// Notes at frames.
    pub markers: BTreeMap<i32, String>,
    /// Controllers in the order in which they are computed.
    pub turns: Vec<Turn>,
    /// All tracks, with the group that holds them first.
    pub tracks: Vec<Track>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Animation {
    pub name: String,
    /// Where the project was saved, a path of any system.
    pub path: String,
    pub scenes: Vec<Scene>,
    /// Paths of the files that tracks show.
    pub files: Vec<(Guid, String)>,
}

impl Animation {
    pub fn read<'a>(doc: &'a Document) -> Result<Self, Error> {
        let r = Reader { graph: doc.graph() };
        let source = doc
            .main()
            .and_then(|e| r.graph.resolve(e))
            .filter(|e| &*e.tag == "CAnimation")
            .ok_or(Error::NotAnAnimation)?;
        let manager = r.object(source, "resourceManager");
        let entries = manager.map(|m| r.list(m, "_resourceRefList").collect::<Vec<_>>());
        let entries = entries.unwrap_or_default().into_iter();
        let file = |e: &'a Element| {
            let f = r.object(e, "resourceRef")?;
            Some((r.guid(f, "guid")?, r.string(f, "srcFile")))
        };
        Ok(Animation {
            name: r.string(source, "name"),
            path: r.string(source, "file"),
            files: entries.filter_map(file).collect(),
            scenes: r
                .list(source, "_scenes")
                .map(|e| scene(&r, e))
                .collect::<Result<_, Error>>()?,
        })
    }
}

/// Negative times mean that none is set.
fn time(v: Option<i32>) -> Option<i32> {
    v.filter(|v| *v >= 0)
}

fn scene<'a>(r: &Reader<'a>, e: &'a Element) -> Result<Scene, Error> {
    let movie = r.need(e, "movieInfo")?;
    let canvas = r.need(e, "canvas")?;
    let duration = r.number(movie, "duration")?;
    let tracks = r
        .object(e, "trackSourceSet")
        .map(|s| r.list(s, "_sources").collect::<Vec<_>>())
        .unwrap_or_default();
    Ok(Scene {
        guid: r.guid(e, "guid").ok_or_else(|| missing(e, "guid"))?,
        name: r.string(e, "sceneName"),
        tag: r.string(e, "tag"),
        width: r.number(canvas, "pixelWidth")?,
        height: r.number(canvas, "pixelHeight")?,
        duration,
        fps: r.number(movie, "fps")?,
        workspace: [
            r.value(movie, "workspaceStart")?.unwrap_or(0),
            r.value(movie, "workspaceEnd")?.unwrap_or(duration),
        ],
        numbered_from: r.value(movie, "startFrame")?.unwrap_or(0),
        fade_in: time(r.value(movie, "fadeInMSec")?),
        fade_out: time(r.value(movie, "fadeOutMSec")?),
        restricted: r.flag(movie, "isBezierRestricted"),
        export: r.text(e, "exportMotionFile") != Some("false"),
        frozen: r.flag(e, "isFreezeMode"),
        loops: r.flag(movie, "isLoopMotion"),
        loop_keys: r.text(e, "loopMotionEditAssist") == Some("true"),
        markers: texts(r, e, "marker")?,
        turns: controllers::turns(r, e),
        tracks: tracks
            .into_iter()
            .map(|t| track(r, t))
            .collect::<Result<_, Error>>()?,
    })
}

fn track<'a>(r: &Reader<'a>, e: &'a Element) -> Result<Track, Error> {
    let effect = |name: &str| {
        r.object(e, name)
            .map(|e| r.list(e, "attrList").collect::<Vec<_>>())
            .unwrap_or_default()
    };
    // Points, integers and the like are other classes.
    let all = |name| -> Result<Vec<Attribute>, Error> {
        let list = effect(name);
        list.into_iter()
            .filter(|a| &*a.tag == "CMvAttrF")
            .map(|a| attribute(r, a))
            .collect()
    };
    let moving = |name, names: [&str; 2], invert: &str, relative: &str| {
        let Some(e) = r.object(e, name) else {
            return Ok(None);
        };
        let mut all = all(name)?;
        let mut take = |id: &str| {
            let i = all.iter().position(|a| a.id == id);
            i.map(|i| all.remove(i))
        };
        let Some(main) = take(names[0]) else {
            return Ok(None);
        };
        let ids = r.list(e, "effectParameterAttrIds");
        Ok::<_, Error>(Some(Effect {
            active: r.flag(e, "isActive"),
            main,
            level: take(names[1]),
            scale: take("lipSyncScale").map_or(1.0, |a| a.base),
            base: take("lipSyncBase").map_or(0.0, |a| a.base),
            parameters: ids
                .filter_map(|i| i.attr("idstr").map(str::to_owned))
                .collect(),
            invert: r.flag(e, invert),
            relative: r.flag(e, relative),
        }))
    };
    let kind = match &*e.tag {
        "CMvTrack_Live2DModel_Source" | "CMvTrack_Moc3_Source" => {
            TrackKind::Model(Box::new(ModelTrack {
                parameters: all("keyParamEffect")?,
                parts: all("partsVisibleEffect")?,
                eye_blink: moving(
                    "eyeBlinkEffect",
                    ["eyeOpen", "effectLevel"],
                    "invert",
                    "relative",
                )?,
                lip_sync: moving(
                    "lipSyncEffect",
                    ["soundLevel", "lipSyncLevel"],
                    "isInvert",
                    "isRelative",
                )?,
                controllers: controllers::controllers(r, e, all("paramCtrlGroupEffect")?)?,
                forms: forms::forms(r, e)?,
            }))
        }
        "CMvTrack_Group_Source" => TrackKind::Group(r.guids(e, "_childTrackGuids")),
        "CMvTrack_Image_Source" => TrackKind::Image,
        "CMvTrack_GuideImage_Source" => TrackKind::Pictures {
            number: all("guideImageEffect")?
                .pop()
                .ok_or_else(|| missing(e, "guideImageEffect"))?,
            guide: r.flag(e, "isGuide"),
        },
        "CMvTrack_Scene_Source" => TrackKind::Scene(Box::new(Inner {
            scene: r
                .guid(e, "resourceGuid")
                .ok_or_else(|| missing(e, "resourceGuid"))?,
            work_area: r.flag(e, "isWorkAreaReferenced"),
            start: r.value(e, "startFrame")?.unwrap_or(0),
            repeat: r.flag(e, "isRepeat"),
            remap: all("sceneTrackEffect")?.pop(),
        })),
        "CMvTrack_JavaSoundTrack_Source" => TrackKind::Sound {
            start: r.value(e, "startFrame")?.unwrap_or(0),
            volume: all("soundEffect")?.first().map_or(0.0, |a| a.base),
        },
        other => TrackKind::Other(other.to_owned()),
    };
    Ok(Track {
        guid: r.guid(e, "guid").ok_or_else(|| missing(e, "guid"))?,
        name: r.string(e, "name"),
        parent: r.guid(e, "parentGuid"),
        visible: r.flag(e, "visible"),
        solo: r.flag(e, "soloSwitch"),
        mute: r.flag(e, "mute"),
        locked: r.text(e, "editable") == Some("false"),
        start: r.value(e, "start")?.unwrap_or(0),
        duration: r.value(e, "duration")?.unwrap_or(0),
        file: r.guid(e, "_resourceGuid"),
        placement: placement(r, effect("visualEffect"))?,
        events: texts(r, e, "userData")?,
        kind,
    })
}

fn placement<'a>(r: &Reader<'a>, list: Vec<&'a Element>) -> Result<Option<Placement>, Error> {
    let find = |id: &str| {
        let mut all = list.iter().copied();
        all.find(|a| r.id(a, "id").as_deref() == Some(id))
    };
    let curve = |id| find(id).map(|a| attribute(r, a)).transpose();
    let point = |id| -> Result<PointCurve, Error> {
        let Some(data) = find(id).and_then(|a| r.object(a, "valueDataXY")) else {
            return Ok(PointCurve::default());
        };
        let xy = |e: &'a Element| Ok::<_, Error>([r.number(e, "x")?, r.number(e, "y")?]);
        let keys = r.list(data, "points");
        Ok(PointCurve {
            base: r
                .object(data, "basePt")
                .map(xy)
                .transpose()?
                .unwrap_or_default(),
            keys: keys
                .map(|k| Ok((r.number(k, "pos")?, xy(k)?)))
                .collect::<Result<_, Error>>()?,
        })
    };
    let all = [
        curve("scalex")?,
        curve("scaley")?,
        curve("rotate")?,
        curve("shear")?,
        curve("opacity")?,
    ];
    let [Some(x), Some(y), Some(rotate), Some(shear), Some(opacity)] = all else {
        return Ok(None);
    };
    let steps = find("frameStep").and_then(|a| r.object(a, "valueData"));
    let steps = steps.map(|s| r.list(s, "points").collect::<Vec<_>>());
    let step = |k: &'a Element| {
        Ok((
            r.number(k, "pos")?,
            r.number::<f64>(k, "doubleValue")? as i32,
        ))
    };
    Ok(Some(Placement {
        at: point("xy")?,
        anchor: point("anchor")?,
        scale: [x, y],
        rotate,
        shear,
        opacity,
        steps: steps
            .unwrap_or_default()
            .into_iter()
            .map(step)
            .collect::<Result<_, Error>>()?,
    }))
}

fn texts<'a>(r: &Reader<'a>, e: &'a Element, name: &str) -> Result<BTreeMap<i32, String>, Error> {
    r.list(e, name)
        .map(|entry| Ok((r.number(entry, "key")?, r.string(entry, "value"))))
        .collect()
}

pub(crate) fn attribute<'a>(r: &Reader<'a>, e: &'a Element) -> Result<Attribute, Error> {
    let data = r.need(e, "valueData")?;
    let curves: Vec<Curve> = r
        .list(data, "curveTypes")
        .map(|c| match c.attr("v") {
            Some("LINEAR") => Ok(Curve::Linear),
            Some("STEP") => Ok(Curve::Step),
            Some("INVERSE_STEP") => Ok(Curve::InverseStep),
            Some("BEZIER") => Ok(Curve::Bezier),
            Some("SMOOTH") => Ok(Curve::Smooth),
            other => Err(Error::Value {
                class: c.tag.to_string(),
                field: "v",
                value: other.unwrap_or_default().to_owned(),
            }),
        })
        .collect::<Result<_, _>>()?;
    let handle = |e: &'a Element, name| {
        let h = r.need(e, name)?;
        Ok::<_, Error>(Handle {
            frame: r.number(h, "posF")?,
            value: r.number(h, "doubleValue")?,
        })
    };
    let keys = r
        .list(data, "points")
        .enumerate()
        .map(|(i, p)| {
            let anchor = r.need(p, "anchor")?;
            Ok(Key {
                frame: r.number(anchor, "pos")?,
                value: r.number(anchor, "doubleValue")?,
                before: handle(p, "prev")?,
                after: handle(p, "next")?,
                curve: curves.get(i).copied().unwrap_or(Curve::Bezier),
            })
        })
        .collect::<Result<Vec<_>, Error>>()?;
    let options = r.object(e, "optionParam");
    let option = |name: &str| {
        let text = r.text(options?, name)?;
        time(text.trim().parse().ok())
    };
    Ok(Attribute {
        id: r.id(e, "id").ok_or_else(|| missing(e, "id"))?,
        name: r.string(e, "name"),
        shy: r.flag(e, "isShyMode"),
        frozen: r.flag(e, "isFreezeMode"),
        base: r.number(data, "baseValue")?,
        keys,
        extent: [r.number(data, "curMin")?, r.number(data, "curMax")?],
        range: [
            r.value(e, "rangeMin")?.unwrap_or(f64::MIN),
            r.value(e, "rangeMax")?.unwrap_or(f64::MAX),
        ],
        fade_in: option("KEY_ATTR_FADE_IN"),
        fade_out: option("KEY_ATTR_FADE_OUT"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(frame: i32, value: f64, curve: Curve) -> Key {
        let handle = |by| Handle {
            frame: frame as f32 + by,
            value,
        };
        Key {
            frame,
            value,
            before: handle(-10.0),
            after: handle(10.0),
            curve,
        }
    }

    #[test]
    fn curves_between_two_keys() {
        let value = |curve, frame| {
            let a = Attribute {
                id: String::new(),
                name: String::new(),
                shy: false,
                frozen: false,
                base: 7.0,
                keys: vec![key(0, 1.0, curve), key(30, 3.0, curve)],
                extent: [1.0, 3.0],
                range: [0.0, 5.0],
                fade_in: None,
                fade_out: None,
            };
            a.value(frame)
        };
        for curve in [Curve::Linear, Curve::Step, Curve::Bezier] {
            assert_eq!(value(curve, -5.0), 1.0);
            assert_eq!(value(curve, 0.0), 1.0);
            assert_eq!(value(curve, 30.0), 3.0);
            assert_eq!(value(curve, 40.0), 3.0);
        }
        assert_eq!(value(Curve::Linear, 15.0), 2.0);
        assert_eq!(value(Curve::Step, 29.0), 1.0);
        assert_eq!(value(Curve::InverseStep, 1.0), 3.0);
        assert!((value(Curve::Smooth, 15.0) - 2.0).abs() < 1e-3);
    }
}
