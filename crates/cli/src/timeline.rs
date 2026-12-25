//! `l2d motion PROJECT.can3`: whole scenes with all their tracks.

use std::collections::HashMap;
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::time::Instant;

use l2d_edit::animation::Swinging;
use l2d_eval::Model;
use l2d_moc3::Sec;
use l2d_play::{PhysicsFile, State};
use l2d_project::animation::{Animation, Inner, ModelTrack, Scene, Track, TrackKind, short_id};
use l2d_project::controllers::{self, Following, Moved};
use l2d_project::forms::{Fitted, Forms, ObjectForms};
use l2d_project::{Guid, Project, place};
use l2d_render::{Image, Matrix, Texture};
use serde_json::{Map, Value, json};

use crate::Outcome;
use crate::output::{Format, Heard, Movie};
use crate::scene::{self, Framing, Options, moments, number};

/// A scene by its name, or by its number as `#1`.
pub fn find<'a>(animation: &'a Animation, wanted: Option<&str>) -> Outcome<&'a Scene> {
    let all = &animation.scenes;
    let names = || {
        let names = all.iter().enumerate();
        let names = names.map(|(i, s)| format!("#{} {}", i + 1, s.name));
        names.collect::<Vec<_>>().join(", ")
    };
    let Some(wanted) = wanted else {
        return match &all[..] {
            [one] => Ok(one),
            _ => Err(format!("say which scene; there are {}", names()).into()),
        };
    };
    let number = wanted.strip_prefix('#').and_then(|n| n.parse().ok());
    let number = number.and_then(|n: usize| n.checked_sub(1));
    let by_number = number.and_then(|n| all.get(n));
    let found = by_number.or_else(|| all.iter().find(|s| s.name == wanted));
    found.ok_or_else(|| format!("no scene {wanted:?}; there are {}", names()).into())
}

/// Where the file of a track is now.
pub fn file_of(animation: &Animation, project: &Path, track: &Track) -> Outcome<PathBuf> {
    let mut files = animation.files.iter();
    let stored = files.find(|(guid, _)| Some(guid) == track.file.as_ref());
    let (_, stored) = stored.ok_or_else(|| format!("{}: leads to no file", track.name))?;
    let project = std::path::absolute(project)?;
    let found = place::find(&animation.path, stored, &project);
    found.ok_or_else(|| format!("{}: there is no file {stored}", track.name).into())
}

/// What tracks show; those with the same file share it.
enum Content {
    Model(Box<scene::Scene>, Vec<Texture>),
    Picture(Texture),
    /// Files that are read when their turn comes.
    Pictures(Vec<Option<PathBuf>>),
}

/// A scene that is played, with the scenes in it.
struct Stage<'a> {
    scene: &'a Scene,
    contents: &'a HashMap<Guid, Content>,
    /// The size of the picture.
    size: [usize; 2],
    /// By the guids of the tracks, like all that follows.
    models: HashMap<Guid, &'a Model>,
    following: Following<'a>,
    forms: HashMap<Guid, Fitted<'a>>,
    /// Models that swing.
    swinging: HashMap<Guid, Swinging<'a>>,
    /// Other scenes in this one.
    inner: HashMap<Guid, Stage<'a>>,
    /// The picture of a series that was shown last.
    seen: HashMap<Guid, (PathBuf, Texture)>,
    /// What controllers change at the present frame.
    moved: HashMap<Guid, Moved>,
    /// Parameters of models that swing at the present frame.
    swung: HashMap<Guid, Vec<f32>>,
}

/// How a movie is made of scenes.
struct Playing<'a> {
    animation: &'a Animation,
    contents: &'a HashMap<Guid, Content>,
    size: [usize; 2],
    /// Pictures per second, when physics moves the models.
    physics: Option<f64>,
    notes: Vec<String>,
}

fn inner_scene<'a>(animation: &'a Animation, inner: &Inner) -> Option<&'a Scene> {
    animation.scenes.iter().find(|s| s.guid == inner.scene)
}

/// A scene and those in it, each one once.
fn with_inner<'a>(
    animation: &'a Animation,
    scene: &'a Scene,
    above: &mut Vec<&'a Guid>,
    out: &mut Vec<&'a Scene>,
) -> Outcome<()> {
    if above.contains(&&scene.guid) {
        return Err(format!("the scene {} is inside of itself", scene.name).into());
    }
    if !out.iter().any(|s| s.guid == scene.guid) {
        out.push(scene);
    }
    above.push(&scene.guid);
    for t in &scene.tracks {
        if let TrackKind::Scene(i) = &t.kind
            && let Some(inner) = inner_scene(animation, i)
        {
            with_inner(animation, inner, above, out)?;
        }
    }
    above.pop();
    Ok(())
}

/// First `b`, then `a`.
fn after(a: &Matrix, b: &Matrix) -> Matrix {
    let point = |x: f32, y: f32| [a[0] * x + a[2] * y, a[1] * x + a[3] * y];
    let (x, y, o) = (point(b[0], b[1]), point(b[2], b[3]), point(b[4], b[5]));
    [x[0], x[1], y[0], y[1], o[0] + a[4], o[1] + a[5]]
}

fn is_shown(scene: &Scene, track: &Track) -> bool {
    if !track.visible {
        return false;
    }
    if matches!(track.kind, TrackKind::Group(_)) {
        return true;
    }
    let mut solo = scene.tracks.iter().filter(|t| t.visible && t.solo);
    if solo.next().is_none() {
        return true;
    }
    let mut at = Some(track);
    while let Some(t) = at {
        if t.solo {
            return true;
        }
        let parent = t.parent.as_ref();
        at = parent.and_then(|p| scene.tracks.iter().find(|t| t.guid == *p));
    }
    false
}

impl<'a> Playing<'a> {
    /// Prepare a scene that is shown between two of its frames.
    fn stage(
        &mut self,
        scene: &'a Scene,
        [first, last]: [f64; 2],
        looped: bool,
    ) -> Outcome<Stage<'a>> {
        let contents = self.contents;
        let content = |t: &Track| contents.get(t.file.as_ref()?);
        let models = scene.tracks.iter().filter_map(|t| match content(t)? {
            Content::Model(m, _) => Some((t.guid.clone(), &m.model)),
            _ => None,
        });
        let models: HashMap<Guid, &Model> = models.collect();
        let mut forms: HashMap<Guid, Fitted> = HashMap::new();
        for t in &scene.tracks {
            let (TrackKind::Model(m), Some(Content::Model(shown, _))) = (&t.kind, content(t))
            else {
                continue;
            };
            if m.forms.all.is_empty() {
                continue;
            }
            let Some(objects) = &shown.objects else {
                let what = "forms are not shown: they need the modeling project";
                self.notes.push(format!("{}: {what}", t.name));
                continue;
            };
            let unit = shown.model.moc().canvas.pixels_per_unit;
            let fitted = Fitted::new(&m.forms, objects, unit);
            let notes = fitted.notes.iter().map(|n| format!("{}: {n}", t.name));
            self.notes.extend(notes);
            forms.insert(t.guid.clone(), fitted);
        }
        let mut following = Following::new(scene, models.clone());
        self.notes.append(&mut following.notes);
        let mut stage = Stage {
            scene,
            contents,
            size: self.size,
            models,
            following,
            forms,
            swinging: HashMap::new(),
            inner: HashMap::new(),
            seen: HashMap::new(),
            moved: HashMap::new(),
            swung: HashMap::new(),
        };
        for t in scene.tracks.iter().filter(|t| is_shown(scene, t)) {
            let TrackKind::Scene(i) = &t.kind else {
                continue;
            };
            let Some(inner) = inner_scene(self.animation, i) else {
                self.notes.push(format!("{}: leads to no scene", t.name));
                continue;
            };
            let begin = first.max(f64::from(t.start));
            let begin = i.frame(inner, t, begin).unwrap_or(0.0);
            let looped = i.repeat || inner.loops || inner.loop_keys;
            let range = [begin, f64::from(inner.duration)];
            let inner = self.stage(inner, range, looped)?;
            stage.inner.insert(t.guid.clone(), inner);
        }
        let Some(rate) = self.physics else {
            return Ok(stage);
        };
        stage.follow(first);
        for t in scene.tracks.iter().filter(|t| is_shown(scene, t)) {
            if let (TrackKind::Model(m), Some(Content::Model(model, _))) = (&t.kind, content(t))
                && let Some(name) = &model.settings.physics
            {
                let file = PhysicsFile::read(&model.file(name)?)?;
                let mut s = Swinging::new(&file, State::new(model.model.moc()), m, rate);
                s.give(stage.moved.get(&t.guid).unwrap_or(&Moved::new()));
                s.settle([first as i32, last as i32], looped);
                stage.swinging.insert(t.guid.clone(), s);
            }
        }
        Ok(stage)
    }
}

impl Stage<'_> {
    /// What controllers change at a frame.
    fn follow(&mut self, frame: f64) {
        let (models, forms) = (&self.models, &self.forms);
        let start = |t: &Track, frame: f64| {
            let mut pose = t.pose(models[&t.guid], frame);
            if let Some(f) = forms.get(&t.guid) {
                pose.changes = f.at(t.placement.as_ref().map_or(frame, |p| p.frame(frame)));
            }
            pose
        };
        self.moved = self.following.at(frame, &start);
    }

    /// Go to a frame. Physics makes a step, or is left out.
    fn go(&mut self, frame: f64, physics: bool) {
        self.follow(frame);
        self.swung.clear();
        for t in &self.scene.tracks {
            let at = t.placement.as_ref().map_or(frame, |p| p.frame(frame));
            if let Some(s) = self.swinging.get_mut(&t.guid).filter(|_| physics) {
                s.give(self.moved.get(&t.guid).unwrap_or(&Moved::new()));
                let parameters = s.at(at).parameters.clone();
                self.swung.insert(t.guid.clone(), parameters);
            }
            if let TrackKind::Scene(i) = &t.kind
                && let Some(inner) = self.inner.get_mut(&t.guid)
                && t.covers(frame)
                && let Some(at) = i.frame(inner.scene, t, at)
            {
                inner.go(at, physics);
            }
        }
    }

    /// The whole scene at the frame where it is.
    fn draw(&mut self, to: &Matrix, frame: f64) -> Outcome<Image> {
        let root = self.scene.tracks.iter().find_map(|t| match &t.kind {
            TrackKind::Group(inner) if t.parent.is_none() => Some(inner),
            _ => None,
        });
        let root = root.ok_or_else(|| format!("the scene {} has no tracks", self.scene.name))?;
        self.group(root, to, frame)
    }

    /// Everything in a group, the first track on top.
    fn group(&mut self, tracks: &[Guid], to: &Matrix, frame: f64) -> Outcome<Image> {
        let mut image = Image::new(self.size[0], self.size[1]);
        for guid in tracks.iter().rev() {
            let scene = self.scene;
            let Some(track) = scene.tracks.iter().find(|t| t.guid == *guid) else {
                continue;
            };
            if !is_shown(scene, track) || !track.covers(frame) {
                continue;
            }
            let opacity = track.opacity().map_or(1.0, |o| o.value(frame)) as f32;
            if opacity <= 0.0 {
                continue;
            }
            let (own, at) = match &track.placement {
                Some(p) => (p.matrix(frame).map(|v| v as f32), p.frame(frame)),
                None => ([1.0, 0.0, 0.0, 1.0, 0.0, 0.0], frame),
            };
            let matrix = after(to, &own);
            let content = track.file.as_ref().and_then(|f| self.contents.get(f));
            let top = match (&track.kind, content) {
                (TrackKind::Group(inner), _) => self.group(inner, &matrix, frame)?,
                (TrackKind::Model(m), _) => self.model(track, m, &matrix, at)?,
                (TrackKind::Image, Some(Content::Picture(p))) => {
                    l2d_render::place(p, &matrix, self.size, 2)?
                }
                (TrackKind::Pictures { number, .. }, Some(Content::Pictures(all))) => {
                    let wanted = (number.value(at) + 1e-6) as i64;
                    let wanted = usize::try_from(wanted).ok().and_then(|n| all.get(n));
                    let Some(Some(path)) = wanted.or(all.last()) else {
                        continue;
                    };
                    if self.seen.get(guid).is_none_or(|(p, _)| p != path) {
                        let picture = open_picture(path)?;
                        self.seen.insert(guid.clone(), (path.clone(), picture));
                    }
                    l2d_render::place(&self.seen[guid].1, &matrix, self.size, 2)?
                }
                (TrackKind::Scene(i), _) => {
                    let Some(inner) = self.inner.get_mut(guid) else {
                        continue;
                    };
                    let Some(at) = i.frame(inner.scene, track, at) else {
                        continue;
                    };
                    inner.draw(&matrix, at)?
                }
                _ => continue,
            };
            image.cover(&top, opacity);
        }
        Ok(image)
    }

    fn model(&mut self, t: &Track, m: &ModelTrack, to: &Matrix, frame: f64) -> Outcome<Image> {
        let Some(Content::Model(scene, textures)) =
            t.file.as_ref().and_then(|f| self.contents.get(f))
        else {
            return Ok(Image::new(self.size[0], self.size[1]));
        };
        let moc = scene.model.moc();
        let mut state = State::new(moc);
        m.pose(&mut state, frame);
        for (i, v) in self.moved.get(&t.guid).into_iter().flatten() {
            state.parameters[*i] = *v;
        }
        if let Some(all) = self.swung.get(&t.guid) {
            state.parameters.clone_from(all);
        }
        let mut pose = state.pose();
        if let Some(f) = self.forms.get(&t.guid) {
            pose.changes = f.at(frame);
        }
        let frame = scene.model.evaluate(&pose);
        let image = l2d_render::render_at(moc, &frame, textures, to, self.size, 2)?;
        Ok(image)
    }
}

fn open_picture(path: &Path) -> Outcome<Texture> {
    let data = std::fs::File::open(path)?;
    let image = Image::read_png(BufReader::new(data));
    let image = image.map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(Texture::new(image))
}

/// Looks for sounds, also in scenes in scenes.
struct Listener<'a> {
    animation: &'a Animation,
    project: &'a Path,
    fps: f64,
    first: f64,
    heard: Vec<Heard>,
}

impl Listener<'_> {
    /// `later` is where the first frame of a scene lies in the outermost one,
    /// whose frames count here. A scene that repeats is heard once, as in the
    /// reference.
    fn listen(&mut self, scene: &Scene, later: f64, [first, end]: [f64; 2]) -> Outcome<()> {
        for t in &scene.tracks {
            if t.mute {
                continue;
            }
            let (mut from, mut to, mut heard) = (first, end, true);
            let mut at = Some(t);
            while let Some(t) = at {
                heard &= t.visible;
                // The group around everything has no limits.
                if t.parent.is_some() {
                    from = from.max(f64::from(t.start) + later);
                    to = to.min(f64::from(t.start + t.duration) + later);
                }
                let parent = t.parent.as_ref();
                at = parent.and_then(|p| scene.tracks.iter().find(|t| t.guid == *p));
            }
            if !heard || from >= to {
                continue;
            }
            match &t.kind {
                TrackKind::Sound { start, volume } => {
                    let zero = f64::from(*start) + later;
                    let from = from.max(zero);
                    if from < to {
                        self.heard.push(Heard {
                            file: file_of(self.animation, self.project, t)?,
                            from: (from - zero) / self.fps,
                            length: (to - from) / self.fps,
                            at: (from - self.first) / self.fps,
                            volume: *volume,
                        });
                    }
                }
                TrackKind::Scene(i) => {
                    let Some(inner) = inner_scene(self.animation, i) else {
                        continue;
                    };
                    let mut later = later + f64::from(i.start);
                    if i.work_area {
                        later -= f64::from(inner.workspace[0]);
                        to = to.min(f64::from(inner.workspace[1] + 1) + later);
                    }
                    self.listen(inner, later, [from, to])?;
                }
                _ => {}
            }
        }
        Ok(())
    }
}

/// Values that change, by track and curve. `given` are values that count more
/// than the curves, by the number of the frame in the list.
fn curves(
    scene: &Scene,
    frames: &[f64],
    given: &dyn Fn(&Track, &str, usize) -> Option<f64>,
) -> Value {
    let mut out = Map::new();
    for t in &scene.tracks {
        let TrackKind::Model(m) = &t.kind else {
            continue;
        };
        let mut own = Map::new();
        let mut add = |id: &str, value: &dyn Fn(f64) -> f64| {
            let one =
                |(i, f): (usize, &f64)| given(t, short_id(id), i).unwrap_or_else(|| value(*f));
            let values: Vec<f64> = frames.iter().enumerate().map(one).collect();
            if values.iter().any(|v| *v != values[0]) {
                let short = values.iter().map(|v| (v * 1e4).round() / 1e4);
                own.insert(short_id(id).to_owned(), short.collect());
            }
        };
        for a in &m.parameters {
            add(&a.id, &|f| m.parameter(a, f));
        }
        for a in &m.parts {
            add(&a.id, &|f| a.value(f));
        }
        if let Some(o) = t.opacity() {
            add("opacity", &|f| o.value(f));
        }
        out.insert(t.name.clone(), Value::Object(own));
    }
    Value::Object(out)
}

pub fn run(project: &Path, out: &Path, options: &[&str]) -> Outcome<Value> {
    let started = Instant::now();
    let format = Format::of(out)?;
    let animation = Project::read(&std::fs::read(project)?)?.animation()?;
    let mut framing = Framing::default();
    let (mut wanted, mut range, mut whole) = (None, None, false);
    let (mut fps, mut count, mut physics) = (None, 12.0, false);
    let mut options = Options::new(options);
    while let Some(name) = options.name() {
        match name {
            "--scene" => wanted = Some(options.value(name)?),
            "--range" => {
                let v = scene::numbers(name, options.value(name)?)?;
                let v = <[f32; 2]>::try_from(v).ok().filter(|v| v[0] <= v[1]);
                range = Some(v.ok_or("--range needs FIRST,LAST")?.map(f64::from));
            }
            "--whole" => whole = true,
            "--fps" => fps = Some(f64::from(number(name, options.value(name)?)?)),
            "--frames" => count = f64::from(moments(name, options.value(name)?)?),
            "--physics" => physics = true,
            _ if framing.option(name, &mut options)? => {}
            _ => return Err(format!("unknown option {name} for a .can3").into()),
        }
    }
    let scene = find(&animation, wanted)?;
    let all = [0.0, f64::from(scene.duration)];
    let usual = match whole || scene.workspace[1] < scene.workspace[0] {
        true => all,
        false => scene.workspace.map(f64::from),
    };
    let [first, last] = range.unwrap_or(usual);
    let is_movie = matches!(format, Format::Gif | Format::Apng | Format::Video);
    // Files that repeat would show the first pose twice.
    let twice = is_movie && format != Format::Video && scene.loops && !scene.loop_keys;
    let last = match twice && last > first && last >= all[1] {
        true => last - 1.0,
        false => last,
    };
    // Browsers slow down pictures that are faster than 50 frames a second.
    let highest = if format == Format::Gif { 30.0 } else { 240.0 };
    let fps = fps.unwrap_or(f64::min(scene.fps, highest));
    if !(1.0..=240.0).contains(&fps) {
        return Err("--fps must be from 1 to 240".into());
    }
    let frames: Vec<f64> = if format == Format::Sheet {
        let count = count.min(last - first + 1.0);
        let step = (last - first) / (count - 1.0).max(1.0);
        let frames = (0..count as usize).map(|i| first + (step * i as f64).round());
        frames.collect()
    } else {
        let n = ((last - first + 1.0) * fps / scene.fps - 1e-6).ceil();
        if !(1.0..=100_000.0).contains(&n) {
            return Err(format!("cannot make {n} frames").into());
        }
        let frames = (0..n as usize).map(|i| first + i as f64 * scene.fps / fps);
        frames.collect()
    };
    let mut report = json!({
        "output": out,
        "scene": scene.name,
        "range": [first, last],
        "fps": fps,
        "frames": frames.len(),
        "seconds": (last - first + 1.0) / scene.fps,
    });
    // Open what is shown, and what is needed to follow it.
    let mut scenes = Vec::new();
    with_inner(&animation, scene, &mut Vec::new(), &mut scenes)?;
    if format == Format::Json {
        scenes.truncate(1);
    }
    let mut contents: HashMap<Guid, Content> = HashMap::new();
    let mut notes: Vec<String> = Vec::new();
    for scene in scenes {
        let involved = controllers::involved(scene);
        for t in &scene.tracks {
            let Some(file) = &t.file else { continue };
            // Values alone need the model where something else moves it.
            let swings = physics && matches!(t.kind, TrackKind::Model(_));
            let needed = (format != Format::Json || swings) && is_shown(scene, t);
            if !needed && !involved.contains(&t.guid) {
                continue;
            }
            let mut left_out = |what: &str| notes.push(format!("{}: {what}", t.name));
            if let TrackKind::Other(kind) = &t.kind {
                left_out(&format!("tracks of the kind {kind} are not drawn"));
            }
            if contents.contains_key(file) {
                continue;
            }
            let content = match t.kind {
                TrackKind::Image => {
                    Content::Picture(open_picture(&file_of(&animation, project, t)?)?)
                }
                TrackKind::Pictures { guide: true, .. } => {
                    left_out("a guide for drawing is not part of the picture");
                    continue;
                }
                TrackKind::Pictures { .. } => {
                    let folder = file_of(&animation, project, t)?;
                    let all = place::numbered(&folder, &["png"])?;
                    if all.is_empty() {
                        return Err(format!("{}: no PNG files", folder.display()).into());
                    }
                    Content::Pictures(all)
                }
                TrackKind::Model(_) => {
                    let scene = scene::Scene::open(&file_of(&animation, project, t)?)?;
                    let textures = match format {
                        Format::Json => Vec::new(),
                        _ => scene.textures()?,
                    };
                    Content::Model(Box::new(scene), textures)
                }
                _ => continue,
            };
            contents.insert(file.clone(), content);
        }
    }
    let area = framing
        .fixed()?
        .unwrap_or([0.0, 0.0, scene.width as f32, scene.height as f32]);
    let width = framing.width.unwrap_or(match format {
        Format::Sheet if frames.len() > 1 => 320,
        Format::Sheet | Format::Video | Format::Folder => scene.width as usize,
        _ => 480.min(scene.width as usize),
    });
    let scale = width as f32 / area[2];
    let size = [width, (area[3] * scale).round().max(1.0) as usize];
    let rate = match format {
        Format::Sheet => scene.fps,
        _ => fps,
    };
    let mut playing = Playing {
        animation: &animation,
        contents: &contents,
        size,
        physics: physics.then_some(rate),
        notes,
    };
    let looped = scene.loops || scene.loop_keys;
    // A part of a scene looks as it does in the whole one: physics comes from its beginning.
    let step = scene.fps / rate;
    let before = match physics && first > usual[0] {
        true => ((first - usual[0]) / step - 1e-6).ceil() as usize,
        false => 0,
    };
    let begin = first - before as f64 * step;
    let end = if before > 0 { last.max(usual[1]) } else { last };
    let mut stage = playing.stage(scene, [begin, end], looped)?;
    for i in 0..before {
        stage.go(begin + i as f64 * step, true);
    }
    let notes = playing.notes;
    if format == Format::Json {
        let moved = frames.iter().map(|f| {
            stage.go(*f, true);
            let moved = std::mem::take(&mut stage.moved);
            (moved, std::mem::take(&mut stage.swung))
        });
        let moved: Vec<_> = moved.collect();
        let given = |t: &Track, id: &str, i: usize| {
            let (moved, swung) = &moved[i];
            let Some(Content::Model(m, _)) = contents.get(t.file.as_ref()?) else {
                return None;
            };
            let ids = m.model.moc().ids(Sec::ParameterId);
            let place = ids.iter().position(|p| p == id)?;
            let v = match swung.get(&t.guid) {
                Some(all) => all.get(place),
                None => moved.get(&t.guid)?.get(&place),
            };
            v.map(|v| f64::from(*v))
        };
        let mut data = report.clone();
        data["tracks"] = curves(scene, &frames, &given);
        std::fs::write(out, format!("{data:#}\n"))?;
        if !notes.is_empty() {
            report["notes"] = json!(notes);
        }
        return Ok(report);
    }

    let background = framing.background.unwrap_or(match format {
        Format::Gif | Format::Video => Some([255; 3]),
        _ => None,
    });
    let view = [scale, 0.0, 0.0, scale, -area[0] * scale, -area[1] * scale];
    let draw = |stage: &mut Stage, frame: f64, physics: bool| -> Outcome<Image> {
        stage.go(frame, physics);
        let image = stage.draw(&view, frame)?;
        Ok(match background {
            Some(b) => image.on(b),
            None => image,
        })
    };
    // A GIF takes its colors from some frames; these do not move physics on.
    let mut examples = Vec::new();
    if format == Format::Gif {
        for f in frames.iter().step_by(frames.len().div_ceil(4)) {
            examples.push(draw(&mut stage, *f, false)?);
        }
    }
    let mut heard = Vec::new();
    if format == Format::Video {
        let mut listener = Listener {
            animation: &animation,
            project,
            fps: scene.fps,
            first,
            heard,
        };
        listener.listen(scene, 0.0, [first, last + 1.0])?;
        heard = listener.heard;
    }
    let mut movie = Movie::create(
        out,
        format,
        size,
        frames.len(),
        fps as f32,
        &examples,
        &heard,
    )?;
    let mut now = first;
    for f in &frames {
        // Physics needs the frames between the moments of a sheet, too.
        while format == Format::Sheet && physics && now + 1.0 < *f {
            now += 1.0;
            stage.go(now, true);
        }
        now = *f;
        movie.add(&draw(&mut stage, *f, true)?)?;
    }
    let (size, columns) = movie.finish(size)?;
    report["width"] = json!(size[0]);
    report["height"] = json!(size[1]);
    if let Some(c) = columns {
        report["columns"] = json!(c);
        report["shown"] = json!(frames);
    }
    if !heard.is_empty() {
        report["sounds"] = json!(heard.len());
    }
    if !notes.is_empty() {
        report["notes"] = json!(notes);
    }
    report["milliseconds"] = json!(started.elapsed().as_millis() as u64);
    Ok(report)
}

// --- What a project contains ---------------------------------------------------------

/// Tracks and curves of the scenes of a project. Keys have the form that
/// `set_keys` takes.
pub fn list(project: &Path, options: &[&str]) -> Outcome<Value> {
    let animation = Project::read(&std::fs::read(project)?)?.animation()?;
    let (mut wanted, mut track, mut text, mut keys) = (None, None, None, false);
    let mut options = Options::new(options);
    while let Some(name) = options.name() {
        match name {
            "--scene" => wanted = Some(options.value(name)?),
            "--track" => track = Some(options.value(name)?),
            "--text" => text = Some(options.value(name)?.to_lowercase()),
            "--keys" => keys = true,
            _ => return Err(format!("unknown option {name} for a .can3").into()),
        }
    }
    let scenes: Vec<&Scene> = match wanted {
        Some(_) => vec![find(&animation, wanted)?],
        None => animation.scenes.iter().collect(),
    };
    if let Some(name) = track
        && !scenes
            .iter()
            .any(|s| s.tracks.iter().any(|t| t.name == name))
    {
        return Err(format!("there is no track {name:?}").into());
    }
    let one = |s: &&Scene| {
        let tracks = s.tracks.iter().filter(|t| t.parent.is_some());
        let tracks = tracks.filter(|t| track.is_none_or(|name| t.name == name));
        let tracks = tracks.map(|t| {
            let mut out = crate::info_track(&animation, t);
            let group = t.parent.as_ref();
            let group = group.and_then(|p| s.tracks.iter().find(|t| t.guid == *p));
            if let Some(g) = group.filter(|g| g.parent.is_some()) {
                out["group"] = json!(g.name);
            }
            out["frames"] = json!([t.start, t.start + t.duration - 1]);
            if t.file.is_some() {
                out["file"] = match file_of(&animation, project, t) {
                    Ok(path) => json!(path),
                    Err(e) => json!({ "error": e.to_string() }),
                };
            }
            for (name, on) in [
                ("hidden", !t.visible),
                ("solo", t.solo),
                ("mute", t.mute),
                ("locked", t.locked),
            ] {
                if on {
                    out[name] = json!(true);
                }
            }
            if !t.events.is_empty() {
                out["events"] = json!(t.events);
            }
            let list = list_controllers(s, t);
            if !list.is_empty() {
                out["controllers"] = Value::Object(list);
            }
            if let TrackKind::Model(m) = &t.kind
                && !m.forms.all.is_empty()
            {
                out["forms"] = list_forms(&m.forms);
            }
            let curves = track_curves(t, text.as_deref(), keys);
            out["curves"] = Value::Object(curves);
            out
        });
        let mut out = crate::info_scene(&animation, s);
        out["tracks"] = tracks.collect();
        if !s.markers.is_empty() {
            out["markers"] = json!(s.markers);
        }
        out
    };
    Ok(json!({ "scenes": scenes.iter().map(one).collect::<Value>() }))
}

/// Objects with own looks at some frames.
fn list_forms(forms: &Forms) -> Value {
    let one = |f: &ObjectForms| {
        let frames: Vec<i32> = f.keys.iter().map(|k| k.0).collect();
        let mut out = json!({ "object": f.id(), "name": f.name, "frames": frames });
        if !f.local {
            out["on_canvas"] = json!(true);
        }
        let ways = || f.time.keys.iter().map(|k| k.curve.name());
        if ways().any(|c| c != "linear") {
            out["curves"] = ways().collect();
        }
        if !forms.active {
            out["shown"] = json!(false);
        }
        out
    };
    forms.all.iter().map(one).collect()
}

/// Points and lines that follow something, by their names.
fn list_controllers(scene: &Scene, t: &Track) -> Map<String, Value> {
    let TrackKind::Model(m) = &t.kind else {
        return Map::new();
    };
    let all = &m.controllers;
    let one = |c: &controllers::Controller| {
        let points: Vec<_> = c.points.iter().filter_map(|p| all.point(p)).collect();
        let mut out = json!({ "curve": format!("{}{}", controllers::BLEND, c.guid) });
        for (p, [mesh, at]) in points.iter().zip([["mesh", "at"], ["to_mesh", "to"]]) {
            out[mesh] = json!(p.mesh);
            out[at] = json!(p.home);
        }
        if !c.parameters.is_empty() {
            out["parameters"] = json!(c.parameters);
        }
        if c.alone {
            out["alone"] = json!(true);
        }
        if let Some(target) = &c.target {
            let track = scene.tracks.iter().find(|t| t.guid == target.track);
            let name = track.and_then(|t| match &t.kind {
                TrackKind::Model(m) => m.controllers.get(&target.controller),
                _ => None,
            });
            out["follows"] = json!(name.map(|c| &c.name));
            if let Some(track) = track.filter(|o| o.guid != t.guid) {
                out["follows_track"] = json!(track.name);
            }
            for (name, on) in [("before", target.before), ("after", target.after)] {
                if !on {
                    out[name] = json!(false);
                }
            }
            let mut turns = scene.turns.iter();
            let turn = turns.find(|t| t.controllers.contains(&c.guid));
            out["enabled"] = json!(turn.is_some_and(|t| t.enabled));
        }
        (c.name.clone(), out)
    };
    all.all.iter().map(one).collect()
}

fn round(v: f64) -> f64 {
    (v * 1e6).round() / 1e6
}

fn track_curves(t: &Track, text: Option<&str>, all_keys: bool) -> Map<String, Value> {
    use l2d_project::animation::{Attribute, Curve, PointCurve};
    let mut out = Map::new();
    let fits = |id: &str, name: &str| {
        text.is_none_or(|t| [id, name].iter().any(|v| v.to_lowercase().contains(t)))
    };
    let mut add = |a: &Attribute, kind: &str| {
        let id = short_id(&a.id);
        // Without keys only what somebody asked for, or what is not as usual.
        if !fits(id, &a.name) || (a.keys.is_empty() && text.is_none() && kind != "placement") {
            return;
        }
        let mut about = json!({ "kind": kind, "name": a.name, "range": a.range.map(round) });
        if a.keys.is_empty() {
            about["value"] = json!(round(a.base));
        } else if all_keys {
            let key = |(i, k): (usize, &l2d_project::animation::Key)| {
                if k.curve != Curve::Bezier && (i == 0 || a.keys[i - 1].curve != Curve::Bezier) {
                    return json!([k.frame, round(k.value), k.curve.name()]);
                }
                let handle = |h: l2d_project::animation::Handle| {
                    json!([round(f64::from(h.frame)), round(h.value)])
                };
                json!({
                    "frame": k.frame, "value": round(k.value), "curve": k.curve.name(),
                    "before": handle(k.before), "after": handle(k.after),
                })
            };
            about["keys"] = a.keys.iter().enumerate().map(key).collect();
        } else {
            let values = || a.keys.iter().map(|k| k.value);
            about["key_count"] = json!(a.keys.len());
            about["key_frames"] = json!([a.keys[0].frame, a.keys[a.keys.len() - 1].frame]);
            about["key_values"] = json!([
                round(values().fold(f64::INFINITY, f64::min)),
                round(values().fold(f64::NEG_INFINITY, f64::max)),
            ]);
        }
        if kind != "placement" || !a.keys.is_empty() || text.is_some() {
            out.insert(id.to_owned(), about);
        } else {
            out.insert(id.to_owned(), json!({ "value": round(a.base) }));
        }
    };
    if let TrackKind::Model(m) = &t.kind {
        m.parameters.iter().for_each(|a| add(a, "parameter"));
        m.parts.iter().for_each(|a| add(a, "part"));
        for e in [&m.eye_blink, &m.lip_sync].into_iter().flatten() {
            add(&e.main, "effect");
            e.level.iter().for_each(|a| add(a, "effect"));
        }
    }
    if let TrackKind::Pictures { number, .. } = &t.kind {
        add(number, "effect");
    }
    if let TrackKind::Scene(i) = &t.kind {
        i.remap.iter().for_each(|a| add(a, "effect"));
    }
    if let Some(p) = &t.placement {
        for a in [&p.scale[0], &p.scale[1], &p.rotate, &p.shear, &p.opacity] {
            add(a, "placement");
        }
        let mut point = |id: &str, c: &PointCurve| {
            if !fits(id, "") {
                return;
            }
            let about = match c.keys.is_empty() {
                true => json!({ "value": c.base.map(round) }),
                false => {
                    let keys = c.keys.iter().map(|(f, v)| json!([f, v.map(round)]));
                    json!({ "kind": "placement", "keys": keys.collect::<Value>() })
                }
            };
            out.insert(id.to_owned(), about);
        };
        point("xy", &p.at);
        point("anchor", &p.anchor);
        if !p.steps.is_empty() && fits("frameStep", "") {
            out.insert("frameStep".into(), json!({ "keys": p.steps }));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use l2d_edit::animation::{Animator, Target, ops};

    use super::*;

    #[test]
    fn values_have_what_physics_moves() {
        let samples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../re-cache/samples");
        let model = samples.join("proj/hiyori_en/hiyori_free/hiyori_free_t08.cmo3");
        if !model.exists() {
            eprintln!("no sample, skipped");
            return;
        }
        let dir = std::env::temp_dir().join(format!("l2d-values-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (scene, out) = (dir.join("scene.can3"), dir.join("values.json"));
        let mut a = Animator::new(Target::Unity).unwrap();
        let script = json!([
            {"do": "create_scene", "name": "one", "model": model, "length": 31},
            {"do": "set_keys", "keys": {"ParamAngleX": [[0, 0], [10, 30], [20, -30], [30, 0]]}},
        ]);
        ops::run(&mut a, &script).unwrap();
        std::fs::write(&scene, a.write(None).unwrap()).unwrap();
        let values = |options: &[&str]| {
            run(&scene, &out, options).unwrap();
            let v: Value = serde_json::from_slice(&std::fs::read(&out).unwrap()).unwrap();
            let tracks = v["tracks"].as_object().unwrap().clone();
            tracks.values().next().unwrap().as_object().unwrap().clone()
        };
        let (still, swinging) = (values(&[]), values(&["--physics"]));
        let part = values(&["--physics", "--range", "17,25"]);
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(!still.contains_key("ParamHairFront"));
        let hair = swinging["ParamHairFront"].as_array().unwrap();
        assert!(
            hair.iter().any(|v| v.as_f64().unwrap().abs() > 0.05),
            "{hair:?}"
        );
        // A part is the same as in the whole scene.
        assert_eq!(part["ParamHairFront"].as_array().unwrap(), &hair[17..=25]);
        // What has keys stays as it is.
        assert_eq!(still["ParamAngleX"].as_array().unwrap().len(), hair.len());
        for (a, b) in still["ParamAngleX"]
            .as_array()
            .unwrap()
            .iter()
            .zip(swinging["ParamAngleX"].as_array().unwrap())
        {
            assert!((a.as_f64().unwrap() - b.as_f64().unwrap()).abs() < 1e-3);
        }
    }
}
