//! Pendulums: made, changed, and taken from files.

mod common;

use common::{REN, sample};
use l2d_edit::{Editor, ops};
use l2d_project::{Project, settings};
use serde_json::{Value, json};

const PRO: &str = "proj/hiyori_en/hiyori_pro/hiyori_pro_t11.cmo3";

fn exported(e: &Editor) -> Option<Value> {
    settings::physics(&Project::read(&e.write()).unwrap().model().unwrap())
}

#[test]
fn an_exported_file_comes_back_the_same() {
    for file in [PRO, REN] {
        let Some(data) = sample(file) else { return };
        let mut e = Editor::open(&data).unwrap();
        let before = exported(&e).unwrap();
        assert!(before["Meta"]["PhysicsSettingCount"].as_i64() > Some(5));
        let notes = e.import_physics(&before).unwrap();
        assert!(notes.is_empty(), "{notes:?}");
        let after = exported(&e).unwrap();
        for (a, b) in ["PhysicsSettings", "Meta"].iter().flat_map(|k| {
            let list = |v: &Value| v[*k].as_array().cloned().unwrap_or(vec![v[*k].clone()]);
            list(&after)
                .into_iter()
                .zip(list(&before))
                .collect::<Vec<_>>()
        }) {
            assert_eq!(a, b, "{file}");
        }
    }
}

#[test]
fn a_pendulum_written_as_it_is_read_stays_the_same() {
    let Some(data) = sample(REN) else { return };
    let mut e = Editor::open(&data).unwrap();
    let before = exported(&e).unwrap();
    for name in e.pendulum_names() {
        let p = e.read_pendulum(&name).unwrap();
        e.change_pendulum(&name, &p).unwrap();
    }
    assert!(exported(&e).unwrap() == before);
}

#[test]
fn pendulums_are_made_from_presets_and_lists() {
    let Some(data) = sample(PRO) else { return };
    let mut e = Editor::open(&data).unwrap();
    let count = e.pendulum_names().len();
    let run = |e: &mut Editor, op: Value| ops::run(e, &op).map(|v| v[0].clone());
    run(
        &mut e,
        json!({
            "do": "create_pendulum", "name": "Tail", "input_preset": "body",
            "inputs": [{ "parameter": "ParamAngleZ", "weight": 20 }], "preset": "double hair",
            "outputs": [{ "parameter": "ParamAngleX" }, { "parameter": "ParamAngleY", "scale": 2.5 }],
            "index": 0,
        }),
    )
    .unwrap();
    assert_eq!(e.pendulum_names().len(), count + 1);
    let file = exported(&e).unwrap();
    let tail = &file["PhysicsSettings"][0];
    assert_eq!(file["Meta"]["PhysicsDictionary"][0]["Name"], "Tail");
    let kinds: Vec<&Value> = tail["Input"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| &i["Type"])
        .collect();
    assert_eq!(kinds, ["X", "Angle", "Angle"]);
    let places: Vec<&Value> = tail["Output"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| &o["VertexIndex"])
        .collect();
    assert_eq!(places, [1, 2]);
    let depth: Vec<f64> = tail["Vertices"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["Position"]["Y"].as_f64().unwrap())
        .collect();
    assert_eq!(depth, [0.0, 10.0, 18.0]);

    // Errors: a name twice, a vertex that is not there, numbers out of range.
    for wrong in [
        json!({ "do": "create_pendulum", "name": "Tail" }),
        json!({ "do": "change_pendulum", "pendulum": "Tail", "preset": "short hair" }),
        json!({ "do": "change_pendulum", "pendulum": "Tail", "position": [5, 0, 10] }),
        json!({ "do": "change_pendulum", "pendulum": "Tail", "vertices": [{ "mobility": 2 }] }),
        json!({ "do": "change_pendulum", "pendulum": "Tail", "vertices": [{ "weight": 2 }] }),
        json!({ "do": "delete_pendulums", "pendulums": ["Tale"] }),
        json!({ "do": "physics_rate", "fps": 500 }),
    ] {
        let mut e = Editor::open(&e.write()).unwrap();
        assert!(run(&mut e, wrong.clone()).is_err(), "{wrong}");
    }
    run(
        &mut e,
        json!({ "do": "delete_pendulums", "pendulums": ["Tail"] }),
    )
    .unwrap();
    assert_eq!(e.pendulum_names().len(), count);
    // Without inputs a pendulum does nothing and is not exported.
    run(&mut e, json!({ "do": "create_pendulum", "name": "Still", "preset": "long hair", "outputs": [{ "parameter": "ParamAngleX" }] })).unwrap();
    let file = exported(&e).unwrap();
    assert_eq!(file["Meta"]["PhysicsSettingCount"], count);
}
