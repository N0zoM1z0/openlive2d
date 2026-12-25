//! The example of the repository, built from its picture step by step.

mod common;

use std::path::Path;

use common::Player;
use l2d_edit::{Editor, Import, import_psd, ops};
use l2d_moc3::Sec;
use serde_json::{Value, json};

fn example(name: &str) -> Vec<u8> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/mascot");
    std::fs::read(dir.join(name)).unwrap()
}

fn step(e: &mut Editor, name: &str) {
    let script: Value = serde_json::from_slice(&example(name)).unwrap();
    ops::run(e, &script).unwrap_or_else(|x| panic!("{name}: {x}"));
}

#[test]
fn a_model_from_nothing_but_a_picture() {
    let picture = l2d_svg::read(&example("mascot.svg"), None).unwrap();
    assert!(picture.notes.is_empty(), "{:?}", picture.notes);
    let how = Import {
        name: "mascot".into(),
        file: "mascot.svg".into(),
        clipping: true,
    };
    let (mut e, notes) = import_psd(&picture, &how).unwrap();
    assert!(notes.is_empty(), "{notes:?}");
    let all = e.visible_meshes();
    assert_eq!(all.len(), 45);
    let mesh = json!({"do": "generate_mesh", "objects": all, "preset": "standard"});
    ops::run(&mut e, &mesh).unwrap();
    ops::run(&mut e, &json!({"do": "create_atlas", "objects": all})).unwrap();
    // The face without the networks of the reference.
    for name in [
        "1-deformers.json",
        "2-face-plain.json",
        "3-rig.json",
        "4-physics.json",
    ] {
        step(&mut e, name);
    }

    let p = Player::new(&e);
    let ids = p.model.moc().ids(Sec::MeshId).to_vec();
    let unit = p.model.moc().canvas.pixels_per_unit;
    // Middle and size of a mesh at a pose, in pixels, y down.
    let place = |id: &str, pose: &[(&str, f32)]| -> [f32; 4] {
        let pose: Vec<(String, f32)> = pose.iter().map(|(k, v)| (k.to_string(), *v)).collect();
        let i = ids.iter().position(|x| x == id).unwrap();
        let points = &p.at(&pose).drawables[i].positions;
        let ends = |k: usize| {
            let all = points.iter().skip(k).step_by(2);
            all.fold([f32::MAX, f32::MIN], |[a, b], v| [a.min(*v), b.max(*v)])
        };
        let ([l, r], [low, high]) = (ends(0), ends(1));
        [l + r, -low - high, 2.0 * (r - l), 2.0 * (high - low)].map(|v| v / 2.0 * unit)
    };
    // How far a closed eye is from a flat bow at most, as a share of its width.
    let unrest = |id: &str, open: &str| -> f32 {
        let i = ids.iter().position(|x| x == id).unwrap();
        let points = &p.at(&[(open.to_string(), 0.0)]).drawables[i].positions;
        let points = points.as_chunks::<2>().0;
        let xs = || points.iter().map(|p| p[0]);
        let (l, r) = (xs().fold(f32::MAX, f32::min), xs().fold(f32::MIN, f32::max));
        // Least squares for a + b u + c u^2, u from -1 to 1.
        let row = |p: &[f32; 2]| {
            let u = f64::from(2.0 * (p[0] - l) / (r - l) - 1.0);
            [1.0, u, u * u, f64::from(p[1])]
        };
        let mut m = [[0.0f64; 4]; 3];
        for v in points.iter().map(row) {
            (0..3).for_each(|a| (0..4).for_each(|b| m[a][b] += v[a] * v[b]));
        }
        for a in 0..3 {
            let pivot = m[a];
            for (_, other) in m.iter_mut().enumerate().filter(|(b, _)| *b != a) {
                let f = other[a] / pivot[a];
                (0..4).for_each(|k| other[k] -= f * pivot[k]);
            }
        }
        let c = [0, 1, 2].map(|a| m[a][3] / m[a][a]);
        let off = |v: [f64; 4]| (v[3] - c[0] - c[1] * v[1] - c[2] * v[2]).abs();
        points.iter().map(row).map(off).fold(0.0, f64::max) as f32 / (r - l)
    };
    for side in ["L", "R"] {
        let (white, lash) = (format!("EyeWhite{side}"), format!("LashUpper{side}"));
        let (open, smile) = (
            format!("ParamEye{side}Open"),
            format!("ParamEye{side}Smile"),
        );
        let rest = place(&white, &[]);
        let shut = place(&white, &[(&open, 0.0)]);
        let glad = place(&white, &[(&open, 0.0), (&smile, 1.0)]);
        assert!(rest[3] > 160.0, "{rest:?}");
        // What is left of the white hides behind the lashes.
        assert!(shut[3] < 0.4 * rest[3], "{shut:?}");
        let (up, down) = (place(&lash, &[]), place(&lash, &[(&open, 0.0)]));
        assert!(down[1] - up[1] > 80.0, "{up:?} {down:?}");
        let smiling = place(&lash, &[(&open, 0.0), (&smile, 1.0)]);
        assert!(up[1] < smiling[1] && smiling[1] < down[1], "{smiling:?}");
        // The closed lid is one flat bow, with no kink beside the corners.
        let off = unrest(&white, &open);
        assert!(off < 0.025, "{off}");
        assert!(glad[1] < shut[1]);
    }
    let mouth = |open: f32, form: f32| {
        let pose = [("ParamMouthOpenY", open), ("ParamMouthForm", form)];
        place("MouthInside", &pose)
    };
    // Drawn open and smiling: that is the picture itself.
    let drawn = mouth(1.0, 1.0);
    assert!(drawn[3] > 60.0);
    for form in [-1.0, 0.0, 1.0] {
        assert!(mouth(0.0, form)[3] < 0.4 * drawn[3], "{form}");
        assert!(mouth(1.0, form)[3] > 0.6 * drawn[3], "{form}");
    }
    assert!(mouth(1.0, 0.0)[2] < 0.8 * drawn[2]);
    // The face goes where it looks, what is behind it the other way.
    let turned = |id: &str| {
        let at = |v: f32| place(id, &[("ParamAngleX", v)])[0];
        at(30.0) - at(-30.0)
    };
    assert!(turned("Nose") > 80.0 && turned("Nose") > turned("EarL"));
    assert!(turned("HairBack") < -20.0 && turned("HairFront") > 50.0);
    // Nothing is torn or far away at any pose.
    for pose in p.poses(20) {
        for d in p.at(&pose).drawables {
            assert!(d.positions.iter().all(|v| v.abs() < 1.5));
        }
    }
}
