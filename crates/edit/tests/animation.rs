//! Animation projects: made anew, changed, and against the samples.

mod common;

use std::path::PathBuf;

use common::{FREE, REN, sample};
use l2d_edit::Error;
use l2d_edit::animation::{Animator, Target, ops};
use l2d_project::Project;
use l2d_project::animation::{Animation, Attribute, ModelTrack, Scene, TrackKind};
use l2d_project::motion::{Settings, motion3};
use serde_json::{Value, json};

const REN_SCENES: &str = "proj/ren_en/ren_t01.can3";

fn path(name: &str) -> Option<PathBuf> {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../re-cache/samples");
    let path = PathBuf::from(folder).join(name);
    path.is_file().then_some(path)
}

fn open(name: &str) -> Option<Animator> {
    let (path, data) = (path(name)?, sample(name)?);
    Some(Animator::open(&data, Some(&path)).unwrap())
}

fn run(a: &mut Animator, op: Value) -> Result<Value, Error> {
    ops::run(a, &op).map(|mut v| v.remove(0))
}

/// What a file of the project contains.
fn view(a: &mut Animator) -> Animation {
    Project::read(&a.write(None).unwrap())
        .unwrap()
        .animation()
        .unwrap()
}

fn model(s: &Scene) -> &ModelTrack {
    let mut all = s.tracks.iter();
    all.find_map(|t| match &t.kind {
        TrackKind::Model(m) => Some(&**m),
        _ => None,
    })
    .unwrap()
}

fn curve<'a>(s: &'a Scene, id: &str) -> &'a Attribute {
    let m = model(s);
    let mut all = m.parameters.iter().chain(&m.parts);
    all.find(|a| a.id.ends_with(&format!("_{id}"))).unwrap()
}

/// A new track has the same curves as the one that the reference made for the
/// same model.
#[test]
fn a_new_track_is_like_one_of_the_reference() {
    let (Some(sample), Some(file)) = (open(REN_SCENES), path(REN)) else {
        return;
    };
    let mut a = Animator::new(Target::Unity).unwrap();
    let scene = json!({"do": "create_scene", "name": "idle", "model": file, "length": 120,
        "fps": 60, "fade_in": 0.5, "tag": "Idle"});
    run(&mut a, scene).unwrap();
    let (new, old) = (view(&mut a), sample.view().unwrap());
    let (s, t) = (&new.scenes[0], &old.scenes[0]);
    assert_eq!(
        (s.name.as_str(), s.tag.as_str(), s.fps),
        ("idle", "Idle", 60.0)
    );
    assert_eq!(
        (s.duration, s.workspace, s.fade_in),
        (119, [0, 119], Some(500))
    );
    assert!(s.restricted && s.export);
    let about = |a: &Attribute| (a.id.clone(), a.name.clone(), a.range, a.base);
    let list = |l: &[Attribute]| l.iter().map(about).collect::<Vec<_>>();
    let (m, o) = (model(s), model(t));
    assert_eq!(list(&m.parameters), list(&o.parameters));
    assert_eq!(list(&m.parts), list(&o.parts));
    for (a, b) in [(&m.eye_blink, &o.eye_blink), (&m.lip_sync, &o.lip_sync)] {
        let (a, b) = (a.as_ref().unwrap(), b.as_ref().unwrap());
        assert_eq!(a.parameters, b.parameters);
        assert_eq!(
            (a.scale, a.base, a.invert, a.relative),
            (b.scale, b.base, b.invert, b.relative)
        );
        assert_eq!((&a.main.id, a.main.range), (&b.main.id, b.main.range));
    }
    // It lies in the middle and is found again.
    let track = &s.tracks[1];
    let p = track.placement.as_ref().unwrap();
    assert_eq!(
        p.at.base,
        [f64::from(s.width) / 2.0, f64::from(s.height) / 2.0]
    );
    assert_eq!(new.files.len(), 1);
    assert_eq!(Some(&new.files[0].0), track.file.as_ref());
    assert!(PathBuf::from(&new.files[0].1).is_file());
}

/// The copies of keys around a looping scene are those that the reference
/// stored.
#[test]
fn copies_of_a_looping_scene_are_those_of_the_reference() {
    let Some(mut a) = open(REN_SCENES) else {
        return;
    };
    let old = a.view().unwrap();
    let s = &old.scenes[0];
    assert!(s.loop_keys);
    // Setting the present length makes them anew.
    let same = json!({"do": "change_scene", "scene": "#1", "length": s.duration + 1});
    run(&mut a, same).unwrap();
    let new = view(&mut a);
    let mut count = 0;
    let (m, o) = (model(&new.scenes[0]), model(s));
    for (x, y) in m.parameters.iter().zip(&o.parameters) {
        assert_eq!(x.keys.len(), y.keys.len(), "{}", x.id);
        for (k, l) in x.keys.iter().zip(&y.keys) {
            assert_eq!((k.frame, k.value, k.curve), (l.frame, l.value, l.curve));
            assert!((k.after.value - l.after.value).abs() < 1e-9 || k == x.keys.last().unwrap());
            count += 1;
        }
    }
    assert!(count > 500, "{count}");
    // A changed key changes its copies.
    let whole = s.duration + 1;
    let set = json!({"do": "set_keys", "scene": "#1", "keys": {"ParamAngleX": [[17, 12.5]]}});
    run(&mut a, set).unwrap();
    let new = view(&mut a);
    let c = curve(&new.scenes[0], "ParamAngleX");
    for f in [17 - whole, 17, 17 + whole] {
        assert!(c.keys.iter().any(|k| k.frame == f && k.value == 12.5));
    }
    let outside = json!({"do": "set_keys", "scene": "#1", "keys": {"ParamAngleX": [[whole, 1]]}});
    assert!(run(&mut a, outside).is_err());
}

#[test]
fn motions_come_back_from_their_files() {
    let (Some(a), Some(file)) = (open(REN_SCENES), path(REN)) else {
        return;
    };
    let folder = std::env::temp_dir().join(format!("l2d-animation-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let old = a.view().unwrap();
    let export = |s: &Scene| {
        let mut all = s.tracks.iter();
        let track = all.find(|t| matches!(t.kind, TrackKind::Model(_))).unwrap();
        motion3(s, track, &Settings::default()).unwrap().value
    };
    let mut new = Animator::new(Target::Unity).unwrap();
    for (i, s) in old.scenes.iter().enumerate() {
        let want = export(s);
        let motion = folder.join(format!("{i}.motion3.json"));
        std::fs::write(&motion, want.to_string()).unwrap();
        let name = format!("{} {i}", s.name);
        let create = json!({"do": "create_scene", "name": name, "model": file});
        run(&mut new, create).unwrap();
        let import = json!({"do": "import_motion", "scene": name, "file": motion});
        let answer = run(&mut new, import).unwrap();
        assert_eq!(answer["unknown"], json!([]));
        assert_eq!(answer["notes"], json!([]));
        let got = export(&view(&mut new).scenes[i]);
        assert_eq!(got["Meta"]["Duration"], want["Meta"]["Duration"]);
        for c in want["Curves"].as_array().unwrap() {
            let mut all = got["Curves"].as_array().unwrap().iter();
            let same = |d: &&Value| d["Id"] == c["Id"] && d["Target"] == c["Target"];
            let Some(d) = all.find(same) else {
                panic!("{i}: no curve {}", c["Id"]);
            };
            let (x, y) = (
                c["Segments"].as_array().unwrap(),
                d["Segments"].as_array().unwrap(),
            );
            assert_eq!(x.len(), y.len(), "{i} {}", c["Id"]);
            for (v, w) in x.iter().zip(y) {
                let off = (v.as_f64().unwrap() - w.as_f64().unwrap()).abs();
                assert!(off < 0.0021, "{i} {}: {v} {w}", c["Id"]);
            }
        }
    }
    // Another rate: the same time.
    let keep = json!([
        {"do": "create_scene", "name": "slow", "model": file, "fps": 30, "length": 2},
        {"do": "import_motion", "scene": "slow", "file": folder.join("0.motion3.json"), "keep_rate": true}
    ]);
    ops::run(&mut new, &keep).unwrap();
    let all = view(&mut new);
    let slow = all.scenes.last().unwrap();
    let first = &old.scenes[0];
    assert!((f64::from(slow.duration) - f64::from(first.duration) / 2.0).abs() <= 1.0);
    let (x, y) = (
        curve(slow, "ParamBodyAngleX"),
        curve(first, "ParamBodyAngleX"),
    );
    for i in 0..=slow.duration {
        let off = (x.value(f64::from(i)) - y.value(f64::from(2 * i))).abs();
        assert!(off < 0.5, "{i}: {off}");
    }
    std::fs::remove_dir_all(folder).unwrap();
}

/// A cut: the place jumps, although the file only knows gliding places.
#[test]
fn places_jump() {
    let mut a = Animator::new(Target::Unity).unwrap();
    let script = json!([
        {"do": "create_scene", "name": "one", "size": [400, 300], "length": 61},
        {"do": "create_scene", "name": "film", "size": [400, 300], "length": 61},
        {"do": "add_scene", "scene": "film", "shows": "one", "name": "shot"},
        {"do": "set_keys", "scene": "film", "track": "shot", "keys": {
            "xy": [[0, [100, 50], "step"], [20, [300, 80], "step"], [21, [10, 20], "inverse_step"],
                [40, [200, 200]], [60, [100, 200], "step"]],
        }},
    ]);
    ops::run(&mut a, &script).unwrap();
    let all = view(&mut a);
    let film = all.scenes.iter().find(|s| s.name == "film").unwrap();
    let shot = film.tracks.iter().find(|t| t.name == "shot").unwrap();
    let at = &shot.placement.as_ref().unwrap().at;
    for (frames, place) in [
        (0..20, [100.0, 50.0]),
        (20..21, [300.0, 80.0]),
        (21..22, [10.0, 20.0]),
        (22..41, [200.0, 200.0]),
        (60..61, [100.0, 200.0]),
    ] {
        for f in frames {
            let [x, y] = at.value(f64::from(f));
            let off = (x - place[0]).abs().max((y - place[1]).abs());
            assert!(off < 1e-3, "{f}: {x}, {y}");
        }
    }
    let middle = at.value(50.0)[0];
    assert!(middle > 110.0 && middle < 190.0, "{middle}");
    for wrong in [
        json!([0, [1, 2], "linear"]),
        json!([0, [1, 2], "bezier"]),
        json!({"frame": 0, "value": [1, 2], "after": [3, 4]}),
    ] {
        let one =
            json!({"do": "set_keys", "scene": "film", "track": "shot", "keys": {"xy": [wrong]}});
        assert!(run(&mut a, one).is_err(), "{wrong}");
    }
}

#[test]
fn keys_scenes_and_tracks() {
    let Some(file) = path(FREE) else { return };
    let mut a = Animator::new(Target::Unity).unwrap();
    let script = json!([
        {"do": "create_scene", "name": "one", "model": file, "length": 61},
        {"do": "set_keys", "keys": {
            "ParamAngleX": [[0, 0], [20, 30], [40, -30], [60, 0]],
            "ParamAngleY": [[0, 0, "linear"], [60, 12]],
            "ParamBodyAngleX": [[0, 10], [60, -10, "bezier"]],
            "PartArmA": [[10, 0.5], [30, 1]],
            "xy": [[0, [100, 200]], [30, [300, 200]], [60, [300, 500]]],
            "frameStep": [[0, 2]],
        }},
        {"do": "copy_keys", "curves": ["ParamAngleX"], "frames": [0, 40], "at": 10,
            "rename": {"ParamAngleX": "ParamAngleZ"}},
        {"do": "move_keys", "curves": ["ParamAngleX"], "frames": [20, 40], "by": 5, "raise": -1},
        {"do": "stretch_keys", "curves": ["ParamAngleY"], "frames": [0, 60], "to": [0, 30], "reverse": true},
        {"do": "set_event", "frame": 30, "text": "clap & go"},
        {"do": "set_marker", "frame": 12, "text": "here"},
        {"do": "copy_scene", "name": "two"},
        {"do": "add_group", "scene": "two", "name": "all"},
        {"do": "change_track", "scene": "two", "group": "all", "start": 5, "length": 20},
        {"do": "move_track", "scene": "two", "track": "all", "by": 3},
        {"do": "change_scene", "scene": "one", "length": 91, "loops": true, "index": 1},
    ]);
    let answers = ops::run(&mut a, &script).unwrap();
    assert_eq!(answers[2], json!({"curves": 1, "missing": []}));
    assert_eq!(answers[3], json!({"keys": 2}));
    let all = view(&mut a);
    assert_eq!(all.scenes[1].name, "one");
    let s = &all.scenes[1];
    let keys = |id: &str| -> Vec<(i32, f64)> {
        curve(s, id)
            .keys
            .iter()
            .map(|k| (k.frame, k.value))
            .collect()
    };
    assert_eq!(
        keys("ParamAngleX"),
        [(0, 0.0), (25, 29.0), (45, -30.0), (60, 0.0)]
    );
    assert_eq!(keys("ParamAngleZ"), [(10, 0.0), (30, 30.0), (50, -30.0)]);
    assert_eq!(keys("ParamAngleY"), [(0, 12.0), (30, 0.0)]);
    assert_eq!(keys("PartArmA"), [(10, 0.5), (30, 1.0)]);
    let step = l2d_project::animation::Curve::Step;
    assert_eq!(curve(s, "PartArmA").keys[0].curve, step);
    assert_eq!((s.duration, s.loops, s.tracks[1].duration), (90, true, 91));
    assert_eq!(s.markers[&12], "here");
    assert_eq!(s.tracks[1].events[&30], "clap & go");
    let place = s.tracks[1].placement.as_ref().unwrap();
    assert_eq!(place.at.value(30.0), [300.0, 200.0]);
    assert!(place.at.value(15.0)[0] > 150.0 && place.at.value(15.0)[0] < 250.0);
    assert_eq!((place.frame(7.0), place.frame(8.5)), (6.0, 8.0));

    // The copy has its own identity, and moved with its group.
    let t = &all.scenes[0];
    assert_eq!(t.name, "two");
    let find = |name: &str| t.tracks.iter().find(|x| x.name == name).unwrap();
    let inside = t
        .tracks
        .iter()
        .find(|x| matches!(x.kind, TrackKind::Model(_)))
        .unwrap();
    assert_ne!(inside.guid, s.tracks[1].guid);
    assert_eq!(inside.parent.as_ref(), Some(&find("all").guid));
    assert_eq!((inside.start, inside.duration), (8, 20));
    assert_eq!(curve(t, "ParamAngleY").keys[1].frame, 33);
    assert_eq!(inside.events[&33], "clap & go");
    assert_eq!(all.files.len(), 1);

    for wrong in [
        json!({"do": "set_keys", "keys": {"ParamAngleX": [[0, 0]]}}),
        json!({"do": "set_keys", "scene": "one", "keys": {"ParamAngleX": [[0, 99]]}}),
        json!({"do": "set_keys", "scene": "one", "keys": {"ParamNothing": [[0, 0]]}}),
        json!({"do": "set_keys", "scene": "one", "keys": {"xy": [[0, 5]]}}),
        json!({"do": "change_track", "scene": "two", "track": "all", "group": "all"}),
        json!({"do": "set_values", "scene": "one", "values": {"ParamAngleX": 3}}),
    ] {
        assert!(run(&mut a, wrong.clone()).is_err(), "{wrong}");
    }
    run(
        &mut a,
        json!({"do": "delete_track", "scene": "two", "track": "all"}),
    )
    .unwrap();
    run(&mut a, json!({"do": "delete_scene", "scene": "one"})).unwrap();
    let all = view(&mut a);
    assert_eq!(
        (
            all.scenes.len(),
            all.scenes[0].tracks.len(),
            all.files.len()
        ),
        (1, 1, 0)
    );
}

#[test]
fn another_model_keeps_the_keys() {
    let (Some(free), Some(ren)) = (path(FREE), path(REN)) else {
        return;
    };
    let mut a = Animator::new(Target::Sdk).unwrap();
    let script = json!([
        {"do": "create_scene", "name": "s", "model": free},
        {"do": "set_keys", "keys": {
            "ParamAngleX": [[0, 0], [20, 30]], "ParamHairAhoge": [[0, 0], [20, 5]]}},
        {"do": "replace_model", "file": ren},
    ]);
    let answers = ops::run(&mut a, &script).unwrap();
    assert_eq!(answers[2], json!({"lost": ["ParamHairAhoge"]}));
    let mut fresh = Animator::new(Target::Sdk).unwrap();
    run(
        &mut fresh,
        json!({"do": "create_scene", "name": "s", "model": ren}),
    )
    .unwrap();
    let (x, y) = (view(&mut a), view(&mut fresh));
    let ids = |v: &Animation| -> Vec<(String, [f64; 2], f64)> {
        let m = model(&v.scenes[0]);
        let all = m.parameters.iter().chain(&m.parts);
        all.map(|a| (a.id.clone(), a.range, a.base)).collect()
    };
    assert_eq!(ids(&x), ids(&y));
    assert_eq!(curve(&x.scenes[0], "ParamAngleX").keys.len(), 2);
    assert_eq!(x.files.len(), 1);
    assert!(!x.scenes[0].restricted);
}

/// Baked effects and physics give the same poses as playing them.
#[test]
fn computed_keys() {
    let Some(free) = path(FREE) else { return };
    let folder = std::env::temp_dir().join(format!("l2d-voice-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    // One second of silence, one of a tone.
    let rate = 8000u32;
    let tone = |i: u32| {
        if i < rate {
            0.0
        } else {
            (f64::from(i) * 0.3).sin() * 9000.0
        }
    };
    let body: Vec<u8> = (0..2 * rate)
        .flat_map(|i| (tone(i) as i16).to_le_bytes())
        .collect();
    let mut wav = b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0".to_vec();
    wav.extend(rate.to_le_bytes());
    wav.extend((rate * 2).to_le_bytes());
    wav.extend([2, 0, 16, 0]);
    wav.extend(b"data");
    wav.extend((body.len() as u32).to_le_bytes());
    wav.extend(body);
    let voice = folder.join("voice.wav");
    std::fs::write(&voice, wav).unwrap();

    let mut a = Animator::new(Target::Unity).unwrap();
    let script = json!([
        {"do": "create_scene", "name": "talk", "model": free, "length": 151, "fps": 30},
        {"do": "add_sound", "file": voice, "start": 30},
        {"do": "lip_sync"},
        {"do": "blink", "pause": [1, 2]},
        {"do": "set_keys", "keys": {"ParamAngleX": [[0, 0], [30, 30], [60, -30], [90, 0]],
            "ParamEyeLOpen": [[0, 1], [150, 0.6]]}},
    ]);
    let answers = ops::run(&mut a, &script).unwrap();
    assert_eq!(answers[1]["frames"], 60);
    let blinks = answers[3]["at"].as_array().unwrap();
    assert!((2..=4).contains(&blinks.len()), "{blinks:?}");
    let before = view(&mut a);
    let s = &before.scenes[0];
    let m = model(s);
    let mouth = curve(s, "ParamMouthOpenY");
    assert!(
        m.parameter(mouth, 50.0) < 0.05,
        "{}",
        m.parameter(mouth, 50.0)
    );
    assert!(
        m.parameter(mouth, 75.0) > 0.5,
        "{}",
        m.parameter(mouth, 75.0)
    );
    let eye = curve(s, "ParamEyeLOpen");
    let closed = blinks[0].as_f64().unwrap() + 2.0;
    assert!(m.parameter(eye, closed) < 0.05 && m.parameter(eye, 0.0) == 1.0);

    let baked = run(&mut a, json!({"do": "bake_effects"})).unwrap();
    assert!(
        baked["parameters"].as_array().unwrap().len() >= 3,
        "{baked}"
    );
    let physics = run(&mut a, json!({"do": "bake_physics"})).unwrap();
    assert!(
        physics["parameters"].as_array().unwrap().len() > 3,
        "{physics}"
    );
    let after = view(&mut a);
    let n = model(&after.scenes[0]);
    assert!(n.eye_blink.as_ref().unwrap().main.keys.is_empty());
    for id in ["ParamMouthOpenY", "ParamEyeLOpen", "ParamEyeROpen"] {
        for f in 0..=150 {
            let f = f64::from(f);
            let off = (m.parameter(curve(s, id), f) - curve(&after.scenes[0], id).value(f)).abs();
            assert!(off < 0.01, "{id} at {f}: {off}");
        }
    }
    // Hair swings behind the head and comes to rest.
    let hair = curve(&after.scenes[0], "ParamHairFront");
    let far = (0..=150)
        .map(|f| hair.value(f64::from(f)).abs())
        .fold(0.0, f64::max);
    assert!((0.1..0.3).contains(&far), "{far}");
    assert!(hair.keys.len() < 60, "{}", hair.keys.len());
    std::fs::remove_dir_all(folder).unwrap();
}

/// Scenes of another project look the same here.
#[test]
fn scenes_of_another_project() {
    let (Some(a), Some(file), Some(free)) = (open(REN_SCENES), path(REN_SCENES), path(FREE)) else {
        return;
    };
    let old = a.view().unwrap();
    let names: Vec<&str> = old.scenes.iter().map(|s| s.name.as_str()).collect();
    let mut b = Animator::new(Target::Unity).unwrap();
    let script = json!([
        {"do": "create_scene", "name": "own", "model": free},
        {"do": "import_scenes", "file": file},
        {"do": "import_scenes", "file": file, "scenes": ["#2"]},
    ]);
    let answers = ops::run(&mut b, &script).unwrap();
    assert_eq!(answers[1], json!({"scenes": names}));
    let new = view(&mut b);
    assert_eq!(new.scenes.len(), old.scenes.len() + 2);
    assert_eq!(new.files.len(), 2);
    let twice = [(1, 0), (2, 1), (old.scenes.len() + 1, 1)];
    for (i, k) in twice {
        let (x, y) = (&new.scenes[i], &old.scenes[k]);
        assert_ne!(x.guid, y.guid);
        assert_eq!(
            (x.duration, x.fps, x.loops, x.width),
            (y.duration, y.fps, y.loops, y.width)
        );
        assert_eq!(x.tracks.len(), y.tracks.len());
        // The group around everything is always the same one.
        assert_eq!(x.tracks[0].guid, y.tracks[0].guid);
        assert_ne!(x.tracks[1].guid, y.tracks[1].guid);
        assert_eq!(x.tracks[1].parent, y.tracks[1].parent);
        assert_eq!(x.tracks[1].placement, y.tracks[1].placement);
        assert_eq!(model(x), model(y));
        assert!(
            new.files
                .iter()
                .any(|(g, _)| Some(g) == x.tracks[1].file.as_ref())
        );
    }
    assert_ne!(new.scenes[2].guid, new.scenes[old.scenes.len() + 1].guid);
    // Nothing else is lost or mixed up: written again, they are the same.
    let count = |a: &mut Animator, scene: &str| {
        let mut one = Animator::new(Target::Unity).unwrap();
        let folder = std::env::temp_dir().join(format!("l2d-scenes-{}.can3", std::process::id()));
        std::fs::write(&folder, a.write(None).unwrap()).unwrap();
        let import = json!({"do": "import_scenes", "file": folder, "scenes": [scene]});
        run(&mut one, import).unwrap();
        std::fs::remove_file(folder).unwrap();
        let project = Project::read(&one.write(None).unwrap()).unwrap();
        let mut tags = std::collections::BTreeMap::new();
        project
            .document
            .root
            .walk(&mut |e| *tags.entry(e.tag.to_string()).or_insert(0) += 1);
        tags
    };
    let mut a = a;
    assert_eq!(count(&mut a, "#1"), count(&mut b, "#2"));
    // The copies can be worked on.
    let set = json!({"do": "set_keys", "scene": "#2", "keys": {"ParamAngleX": [[3, 1.5]]}});
    run(&mut b, set).unwrap();
}
