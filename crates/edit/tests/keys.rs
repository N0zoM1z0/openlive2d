//! Edits of the vendor's sample projects, checked by what has to hold: an edit
//! and its reverse give the same document, and the model moves as expected.

mod common;

use common::{FREE, Player, REN, distance, sample};
use l2d_edit::{Change, Editor, Import, Keys, Place, import_psd, ops};
use l2d_project::Project;
use serde_json::json;

#[test]
fn adding_and_removing_keys_gives_the_same_document() {
    let Some(data) = sample(REN) else { return };
    let mut e = Editor::open(&data).unwrap();
    let before = e.document().write();
    // More keys on a parameter in use; a new parameter; a blend shape.
    for (object, parameter, v) in [
        ("ArtMesh46", "ParamMouthOpenY", 0.25),
        ("ArtMesh46", "ParamBreath", 0.5),
        ("Warp95", "ParamAngleX", 12.0),
        ("PartAll", "ParamAngleX", 0.0),
    ] {
        assert_eq!(
            e.add_keys(object, parameter, &Keys::At(vec![v])).unwrap(),
            [v]
        );
        assert_ne!(e.document().write(), before);
        assert!(
            e.add_keys(object, parameter, &Keys::At(vec![v]))
                .unwrap()
                .is_empty()
        );
        e.remove_key(object, parameter, v).unwrap();
        assert!(e.document().write() == before, "{object} {parameter}");
    }
    for _ in 0..2 {
        e.reverse_keys("ArtMesh46", "ParamMouthOpenY").unwrap();
    }
    assert!(e.document().write() == before);
    e.move_keys("ArtMesh46", "ParamMouthOpenY", "ParamBreath")
        .unwrap();
    e.move_keys("ArtMesh46", "ParamBreath", "ParamMouthOpenY")
        .unwrap();
    assert!(e.document().write() == before);
}

#[test]
fn more_keys_do_not_change_the_movement() {
    let Some(data) = sample(FREE) else { return };
    let mut e = Editor::open(&data).unwrap();
    let old = Player::new(&e);
    let project = Project::read(&data).unwrap().model().unwrap();
    let mut count = 0;
    let all = project.meshes.iter().map(|m| (&m.id, &m.grid));
    for (id, grid) in all.chain(project.deformers.iter().map(|d| (&d.id, &d.grid))) {
        for b in &grid.bindings {
            let p = project.parameters.iter().find(|p| p.guid == b.parameter);
            if let (Some(p), [first, second, ..]) = (p, b.keys.as_slice()) {
                let v = first + (second - first) * 0.3;
                count += e.add_keys(id, &p.id, &Keys::At(vec![v])).unwrap().len();
            }
        }
    }
    assert!(count > 100, "{count}");
    let new = Player::new(&e);
    for pose in old.poses(20) {
        let d = distance(&old.at(&pose), &new.at(&pose));
        assert!(d < 2e-4, "{d}");
    }
}

#[test]
fn a_reversed_parameter_runs_backwards() {
    let Some(data) = sample(FREE) else { return };
    let mut e = Editor::open(&data).unwrap();
    let old = Player::new(&e);
    let project = Project::read(&data).unwrap().model().unwrap();
    let id = "ParamAngleX";
    let p = project.parameters.iter().find(|p| p.id == id).unwrap();
    let on = |b: &l2d_project::model::Grid| b.bindings.iter().any(|b| b.parameter == p.guid);
    let meshes = project.meshes.iter().filter(|m| on(&m.grid)).map(|m| &m.id);
    let deformers = project
        .deformers
        .iter()
        .filter(|d| on(&d.grid))
        .map(|d| &d.id);
    for object in meshes.chain(deformers) {
        e.reverse_keys(object, id).unwrap();
    }
    let new = Player::new(&e);
    for pose in old.poses(20) {
        let turned: Vec<_> = pose
            .iter()
            .map(|(k, v)| (k.clone(), if k == id { -v } else { *v }))
            .collect();
        let d = distance(&old.at(&pose), &new.at(&turned));
        assert!(d < 2e-4, "{d}");
    }
}

#[test]
fn deleting_a_parameter_leaves_the_look_at_its_default() {
    let Some(data) = sample(FREE) else { return };
    let mut e = Editor::open(&data).unwrap();
    let old = Player::new(&e);
    for id in ["ParamAngleX", "ParamMouthOpenY", "ParamHairFront"] {
        e.delete_parameter(id).unwrap();
    }
    let project = Project::read(&e.write()).unwrap().model().unwrap();
    assert!(project.lip_sync.is_empty());
    assert!(project.parameters.iter().all(|p| p.id != "ParamAngleX"));
    let new = Player::new(&e);
    assert_eq!(new.ids.len(), old.ids.len() - 3);
    for mut pose in old.poses(20) {
        pose.retain(|(k, _)| new.ids.contains(k));
        let d = distance(&old.at(&pose), &new.at(&pose));
        assert!(d < 2e-4, "{d}");
    }
}

#[test]
fn parameters_come_and_go() {
    let Some(data) = sample(REN) else { return };
    let mut e = Editor::open(&data).unwrap();
    let before = e.document().write();
    let group = e.create_group("Extra", None).unwrap();
    let change = Change {
        name: Some("Wind".into()),
        min: Some(0.0),
        max: Some(1.0),
        default: Some(0.0),
        ..Change::default()
    };
    let id = e
        .create_parameter(&change, &Place::In(group.clone()))
        .unwrap();
    assert_eq!(id, "Param");
    let second = e.duplicate_parameter(&id).unwrap();
    assert_eq!(second, "Param2");
    e.add_keys("ArtMesh46", &second, &Keys::Two).unwrap();
    let model = Project::read(&e.write()).unwrap().model().unwrap();
    let order: Vec<&str> = model
        .parameter_order()
        .into_iter()
        .map(|i| model.parameters[i].id.as_str())
        .collect();
    assert_eq!(&order[order.len() - 2..], ["Param", "Param2"]);
    let p = model.parameters.iter().find(|p| p.id == second).unwrap();
    assert_eq!((p.name.as_str(), p.min, p.max), ("Wind", 0.0, 1.0));

    e.move_parameter(&second, &Place::After("ParamAngleX".into()))
        .unwrap();
    e.change_parameter(
        &id,
        &Change {
            id: Some("ParamWind".into()),
            ..Change::default()
        },
    )
    .unwrap();
    assert!(
        e.create_parameter(
            &Change {
                id: Some("ParamWind".into()),
                ..Change::default()
            },
            &Place::End
        )
        .is_err()
    );
    assert_eq!(e.delete_group(&group).unwrap(), ["ParamWind"]);
    e.delete_parameter(&second).unwrap();
    assert!(e.document().write() == before);
}

/// A mesh that moves to the right and back up on an arc between three keys.
#[test]
fn points_move_on_curves() {
    let Some(data) = sample(FREE) else { return };
    let mut e = Editor::open(&data).unwrap();
    let id = "ArtMesh2";
    let script = serde_json::json!([
        { "do": "create_parameter", "id": "ParamArc", "min": -90, "max": 90, "default": 0 },
        { "do": "set_deformer", "object": id },
        { "do": "add_keys", "object": id, "parameter": "ParamArc", "count": 3 },
        { "do": "change_forms", "object": id, "at": { "ParamArc": -90 }, "move": [-500, 500] },
        { "do": "change_forms", "object": id, "at": { "ParamArc": 90 }, "move": [500, 500] },
        { "do": "set_curve", "object": id, "parameter": "ParamArc", "kind": "ellipse", "points": 8 },
    ]);
    l2d_edit::ops::run(&mut e, &script).unwrap();
    let player = Player::new(&e);
    let moc = player.model.moc();
    let index = moc
        .ids(l2d_moc3::Sec::MeshId)
        .iter()
        .position(|x| x == id)
        .unwrap();
    let unit = moc.canvas.pixels_per_unit;
    let first = |v: f32| {
        let f = player.at(&[("ParamArc".to_owned(), v)]);
        [0, 1].map(|i| f.drawables[index].positions[i] * unit)
    };
    let top = first(0.0);
    // A quarter circle of 500 pixels on each side; keys lie every 10 degrees.
    for v in [-90.0f32, -60.0, -30.0, 30.0, 50.0, 90.0] {
        let p = first(v);
        let (sin, cos) = v.to_radians().sin_cos();
        let want = [top[0] + 500.0 * sin, top[1] - 500.0 + 500.0 * cos];
        assert!(
            (p[0] - want[0]).abs() < 0.1 && (p[1] - want[1]).abs() < 0.1,
            "{v}: {p:?} {want:?}"
        );
    }
    e.set_curve(id, "ParamArc", "LINEAR", 1, 1.0).unwrap();
    assert!(
        e.set_curve("ArtMesh1", "ParamArc", "ELLIPSE", 5, 1.0)
            .is_err()
    );
}

#[test]
fn an_object_is_only_drawn_between_its_keys() {
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="200" height="200">
        <rect id="Mouth" x="60" y="60" width="80" height="80" fill="#c04040"/></svg>"##;
    let picture = l2d_svg::read(svg.as_bytes(), None).unwrap();
    let how = Import {
        name: "mouth".into(),
        file: "mouth.svg".into(),
        clipping: true,
    };
    let (mut e, _) = import_psd(&picture, &how).unwrap();
    let open = "ParamMouthOpenY";
    let mut add = |at: &[f32]| {
        let script = json!([
            {"do": "add_keys", "object": "Mouth", "parameter": open, "at": at}
        ]);
        ops::run(&mut e, &script).unwrap()[0]["only_seen_between"].clone()
    };
    assert_eq!(add(&[0.25, 0.5]), json!([0.25, 0.5]));
    assert_eq!(add(&[0.0]), json!([0.0, 0.5]));

    let atlas = json!([{"do": "create_atlas"}]);
    ops::run(&mut e, &atlas).unwrap();
    let drawn =
        |e: &Editor, v: f32| Player::new(e).at(&[(open.to_owned(), v)]).drawables[0].visible;
    assert_eq!(
        [0.0, 0.5, 0.6, 1.0].map(|v| drawn(&e, v)),
        [true, true, false, false]
    );
    let answers = ops::run(
        &mut e,
        &json!([{"do": "add_keys", "object": "Mouth", "parameter": open, "at": [1]}]),
    );
    assert_eq!(answers.unwrap()[0], json!({"added": [1.0]}));
    assert!(drawn(&e, 1.0));
}
