//! Line art: drawn, keyed, and turned into meshes.

mod common;

use common::{Player, sample, tree_is_whole};
use l2d_edit::ops;
use l2d_edit::{Editor, Error};
use serde_json::{Value, json};

fn run(e: &mut Editor, op: Value) -> Result<Value, Error> {
    ops::run(e, &op).map(|mut v| v.remove(0))
}

/// Vertices of a drawable on the canvas of a model without other settings.
fn points(p: &Player, id: &str, pose: &[(&str, f32)]) -> Vec<[f32; 2]> {
    let pose: Vec<(String, f32)> = pose.iter().map(|(k, v)| ((*k).into(), *v)).collect();
    let moc = p.model.moc();
    let ids = moc.ids(l2d_moc3::Sec::MeshId);
    let i = ids.iter().position(|x| x == id).unwrap();
    let c = &moc.canvas;
    let place = |p: &[f32]| {
        [
            p[0] * c.pixels_per_unit + c.origin_x,
            c.origin_y - p[1] * c.pixels_per_unit,
        ]
    };
    let f = p.at(&pose);
    f.drawables[i]
        .positions
        .chunks_exact(2)
        .map(place)
        .collect()
}

fn near(a: [f32; 2], b: [f32; 2], by: f32) -> bool {
    (a[0] - b[0]).hypot(a[1] - b[1]) < by
}

#[test]
fn a_line_becomes_a_mesh_that_moves_the_same_way() {
    let mut e = Editor::new("lines", 400, 300).unwrap();
    let script = json!([
        {"do": "create_line", "id": "Brow", "points": [
            {"at": [100, 100], "width": 0, "color": "804020"},
            {"at": [200, 80], "width": 20},
            {"at": [300, 100], "width": 4, "opacity": 0.5}]},
        {"do": "create_line", "id": "Box", "closed": true, "points": [
            {"at": [50, 200], "corner": true}, {"at": [150, 200], "corner": true},
            {"at": [150, 260], "corner": true}, {"at": [50, 260], "corner": true}]},
        {"do": "add_keys", "object": "Brow", "parameter": "ParamAngleX", "at": [-30, 0, 30]},
        {"do": "change_forms", "object": "Brow", "at": {"ParamAngleX": 30}, "move": [10, 0]},
        {"do": "change_line", "line": "Brow", "at": {"ParamAngleX": 30},
            "points": [{"index": 1, "width": 40}]},
        {"do": "create_warp", "objects": ["Box"], "id": "Warp1"},
        {"do": "add_line_point", "line": "Box", "index": 1},
        {"do": "add_line_point", "line": "Box", "index": 5, "share": 0.25},
        {"do": "show_line", "line": "Box"},
        {"do": "show_line", "line": "Brow", "pose": {"ParamAngleX": 15}},
    ]);
    let answers = ops::run(&mut e, &script).unwrap();
    let box_points: Vec<Value> = answers[8]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["at"].clone())
        .collect();
    let want = [
        [50, 200],
        [100, 200],
        [150, 200],
        [150, 260],
        [50, 260],
        [50, 245],
    ];
    for (a, b) in box_points.iter().zip(want) {
        for c in 0..2 {
            assert!(
                (a[c].as_f64().unwrap() - f64::from(b[c])).abs() < 0.01,
                "{box_points:?}"
            );
        }
    }
    assert_eq!(answers[9][1]["at"], json!([205.0, 80.0]));
    assert_eq!(answers[9][1]["width"], 30.0);
    assert_eq!(answers[9][2]["color"], "804020");

    // It can be read again, and an edit and its reverse change nothing.
    let mut e = Editor::open(&e.write()).unwrap();
    let before = e.write();
    let forth =
        json!({"do": "change_line", "line": "Brow", "points": [{"index": 0, "opacity": 0.5}]});
    let back = json!({"do": "change_line", "line": "Brow", "points": [{"index": 0, "opacity": 1}]});
    run(&mut e, forth).unwrap();
    assert!(e.write() != before);
    run(&mut e, back).unwrap();
    assert!(e.write() == before);

    let made = run(&mut e, json!({"do": "lines_to_meshes"})).unwrap();
    assert_eq!(made["meshes"], json!(["Brow", "Box"]));
    ops::run(&mut e, &json!({"do": "create_atlas"})).unwrap();
    let again = Editor::open(&e.write()).unwrap();
    tree_is_whole(&again);
    let p = Player::new(&again);
    // Two or three points at each place; those of the thick line are beside
    // and on it.
    let rest = points(&p, "Brow", &[]);
    let there = |all: &[[f32; 2]], at: [f32; 2]| all.iter().any(|p| near(*p, at, 0.1));
    assert!(
        there(&rest, [200.0, 80.0]) && there(&rest, [200.0, 69.0]) && there(&rest, [200.0, 91.0])
    );
    let wide = points(&p, "Brow", &[("ParamAngleX", 30.0)]);
    assert!(there(&wide, [210.0, 59.0]) && there(&wide, [210.0, 101.0]));
    let frame = points(&p, "Box", &[]);
    // Corners are sharp.
    for at in [[46.0, 196.0], [154.0, 264.0], [54.0, 204.0]] {
        assert!(there(&frame, at), "{at:?} {frame:?}");
    }
    assert!(run(&mut e, json!({"do": "change_line", "line": "Brow"})).is_err());
}

#[test]
fn a_line_around_a_mesh() {
    let Some(data) = sample(common::FREE) else {
        return;
    };
    let mut e = Editor::open(&data).unwrap();
    let mesh = "ArtMesh44";
    let area = e.boxes(&[mesh.into()]).unwrap()[mesh];
    let made = run(
        &mut e,
        json!({"do": "outline", "mesh": mesh, "id": "Edge", "width": 8}),
    )
    .unwrap();
    assert!(made["points"].as_u64().unwrap() > 6, "{made}");
    let line = e.line_points("Edge", &[]).unwrap();
    for p in &line {
        for c in 0..2 {
            assert!(p.at[c] > area[c] - 12.0 && p.at[c] < area[c] + area[c + 2] + 12.0);
        }
    }
    let wide = |c: usize| {
        let all = line.iter().map(|p| p.at[c]);
        all.clone().fold(f32::MIN, f32::max) - all.fold(f32::MAX, f32::min)
    };
    assert!(
        wide(0) > area[2] * 0.6 && wide(1) > area[3] * 0.6,
        "{area:?}"
    );
}
