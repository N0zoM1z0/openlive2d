//! A changed picture for a project that has been worked on.

use l2d_edit::{Editor, Import, Role, import_psd, ops};
use l2d_project::Project;
use l2d_project::export::{Settings, moc3};
use l2d_project::model::Model;
use l2d_psd::{Content, Document, Layer, Picture};
use serde_json::json;

const GREEN: [u8; 4] = [10, 200, 30, 255];
const RED: [u8; 4] = [220, 10, 20, 255];

fn layer(name: &str, id: u32, at: [i32; 2], size: [usize; 2], color: [u8; 4]) -> Layer {
    let picture = Picture {
        x: at[0],
        y: at[1],
        width: size[0],
        height: size[1],
        pixels: vec![color; size[0] * size[1]],
    };
    Layer {
        id: Some(id),
        ..Layer::new(name, Content::Picture(picture))
    }
}

fn picture(layers: Vec<Layer>) -> Document {
    Document {
        width: 200,
        height: 160,
        layers,
        notes: Vec::new(),
    }
}

fn how(file: &str) -> Import {
    Import {
        name: "girl".into(),
        file: file.into(),
        clipping: true,
    }
}

/// A project with keys, meshes and an atlas.
fn worked_on() -> Editor {
    let old = picture(vec![
        layer("eye", 1, [20, 20], [30, 20], GREEN),
        layer("mouth", 2, [30, 60], [24, 12], GREEN),
        layer("body", 3, [10, 80], [90, 70], GREEN),
    ]);
    let (mut e, _) = import_psd(&old, &how("a.psd")).unwrap();
    let script = json!([
        { "do": "generate_mesh" },
        { "do": "create_atlas" },
        { "do": "create_warp", "objects": ["eye"], "id": "WarpEye" },
        { "do": "add_keys", "object": "WarpEye", "parameter": "ParamAngleX", "count": 3 },
        { "do": "change_forms", "object": "WarpEye", "at": { "ParamAngleX": 30 }, "move": [5, 0] },
        { "do": "add_keys", "object": "eye", "parameter": "ParamEyeLOpen", "count": 2 },
    ]);
    ops::run(&mut e, &script).unwrap();
    e
}

fn model(e: &Editor) -> (Project, Model) {
    let project = Project::read(&e.write()).unwrap();
    let model = project.model().unwrap();
    (project, model)
}

#[test]
fn meshes_and_keys_stay_and_pictures_change() {
    let mut e = worked_on();
    let (_, before) = model(&e);
    // The eye is renamed and painted anew, the mouth is gone, a hat is new.
    let new = picture(vec![
        layer("hat", 9, [120, 5], [40, 30], RED),
        layer("eye left", 1, [20, 20], [30, 20], RED),
        layer("body", 3, [10, 80], [90, 70], GREEN),
    ]);
    let done = e.reimport_psd(&new, &how("b.psd"), Role::Changed).unwrap();
    assert_eq!(done.replaced, 2);
    assert_eq!(done.added, ["hat"]);
    assert_eq!(done.missing, ["mouth"]);
    assert_eq!(done.meshes.len(), 1);

    let (project, after) = model(&e);
    assert_eq!(after.meshes.len(), before.meshes.len() + 1);
    for old in &before.meshes {
        let new = after.meshes.iter().find(|m| m.id == old.id).unwrap();
        assert_eq!(new.own.positions, old.own.positions, "{}", old.id);
        assert_eq!(new.name, old.name);
        assert_eq!(new.forms.len(), old.forms.len());
        for (a, b) in new.forms.iter().zip(&old.forms) {
            assert_eq!((&a.guid, &a.shape), (&b.guid, &b.shape));
        }
    }
    assert_eq!(after.deformers.len(), before.deformers.len());

    // The old atlas shows the new eye and still the mouth.
    let made = moc3(&after, &Settings::of(&after)).unwrap();
    let texture = project.atlas(&made.textures[0]).unwrap();
    let count = |c: [u8; 4]| texture.pixels.iter().filter(|p| **p == c).count();
    assert!(count(RED) >= 400, "{}", count(RED));
    assert!(count(GREEN) >= 90 * 70, "{}", count(GREEN));

    // The document is complete, and one more change works on top of it.
    let mut again = Editor::open(&e.write()).unwrap();
    assert!(again.document().write() == e.document().write());
    // The mouth is back. Only the first state of the picture had it.
    let mut new = new;
    new.layers.push(layer("mouth", 2, [30, 60], [24, 12], RED));
    let done = again
        .reimport_psd(&new, &how("c.psd"), Role::Changed)
        .unwrap();
    assert_eq!((done.replaced, done.added.len()), (4, 0));
    assert!(done.missing.is_empty(), "{:?}", done.missing);
    assert_eq!(model(&again).1.meshes.len(), after.meshes.len());
}

#[test]
fn a_deleted_mesh_does_not_come_back() {
    let mut e = worked_on();
    let delete = json!({ "do": "delete", "objects": ["mouth"] });
    ops::run(&mut e, &delete).unwrap();
    let new = picture(vec![
        layer("eye", 1, [20, 20], [30, 20], RED),
        layer("mouth", 2, [30, 60], [24, 12], RED),
        layer("body", 3, [10, 80], [90, 70], GREEN),
    ]);
    let done = e.reimport_psd(&new, &how("a.psd"), Role::Changed).unwrap();
    assert_eq!(
        (done.replaced, done.added.len(), done.missing.len()),
        (3, 0, 0)
    );
    assert_eq!(model(&e).1.meshes.len(), 2);
}

#[test]
fn a_picture_that_is_not_there_is_an_error() {
    let mut e = worked_on();
    let new = picture(vec![layer("eye", 1, [20, 20], [30, 20], RED)]);
    let error = e.reimport_psd(&new, &how("b.psd"), Role::ChangedFrom("x.psd"));
    assert!(error.unwrap_err().to_string().contains("a.psd"));
}

#[test]
fn pictures_of_one_project_do_not_mix() {
    let mut e = worked_on();
    let (_, before) = model(&e);
    // The same names, numbers and places as in the first picture.
    let other = |color| {
        picture(vec![
            layer("eye", 1, [20, 20], [30, 20], color),
            layer("mouth", 2, [30, 60], [24, 12], color),
        ])
    };
    let done = e.reimport_psd(&other(RED), &how("other.psd"), Role::Another);
    let done = done.unwrap();
    assert_eq!(
        (done.replaced, done.added.len(), done.meshes.len()),
        (0, 2, 2)
    );
    assert!(done.missing.is_empty());
    let count = |e: &Editor| model(e).1.meshes.len();
    assert_eq!(count(&e), before.meshes.len() + 2);

    // A name that no picture has does not say which one is meant.
    let error = e.reimport_psd(&other(GREEN), &how("new.psd"), Role::Changed);
    assert!(error.unwrap_err().to_string().contains("a.psd, other.psd"));
    let first = model(&e).0;
    let done = e.reimport_psd(&other(GREEN), &how("other.psd"), Role::Changed);
    let done = done.unwrap();
    assert_eq!(
        (done.replaced, done.added.len(), done.missing.len()),
        (2, 0, 0)
    );
    assert_eq!(count(&e), before.meshes.len() + 2);

    // The atlas of the first picture did not change.
    let texture = |p: &Project| {
        let m = p.model().unwrap();
        let made = moc3(&m, &Settings::of(&m)).unwrap();
        p.atlas(&made.textures[0]).unwrap().pixels
    };
    assert!(texture(&first) == texture(&model(&e).0));
}
