//! A finished model as the template for another drawing.

mod common;

use common::{Player, bare, sample, tree_is_whole};
use l2d_edit::ops;
use l2d_edit::{Editor, OrderFrom, Template};
use serde_json::json;

#[test]
fn a_drawing_moves_like_the_model_it_was_taken_from() {
    let Some(data) = sample(common::FREE) else {
        return;
    };
    let whole = Editor::open(&data).unwrap();
    let mut e = bare(&data);
    let before = Player::new(&e);
    let how = Template {
        order: OrderFrom::Template,
        ..Template::default()
    };
    let done = e
        .apply_template(Editor::open(&data).unwrap(), None, &how)
        .unwrap();
    assert!(done.alone.is_empty(), "{:?}", done.alone);
    for p in &done.pairs {
        assert!(p.why == "name" && p.apart < 1e-4, "{p:?}");
    }
    let e = Editor::open(&e.write()).unwrap();
    tree_is_whole(&e);
    let after = Player::new(&e);
    let model = Player::new(&whole);
    // At the default values nothing has moved.
    let place = |p: &Player, id: &str, pose: &[(String, f32)]| {
        let ids = p.model.moc().ids(l2d_moc3::Sec::MeshId);
        let i = ids.iter().position(|x| x == id).unwrap();
        p.at(pose).drawables[i].positions.clone()
    };
    let far = |a: &[f32], b: &[f32]| {
        assert_eq!(a.len(), b.len());
        let all = a.iter().zip(b).map(|(a, b)| (a - b).abs());
        all.fold(0.0, f32::max)
    };
    for p in &done.pairs {
        let d = far(&place(&before, &p.mesh, &[]), &place(&after, &p.mesh, &[]));
        assert!(d < 2e-4, "{} moved by {d}", p.mesh);
    }
    // And the same mesh with the same forms follows the same way.
    let mut worst: f32 = 0.0;
    for pose in model.poses(6) {
        for p in &done.pairs {
            let d = far(
                &place(&model, &p.template, &pose),
                &place(&after, &p.mesh, &pose),
            );
            worst = worst.max(d);
        }
    }
    assert!(worst < 2e-3, "{worst}");
}

#[test]
fn other_ways_to_find_partners() {
    let Some(data) = sample(common::FREE) else {
        return;
    };
    let whole = Editor::open(&data).unwrap();
    let mut e = bare(&data);
    let how = Template {
        names: false,
        pairs: [("ArtMesh44".to_owned(), None)].into(),
        ..Template::default()
    };
    let done = e.apply_template(whole, None, &how).unwrap();
    assert_eq!(done.alone, ["ArtMesh44"]);
    let right = done.pairs.iter().filter(|p| p.mesh == p.template).count();
    assert!(
        right * 100 >= done.pairs.len() * 95,
        "{right} of {}",
        done.pairs.len()
    );
    let none = ops::run(
        &mut e,
        &json!({"do": "apply_template", "template": "missing.cmo3"}),
    );
    assert!(none.is_err());
}
