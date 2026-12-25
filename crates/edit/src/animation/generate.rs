//! Keys that are computed: mouths from sounds, blinking, and what effects and
//! physics do, written into the curves.

use std::collections::BTreeMap;
use std::path::Path;

use l2d_play::{MotionSync, Physics, PhysicsFile, Sound, State};
use l2d_project::animation::{
    Attribute, Curve, Effect, Key, ModelTrack, Scene, Track, TrackKind, short_id,
};
use l2d_project::{Project, settings};
use l2d_xml::Node;
use serde_json::Value;

use super::Animator;
use super::curves::{Change, Data, KeyFrame};
use super::sequence::{Sequence, fit};
use crate::{Editor, Error, fail};

/// How the shapes of a mouth become keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shapes {
    /// As few keys as possible.
    Few,
    /// One in every frame.
    All,
    /// Each stays that many frames, like the drawings of an animated film.
    Held(i32),
}

/// Blinking at irregular times.
#[derive(Debug, Clone, PartialEq)]
pub struct Blinks {
    pub frames: Option<[i32; 2]>,
    /// Shortest and longest time between two blinks, in seconds.
    pub pause: [f64; 2],
    /// Seconds for closing, staying closed and opening.
    pub times: [f64; 3],
    /// The same number gives the same times again.
    pub seed: u64,
}

impl Default for Blinks {
    fn default() -> Self {
        Blinks {
            frames: None,
            pause: [2.0, 5.0],
            times: [0.08, 0.04, 0.16],
            seed: 1,
        }
    }
}

/// Physics as keys.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PhysicsBake {
    /// The parameters that get keys; without them all that physics moves.
    pub parameters: Option<Vec<String>>,
    /// The scene repeats: the end fits the beginning.
    pub loops: Option<bool>,
}

/// Deviation of fitted curves, in shares of the range of a parameter.
pub(super) const CLOSE: f64 = 0.002;

/// The physics of a model while the curves of a track move it.
pub struct Swinging<'a> {
    track: &'a ModelTrack,
    state: State,
    physics: Physics,
    /// The parameters that physics moves. Their own curves do not count.
    pub outputs: Vec<String>,
    /// Curves with the places of their parameters.
    curves: Vec<(&'a Attribute, usize)>,
    /// Values that something else gave parameters: before and now.
    given: BTreeMap<usize, [f32; 2]>,
    fps: f64,
}

impl<'a> Swinging<'a> {
    pub fn new(file: &PhysicsFile, state: State, track: &'a ModelTrack, fps: f64) -> Self {
        let curves = track.parameters.iter();
        let curves = curves.filter_map(|a| Some((a, state.known_parameter(short_id(&a.id))?)));
        let curves: Vec<_> = curves.collect();
        let mut outputs = file.outputs();
        outputs.retain(|o| curves.iter().any(|(a, _)| short_id(&a.id) == o));
        Swinging {
            track,
            physics: Physics::new(file, &state),
            state,
            outputs,
            curves,
            given: BTreeMap::new(),
            fps,
        }
    }

    /// Values for the next frame that count more than the curves.
    pub fn give(&mut self, values: &BTreeMap<usize, f32>) {
        let old = std::mem::take(&mut self.given);
        let one = |(i, v): (&usize, &f32)| (*i, [old.get(i).map_or(*v, |o| o[1]), *v]);
        self.given = values.iter().map(one).collect();
    }

    /// Go on by one frame, and to the pose of this one.
    pub fn at(&mut self, frame: f64) -> &State {
        self.go(frame, true)
    }

    /// Without `moving` the pose was the same all the time since the last frame.
    fn go(&mut self, frame: f64, moving: bool) -> &State {
        // As in the player: physics without a rate of its own depends on the
        // length of its steps, and programs show 60 pictures per second.
        let steps = (60.0 / self.fps).ceil().max(1.0);
        for k in 1..=steps as i32 {
            let before = match moving {
                true => 1.0 - f64::from(k) / steps,
                false => 0.0,
            };
            for (a, place) in &self.curves {
                let hangs = self.outputs.iter().any(|o| o == short_id(&a.id));
                self.state.parameters[*place] = match hangs {
                    true => self.state.range(*place)[2],
                    false => self.track.parameter(a, frame - before) as f32,
                };
            }
            for (place, [old, new]) in &self.given {
                self.state.parameters[*place] = new + (old - new) * before as f32;
            }
            let time = (1.0 / self.fps / steps) as f32;
            self.physics.advance(&mut self.state, time);
        }
        &self.state
    }

    /// Before the first frame: until everything hangs still, or once around.
    pub fn settle(&mut self, [first, last]: [i32; 2], looped: bool) {
        match looped {
            true => (first..=last).for_each(|f| {
                self.at(f64::from(f));
            }),
            false => (0..(4.0 * self.fps) as i32).for_each(|_| {
                self.go(f64::from(first), false);
            }),
        }
    }
}

/// A sound of a scene.
struct Voice {
    sound: Sound,
    /// The frame where it begins.
    zero: i32,
    /// The part of the scene in which it is heard.
    frames: [i32; 2],
}

impl Animator {
    /// A copy of a scene and a track with everything typed.
    fn typed(&self, scene: Node, track: Node) -> Result<(Scene, Track), Error> {
        let view = self.view()?;
        let guids = [scene, track].map(|n| self.e.guid(n, "guid"));
        let mut scenes = view.scenes.into_iter();
        let scene = scenes.find(|s| *s.guid == *guids[0]);
        let mut scene = scene.ok_or_else(|| Error("a scene without identity".into()))?;
        let at = scene.tracks.iter().position(|t| *t.guid == *guids[1]);
        let at = at.ok_or_else(|| Error("a track without identity".into()))?;
        let track = scene.tracks.remove(at);
        Ok((scene, track))
    }

    pub(super) fn file_of(&self, track: Node) -> Result<String, Error> {
        let guid = self.e.guid(track, "_resourceGuid");
        let mut all = self.files().into_iter();
        let file = all.find(|f| self.e.guid(*f, "guid") == guid);
        let path = file.and_then(|f| self.e.text(f, "srcFile"));
        path.map(str::to_owned)
            .ok_or_else(|| Error("the track leads to no file".into()))
    }

    /// The sound track of a scene, by its name or the only one.
    fn voice_of(&self, scene: Node, sound: Option<&str>) -> Result<Voice, Error> {
        let sounds = self.tracks(scene).into_iter().filter(|t| self.is_sound(*t));
        let mut sounds: Vec<Node> = sounds.collect();
        if let Some(name) = sound {
            sounds.retain(|t| self.e.text(*t, "name") == Some(name));
        }
        let [source] = sounds[..] else {
            return fail(match sounds.len() {
                0 => "the scene has no such sound track",
                _ => "there is more than one sound track; say which",
            });
        };
        let sound = Sound::open(Path::new(&self.file_of(source)?))?;
        let zero: i32 = self.e.number(source, "startFrame")?;
        let start: i32 = self.e.number(source, "start")?;
        let length: i32 = self.e.number(source, "duration")?;
        let end = (start + length - 1).min(self.last_frame(scene)?);
        if end <= start {
            return fail("the sound is not inside of the scene");
        }
        let frames = [start, end];
        Ok(Voice {
            sound,
            zero,
            frames,
        })
    }

    /// Keys of the voice from a sound track of the scene. Gives back their
    /// number.
    pub fn lip_sync(
        &mut self,
        scene: Node,
        track: Node,
        sound: Option<&str>,
    ) -> Result<usize, Error> {
        let voice = self.attribute(track, "soundLevel").map_err(|_| {
            Error("the model has no parameters for lip sync; see set_effect".into())
        })?;
        let heard = self.voice_of(scene, sound)?;
        let ([start, end], zero) = (heard.frames, heard.zero);
        let fps = self.fps(scene)?;
        // Every second frame is enough for a mouth and does not tremble.
        let level = |f: i32| heard.sound.level(f64::from(f - zero) / fps);
        let keys = (start..=end).step_by(2).chain([end]);
        let keys = keys.map(|f| Key::flat(f, (level(f) * 1000.0).round() / 1000.0, Curve::Smooth));
        let mut keys: Vec<Key> = keys.collect();
        keys.dedup_by_key(|k| k.frame);
        self.replace_part(scene, voice, heard.frames, keys, Some(0.02))
    }

    /// New keys for some frames of a curve, thinned out within a tolerance.
    /// Gives back their number.
    pub(super) fn replace_part(
        &mut self,
        scene: Node,
        curve: Node,
        frames: [i32; 2],
        keys: Vec<Key>,
        tolerance: Option<f64>,
    ) -> Result<usize, Error> {
        let rules = self.rules(scene, curve)?;
        let mut new = Sequence { keys };
        new.update(&rules, &[]);
        if let Some(t) = tolerance {
            new.simplify(frames, t, &rules);
        }
        let Data::Curve(mut s) = self.data(curve)? else {
            return fail("the attribute has another kind of curve");
        };
        s.keys
            .retain(|k| !(frames[0]..=frames[1]).contains(&k.frame));
        let count = new.keys.len();
        s.keys.extend(new.keys);
        s.keys.sort_by_key(|k| k.frame);
        s.update(&rules, &[]);
        self.finish(scene, curve, Data::Curve(s))?;
        Ok(count)
    }

    /// Keys of the parameters that motion sync moves, from the vowels of a
    /// sound track. Gives back their number for each parameter. Sound that is
    /// `quiet` decibels softer than the loudest moment leaves the mouth closed.
    #[allow(clippy::too_many_arguments)]
    pub fn motion_sync(
        &mut self,
        scene: Node,
        track: Node,
        sound: Option<&str>,
        setting: Option<&str>,
        quiet: Option<f64>,
        shapes: Shapes,
    ) -> Result<Vec<(String, Value)>, Error> {
        if matches!(shapes, Shapes::Held(n) if !(1..=30).contains(&n)) {
            return fail("hold lies between 1 and 30 frames");
        }
        if quiet.is_some_and(|q| !(3.0..=90.0).contains(&q)) {
            return fail("quiet lies between 3 and 90 decibels");
        }
        let (_, typed) = self.typed(scene, track)?;
        let TrackKind::Model(model) = &typed.kind else {
            return fail("the track shows no model");
        };
        let file = self.file_of(track)?;
        let bad = |e: &dyn std::fmt::Display| Error(format!("{file}: {e}"));
        let data = std::fs::read(&file).map_err(|e| bad(&e))?;
        let project = Project::read(&data).and_then(|p| p.model());
        let project = project.map_err(|e| bad(&e))?;
        let all = &project.motion_sync;
        let mut wanted = match setting {
            Some(name) => all
                .iter()
                .find(|s| s.name == name)
                .cloned()
                .ok_or_else(|| {
                    let names: Vec<&str> = all.iter().map(|s| s.name.as_str()).collect();
                    bad(&format!(
                        "there is no motion sync setting {name:?} but {names:?}"
                    ))
                })?,
            None => match all.iter().find(|s| s.check().is_ok()) {
                Some(s) => s.clone(),
                None => {
                    let mut usual = MotionSync::new("", "usual");
                    let shapes = MotionSync::preset("basic")?;
                    usual.followers = Editor::open(&data)?.known_followers(shapes).0;
                    usual
                }
            },
        };
        wanted.check()?;
        let known = |id: &str| self.attribute(track, id).is_ok();
        wanted.followers.retain(|f| known(&f.id));
        if wanted.followers.is_empty() {
            return fail("the track has no parameter that motion sync moves");
        }
        if let Some(e) = model.lip_sync.as_ref().filter(|e| !e.main.keys.is_empty())
            && let Some(id) = e.parameters.iter().map(|id| short_id(id)).find(|id| {
                let mut all = wanted.followers.iter();
                all.any(|f| f.id == *id)
            })
        {
            return fail(format!(
                "{id} already follows the keys of soundLevel; delete them first"
            ));
        }
        let heard = self.voice_of(scene, sound)?;
        let [start, end] = heard.frames;
        let fps = self.fps(scene)?;
        let mut values = wanted.follow(&heard.sound, fps);
        if let Some(quiet) = quiet {
            for (row, share) in values.iter_mut().zip(heard.sound.spoken(fps, quiet)) {
                for (v, f) in row.iter_mut().zip(&wanted.followers) {
                    *v = f.targets[0] + (*v - f.targets[0]) * share;
                }
            }
        }
        // The farthest shape of a group of frames stands for all of them, in all parameters.
        let far = |frame: i32| -> f32 {
            let at = usize::try_from(frame - heard.zero).ok();
            let row = at.and_then(|n| values.get(n)).filter(|_| frame < end);
            let each =
                |(v, f): (&f32, &l2d_play::Follower)| (v - f.targets[0]).abs() / (f.max - f.min);
            row.map_or(0.0, |r| r.iter().zip(&wanted.followers).map(each).sum())
        };
        let frames: Vec<[i32; 2]> = match shapes {
            Shapes::Held(n) => (start..end)
                .step_by(n as usize)
                .map(|a| {
                    let group = (a + 1..(a + n).min(end))
                        .fold(a, |best, f| if far(f) > far(best) { f } else { best });
                    [a, group]
                })
                .chain([[end, end]])
                .collect(),
            _ => (start..=end).map(|n| [n, n]).collect(),
        };
        let kind = match shapes {
            Shapes::Held(_) => Curve::Step,
            _ => Curve::Smooth,
        };
        let mut out = Vec::new();
        for (i, f) in wanted.followers.iter().enumerate() {
            let value = |frame: i32| {
                let at = usize::try_from(frame - heard.zero).ok();
                let v = at.and_then(|n| values.get(n)).filter(|_| frame < end);
                let v = v.map_or(f.targets[0], |v| v[i]);
                (f64::from(v) * 1000.0).round() / 1000.0
            };
            let mut keys: Vec<Key> = frames
                .iter()
                .map(|[at, from]| Key::flat(*at, value(*from), kind))
                .collect();
            if kind == Curve::Step {
                keys.dedup_by(|b, a| a.value == b.value);
            }
            let close = (shapes == Shapes::Few).then_some(f64::from(f.max - f.min) * 0.02);
            let node = self.attribute(track, &f.id)?;
            let count = self.replace_part(scene, node, heard.frames, keys, close)?;
            out.push((f.id.clone(), count.into()));
        }
        Ok(out)
    }

    /// Let the eyes blink now and then. Gives back the frames.
    pub fn blink(&mut self, scene: Node, track: Node, b: &Blinks) -> Result<Vec<i32>, Error> {
        let fps = self.fps(scene)?;
        let last = self.last_frame(scene)?;
        let [from, to] = b.frames.unwrap_or([0, last]);
        if !(0.2..=b.pause[1]).contains(&b.pause[0]) || b.times.iter().any(|t| *t < 0.0) {
            return fail("the pause is given as shortest and longest, 0.2 seconds at least");
        }
        if self.attribute(track, "eyeOpen").is_err() {
            return fail("the model has no parameters for blinking; see set_effect");
        }
        let mut seed = b.seed;
        let mut random = || {
            // SplitMix64: enough to look irregular, and the same everywhere.
            seed = seed.wrapping_add(0x9e37_79b9_7f4a_7c15);
            let mut z = seed;
            z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
            (z ^ (z >> 31)) as f64 / u64::MAX as f64
        };
        let steps = b.times.map(|t| (t * fps).round() as i32);
        let steps = [steps[0].max(1), steps[1].max(0), steps[2].max(1)];
        let whole: i32 = steps.iter().sum();
        let mut keys = Vec::new();
        let mut frames = Vec::new();
        let mut at = f64::from(from);
        loop {
            // The first one comes sooner.
            let share = if frames.is_empty() { 0.5 } else { 1.0 };
            at += (b.pause[0] + (b.pause[1] - b.pause[0]) * random()) * fps * share;
            let start = at.round() as i32;
            if start + whole > to {
                break;
            }
            let key = |frame, value: f64| KeyFrame {
                frame,
                value: vec![value],
                curve: Some(Curve::Smooth),
                ..KeyFrame::default()
            };
            let closed = start + steps[0];
            keys.extend([key(start, 1.0), key(closed, 0.0)]);
            if steps[1] > 0 {
                keys.push(key(closed + steps[1], 0.0));
            }
            keys.push(key(start + whole, 1.0));
            frames.push(start);
            at += f64::from(whole);
        }
        let names = ["eyeOpen".to_owned()];
        self.change_keys(
            scene,
            track,
            Some(&names),
            Some([from, to]),
            &Change::Delete,
        )?;
        if !keys.is_empty() {
            self.set_keys(scene, track, "eyeOpen", &keys, false)?;
        }
        Ok(frames)
    }

    /// Write what blinking and lip sync do into the parameters. Gives back
    /// their names.
    pub fn bake_effects(&mut self, scene: Node, track: Node) -> Result<Vec<String>, Error> {
        let (_, typed) = self.typed(scene, track)?;
        let TrackKind::Model(model) = &typed.kind else {
            return fail("the track shows no model");
        };
        let effects: Vec<&Effect> = [&model.eye_blink, &model.lip_sync]
            .into_iter()
            .flatten()
            .filter(|e| e.active && !e.main.keys.is_empty())
            .collect();
        let last = self.last_frame(scene)?;
        let mut names = Vec::new();
        let moved = |id: &String| effects.iter().any(|e| e.parameters.contains(id));
        for a in model.parameters.iter().filter(|a| moved(&a.id)) {
            let samples = (0..=last * 3).map(|i| model.parameter(a, f64::from(i) / 3.0));
            let samples: Vec<f64> = samples.collect();
            let node = self
                .attributes(track)
                .into_iter()
                .find(|n| self.e.id(*n) == a.id);
            let node = node.ok_or_else(|| Error(format!("no attribute {}", a.id)))?;
            let rules = self.rules(scene, node)?;
            let mut s = Sequence {
                keys: fit(&samples, 0, (a.range[1] - a.range[0]) * CLOSE),
            };
            s.update(&rules, &[]);
            self.finish(scene, node, Data::Curve(s))?;
            names.push(self.curve_name(node).to_owned());
        }
        for e in &effects {
            let main = [self
                .curve_name(self.attribute(track, &e.main.id)?)
                .to_owned()];
            self.change_keys(scene, track, Some(&main), None, &Change::Delete)?;
        }
        Ok(names)
    }

    /// Write what the physics of the model does into the parameters. Gives
    /// back their names.
    pub fn bake_physics(
        &mut self,
        scene: Node,
        track: Node,
        b: &PhysicsBake,
    ) -> Result<Vec<String>, Error> {
        let (view, typed) = self.typed(scene, track)?;
        let TrackKind::Model(model) = &typed.kind else {
            return fail("the track shows no model");
        };
        let file = self.file_of(track)?;
        let bad = |e: &dyn std::fmt::Display| Error(format!("{file}: {e}"));
        let data = std::fs::read(&file).map_err(|e| bad(&e))?;
        let project = Project::read(&data).and_then(|p| p.model());
        let project = project.map_err(|e| bad(&e))?;
        let Some(physics) = settings::physics(&project) else {
            return fail("the model has no physics");
        };
        let physics = PhysicsFile::read(physics.to_string().as_bytes()).map_err(|e| bad(&e))?;
        let ranges = project.parameters.iter();
        let ranges = ranges.map(|p| (p.id.clone(), [p.min, p.max, p.default], p.repeat));
        let state = State::with_parameters(ranges);
        let mut swinging = Swinging::new(&physics, state, model, view.fps);
        if let Some(wanted) = &b.parameters {
            let all = &mut swinging.outputs;
            if let Some(other) = wanted.iter().find(|w| !all.contains(w)) {
                return fail(format!(
                    "physics does not move {other}, but {}",
                    all.join(", ")
                ));
            }
            all.retain(|o| wanted.contains(o));
        }
        let last = self.last_frame(scene)?;
        let looped = b.loops.unwrap_or(view.loops || view.loop_keys);
        swinging.settle([0, last], looped);
        let outputs = swinging.outputs.clone();
        let mut values: Vec<Vec<f64>> = vec![Vec::new(); outputs.len()];
        for f in 0..=last {
            let state = swinging.at(f64::from(f));
            for (list, id) in values.iter_mut().zip(&outputs) {
                let place = state.known_parameter(id);
                list.push(place.map_or(0.0, |p| f64::from(state.parameters[p])));
            }
        }
        for (id, list) in outputs.iter().zip(values) {
            let node = self.attribute(track, id)?;
            let rules = self.rules(scene, node)?;
            let list = (0..).zip(list);
            let mut s = Sequence {
                keys: list.map(|(f, v)| Key::flat(f, v, Curve::Smooth)).collect(),
            };
            s.update(&rules, &[]);
            let wide = rules.range[1] - rules.range[0];
            let wide = if wide < 1e300 { wide } else { 100.0 };
            s.simplify([0, last], wide * CLOSE, &rules);
            self.finish(scene, node, Data::Curve(s))?;
        }
        Ok(outputs)
    }
}
