//! Points and edges of finished meshes, and deform paths.

mod common;

use common::{Canvas, FREE, Points, REN, sample};
use l2d_edit::{Editor, MeshView, ops};
use serde_json::{Value, json};

const HAIR: &str = "ArtMesh54";

fn far(a: [f32; 2], b: [f32; 2]) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

fn of<'a>(points: &'a Points, id: &str) -> &'a [[f32; 2]] {
    let found = points.iter().find(|(i, _)| i == id);
    &found.unwrap_or_else(|| panic!("no {id}")).1
}

fn area(v: &MeshView) -> f32 {
    let one = |t: &[usize; 3]| {
        let [a, b, c] = t.map(|i| v.points[i]);
        ((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])) / 2.0
    };
    v.triangles.iter().map(one).sum()
}

fn run(e: &mut Editor, op: Value) -> Result<Value, l2d_edit::Error> {
    ops::run(e, &op).map(|mut v| v.remove(0))
}

#[test]
fn meshes_can_be_refined_in_all_poses() {
    for file in [FREE, REN] {
        let Some(data) = sample(file) else { return };
        let mut e = Editor::open(&data).unwrap();
        let old = Canvas::new(&e);
        let poses = old.player.poses(3);
        let before: Vec<Points> = poses.iter().map(|p| old.at(p)).collect();
        let meshes: Vec<String> = before[0].iter().map(|(id, _)| id.clone()).collect();
        let mut done = Vec::new();
        for id in meshes.iter().step_by(9) {
            let view = e.mesh_view(id).unwrap();
            let count = e.refine_mesh(id).unwrap();
            let new = e.mesh_view(id).unwrap();
            assert_eq!(new.triangles.len(), view.triangles.len() * 4, "{id}");
            assert_eq!(new.points.len(), count);
            let sizes = (area(&view).abs(), area(&new).abs());
            assert!(
                (sizes.0 - sizes.1).abs() <= sizes.0 * 1e-3 + 0.01,
                "{id}: {sizes:?}"
            );
            done.push(id);
        }
        assert!(done.len() > 8);
        let new = Canvas::new(&e);
        for (pose, before) in poses.iter().zip(&before) {
            let after = new.at(pose);
            for id in meshes.iter() {
                let (a, b) = (of(before, id), of(&after, id));
                assert_eq!(a.len() == b.len(), !done.contains(&id));
                // The first points are the old ones, also when they are glued
                // or follow curves.
                let worst = a
                    .iter()
                    .zip(b)
                    .map(|(a, b)| far(*a, *b))
                    .fold(0.0, f32::max);
                assert!(worst < 0.05, "{id}: {worst}");
            }
        }
    }
}

#[test]
fn points_can_go_come_and_move() {
    let Some(data) = sample(FREE) else { return };
    let mut e = Editor::open(&data).unwrap();
    let before = e.mesh_view(HAIR).unwrap();
    // A change that is none.
    run(&mut e, json!({ "do": "edit_mesh", "mesh": HAIR })).unwrap();
    let same = e.mesh_view(HAIR).unwrap();
    assert_eq!(same.triangles.len(), before.triangles.len());
    assert!((area(&same) - area(&before)).abs() < 1.0);
    let worst = same
        .points
        .iter()
        .zip(&before.points)
        .map(|(a, b)| far(*a, *b));
    assert!(worst.fold(0.0, f32::max) < 1e-2);

    // A border point goes, the border closes again.
    let on_border = before.border[0][0];
    let answer = run(
        &mut e,
        json!({ "do": "edit_mesh", "mesh": HAIR, "delete": [on_border] }),
    );
    let count = answer.unwrap()["points"].as_u64().unwrap() as usize;
    assert_eq!(count, before.points.len() - 1);
    let less = e.mesh_view(HAIR).unwrap();
    assert_eq!(less.border.len(), before.border.len() - 1);
    assert!(area(&less).abs() < area(&before).abs() * 1.05);

    // The middle of a triangle, and a place outside.
    let [a, b, c] = less.triangles[3].map(|i| less.points[i]);
    let middle = [0, 1].map(|k| (a[k] + b[k] + c[k]) / 3.0);
    let left = less
        .points
        .iter()
        .copied()
        .min_by(|a, b| a[0].total_cmp(&b[0]))
        .unwrap();
    let out = [left[0] - 30.0, left[1]];
    let op = json!({ "do": "edit_mesh", "mesh": HAIR, "add": [middle, out] });
    run(&mut e, op).unwrap();
    let more = e.mesh_view(HAIR).unwrap();
    assert_eq!(more.points.len(), count + 2);
    assert!(far(more.points[count], middle) < 0.05 && far(more.points[count + 1], out) < 0.2);
    assert_eq!(more.border.len(), less.border.len() + 1);
    assert!(area(&more).abs() > area(&less).abs());

    // Moving a point keeps the others where they are.
    let to = [middle[0] + 4.0, middle[1] - 3.0];
    let op = json!({
        "do": "edit_mesh", "mesh": HAIR, "move": [{ "point": count, "to": to }],
    });
    run(&mut e, op).unwrap();
    let moved = e.mesh_view(HAIR).unwrap();
    for (i, (a, b)) in moved.points.iter().zip(&more.points).enumerate() {
        let want = if i == count { to } else { *b };
        assert!(far(*a, want) < 0.1, "{i}");
    }
    assert!((area(&moved) - area(&more)).abs() < 1.0);

    for wrong in [
        json!({ "do": "edit_mesh", "mesh": HAIR, "delete": [9999] }),
        json!({ "do": "edit_mesh", "mesh": HAIR, "connect": [[1, 1]] }),
        json!({ "do": "edit_mesh", "mesh": HAIR, "move": [{ "point": 1 }] }),
        json!({ "do": "draw_mesh", "mesh": HAIR, "outline": [[1, 1], [2, 2]] }),
        json!({ "do": "draw_mesh", "mesh": HAIR, "points": [[1, 1]], "edges": [[0, 4]] }),
        json!({ "do": "stroke_mesh", "mesh": HAIR, "line": [[1, 1]], "width": 5 }),
    ] {
        let mut e = Editor::open(&e.write()).unwrap();
        assert!(run(&mut e, wrong.clone()).is_err(), "{wrong}");
    }
}

#[test]
fn a_glue_loses_the_pairs_of_points_that_go() {
    let Some(data) = sample(REN) else { return };
    let mut e = Editor::open(&data).unwrap();
    let id = "Glue__ArtMesh48__ArtMesh49";
    let (meshes, pairs) = e.glue_pairs(id).unwrap();
    let gone = pairs[0].vertices[0];
    run(
        &mut e,
        json!({ "do": "edit_mesh", "mesh": meshes[0], "delete": [gone] }),
    )
    .unwrap();
    let left = e.glue_pairs(id).unwrap().1;
    assert_eq!(left.len(), pairs.len() - 1);
    for (a, b) in left.iter().zip(&pairs[1..]) {
        assert!(far(a.places[0], b.places[0]) < 0.05 && a.weights == b.weights);
    }
    assert!(run(&mut e, json!({ "do": "draw_mesh", "mesh": meshes[0] })).is_err());
}

#[test]
fn bands_and_outlines_make_meshes() {
    let Some(data) = sample(FREE) else { return };
    let mut e = Editor::open(&data).unwrap();
    for centre in [false, true] {
        let op = json!({
            "do": "stroke_mesh", "mesh": HAIR, "width": 60, "step": 50, "centre": centre,
            "line": [[1160, 470], [1110, 950], [1130, 1290]],
        });
        let count = run(&mut e, op).unwrap()["points"].as_u64().unwrap() as usize;
        let v = e.mesh_view(HAIR).unwrap();
        assert_eq!(v.points.len(), count);
        // About as long as the line and as wide as the band.
        let (long, size) = (830.0f32, area(&v).abs());
        assert!((size / (long * 120.0) - 1.0).abs() < 0.15, "{size}");
        assert_eq!(v.triangles.len(), if centre { 34 } else { 17 });
    }
    let op = json!({
        "do": "draw_mesh", "mesh": HAIR,
        "outline": [[1020, 430], [1270, 430], [1270, 1320], [1020, 1320]],
        "points": [[1140, 700], [1140, 1000]], "edges": [[4, 5]],
    });
    run(&mut e, op).unwrap();
    let v = e.mesh_view(HAIR).unwrap();
    assert_eq!(
        (v.points.len(), v.border.len(), v.triangles.len()),
        (6, 4, 6)
    );
    assert!((area(&v).abs() - 250.0 * 890.0).abs() < 100.0);
    assert!(v.inner.contains(&[4, 5]));
}

#[test]
fn paths_are_kept_on_their_mesh() {
    let Some(data) = sample(FREE) else { return };
    let mut e = Editor::open(&data).unwrap();
    let points = [
        [1160.0, 470.0],
        [1120.0, 700.0],
        [1110.0, 950.0],
        [1130.0, 1290.0],
    ];
    let set = json!({ "do": "set_path", "mesh": HAIR, "points": points, "corners": [1] });
    run(&mut e, set.clone()).unwrap();
    run(&mut e, set).unwrap();
    let check = |e: &Editor| {
        let paths = e.paths(HAIR).unwrap();
        assert_eq!(paths.len(), 1);
        assert_eq!(
            (paths[0].corners.as_slice(), paths[0].closed),
            (&[1][..], false)
        );
        for (a, b) in paths[0].points.iter().zip(points) {
            assert!(far(*a, b) < 0.1, "{a:?} {b:?}");
        }
    };
    check(&e);
    e.refine_mesh(HAIR).unwrap();
    check(&e);
    check(&Editor::open(&e.write()).unwrap());
    // Bending along it moves its points about as far as asked.
    let to = [[1160, 470], [1110, 700], [1070, 940], [1040, 1270]];
    run(&mut e, json!({ "do": "bend", "object": HAIR, "to": to })).unwrap();
    let after = e.paths(HAIR).unwrap()[0].points.clone();
    for (a, b) in after.iter().zip(to) {
        assert!(far(*a, b.map(|v| v as f32)) < 12.0, "{a:?} {b:?}");
    }
    // Or by an angle at its end: the start stays, the end turns by all of it.
    let turned = |e: &Editor| {
        let p = e.paths(HAIR).unwrap()[0].points.clone();
        let way = |a: [f32; 2], b: [f32; 2]| (b[1] - a[1]).atan2(b[0] - a[0]).to_degrees();
        [way(p[0], p[1]), way(p[2], p[3])]
    };
    let was = turned(&e);
    run(
        &mut e,
        json!({ "do": "bend", "object": HAIR, "by": 40, "from": 0.2 }),
    )
    .unwrap();
    let is = turned(&e);
    assert!((is[0] - was[0]).abs() < 6.0, "{was:?} {is:?}");
    assert!((is[1] - was[1] - 40.0).abs() < 8.0, "{was:?} {is:?}");
    for wrong in [
        json!({"by": 40, "to": to}),
        json!({}),
        json!({"by": 40, "from": 1}),
    ] {
        let mut op = wrong;
        op["do"] = json!("bend");
        op["object"] = json!(HAIR);
        assert!(run(&mut e, op).is_err());
    }
    run(&mut e, json!({ "do": "delete_path", "mesh": HAIR })).unwrap();
    assert!(e.paths(HAIR).unwrap().is_empty());
    assert!(run(&mut e, json!({ "do": "delete_path", "mesh": HAIR })).is_err());
}
