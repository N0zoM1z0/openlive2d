//! Deformers for a whole figure, and a face that turns. The parts with networks
//! need the files of the reference in `re-cache/ai`.

mod common;

use std::path::Path;

use common::{Player, bare, sample, tree_is_whole};
use l2d_edit::auto::{Plan, Role, network};
use l2d_edit::face::{FaceMotion, FacePart, Strength};
use l2d_edit::{Editor, ops};
use serde_json::json;

/// What some layers of the sample show.
const ROLES: [(&str, &str); 16] = [
    ("ArtMesh44", "face"),
    ("ArtMesh15", "eye"),
    ("ArtMesh23", "eye"),
    ("ArtMesh8", "eyeball L"),
    ("ArtMesh10", "eyeball R"),
    ("ArtMesh5", "brow"),
    ("ArtMesh6", "brow"),
    ("ArtMesh38", "mouth"),
    ("ArtMesh37", "nose"),
    ("ArtMesh45", "ear"),
    ("ArtMesh46", "ear"),
    ("ArtMesh60", "neck"),
    ("ArtMesh57", "head"),
    ("ArtMesh67", "upper body"),
    ("ArtMesh68", "lower body"),
    ("ArtMesh77", "arm"),
];

const WHOLE: Plan = Plan {
    face_only: false,
    symmetric: false,
    cells: [5, 5],
};

fn roles() -> Vec<(String, Role, Option<bool>)> {
    let read = |(id, text): (&str, &str)| {
        let (role, left) = Role::read(text).unwrap();
        (id.to_owned(), role, left)
    };
    ROLES.into_iter().map(read).collect()
}

fn networks() -> Option<String> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../re-cache/ai");
    if !dir.join("face_deformer_xy.onnx").exists() {
        eprintln!("no networks, skipped");
        return None;
    }
    Some(dir.to_string_lossy().into_owned())
}

/// Middle of a mesh in a pose, in model units.
fn middle(p: &Player, mesh: &str, pose: &[(String, f32)]) -> [f32; 2] {
    let ids = p.model.moc().ids(l2d_moc3::Sec::MeshId);
    let i = ids.iter().position(|x| x == mesh).unwrap();
    let points = p.at(pose).drawables[i].positions.clone();
    let n = points.len() as f32 / 2.0;
    [0, 1].map(|a| points.iter().skip(a).step_by(2).sum::<f32>() / n)
}

fn far(a: &Player, b: &Player) -> f32 {
    let (a, b) = (a.at(&[]), b.at(&[]));
    let all = a.drawables.iter().zip(&b.drawables);
    let all = all.flat_map(|(a, b)| a.positions.iter().zip(&b.positions));
    all.map(|(a, b)| (a - b).abs()).fold(0.0, f32::max)
}

#[test]
fn a_figure_gets_deformers_and_stays_as_it_is() {
    let Some(data) = sample(common::FREE) else {
        return;
    };
    for symmetric in [false, true] {
        let mut e = bare(&data);
        let before = Player::new(&e);
        let plan = Plan { symmetric, ..WHOLE };
        let built = e.build_deformers(&roles(), &plan).unwrap();
        let named = |name: &str| built.iter().find(|b| b.name == name);
        // The sides are those of the character: its left eye is on the right.
        assert_eq!(named("Eye L Warp").unwrap().meshes, ["ArtMesh23"]);
        assert_eq!(named("Eyeball L Warp").unwrap().meshes, ["ArtMesh8"]);
        assert_eq!(named("Eyebrow R Angle").unwrap().meshes, ["ArtMesh6"]);
        assert!(named("Eyebrow R Warp").unwrap().meshes.is_empty());
        // Nothing for arms without a mesh.
        assert_eq!(
            built.iter().filter(|b| b.name.starts_with("Arm")).count(),
            1
        );
        let e = Editor::open(&e.write()).unwrap();
        tree_is_whole(&e);
        let moved = far(&before, &Player::new(&e));
        assert!(moved < 2e-4, "{moved}");
    }
    let mut e = bare(&data);
    let twice = [
        ("ArtMesh5", Role::Brow, None),
        ("ArtMesh5", Role::Eye, None),
    ];
    let twice = twice.map(|(id, r, s)| (id.to_owned(), r, s));
    assert!(e.build_deformers(&twice, &WHOLE).is_err());
    assert!(e.build_deformers(&[], &WHOLE).is_err());
}

#[test]
fn a_face_turns_to_all_sides() {
    let (Some(data), Some(dir)) = (sample(common::FREE), networks()) else {
        return;
    };
    let mut e = bare(&data);
    let before = Player::new(&e);
    let face_only = Plan {
        face_only: true,
        ..WHOLE
    };
    let mut roles = roles();
    roles.retain(|(_, r, _)| *r as usize >= Role::Face as usize && *r != Role::Neck);
    e.build_deformers(&roles, &face_only).unwrap();
    let how = FaceMotion {
        parts: Vec::new(),
        parameters: ["ParamAngleX", "ParamAngleY"].map(str::to_owned),
        strengths: Vec::new(),
        replace: false,
    };
    let net = |file: &str| network(Some(&dir), file).unwrap();
    let (turn, corner) = (
        net("face_deformer_xy.onnx"),
        net("face_deformer_4corner.onnx"),
    );
    let changed = e.move_face(&how, Some(&turn), Some(&corner)).unwrap();
    assert_eq!(changed.len(), 9);
    let e = Editor::open(&e.write()).unwrap();
    let after = Player::new(&e);
    assert!(far(&before, &after) < 2e-4);
    // Everything in the face goes where the face looks; y points up.
    let pose = |x: f32, y: f32| {
        let pose = [("ParamAngleX", x), ("ParamAngleY", y)];
        pose.map(|(id, v)| (id.to_owned(), v))
    };
    for mesh in [
        "ArtMesh8",
        "ArtMesh10",
        "ArtMesh37",
        "ArtMesh38",
        "ArtMesh5",
    ] {
        let rest = middle(&after, mesh, &[]);
        for (x, y) in [
            (30.0, 0.0),
            (-30.0, 0.0),
            (0.0, 30.0),
            (0.0, -30.0),
            (30.0, -30.0),
        ] {
            let there = middle(&after, mesh, &pose(x, y));
            let by = [there[0] - rest[0], there[1] - rest[1]];
            assert!(x == 0.0 || by[0] * x > 0.0, "{mesh} at {x}, {y}: {by:?}");
            assert!(y == 0.0 || by[1] * y > 0.0, "{mesh} at {x}, {y}: {by:?}");
        }
    }
    // Less strength, less movement; other keys are only replaced when asked.
    let mut weak = e;
    let less = Strength {
        movement: 0.0,
        deformation: 0.0,
    };
    let weaker = FaceMotion {
        strengths: FacePart::ALL.map(|(_, kind, _)| (kind, less)).to_vec(),
        ..how.clone()
    };
    weak.move_face(&weaker, Some(&turn), None).unwrap();
    let weak_eye = middle(&Player::new(&weak), "ArtMesh8", &pose(30.0, 0.0))[0];
    let (eye, rest) = (
        middle(&after, "ArtMesh8", &pose(30.0, 0.0))[0],
        middle(&after, "ArtMesh8", &[])[0],
    );
    assert!(rest < weak_eye && weak_eye < eye);
    ops::run(
        &mut weak,
        &json!({"do": "add_keys", "object": "FaceWarp", "parameter": "ParamAngleX", "at": [15]}),
    )
    .unwrap();
    assert!(weak.move_face(&how, Some(&turn), None).is_err());
    let replace = FaceMotion {
        replace: true,
        ..how
    };
    weak.move_face(&replace, Some(&turn), Some(&corner))
        .unwrap();
}

#[test]
fn the_network_knows_what_layers_show() {
    let (Some(data), Some(dir)) = (sample(common::FREE), networks()) else {
        return;
    };
    let e = bare(&data);
    let some = [
        ("ArtMesh5", "brow"),
        ("ArtMesh8", "eyeball"),
        ("ArtMesh38", "mouth"),
        ("ArtMesh68", "lower body"),
    ];
    let ids = some.map(|(id, _)| id.to_owned());
    let net = network(Some(&dir), "classifier_for_auto_deformer.onnx").unwrap();
    let said = e.classify(&net, Some(&ids)).unwrap();
    for (g, (id, role)) in said.iter().zip(some) {
        assert!(
            g.mesh == id && g.role.name() == role && g.sure > 0.9,
            "{g:?}"
        );
    }
    assert_eq!(said.len(), 4);
}
