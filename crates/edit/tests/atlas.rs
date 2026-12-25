//! Meshes and texture atlases, compared with a sample project and checked by
//! what has to hold.

mod common;

use std::collections::HashSet;

use common::{FREE, Player, REN, sample};
use l2d_edit::{Atlas, Editor, Import, MeshSettings, import_psd, ops};
use l2d_moc3::Sec;
use l2d_project::Project;
use l2d_psd::{Content, Layer};
use serde_json::json;

/// The atlas of the newest sample, drawn again from its 118 pictures.
#[test]
fn a_stored_atlas_comes_out_again() {
    let Some(data) = sample(REN) else { return };
    let e = Editor::open(&data).unwrap();
    let project = Project::read(&data).unwrap();
    let model = project.model().unwrap();
    let theirs = project.atlas(&model.atlases[0]).unwrap();
    let ours = e.draw_atlas(&model.atlases[0].name).unwrap();
    assert_eq!((ours.width, ours.height), (theirs.width, theirs.height));
    let (mut seen, mut other, mut most) = (0, 0, 0);
    for (a, b) in ours.pixels.iter().zip(&theirs.pixels) {
        if a[3] == 0 && b[3] == 0 {
            continue;
        }
        seen += 1;
        let d = a.iter().zip(b).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
        other += usize::from(d > 0);
        most = most.max(d);
    }
    println!("{other} of {seen} visible pixels differ, by at most {most}");
    assert!(
        seen > 8_000_000 && other <= 20 && most <= 1,
        "{other} of {seen}, {most}"
    );
}

/// With new meshes everything still moves the way it did.
#[test]
fn new_meshes_keep_the_movement() {
    let Some(data) = sample(FREE) else { return };
    let mut e = Editor::open(&data).unwrap();
    let old = Player::new(&e);
    let mut done = HashSet::new();
    for id in e.visible_meshes() {
        // Glued meshes are refused, and some have been cut by hand.
        if e.generate_mesh(std::slice::from_ref(&id), &MeshSettings::FINE)
            .is_ok()
        {
            done.insert(id);
        }
    }
    assert!(done.len() > 60, "{}", done.len());
    let new = Player::new(&e);
    let ids = old.model.moc().ids(Sec::MeshId);
    // The middle of each mesh goes the same way, within a few pixels.
    let middle = |p: &[f32]| {
        let n = p.len() as f32 / 2.0;
        let sum = |k: usize| p.iter().skip(k).step_by(2).sum::<f32>() / n;
        [sum(0), sum(1)]
    };
    let rest = (old.at(&[]), new.at(&[]));
    let unit = old.model.moc().canvas.pixels_per_unit;
    let mut worst = 0.0f32;
    for pose in old.poses(6) {
        let (a, b) = (old.at(&pose), new.at(&pose));
        for (i, _) in ids.iter().enumerate().filter(|(_, id)| done.contains(*id)) {
            let way = |f: &l2d_eval::Frame, r: &l2d_eval::Frame| {
                let (p, q) = (
                    middle(&f.drawables[i].positions),
                    middle(&r.drawables[i].positions),
                );
                [p[0] - q[0], p[1] - q[1]]
            };
            let (p, q) = (way(&a, &rest.0), way(&b, &rest.1));
            worst = worst.max((p[0] - q[0]).abs().max((p[1] - q[1]).abs()) * unit);
        }
    }
    println!("{} meshes, largest difference {worst} pixels", done.len());
    assert!(worst < 40.0, "{worst}");
}

#[test]
fn meshes_leave_an_atlas_and_go_on_another() {
    let Some(data) = sample(FREE) else { return };
    let mut e = Editor::open(&data).unwrap();
    let old = Project::read(&data).unwrap().model().unwrap();
    let names: Vec<String> = old.atlases.iter().map(|a| a.name.clone()).collect();
    for name in &names {
        e.delete_atlas(name).unwrap();
    }
    let none = Project::read(&e.write()).unwrap();
    let files = none.archive.entries.len();
    let none = none.model().unwrap();
    assert!(none.atlases.is_empty() && none.meshes.iter().all(|m| m.own.placement.is_none()));
    let made = e
        .create_atlas(&Atlas {
            size: Some([2048, 1024]),
            ..Atlas::default()
        })
        .unwrap();
    assert!(made.left_out.is_empty() && made.scale < 1.0);
    let project = Project::read(&e.write()).unwrap();
    // The old textures are gone from the file, the new one is there.
    assert_eq!(project.archive.entries.len(), files + 1);
    let new = project.model().unwrap();
    assert_eq!((new.atlases[0].width, new.atlases[0].height), (2048, 1024));
    let on = |m: &l2d_project::Model| {
        m.meshes
            .iter()
            .filter(|x| x.own.placement.is_some())
            .count()
    };
    assert_eq!(on(&new), on(&old));
    let placed = new.meshes.iter().filter(|m| m.own.placement.is_some());
    for uv in placed.flat_map(|m| &m.own.uvs) {
        assert!((-0.02..=1.02).contains(uv), "{uv}");
    }
    let error = ops::run(&mut e, &json!({ "do": "create_atlas" })).unwrap_err();
    assert!(error.to_string().contains("no picture"), "{error}");
}

#[test]
fn pictures_move_on_their_atlas_by_hand() {
    // Two layers, each red on the left and blue on the right.
    let half = |x: i32| {
        let row = [[[255, 0, 0, 255]; 10], [[0, 0, 255, 255]; 10]].concat();
        Content::Picture(l2d_psd::Picture {
            x,
            y: 10,
            width: 20,
            height: 10,
            pixels: row.repeat(10),
        })
    };
    let psd = l2d_psd::Document {
        width: 100,
        height: 80,
        layers: vec![Layer::new("one", half(5)), Layer::new("two", half(50))],
        notes: Vec::new(),
    };
    let how = Import {
        name: "two".into(),
        file: "two.psd".into(),
        clipping: true,
    };
    let (mut e, _) = import_psd(&psd, &how).unwrap();
    let size = json!({"do": "create_atlas", "name": "A", "size": [128, 128], "scale": 1});
    ops::run(&mut e, &size).unwrap();
    // Colors that a mesh sees at its left and right side.
    let sides = |e: &Editor, id: &str| {
        let project = Project::read(&e.write()).unwrap();
        let model = project.model().unwrap();
        let mesh = model.meshes.iter().find(|m| m.id == id).unwrap();
        let picture = e.draw_atlas("A").unwrap();
        let points = mesh.own.positions.as_chunks::<2>().0;
        let uvs = mesh.own.uvs.as_chunks::<2>().0;
        let at = |x: f32| {
            // A little inside, by mixing with the middle.
            let mean = |v: &[[f32; 2]]| {
                [0, 1].map(|a| v.iter().map(|p| p[a]).sum::<f32>() / v.len() as f32)
            };
            let (i, _) = points
                .iter()
                .enumerate()
                .min_by(|a, b| (a.1[0] - x).abs().total_cmp(&(b.1[0] - x).abs()))
                .unwrap();
            let middle = mean(uvs);
            let [u, v] = [0, 1].map(|a| ((uvs[i][a] + middle[a]) / 2.0 * 128.0) as usize);
            picture.pixels[v * 128 + u]
        };
        [at(0.0), at(100.0)]
    };
    let colors = [[255, 0, 0, 255], [0, 0, 255, 255]];
    assert_eq!(sides(&e, "one"), colors);

    let places = e.atlas_places().unwrap();
    assert_eq!(places.len(), 2);
    let to = |mesh: &str, at: [f32; 2], scale: f32, turn: f32| l2d_edit::AtlasMove {
        mesh: mesh.into(),
        at: Some(at),
        scale: Some(scale),
        turn: Some(turn),
        atlas: None,
    };
    let moves = [
        to("one", [70.0, 60.0], 2.0, 90.0),
        to("two", [2.0, 90.0], 1.5, 0.0),
    ];
    let (spots, over) = e.place_on_atlas(&moves).unwrap();
    assert!(over.is_empty(), "{over:?}");
    let one = spots.iter().find(|s| s.meshes == ["one"]).unwrap();
    assert!((one.area[0] - 70.0).abs() < 0.01 && (one.area[1] - 60.0).abs() < 0.01);
    assert!((one.scale - 2.0).abs() < 1e-5 && (one.turn - 90.0).abs() < 1e-3);
    // It lies on its side now, twice as large.
    assert!(one.area[3] > one.area[2] && one.area[3] >= 40.0);
    assert_eq!(sides(&e, "one"), colors);
    assert_eq!(sides(&e, "two"), colors);

    let (_, over) = e
        .place_on_atlas(&[to("two", [72.0, 62.0], 1.0, 0.0)])
        .unwrap();
    assert_eq!(over.len(), 1);
    assert!(
        e.place_on_atlas(&[to("two", [120.0, 0.0], 1.0, 0.0)])
            .is_err()
    );
}
