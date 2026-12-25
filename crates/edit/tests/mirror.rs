//! Corners, the other side of movements, and objects turned over: checked on
//! the canvas, where it can be seen.

mod common;

use common::{Canvas, FREE, Points, largest, sample};
use l2d_edit::{Editor, Import, import_psd, ops};
use l2d_project::Project;
use l2d_psd::{Content, Document, Layer, Picture};
use serde_json::{Value, json};

fn flipped(mut p: Points, middle: [f32; 2], axes: [bool; 2]) -> Points {
    for point in p.iter_mut().flat_map(|(_, m)| m) {
        for i in 0..2 {
            if axes[i] {
                point[i] = 2.0 * middle[i] - point[i];
            }
        }
    }
    p
}

/// A face in the middle of the canvas.
fn face() -> Editor {
    let picture = Picture {
        x: 60,
        y: 50,
        width: 80,
        height: 60,
        pixels: vec![[200, 180, 160, 255]; 80 * 60],
    };
    let psd = Document {
        width: 200,
        height: 160,
        layers: vec![Layer::new("face", Content::Picture(picture))],
        notes: Vec::new(),
    };
    let how = Import {
        name: "girl".into(),
        file: "girl.psd".into(),
        clipping: true,
    };
    let (mut e, _) = import_psd(&psd, &how).unwrap();
    run(&mut e, json!([{ "do": "create_atlas" }]));
    e
}

fn run(e: &mut Editor, script: Value) -> Vec<Value> {
    ops::run(e, &script).unwrap()
}

#[test]
fn corners_add_what_both_parameters_do() {
    let mut e = face();
    let at = |x: Value, y: Value| json!({ "ParamAngleX": x, "ParamAngleY": y });
    let answers = run(
        &mut e,
        json!([
            { "do": "add_keys", "object": "face", "parameter": "ParamAngleX", "count": 3 },
            { "do": "add_keys", "object": "face", "parameter": "ParamAngleY", "count": 3 },
            { "do": "change_forms", "object": "face", "at": at(json!(30), json!(0)), "move": [10, 3], "opacity": 0.6 },
            { "do": "change_forms", "object": "face", "at": at(json!(0), json!(30)), "move": [-2, 20], "opacity": 0.3 },
            { "do": "change_forms", "object": "face", "at": at(json!(0), json!(-30)), "move": [0, -7] },
            { "do": "synthesize_corners", "parameters": ["ParamAngleX", "ParamAngleY"], "corners": ["++", "+-"] },
        ]),
    );
    assert_eq!(answers[5], json!({ "forms": { "face": 2 } }));
    let c = Canvas::new(&e);
    let first = |p: Points| p[0].1[0];
    let rest = first(c.pose(&[]));
    let moved = |x: f32, y: f32| {
        let p = first(c.pose(&[("ParamAngleX", x), ("ParamAngleY", y)]));
        [p[0] - rest[0], p[1] - rest[1]].map(|v| (v * 100.0).round() / 100.0)
    };
    assert_eq!(moved(30.0, 30.0), [8.0, 23.0]);
    assert_eq!(moved(30.0, -30.0), [10.0, -4.0]);
    // Not asked for: as it was.
    assert_eq!(moved(-30.0, 30.0), [0.0, 0.0]);
    // 0.6 + 0.3 - 1 is less than nothing.
    let frame = c
        .player
        .at(&[("ParamAngleX".into(), 30.0), ("ParamAngleY".into(), 30.0)]);
    assert_eq!(frame.drawables[0].opacity, 0.0);

    let few = json!({ "do": "synthesize_corners", "parameters": ["ParamAngleX", "ParamAngleZ"], "objects": ["face"] });
    assert!(ops::run(&mut e, &few).is_err());
}

#[test]
fn the_other_side_of_a_movement_is_its_mirror_image() {
    for vertical in [false, true] {
        let mut e = face();
        let direction = if vertical { "vertical" } else { "horizontal" };
        run(
            &mut e,
            json!([
                { "do": "create_rotation", "objects": ["face"], "id": "Neck", "origin": [100, 130] },
                { "do": "add_keys", "object": "Neck", "parameter": "ParamAngleX", "at": [0, 30] },
                { "do": "add_keys", "object": "face", "parameter": "ParamAngleX", "at": [0, 30] },
                { "do": "change_forms", "object": "Neck", "at": { "ParamAngleX": 30 }, "move": [12, 5], "rotate": 17, "scale": 1.2 },
                { "do": "change_forms", "object": "face", "at": { "ParamAngleX": 30 }, "move": [4, -9], "scale_by": [0.8, 1.1], "opacity": 0.5 },
            ]),
        );
        let mut mirrored = json!({ "do": "mirror_motion", "objects": ["face", "Neck"], "parameter": "ParamAngleX", "from": 30, "direction": direction });
        if vertical {
            // The middle of the face, not of the canvas.
            mirrored["axis"] = json!(80);
        }
        assert_eq!(run(&mut e, mirrored), [json!({ "to": -30.0 })]);
        let c = Canvas::new(&e);
        let (rest, one, other) = (
            c.pose(&[]),
            c.pose(&[("ParamAngleX", 30.0)]),
            c.pose(&[("ParamAngleX", -30.0)]),
        );
        let axes = [!vertical, vertical];
        let middle = [100.0, 80.0];
        let mirror = |p: [f32; 2]| {
            [0, 1].map(|i| {
                if axes[i] {
                    2.0 * middle[i] - p[i]
                } else {
                    p[i]
                }
            })
        };
        let near = |a: [f32; 2], b: [f32; 2]| (a[0] - b[0]).abs() + (a[1] - b[1]).abs() < 0.02;
        for (i, p) in rest[0].1.iter().enumerate() {
            let partner = rest[0].1.iter().position(|q| near(*q, mirror(*p))).unwrap();
            let want = mirror(one[0].1[partner]);
            assert!(
                near(other[0].1[i], want),
                "{direction} {i}: {:?} {want:?}",
                other[0].1[i]
            );
        }
        let opacity = |x: f32| c.player.at(&[("ParamAngleX".into(), x)]).drawables[0].opacity;
        assert_eq!(opacity(-30.0), opacity(30.0));
    }
}

#[test]
fn a_model_turned_over_is_the_mirror_image_in_every_pose() {
    let Some(data) = sample(FREE) else { return };
    let e = Editor::open(&data).unwrap();
    let before = Canvas::new(&e);
    let model = Project::read(&data).unwrap().model().unwrap();
    let on_canvas = |d: &Option<std::rc::Rc<str>>| match d {
        None => true,
        Some(g) => !model.deformers.iter().any(|x| x.guid == *g),
    };
    let deformers = model.deformers.iter().filter(|d| on_canvas(&d.deformer));
    let meshes = model.meshes.iter().filter(|m| on_canvas(&m.deformer));
    let top: Vec<&str> = deformers
        .map(|d| d.id.as_str())
        .chain(meshes.map(|m| m.id.as_str()))
        .collect();
    let poses = before.player.poses(12);
    for axes in [[true, false], [false, true], [true, true]] {
        let mut e = Editor::open(&data).unwrap();
        let script =
            json!({ "do": "reflect", "objects": top, "horizontal": axes[0], "vertical": axes[1] });
        run(&mut e, script.clone());
        let after = Canvas::new(&e);
        for pose in &poses {
            let want = flipped(before.at(pose), before.middle, axes);
            let most = largest(&after.at(pose), &want);
            assert!(most < 0.05, "{axes:?}: {most} pixels");
        }
        // Twice is as before.
        run(&mut e, script);
        let again = Canvas::new(&e);
        let most = largest(&again.at(&poses[0]), &before.at(&poses[0]));
        assert!(most < 0.05, "{axes:?} twice: {most} pixels");
    }
}
