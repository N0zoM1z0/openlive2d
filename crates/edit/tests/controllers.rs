//! Points of models that go to places and follow each other.

mod common;

use std::collections::HashMap;
use std::path::PathBuf;

use common::{REN, sample};
use l2d_edit::animation::{Animator, Target, ops};
use l2d_edit::{Error, compile};
use l2d_eval::Model;
use l2d_project::animation::{Scene, Track, TrackKind};
use l2d_project::controllers::{Following, Spot, go, to_scene};
use l2d_project::motion::{Settings, motion3};
use l2d_project::{Project, export};
use serde_json::{Value, json};

const RIGHT: [&str; 3] = ["ParamArmR01", "ParamArmR02", "ParamArmR03"];
const LEFT: [&str; 3] = ["ParamArmL01", "ParamArmL02", "ParamArmL03"];
const HAND_R: (&str, [f32; 2]) = ("ArtMesh95", [1780.0, 3500.0]);
const HAND_L: (&str, [f32; 2]) = ("ArtMesh127", [3420.0, 3500.0]);

fn run(a: &mut Animator, op: Value) -> Result<Value, Error> {
    ops::run(a, &op).map(|mut v| v.remove(0))
}

fn view(a: &mut Animator) -> Vec<Scene> {
    let project = Project::read(&a.write(None).unwrap()).unwrap();
    project.animation().unwrap().scenes
}

/// A scene with the model in it, and the model for computing.
fn scene() -> Option<(Animator, Model)> {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../re-cache/samples");
    let file = PathBuf::from(folder).join(REN);
    let project = Project::read(&sample(REN)?).unwrap();
    let (project, model, _) = compile::ready(project, false).unwrap();
    let settings = export::Settings {
        version: l2d_moc3::LATEST_VERSION,
        ..export::Settings::of(&model)
    };
    let (made, _) = compile::compile(&project, &model, &settings).unwrap();
    let mut a = Animator::new(Target::Unity).unwrap();
    let scene = json!({"do": "create_scene", "name": "hands", "model": file, "length": 31});
    run(&mut a, scene).unwrap();
    Some((a, Model::new(made.moc)))
}

fn track(s: &Scene) -> &Track {
    let mut all = s.tracks.iter();
    all.find(|t| matches!(t.kind, TrackKind::Model(_))).unwrap()
}

/// Where a place of a mesh is in the scene.
fn place(s: &Scene, model: &Model, (id, at): (&str, [f32; 2]), frame: f64) -> [f32; 2] {
    let ids = model.moc().ids(l2d_moc3::Sec::MeshId);
    let mesh = ids.iter().position(|i| i == id).unwrap();
    let spot = Spot::at(model, mesh, at).unwrap();
    let t = track(s);
    let mut pose = t.pose(model, frame);
    let mut following = Following::new(s, HashMap::from([(t.guid.clone(), model)]));
    let start = |t: &Track, frame: f64| t.pose(model, frame);
    for (i, v) in following
        .at(frame, &start)
        .remove(&t.guid)
        .into_iter()
        .flatten()
    {
        pose.parameters[i] = v;
    }
    let shape = model.positions(&pose, &model.few(&[mesh]));
    go(&to_scene(s, t, frame), spot.place(model, &shape))
}

fn far(a: [f32; 2], b: [f32; 2]) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

#[test]
fn a_hand_goes_to_places() {
    let Some((mut a, model)) = scene() else {
        return;
    };
    let old = view(&mut a);
    let rest = place(&old[0], &model, HAND_R, 0.0);
    // Who does not know what moves the hand is told.
    let mut op = json!({"do": "reach", "mesh": HAND_R.0, "at": HAND_R.1, "goals": [[0, rest]]});
    let error = run(&mut a, op.clone()).unwrap_err().to_string();
    assert!(RIGHT.iter().all(|p| error.contains(p)), "{error}");
    op["parameters"] = json!(LEFT);
    assert!(run(&mut a, op.clone()).is_err());

    // Two places that the arm reaches, taken from poses of its own.
    let pose = json!({"do": "set_keys", "keys":
        {"ParamArmR01": [[0, 0], [30, 6]], "ParamArmR02": [[0, 0], [30, -5]]}});
    run(&mut a, pose).unwrap();
    let goal = place(&view(&mut a)[0], &model, HAND_R, 30.0);
    assert!(far(goal, rest) > 20.0, "{goal:?} {rest:?}");
    let clear = json!({"do": "delete_keys", "curves": RIGHT});
    run(&mut a, clear).unwrap();
    op["parameters"] = json!(RIGHT);
    op["goals"] = json!([[0, rest], [30, goal]]);
    let told = run(&mut a, op.clone()).unwrap();
    // As close as the solver wants to be: a small part of a large canvas.
    let close = model.moc().canvas.height * 0.15 / 1024.0;
    assert!(
        told["left"]["30"].as_f64().unwrap() < f64::from(close),
        "{told}"
    );
    let s = &view(&mut a)[0];
    assert!(far(place(s, &model, HAND_R, 0.0), rest) < close);
    assert!(far(place(s, &model, HAND_R, 30.0), goal) < close);

    // On a path the hand is also there in between.
    op["path"] = json!(true);
    run(&mut a, op).unwrap();
    let s = &view(&mut a)[0];
    let middle = [0, 1].map(|k| (rest[k] + goal[k]) / 2.0);
    let miss = far(place(s, &model, HAND_R, 15.0), middle);
    assert!(miss < far(goal, rest) * 0.05, "{miss}");
}

#[test]
fn a_hand_follows_the_other_one() {
    let Some((mut a, model)) = scene() else {
        return;
    };
    let keys = json!({"do": "set_keys", "keys":
        {"ParamArmR01": [[0, 0], [30, 8]], "ParamAngleZ": [[0, -10], [30, 10]]}});
    run(&mut a, keys).unwrap();
    let before = view(&mut a);
    let first = json!({"do": "set_controller", "name": "right", "mesh": HAND_R.0, "at": HAND_R.1});
    run(&mut a, first).unwrap();
    let second = json!({"do": "set_controller", "name": "left", "mesh": HAND_L.0, "at": HAND_L.1,
        "follows": "right", "parameters": LEFT});
    let curve = run(&mut a, second).unwrap()["curve"].clone();

    let new = view(&mut a);
    let s = &new[0];
    assert_eq!(s.turns.len(), 2);
    let TrackKind::Model(m) = &track(s).kind else {
        unreachable!()
    };
    assert_eq!(
        (m.controllers.points.len(), m.controllers.blends.len()),
        (2, 2)
    );
    let gap = |s: &Scene, f: f64| far(place(s, &model, HAND_L, f), place(s, &model, HAND_R, f));
    // It comes as close as the arm allows, but only that arm moves.
    assert!(gap(s, 30.0) < gap(&before[0], 30.0) * 0.95);
    let moved = place(s, &model, HAND_R, 30.0);
    assert!(far(moved, place(&before[0], &model, HAND_R, 30.0)) < 0.01);
    // Motion files cannot hold this, and say so.
    let notes = motion3(s, track(s), &Settings::default()).unwrap().notes;
    assert!(notes.iter().any(|n| n.contains("bake_controllers")));

    // Half of the weight is half of the way of the parameters.
    let none = json!({"do": "set_controller", "name": "left", "weight": [[0, 0]]});
    assert_eq!(run(&mut a, none).unwrap()["curve"], curve);
    assert!((gap(&view(&mut a)[0], 30.0) - gap(&before[0], 30.0)).abs() < 0.01);
    let all = json!({"do": "delete_keys", "curves": [curve]});
    run(&mut a, all).unwrap();

    // A copy of the scene has its own.
    run(
        &mut a,
        json!({"do": "copy_scene", "scene": "hands", "name": "copy"}),
    )
    .unwrap();
    let copy = &view(&mut a)[1];
    assert_ne!(track(copy).guid, track(s).guid);
    assert!((gap(copy, 30.0) - gap(s, 30.0)).abs() < 0.01);

    // Keys show the same, and then the controllers rest.
    let told = run(&mut a, json!({"do": "bake_controllers", "scene": "hands"})).unwrap();
    assert_eq!(told["parameters"].as_object().unwrap().len(), 1);
    let baked = &view(&mut a)[0];
    assert!(baked.turns.iter().all(|t| !t.enabled));
    for f in [0.0, 7.0, 15.0, 30.0] {
        let (x, y) = (place(s, &model, HAND_L, f), place(baked, &model, HAND_L, f));
        assert!(far(x, y) < 6.0, "{f}: {x:?} {y:?}");
    }

    // Nothing is left when they are gone.
    let gone = |name: &str| json!({"do": "delete_controller", "scene": "copy", "name": name});
    run(&mut a, gone("right")).unwrap();
    let TrackKind::Model(m) = &track(&view(&mut a)[1]).kind.clone() else {
        unreachable!()
    };
    assert!(m.controllers.all.len() == 1 && m.controllers.all[0].target.is_none());
    assert!(run(&mut a, gone("right")).is_err());
    run(&mut a, gone("left")).unwrap();
    let scene = &view(&mut a)[1];
    assert!(scene.turns.is_empty());
}

/// Eyes and head go where something is, the eyes first.
#[test]
fn a_model_looks_at_something() {
    let Some((mut a, model)) = scene() else {
        return;
    };
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../re-cache/samples");
    let other = PathBuf::from(folder).join(REN);
    let new = &view(&mut a)[0];
    let (wide, high) = (f64::from(new.width), f64::from(new.height));
    run(
        &mut a,
        json!({"do": "set_keys", "keys": {"ParamAngleX": [[0, 5], [30, 5]]}}),
    )
    .unwrap();
    let look = json!({"do": "look_at", "frames": [4, 28],
        "goals": [[4, [wide * 5.0, high * 0.1]], [12, [-wide * 5.0, high * 0.1]]]});
    let done = run(&mut a, look).unwrap();
    assert!(done["parameters"].as_array().unwrap().len() >= 5, "{done}");
    let value = |s: &Scene, id: &str, frame: f64| {
        let ids = model.moc().ids(l2d_moc3::Sec::ParameterId);
        let i = ids.iter().position(|p| p == id).unwrap();
        track(s).pose(&model, frame).parameters[i]
    };
    let s = &view(&mut a)[0];
    assert!(value(s, "ParamEyeBallX", 4.0) > 0.6);
    assert!(value(s, "ParamAngleX", 4.0) > 20.0);
    // Shortly after the jump the eyes are there and the head is not.
    assert!(value(s, "ParamEyeBallX", 16.0) < -0.6);
    assert!(value(s, "ParamAngleX", 14.0) > 0.0);
    assert!(value(s, "ParamAngleX", 28.0) < -20.0);
    // Keys outside of the frames stay.
    assert!((value(s, "ParamAngleX", 0.0) - 5.0).abs() < 1e-3);
    assert!((value(s, "ParamAngleX", 30.0) - 5.0).abs() < 1e-3);

    // Another track that is above.
    let own = track(s).name.clone();
    run(
        &mut a,
        json!({"do": "add_model", "file": other, "name": "bird"}),
    )
    .unwrap();
    let up = json!({"xy": [wide / 2.0, -high * 4.0]});
    run(
        &mut a,
        json!({"do": "set_values", "track": "bird", "values": up}),
    )
    .unwrap();
    let look = json!({"do": "look_at", "track": own, "follows_track": "bird"});
    run(&mut a, look).unwrap();
    let scenes = view(&mut a);
    let mut all = scenes[0].tracks.iter();
    let t = all.find(|t| t.name == own).unwrap();
    let ids = model.moc().ids(l2d_moc3::Sec::ParameterId);
    let i = ids.iter().position(|p| p == "ParamAngleY").unwrap();
    assert!(t.pose(&model, 20.0).parameters[i] > 20.0);

    for wrong in [
        json!({"do": "look_at", "track": own}),
        json!({"do": "look_at", "track": own, "follows_track": own}),
        json!({"do": "look_at", "track": own, "goals": [[5, [0, 0]]], "frames": [0, 9]}),
    ] {
        assert!(run(&mut a, wrong.clone()).is_err(), "{wrong}");
    }
}
