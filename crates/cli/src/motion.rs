//! `l2d motion`: play a model and write what it looks like over time.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Instant;

use l2d_eval::{Frame, Pose};
use l2d_moc3::Sec;
use l2d_play::{
    Blink, Breath, Expression, Motion, MotionSync, Physics, PhysicsFile, Player, Sound, State,
    random_numbers,
};
use l2d_render::Image;
use serde_json::{Map, Value, json};

use crate::Outcome;
use crate::output::{Format, Heard, Movie};
use crate::overlay::{Others, Overlay, Painter};
use crate::scene::{Framing, Options, Scene, assignment, moments, number};

/// Physics without a step rate of its own runs at least this often.
const STEPS_PER_SECOND: f32 = 60.0;
const MOST_FRAMES: f32 = 100_000.0;

/// `motions/idle.motion3.json` is also called `idle`.
fn stem(file: &str) -> &str {
    let name = file.rsplit('/').next().unwrap_or(file);
    name.split('.').next().unwrap_or(name)
}

/// A scene of an animation project: `file.can3/scene`.
fn project_scene(file: &str, wanted: &str) -> Outcome<Motion> {
    use l2d_project::animation::TrackKind;
    let animation = l2d_project::Project::read(&std::fs::read(file)?)?.animation()?;
    let Some(scene) = animation.scenes.iter().find(|s| s.name == wanted) else {
        let names: Vec<&str> = animation.scenes.iter().map(|s| s.name.as_str()).collect();
        return Err(format!("no scene {wanted:?}; there are {}", names.join(", ")).into());
    };
    let mut tracks = scene.tracks.iter();
    let track = tracks
        .find(|t| matches!(t.kind, TrackKind::Model(_)))
        .ok_or("the scene has no model")?;
    let made = l2d_project::motion::motion3(scene, track, &Default::default())?;
    Ok(Motion::read(made.value.to_string().as_bytes())?)
}

/// The sound of a motion and the name of its motion sync setting.
struct Spoken {
    file: PathBuf,
    setting: Option<String>,
}

/// Find a motion by `Group/0`, by the group alone, by its name or its path.
/// Those of a model can have a sound.
fn motion(scene: &Scene, wanted: &str) -> Outcome<(Motion, Option<Spoken>)> {
    if let Some((file, name)) = wanted.split_once(".can3/") {
        return Ok((project_scene(&format!("{file}.can3"), name)?, None));
    }
    let groups = &scene.settings.motions;
    let (group, index) = match wanted.rsplit_once('/') {
        Some((g, i)) => (g, i.parse().unwrap_or(usize::MAX)),
        None => (wanted, 0),
    };
    let by_group = groups.iter().find(|(g, _)| g == group);
    let entry = by_group.and_then(|(_, m)| m.get(index)).or_else(|| {
        let mut all = groups.iter().flat_map(|(_, m)| m);
        all.find(|m| m.file == wanted || stem(&m.file) == wanted)
    });
    if let Some(e) = entry {
        let mut m = Motion::read(&scene.file(&e.file)?)?;
        m.fade_in = e.fade_in.unwrap_or(m.fade_in);
        m.fade_out = e.fade_out.unwrap_or(m.fade_out);
        let sound = e.sound.as_ref().map(|s| Spoken {
            file: scene.dir.join(s),
            setting: e.motion_sync.clone(),
        });
        return Ok((m, sound));
    }
    if Path::new(wanted).is_file() {
        return Ok((Motion::read(&std::fs::read(wanted)?)?, None));
    }
    let names: Vec<String> = groups
        .iter()
        .flat_map(|(g, m)| m.iter().enumerate().map(move |(i, m)| (g, i, m)))
        .map(|(g, i, m)| format!("{g}/{i} ({})", stem(&m.file)))
        .collect();
    Err(format!("no motion {wanted:?}; the model has {}", names.join(", ")).into())
}

fn expression(scene: &Scene, wanted: &str) -> Outcome<Expression> {
    let all = &scene.settings.expressions;
    if let Some((_, file)) = all.iter().find(|(n, f)| n == wanted || stem(f) == wanted) {
        return Ok(Expression::read(&scene.file(file)?)?);
    }
    if Path::new(wanted).is_file() {
        return Ok(Expression::read(&std::fs::read(wanted)?)?);
    }
    let names: Vec<&str> = all.iter().map(|(n, _)| n.as_str()).collect();
    let names = names.join(", ");
    Err(format!("no expression {wanted:?}; the model has {names}").into())
}

/// A sound that somebody speaks, and when it begins.
struct Voice {
    file: PathBuf,
    sound: Sound,
    at: f32,
    /// Parameters with their values at every [`MOUTH_RATE`], when the model
    /// has motion sync.
    mouth: Vec<(usize, Vec<f32>)>,
}

/// How often a mouth moves in a second.
const MOUTH_RATE: f64 = 60.0;

impl Voice {
    fn open(file: PathBuf, at: f32) -> Outcome<Self> {
        let sound = Sound::open(&file)?;
        Ok(Voice {
            file,
            sound,
            at,
            mouth: Vec::new(),
        })
    }

    /// Let motion sync move the mouth.
    fn sync(mut self, setting: Option<&MotionSync>, state: &State) -> Self {
        if let Some(s) = setting {
            let values = s.follow(&self.sound, MOUTH_RATE);
            let places = s.followers.iter().map(|f| state.known_parameter(&f.id));
            let places = places.enumerate().filter_map(|(i, p)| Some((i, p?)));
            let mouth = places.map(|(i, p)| (p, values.iter().map(|v| v[i]).collect()));
            self.mouth = mouth.collect();
        }
        self
    }

    fn mouth(&self, time: f32) -> impl Iterator<Item = (usize, f32)> {
        let at = f64::from(time - self.at) * MOUTH_RATE;
        let at = (at >= 0.0).then_some(at.round() as usize);
        let values = self.mouth.iter();
        values.filter_map(move |(p, v)| Some((*p, *v.get(at?)?)))
    }
}

/// One moment to draw.
struct Moment {
    time: f32,
    pose: Pose,
    opacity: f32,
}

/// Parameters that change, one list of values each.
fn curves(ids: &[String], moments: &[Moment]) -> Value {
    let mut out = Map::new();
    for (i, id) in ids.iter().enumerate() {
        let values: Vec<f32> = moments.iter().map(|m| m.pose.parameters[i]).collect();
        if values.iter().any(|v| *v != values[0]) {
            // Four digits are enough to look at and keep the file small.
            let short = |v: &f32| (f64::from(*v) * 1e4).round() / 1e4;
            out.insert(id.clone(), values.iter().map(short).collect());
        }
    }
    Value::Object(out)
}

pub fn run(model3: &Path, out: &Path, options: &[&str]) -> Outcome<Value> {
    if model3.extension().is_some_and(|e| e == "can3") {
        return crate::timeline::run(model3, out, options);
    }
    let start = Instant::now();
    let format = Format::of(out)?;
    let scene = Scene::open(model3)?;
    let moc = scene.model.moc();
    let mut player = Player::new(State::new(moc));
    let ids = |name: &str, state: &mut State| {
        let ids = scene.settings.group(name).iter();
        ids.map(|id| state.parameter(id)).collect::<Vec<_>>()
    };
    player.effects.eye_blink = ids("EyeBlink", &mut player.state);
    player.effects.lip_sync = ids("LipSync", &mut player.state);

    let (mut framing, mut overlay) = (Framing::default(), Overlay::default());
    let mut motions = VecDeque::new();
    let (mut fps, mut seconds, mut count) = (30.0, None, 12.0);
    let (mut looped, mut physics, mut sounds) = (false, true, true);
    let mut voices: Vec<Voice> = Vec::new();
    let syncs = match &scene.settings.motion_sync {
        Some(file) => MotionSync::read_all(&scene.file(file)?)?,
        None => Vec::new(),
    };
    let sync = |name: Option<&String>| {
        let named = name.and_then(|n| syncs.iter().find(|s| s.name == *n));
        named.or(syncs.first())
    };
    let mut options = Options::new(options);
    while let Some(name) = options.name() {
        match name {
            "--motion" => {
                let (motion, sound) = motion(&scene, options.value(name)?)?;
                motions.push_back((Rc::new(motion), sound));
            }
            "--sound" => {
                let voice = Voice::open(options.value(name)?.into(), 0.0)?;
                voices.push(voice.sync(sync(None), &player.state));
            }
            "--no-sound" => sounds = false,
            "--expression" => {
                let e = expression(&scene, options.value(name)?)?;
                player.start_expression(Rc::new(e));
            }
            "--param" => {
                let v = assignment(name, options.value(name)?, moc.ids(Sec::ParameterId))?;
                player.held.push(v);
            }
            "--fps" => fps = number(name, options.value(name)?)?,
            "--seconds" => seconds = Some(number(name, options.value(name)?)?),
            "--frames" => count = moments(name, options.value(name)?)?,
            "--loop" => looped = true,
            "--no-physics" => physics = false,
            "--blink" => {
                let eyes = player.effects.eye_blink.clone();
                player.blink = Some(Blink::new(eyes, random_numbers(1)));
            }
            "--breath" => player.breath = Some(Breath::new(&mut player.state)),
            _ if framing.option(name, &mut options)? || overlay.option(name, &mut options)? => {}
            _ => return Err(format!("unknown option {name}").into()),
        }
    }
    if let Some(name) = scene.settings.physics.as_ref().filter(|_| physics) {
        let file = PhysicsFile::read(&scene.file(name)?)?;
        player.physics = Some(Physics::new(&file, &player.state));
    }
    player.pose = scene.pose_groups()?;

    if !(1.0..=240.0).contains(&fps) {
        return Err("--fps must be from 1 to 240".into());
    }
    let total: f32 = motions.iter().map(|(m, _)| m.duration).sum();
    let spoken = voices.iter().map(|v| v.sound.seconds() as f32);
    let total = spoken.fold(total, f32::max);
    let seconds = seconds.unwrap_or(if total > 0.0 { total } else { 3.0 });
    if format == Format::Sheet {
        // Some moments, spread evenly from beginning to end.
        fps = (count - 1.0).max(1.0) / seconds.max(1e-3);
    }
    let frames = (seconds * fps).round() + f32::from(u8::from(format == Format::Sheet));
    if !(1.0..=MOST_FRAMES).contains(&frames) {
        return Err(format!("cannot make {frames} frames").into());
    }

    let steps = (STEPS_PER_SECOND / fps).ceil();
    let mut events = Vec::new();
    let mut moments = Vec::new();
    let mut silent = Vec::new();
    for n in 0..frames as usize {
        // The first picture shows the very beginning.
        for k in 0..if n == 0 { 1 } else { steps as usize } {
            let time = ((n as f32 - 1.0) + (k as f32 + 1.0) / steps).max(0.0) / fps;
            if player.motions.is_idle()
                && let Some((m, sound)) = motions.pop_front()
            {
                player.start_motion(m, looped && motions.is_empty());
                let setting = sound.as_ref().and_then(|s| sync(s.setting.as_ref()));
                match sound.filter(|_| sounds).map(|s| Voice::open(s.file, time)) {
                    Some(Ok(v)) => voices.push(v.sync(setting, &player.state)),
                    // Models without their sounds are common.
                    Some(Err(e)) => silent.push(e.to_string()),
                    None => {}
                }
            }
            player.mouth = voices.iter().flat_map(|v| v.mouth(time)).collect();
            let levels = voices.iter().filter(|v| v.mouth.is_empty());
            let levels = levels.map(|v| v.sound.level(f64::from(time - v.at)));
            player.voice = levels.fold(0.0, f64::max) as f32;
            let dt = if n == 0 { 0.0 } else { 1.0 / fps / steps };
            let passed = player.advance(dt).into_iter();
            events.extend(passed.map(|text| json!({ "time": time, "text": text })));
        }
        moments.push(Moment {
            time: n as f32 / fps,
            pose: player.state.pose(),
            opacity: player.state.opacity,
        });
    }
    if format == Format::Sheet && count == 1.0 {
        // At the beginning nothing has happened yet, so a single one is the end.
        moments.drain(..moments.len() - 1);
    }

    let mut report = json!({
        "output": out,
        "seconds": seconds,
        "fps": fps,
        "frames": moments.len(),
        "events": events,
        "sounds": voices.iter().map(|v| json!({ "file": v.file, "at": v.at })).collect::<Value>(),
    });
    if !silent.is_empty() {
        report["not_heard"] = json!(silent);
    }
    if format == Format::Json {
        let mut data = report.clone();
        data["parameters"] = curves(moc.ids(Sec::ParameterId), &moments);
        std::fs::write(out, format!("{data:#}\n"))?;
        return Ok(report);
    }

    let textures = scene.textures()?;
    let every = moments.len().div_ceil(16);
    let some: Vec<Frame> = moments
        .iter()
        .step_by(every)
        .map(|m| scene.model.evaluate(&m.pose))
        .collect();
    let width = if format == Format::Sheet { 240 } else { 400 };
    let view = framing.view(moc, &some, width);
    drop(some);
    let background = framing.background.unwrap_or(match format {
        // These formats have no soft transparency.
        Format::Gif | Format::Video => Some([255; 3]),
        _ => None,
    });
    let painter = Painter::new(&overlay, &scene, &textures)?;
    let way = painter.ways(moments.iter().map(|m| &m.pose))?;
    let draw = |n: usize| -> Outcome<Image> {
        let m = &moments[n];
        let ghosts = painter.moments(n, moments.len())?.into_iter();
        let others = Others {
            ghosts: ghosts
                .map(|(i, later)| (moments[i].pose.clone(), later))
                .collect(),
            stops: way.get(n).cloned().into_iter().collect(),
            way: way.clone(),
        };
        let image = painter.render(&m.pose, &others, &view)?.fade(m.opacity);
        Ok(match background {
            Some(b) => image.on(b),
            None => image,
        })
    };
    // A GIF takes its colors from some frames.
    let examples = if format == Format::Gif { 4 } else { 1 };
    let every = moments.len().div_ceil(examples);
    let examples = (0..moments.len()).step_by(every).map(draw);
    let examples = examples.collect::<Outcome<Vec<_>>>()?;
    let size = [examples[0].width, examples[0].height];
    let heard = voices.iter().map(|v| Heard {
        file: v.file.clone(),
        from: 0.0,
        length: v.sound.seconds().min(f64::from(seconds - v.at)),
        at: f64::from(v.at),
        volume: 0.0,
    });
    let heard: Vec<Heard> = heard.filter(|h| h.length > 0.0).collect();
    let mut movie = Movie::create(out, format, size, moments.len(), fps, &examples, &heard)?;
    movie.add(&examples[0])?;
    for n in 1..moments.len() {
        movie.add(&draw(n)?)?;
    }
    let (size, columns) = movie.finish(size)?;
    report["width"] = json!(size[0]);
    report["height"] = json!(size[1]);
    report["area"] = json!(view.area);
    if let Some(c) = columns {
        report["columns"] = json!(c);
        report["times"] = moments.iter().map(|m| m.time).collect();
    }
    report["milliseconds"] = json!(start.elapsed().as_millis() as u64);
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_single_moment_is_the_end() {
        let samples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../re-cache/samples");
        let model = samples.join("native/Hiyori/Hiyori.model3.json");
        if !model.exists() {
            eprintln!("no sample, skipped");
            return;
        }
        let out = std::env::temp_dir().join(format!("l2d-moment-{}.png", std::process::id()));
        let sheet = |count: &str| {
            let wanted = ["--motion", "Idle/0", "--seconds", "1.5", "--width", "60"];
            run(&model, &out, &[&wanted[..], &["--frames", count]].concat())
        };
        let picture = || {
            let file = std::fs::File::open(&out).unwrap();
            Image::read_png(std::io::BufReader::new(file)).unwrap()
        };
        let answer = sheet("2").unwrap();
        assert_eq!(answer["times"], json!([0.0, 1.5]));
        let both = picture();
        let answer = sheet("1").unwrap();
        assert_eq!(answer["times"], json!([1.5]));
        assert_eq!(answer["frames"], 1);
        // The same as the last one of two.
        let one = picture();
        assert_eq!([2 * one.width, one.height], [both.width, both.height]);
        for y in 0..one.height {
            let row = &both.data[y * both.width..][one.width..both.width];
            assert!(one.data[y * one.width..][..one.width] == *row, "row {y}");
        }
        std::fs::remove_file(&out).unwrap();
        for bad in ["0", "201", "1.5", "-3"] {
            assert!(sheet(bad).is_err(), "{bad}");
        }
    }
}
