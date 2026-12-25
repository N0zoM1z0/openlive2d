//! Forms taken from other poses, warp deformers with handles, and turning.

mod common;

use common::{Canvas, FREE, Points, REN, largest, sample};
use l2d_edit::{Editor, Error, ops};
use serde_json::{Value, json};

fn run(e: &mut Editor, op: Value) -> Result<Value, Error> {
    ops::run(e, &op).map(|mut v| v.remove(0))
}

fn of<'a>(points: &'a Points, id: &str) -> &'a [[f32; 2]] {
    let found = points.iter().find(|(i, _)| i == id);
    &found.unwrap_or_else(|| panic!("no {id}")).1
}

/// Largest distance of the vertices of one mesh.
fn worst(a: &Points, b: &Points, id: &str) -> f32 {
    let pairs = of(a, id).iter().zip(of(b, id));
    pairs
        .map(|(a, b)| (a[0] - b[0]).hypot(a[1] - b[1]))
        .fold(0.0, f32::max)
}

fn middle(points: &Points, id: &str) -> [f32; 2] {
    let p = of(points, id);
    [0, 1].map(|k| p.iter().map(|p| p[k]).sum::<f32>() / p.len() as f32)
}

#[test]
fn forms_can_be_taken_from_other_poses() {
    let Some(data) = sample(FREE) else { return };
    let mut e = Editor::open(&data).unwrap();
    let old = Canvas::new(&e);
    let (tie, hair) = ("ArtMesh61", "ArtMesh54");
    let left = old.pose(&[("ParamRibbon", -1.0)]);
    let bent = old.pose(&[("ParamAngleX", 30.0)]);
    let paste = json!({"do": "paste_form", "object": tie, "at": {"ParamRibbon": 1},
        "pose": {"ParamRibbon": -1}});
    assert_eq!(run(&mut e, paste).unwrap()["forms"], 1);
    let on_canvas = json!({"do": "paste_form", "object": hair, "at": {"ParamHairSideUp": 0},
        "pose": {"ParamAngleX": 30}, "on_canvas": true});
    run(&mut e, on_canvas).unwrap();
    let new = Canvas::new(&e);
    let right = new.pose(&[("ParamRibbon", 1.0)]);
    assert!(worst(&right, &left, tie) < 0.01);
    assert!(worst(&new.pose(&[("ParamRibbon", -1.0)]), &left, tie) < 0.01);
    let way = worst(&old.pose(&[]), &bent, hair);
    assert!(way > 10.0, "{way}");
    // Going into a warp and out again ends within a small part of a pixel.
    let gap = worst(&new.pose(&[]), &bent, hair);
    assert!(gap < 0.5, "{gap}");

    // Half way, and only one point.
    let start = Canvas::new(&e);
    let (rest, form) = (start.pose(&[]), start.pose(&[("ParamRibbon", 1.0)]));
    run(
        &mut e,
        json!({"do": "paste_form", "object": tie, "at": {"ParamRibbon": 1}, "weight": 0.5,
            "points": [3]}),
    )
    .unwrap();
    let new = Canvas::new(&e).pose(&[("ParamRibbon", 1.0)]);
    for (i, p) in of(&new, tie).iter().enumerate() {
        let (a, b) = (of(&form, tie)[i], of(&rest, tie)[i]);
        let want = if i == 3 {
            [0, 1].map(|k| (a[k] + b[k]) / 2.0)
        } else {
            a
        };
        assert!((p[0] - want[0]).hypot(p[1] - want[1]) < 0.05, "{i}");
    }

    let bad = [
        json!({"do": "paste_form", "object": tie, "from": hair}),
        json!({"do": "paste_form", "object": tie, "from": "Warp9"}),
        json!({"do": "paste_form", "object": tie, "points": [9999]}),
        json!({"do": "paste_form", "object": tie, "at": {"ParamRibbon": 0.3}}),
    ];
    for op in bad {
        assert!(run(&mut e, op.clone()).is_err(), "{op}");
    }
}

#[test]
fn forms_can_be_put_back() {
    for file in [FREE, REN] {
        let Some(data) = sample(file) else { return };
        let mut e = Editor::open(&data).unwrap();
        let old = Canvas::new(&e);
        let rest = old.pose(&[]);
        // Glue pulls at some of them after that.
        let glues = l2d_project::Project::read(&data)
            .unwrap()
            .model()
            .unwrap()
            .glues;
        let glues = glues.iter().map(|g| e.glue_pairs(&g.id).unwrap().0);
        let glued: Vec<String> = glues.flatten().collect();
        let free = |id: &&String| !glued.contains(id);
        let meshes = rest.iter().map(|m| &m.0).step_by(7).filter(free);
        let meshes: Vec<String> = meshes.cloned().collect();
        assert!(meshes.len() > 9);
        for id in &meshes {
            run(&mut e, json!({"do": "restore_form", "object": id})).unwrap();
        }
        let new = Canvas::new(&e).pose(&[]);
        for id in &meshes {
            let view = e.mesh_view(id).unwrap();
            for (a, b) in of(&new, id).iter().zip(&view.points) {
                let gap = (a[0] - b[0]).hypot(a[1] - b[1]);
                assert!(gap < 0.5, "{file} {id}: {gap}");
            }
        }
    }
    // The face does not turn any more when its deformers are put back.
    let Some(data) = sample(FREE) else { return };
    let mut e = Editor::open(&data).unwrap();
    for id in ["Warp9", "Rotation6", "Rotation"] {
        run(&mut e, json!({"do": "restore_form", "object": id})).unwrap();
    }
    let new = Canvas::new(&e);
    let turned = new.pose(&[("ParamAngleZ", 30.0)]);
    assert!(worst(&turned, &new.pose(&[]), "ArtMesh44") < 0.5);
}

#[test]
fn warps_can_be_divided_and_extended() {
    let Some(data) = sample(FREE) else { return };
    let mut e = Editor::open(&data).unwrap();
    let old = Canvas::new(&e);
    let poses = old.player.poses(4);
    run(
        &mut e,
        json!({"do": "divide_warp", "warp": "Warp9", "size": [10, 10]}),
    )
    .unwrap();
    let new = Canvas::new(&e);
    for pose in &poses {
        let gap = largest(&old.at(pose), &new.at(pose));
        assert!(gap < 12.0, "{gap}");
    }

    // Everything that hangs on it lies inside afterwards, where it was.
    let mut e = Editor::open(&data).unwrap();
    let mut grown = 0;
    for id in [
        "Warp9", "Warp12", "Warp17", "Warp22", "Warp31", "Warp41", "Warp7",
    ] {
        let first = run(&mut e, json!({"do": "cover_with_warp", "warp": id})).unwrap();
        let again = run(&mut e, json!({"do": "cover_with_warp", "warp": id})).unwrap();
        assert_eq!(first, again, "{id}");
        grown += 1;
    }
    assert_eq!(grown, 7);
    let new = Canvas::new(&e);
    for pose in &poses {
        let gap = largest(&old.at(pose), &new.at(pose));
        assert!(gap < 3.0, "{gap}");
    }
    for size in [json!([0, 3]), json!([3]), json!([3, 101])] {
        assert!(
            run(
                &mut e,
                json!({"do": "divide_warp", "warp": "Warp9", "size": size})
            )
            .is_err()
        );
    }
}

#[test]
fn warps_follow_few_handles() {
    let Some(data) = sample(FREE) else { return };
    let mut e = Editor::open(&data).unwrap();
    let old = Canvas::new(&e).pose(&[]);
    let hair = "ArtMesh57";
    let pull = |by: Value| {
        json!({"do": "pull_warp", "warp": "Warp24", "at": {"ParamHairBack": 0},
            "pull": [{"knot": [0, 2], "by": by}, {"knot": [1, 2], "by": by},
                     {"knot": [2, 2], "by": by}]})
    };
    assert_eq!(run(&mut e, pull(json!([0, 0]))).unwrap()["forms"], 1);
    let same = Canvas::new(&e).pose(&[]);
    assert!(worst(&old, &same, hair) < 0.01);
    run(&mut e, pull(json!([80, 0]))).unwrap();
    let new = Canvas::new(&e).pose(&[]);
    // The tips go along, the roots stay.
    let (mut top, mut bottom) = (0.0f32, 0.0f32);
    let (a, b) = (of(&old, hair), of(&new, hair));
    let sorted = |k: f32| {
        let mut y: Vec<f32> = a.iter().map(|p| p[1]).collect();
        y.sort_by(f32::total_cmp);
        y[((y.len() - 1) as f32 * k) as usize]
    };
    let (high, low) = (sorted(0.05), sorted(0.95));
    for (a, b) in a.iter().zip(b) {
        if a[1] <= high {
            top = top.max((b[0] - a[0]).abs());
        }
        if a[1] >= low {
            bottom = bottom.max(b[0] - a[0]);
        }
    }
    assert!(
        top < 12.0 && (40.0..110.0).contains(&bottom),
        "{top} {bottom}"
    );

    let handle = json!({"do": "pull_warp", "warp": "Warp24", "grid": [1, 1],
        "pull": [{"knot": [0, 0], "handle": "down", "by": [-60, 0]}]});
    run(&mut e, handle).unwrap();
    let bent = Canvas::new(&e).pose(&[]);
    assert!(worst(&bent, &new, hair) > 5.0);
    run(
        &mut e,
        json!({"do": "smooth_warp", "warp": "Warp24", "grid": [1, 1]}),
    )
    .unwrap();
    let bad = [
        json!({"do": "pull_warp", "warp": "Warp24", "pull": [{"knot": [3, 0], "by": [1, 1]}]}),
        json!({"do": "pull_warp", "warp": "Warp24", "pull": [{"knot": [0, 0]}]}),
        json!({"do": "pull_warp", "warp": "Warp24",
            "pull": [{"knot": [0, 0], "by": [1, 1], "handle": "up"}]}),
        json!({"do": "pull_warp", "warp": hair, "pull": []}),
    ];
    for op in bad {
        assert!(run(&mut e, op.clone()).is_err(), "{op}");
    }
}

#[test]
fn frames_and_brushes_move_points() {
    let Some(data) = sample(FREE) else { return };
    let mut e = Editor::open(&data).unwrap();
    let old = Canvas::new(&e).pose(&[]);
    let id = "ArtMesh70";
    let p = of(&old, id);
    let low = [0, 1].map(|k| p.iter().map(|p| p[k]).fold(f32::MAX, f32::min));
    let high = [0, 1].map(|k| p.iter().map(|p| p[k]).fold(f32::MIN, f32::max));
    let same = json!([low, [high[0], low[1]], [low[0], high[1]], high]);
    run(&mut e, json!({"do": "distort", "object": id, "to": same})).unwrap();
    assert!(worst(&Canvas::new(&e).pose(&[]), &old, id) < 0.01);
    // A trapeze: the corners arrive, straight lines stay straight.
    let to = json!([
        [low[0] + 60.0, low[1]],
        [high[0] - 60.0, low[1]],
        [low[0], high[1]],
        high
    ]);
    run(&mut e, json!({"do": "distort", "object": id, "to": to})).unwrap();
    let new = Canvas::new(&e).pose(&[]);
    let gap = worst(&new, &old, id);
    assert!((50.0..200.0).contains(&gap), "{gap}");
    assert!(
        run(
            &mut e,
            json!({"do": "distort", "object": id, "to": [[0, 0], [1, 1]]})
        )
        .is_err()
    );

    let tie = "ArtMesh61";
    let centre = of(&old, tie)[0];
    let brush = json!({"do": "brush", "object": tie, "at": {"ParamRibbon": 0},
        "centre": centre, "radius": 60, "shift": [0, -12]});
    run(&mut e, brush).unwrap();
    let new = Canvas::new(&e).pose(&[]);
    for (a, b) in of(&old, tie).iter().zip(of(&new, tie)) {
        let far = (a[0] - centre[0]).hypot(a[1] - centre[1]);
        let way = a[1] - b[1];
        let want = if far > 60.0 { 0.0 } else { 12.0 };
        assert!(way > -0.05 && way < want + 0.05, "{far} {way}");
        assert!(far > 0.0 || (way - 12.0).abs() < 0.05);
    }
}

const FACE: [&str; 5] = ["Warp9", "Warp5", "Warp4", "Warp8", "ArtMesh37"];

#[test]
fn heads_turn_like_balls() {
    let Some(data) = sample(FREE) else { return };
    let mut e = Editor::open(&data).unwrap();
    let old = Canvas::new(&e).pose(&[]);
    let ball = json!([1480, 720, 420, 480, 300]);
    let turn = json!({"do": "turn", "objects": FACE, "ball": ball, "centre": [1480, 800],
        "perspective": 0.3});
    let forms = run(&mut e, turn).unwrap()["forms"].as_u64().unwrap();
    assert_eq!(forms, 5 * 8);
    let new = Canvas::new(&e);
    assert!(largest(&new.pose(&[]), &old) < 0.05);
    let nose = |x: f32, y: f32| {
        middle(
            &new.pose(&[("ParamAngleX", x), ("ParamAngleY", y)]),
            "ArtMesh37",
        )
    };
    let rest = nose(0.0, 0.0);
    assert!(nose(30.0, 0.0)[0] > rest[0] + 40.0 && nose(-30.0, 0.0)[0] < rest[0] - 40.0);
    assert!(nose(0.0, 30.0)[1] < rest[1] - 40.0 && nose(0.0, -30.0)[1] > rest[1] + 40.0);
    // The far brow gets narrower than the near one.
    let turned = new.pose(&[("ParamAngleX", 30.0)]);
    let width = |p: &Points, id: &str| {
        let x = of(p, id).iter().map(|p| p[0]);
        x.clone().fold(f32::MIN, f32::max) - x.fold(f32::MAX, f32::min)
    };
    let change = |id: &str| width(&turned, id) / width(&old, id);
    let (near, far) = (change("ArtMesh6"), change("ArtMesh5"));
    assert!(far < 0.95 && far < near, "{near} {far}");
}

#[test]
fn drawn_forms_tell_the_depth() {
    let Some(data) = sample(FREE) else { return };
    let mut e = Editor::open(&data).unwrap();
    let ball = json!([1480, 720, 420, 480, 300]);
    let base = json!({"do": "turn", "objects": ["Warp9"], "centre": [1480, 800]});
    let with = |more: Value| {
        let mut op = base.clone();
        let all = op.as_object_mut().unwrap();
        all.extend(more.as_object().unwrap().clone());
        op
    };
    run(&mut e, with(json!({"ball": ball}))).unwrap();
    let old = Canvas::new(&e);
    // From one corner all the others come out again.
    run(
        &mut e,
        with(json!({"drawn": {"ParamAngleX": 30, "ParamAngleY": 30}})),
    )
    .unwrap();
    let new = Canvas::new(&e);
    for pose in [[30.0, 0.0], [-30.0, 0.0], [-30.0, -30.0], [30.0, 30.0]] {
        let at = [("ParamAngleX", pose[0]), ("ParamAngleY", pose[1])];
        let gap = worst(&old.pose(&at), &new.pose(&at), "ArtMesh44");
        assert!(gap < 1.0, "{pose:?} {gap}");
    }
    for more in [
        json!({"drawn": {"ParamAngleX": 0}}),
        json!({"depth": [1, 2]}),
        json!({"ball": ball, "depth": [1]}),
        json!({"objects": ["PartCore"]}),
        json!({"x": "ParamNone"}),
    ] {
        let op = with(more);
        assert!(run(&mut e, op.clone()).is_err(), "{op}");
    }
}
