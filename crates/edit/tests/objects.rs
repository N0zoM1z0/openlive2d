//! Edits of objects, checked by how the model moves before and after.

mod common;

use common::{FREE, Player, REN, distance, sample};
use l2d_edit::ops;
use l2d_edit::{Editor, Movement, Removal};
use l2d_moc3::Sec;
use l2d_project::Project;
use l2d_project::model::{Deformer, Mesh, Model, Object};
use serde_json::json;

fn model(e: &Editor) -> Model {
    Project::read(&e.write()).unwrap().model().unwrap()
}

/// The largest difference at random poses.
fn compare(old: &Player, e: &Editor) -> f32 {
    let new = Player::new(e);
    let poses = old.poses(15);
    let each = poses.iter().map(|p| distance(&old.at(p), &new.at(p)));
    each.fold(0.0, f32::max)
}

/// Meshes that hang on the same deformer as this one.
fn siblings(m: &Model, id: &str) -> Vec<String> {
    let one = m.meshes.iter().find(|x| x.id == id).unwrap();
    let same = m.meshes.iter().filter(|x| x.deformer == one.deformer);
    same.map(|x| x.id.clone()).collect()
}

#[test]
fn new_deformers_do_not_move_anything() {
    let Some(data) = sample(FREE) else { return };
    let before = model(&Editor::open(&data).unwrap());
    let old = Player::new(&Editor::open(&data).unwrap());
    let in_warp = |m: &Object<Mesh>| {
        let mut all = before.deformers.iter();
        let d = all.find(|d| Some(&d.guid) == m.deformer.as_ref())?;
        Some(matches!(d.own, Deformer::Warp { .. }))
    };
    // Inside of a joint everything stays exactly. A parent that bends is only
    // followed at the points of the new lattice, so there it is exact at rest
    // and close elsewhere.
    for (want, tolerance) in [(false, 3e-4), (true, 5e-3)] {
        let mut e = Editor::open(&data).unwrap();
        let mesh = before.meshes.iter().find(|m| in_warp(m) == Some(want));
        let objects = siblings(&before, &mesh.unwrap().id);
        let warp = e.create_warp(&objects, None, None, [4, 7]).unwrap();
        e.create_rotation(&[warp], None, None, None).unwrap();
        assert_eq!(model(&e).deformers.len(), before.deformers.len() + 2);
        let rest = distance(&old.at(&[]), &Player::new(&e).at(&[]));
        assert!(rest < 3e-4, "at rest: {rest}");
        let d = compare(&old, &e);
        assert!(d < tolerance, "{want}: {d}");
    }
}

#[test]
fn another_deformer_and_back() {
    let Some(data) = sample(FREE) else { return };
    let mut e = Editor::open(&data).unwrap();
    let old = Player::new(&e);
    let m = model(&e);
    // Meshes without keys keep their place at the resting pose.
    let fixed = m
        .meshes
        .iter()
        .filter(|x| x.grid.bindings.is_empty() && !x.on_root());
    let mut count = 0;
    for mesh in fixed.take(8) {
        let home = m
            .deformers
            .iter()
            .find(|d| Some(&d.guid) == mesh.deformer.as_ref());
        let home = home.unwrap().id.clone();
        e.set_deformer(&mesh.id, None).unwrap();
        let rest = Player::new(&e);
        assert!(distance(&old.at(&[]), &rest.at(&[])) < 2e-4);
        e.set_deformer(&mesh.id, Some(&home)).unwrap();
        count += 1;
    }
    assert!(count > 2);
    let d = compare(&old, &e);
    assert!(d < 3e-4, "{d}");

    let deformer = &m.deformers[0].id;
    assert!(e.set_deformer(deformer, Some(deformer)).is_err());
}

#[test]
fn an_applied_deformer_leaves_its_movement() {
    let Some(data) = sample(FREE) else { return };
    let mut e = Editor::open(&data).unwrap();
    let old = Player::new(&e);
    let m = model(&e);
    // A deformer that moves and has only meshes below it.
    let above = |guid| {
        m.deformers
            .iter()
            .any(|d| d.deformer.as_ref() == Some(guid))
    };
    let one = m
        .deformers
        .iter()
        .find(|d| {
            let children = m
                .meshes
                .iter()
                .filter(|x| x.deformer.as_ref() == Some(&d.guid));
            !d.grid.bindings.is_empty() && !above(&d.guid) && children.count() > 1
        })
        .unwrap();
    e.delete_objects(std::slice::from_ref(&one.id), Removal::Apply)
        .unwrap();
    let new = Player::new(&e);
    let mut poses = vec![Vec::new()];
    for b in &one.grid.bindings {
        let p = m.parameters.iter().find(|p| p.guid == b.parameter).unwrap();
        poses.extend(b.keys.iter().map(|k| vec![(p.id.clone(), *k)]));
    }
    assert!(poses.len() > 2);
    for pose in poses {
        let d = distance(&old.at(&pose), &new.at(&pose));
        assert!(d < 3e-4, "{pose:?}: {d}");
    }
}

#[test]
fn movements_are_in_canvas_pixels() {
    let Some(data) = sample(REN) else { return };
    let mut e = Editor::open(&data).unwrap();
    let old = Player::new(&e);
    let id = "ArtMesh46";
    let index = old
        .model
        .moc()
        .ids(Sec::MeshId)
        .iter()
        .position(|x| x == id)
        .unwrap();
    let unit = old.model.moc().canvas.pixels_per_unit;
    let shift = Movement {
        shift: [52.0, -26.0],
        ..Movement::default()
    };
    let at = [("ParamMouthOpenY".to_owned(), 1.0)];
    let forms = e
        .change_forms(id, &at, &Default::default(), Some(&shift))
        .unwrap();
    assert!(forms >= 1);
    let new = Player::new(&e);
    let points = |p: &Player, open: f32| {
        let pose = [("ParamMouthOpenY".to_owned(), open)];
        p.at(&pose).drawables[index].positions.clone()
    };
    for (a, b) in points(&old, 1.0).chunks(2).zip(points(&new, 1.0).chunks(2)) {
        // Pixels count downwards, units upwards.
        assert!((b[0] - a[0] - 52.0 / unit).abs() < 2e-4);
        assert!((b[1] - a[1] - 26.0 / unit).abs() < 2e-4);
    }
    assert_eq!(points(&old, 0.0), points(&new, 0.0));
}

#[test]
fn scripts_change_parts_and_settings() {
    let Some(data) = sample(REN) else { return };
    let mut e = Editor::open(&data).unwrap();
    let before = e.document().write();
    let script = json!([
        { "do": "create_part", "name": "Extra", "objects": ["ArtMesh46", "ArtMesh27"] },
        { "do": "change_object", "object": "Part", "id": "PartExtra", "order": 700, "group": true },
        { "do": "change_object", "object": "ArtMesh46", "name": "Renamed", "masks": ["ArtMesh27"],
          "color_blend": "SCREEN", "visible": false },
        { "do": "move_object", "object": "ArtMesh27", "part": "PartExtra", "index": 0 },
    ]);
    let answers = ops::run(&mut e, &script).unwrap();
    assert_eq!(answers[0], json!({ "id": "Part" }));
    let m = model(&e);
    let part = m.parts.iter().find(|p| p.id == "PartExtra").unwrap();
    assert!(part.own.group && part.own.default_order == 700);
    let names: Vec<&str> = part
        .own
        .children
        .iter()
        .map(|g| m.meshes.iter().find(|x| x.guid == *g).unwrap().id.as_str())
        .collect();
    assert_eq!(names, ["ArtMesh27", "ArtMesh46"]);
    let mesh = m.meshes.iter().find(|x| x.id == "ArtMesh46").unwrap();
    assert_eq!((mesh.name.as_str(), mesh.visible), ("Renamed", false));
    assert_eq!(mesh.own.compose.masks.len(), 1);

    // A deleted mesh is no mask any more, and its part goes with the rest.
    let gone = e
        .delete_objects(&["ArtMesh27".into()], Removal::Keep)
        .unwrap();
    assert!(gone.contains(&"ArtMesh27".to_owned()));
    let m = model(&e);
    let mesh = m.meshes.iter().find(|x| x.id == "ArtMesh46").unwrap();
    assert!(mesh.own.compose.masks.is_empty());
    let gone = e
        .delete_objects(&["PartExtra".into()], Removal::Keep)
        .unwrap();
    assert!(gone.contains(&"ArtMesh46".to_owned()));

    // Wrong scripts say what is wrong.
    let mut e = Editor::open(&data).unwrap();
    for (op, text) in [
        (
            json!({ "do": "change_object", "object": "Warp95", "culling": true }),
            "only meshes",
        ),
        (
            json!({ "do": "move_object", "object": "PartAll", "part": "PartMouth" }),
            "inside of itself",
        ),
        (
            json!({ "do": "change_forms", "object": "ArtMesh46", "at": { "ParamMouthOpenY": 0.3 }, "opacity": 1 }),
            "no key at",
        ),
        (
            json!({ "do": "delete", "objects": ["ArtMesh46"], "children": "burn" }),
            "burn",
        ),
    ] {
        let error = ops::run(&mut e, &op).unwrap_err().to_string();
        assert!(error.contains(text), "{error}");
    }
    assert!(e.document().write() == before);
}

#[test]
fn a_part_that_comes_and_goes_leaves_no_trace() {
    let Some(data) = sample(REN) else { return };
    let mut e = Editor::open(&data).unwrap();
    let before = e.document().write();
    e.create_part("Empty", None, None, &[]).unwrap();
    assert!(e.document().write() != before);
    assert_eq!(e.delete_empty().unwrap(), ["Part"]);
    assert!(e.document().write() == before);
}

#[test]
fn a_hidden_part_can_be_left_out_with_its_deformers() {
    let Some(data) = sample(FREE) else { return };
    let mut e = Editor::open(&data).unwrap();
    let old = Player::new(&e);
    let m = model(&e);
    // Put a deformer into a hidden part, away from what it moves.
    let used = |d: &&Object<Deformer>| {
        let below = m
            .meshes
            .iter()
            .filter(|x| x.deformer.as_ref() == Some(&d.guid));
        below.count() > 0 && !d.on_root()
    };
    let d = m.deformers.iter().find(used).unwrap().id.clone();
    let script = json!([
        { "do": "create_part", "name": "Hidden", "id": "PartHidden", "objects": [d] },
        { "do": "change_object", "object": "PartHidden", "visible": false },
        { "do": "set_effect", "effect": "blink", "parameters": ["ParamEyeLOpen"] },
    ]);
    ops::run(&mut e, &script).unwrap();
    let hidden = model(&e);
    assert_eq!(hidden.eye_blink.len(), 1);
    let settings = l2d_project::export::Settings::of(&hidden);
    let error = l2d_project::export::moc3(&hidden, &settings).err().unwrap();
    assert!(
        matches!(error, l2d_project::Error::Unprepared(_)),
        "{error}"
    );
    let gone = e.prepare_export(false, false, false).unwrap();
    assert!(gone.contains(&d));
    let rest = distance(&old.at(&[]), &Player::new(&e).at(&[]));
    assert!(rest < 3e-4, "{rest}");
}
