//! Glue, chains and bending, seen from outside.

mod common;

use common::{Canvas, FREE, Points, REN, sample};
use l2d_edit::glue::Hold;
use l2d_edit::{Editor, ops};
use l2d_project::Project;
use serde_json::{Value, json};

fn far(a: [f32; 2], b: [f32; 2]) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// The vertices of a mesh.
fn of<'a>(points: &'a Points, id: &str) -> &'a [[f32; 2]] {
    let found = points.iter().find(|(i, _)| i == id);
    &found.unwrap_or_else(|| panic!("no {id}")).1
}

fn glues(e: &Editor) -> Vec<String> {
    let model = Project::read(&e.write()).unwrap().model().unwrap();
    model.glues.iter().map(|g| g.id.clone()).collect()
}

#[test]
fn glue_can_be_loosened_and_bound_again() {
    let Some(data) = sample(REN) else { return };
    let mut e = Editor::open(&data).unwrap();
    let all = glues(&e);
    assert!(all.len() > 5);
    let mut bound = 0;
    for id in &all {
        let (meshes, pairs) = e.glue_pairs(id).unwrap();
        let side = |i: usize| -> Vec<usize> { pairs.iter().map(|p| p.vertices[i]).collect() };
        let (a, b) = (side(0), side(1));
        assert_eq!(e.unbind_glue(id, &meshes[1], &b[1..]).unwrap(), 1);
        assert_eq!(e.unbind_glue(id, &meshes[0], &a[..1]).unwrap(), 0);
        assert!(e.glue_pairs(id).is_err());
        let names = [meshes[0].as_str(), meshes[1].as_str()];
        let (new, count) = e
            .bind_glue(names, [Some(&a), Some(&b)], 40.0, false)
            .unwrap();
        // The other way round finds the same glue and nothing new.
        let turned = [names[1], names[0]];
        assert!(
            e.bind_glue(turned, [Some(&b), Some(&a)], 40.0, false)
                .is_err()
        );
        let sorted = |mut v: Vec<[usize; 2]>| {
            v.sort();
            v
        };
        let new_pairs = e
            .glue_pairs(&new)
            .unwrap()
            .1
            .iter()
            .map(|p| p.vertices)
            .collect();
        let old_pairs = pairs.iter().map(|p| p.vertices).collect();
        assert_eq!(sorted(new_pairs), sorted(old_pairs), "{id}");
        bound += count;
    }
    assert!(bound > 100);
    assert_eq!(glues(&e).len(), all.len());
}

#[test]
fn glued_vertices_meet_where_they_are_held() {
    let Some(data) = sample(REN) else { return };
    let mut e = Editor::open(&data).unwrap();
    let id = glues(&e)[0].clone();
    let (_, pairs) = e.glue_pairs(&id).unwrap();
    for (hold, share) in [
        (Hold::All(1.0), 0.0),
        (Hold::All(0.0), 1.0),
        (Hold::All(0.25), 0.75),
    ] {
        assert_eq!(e.hold_glue(&id, &hold).unwrap(), pairs.len());
        for p in e.glue_pairs(&id).unwrap().1 {
            let [a, b] = p.places;
            let [wa, wb] = p.weights;
            let end_a = [0, 1].map(|k| a[k] + (b[k] - a[k]) * wa);
            let end_b = [0, 1].map(|k| b[k] + (a[k] - b[k]) * wb);
            assert!(far(end_a, end_b) < 1e-3);
            assert!((wa - share).abs() < 1e-6);
        }
    }
    let ends = [pairs[0].places[0], pairs[pairs.len() - 1].places[0]];
    let ramp = Hold::Ramp([(ends[0], 0.0), (ends[1], 1.0)]);
    e.hold_glue(&id, &ramp).unwrap();
    let after = e.glue_pairs(&id).unwrap().1;
    assert!(after[0].weights[0] > 0.9 && after[after.len() - 1].weights[0] < 0.1);
    assert!(e.hold_glue(&id, &Hold::Each(vec![0.5])).is_err());
    assert!(e.hold_glue(&id, &Hold::All(1.5)).is_err());
}

/// A strand of hair on a chain looks the same at rest and bends without gaps.
#[test]
fn a_skinned_mesh_looks_like_before_and_moves_without_gaps() {
    let Some(data) = sample(FREE) else { return };
    let mut e = Editor::open(&data).unwrap();
    let whole = Canvas::new(&e).at(&[]);
    let line = [[1160, 470], [1120, 700], [1110, 950], [1130, 1290]];
    let chain = json!({ "do": "create_chain", "mesh": "ArtMesh54", "line": line, "angle": 30 });
    let chain = ops::run(&mut e, &chain).unwrap()[0].clone();
    let skin = json!({ "do": "skin", "mesh": "ArtMesh54", "deformers": chain["deformers"] });
    let made = ops::run(&mut e, &skin).unwrap()[0].clone();
    assert_eq!(made["gaps"], 0);
    let new = Canvas::new(&e);
    let texts = |v: &Value| -> Vec<String> {
        let all = v.as_array().unwrap().iter();
        all.map(|t| t.as_str().unwrap().to_owned()).collect()
    };
    let pieces = texts(&made["meshes"]);

    let rest = new.at(&[]);
    let mut count = 0;
    for id in &pieces {
        for p in of(&rest, id) {
            let near = of(&whole, "ArtMesh54").iter().map(|q| far(*p, *q));
            let near = near.fold(f32::MAX, f32::min);
            assert!(near < 0.1, "{id}: {near}");
            count += 1;
        }
    }
    assert!(count > of(&whole, "ArtMesh54").len());

    let bent: Vec<(String, f32)> = texts(&chain["parameters"])
        .into_iter()
        .map(|p| (p, 25.0))
        .collect();
    let after = new.at(&bent);
    for id in texts(&made["glues"]) {
        let (meshes, pairs) = e.glue_pairs(&id).unwrap();
        for p in pairs {
            let at = |i: usize| of(&after, &meshes[i])[p.vertices[i]];
            assert!(far(at(0), at(1)) < 0.01, "{id}");
        }
    }
    let moved = far(of(&after, &pieces[6])[0], of(&rest, &pieces[6])[0]);
    assert!(moved > 200.0, "{moved}");
}

#[test]
fn a_line_bends_what_is_on_it() {
    let Some(data) = sample(FREE) else { return };
    let mut e = Editor::open(&data).unwrap();
    let before = e.document().write();
    let old = Canvas::new(&e).at(&[]);
    let bend = |e: &mut Editor, line: Value, to: Value| {
        let op = json!({
            "do": "bend", "object": "ArtMesh54", "at": { "ParamHairSideUp": 0 },
            "line": line, "to": to,
        });
        ops::run(e, &op).unwrap()[0]["forms"].clone()
    };
    let (line, to) = (
        json!([[1160, 470], [1110, 950], [1130, 1290]]),
        json!([[1160, 470], [1060, 940], [980, 1240]]),
    );
    assert_eq!(bend(&mut e, line.clone(), to), 1);
    assert!(e.document().write() != before);
    let distances = |e: &Editor| -> Vec<f32> {
        let new = Canvas::new(e).at(&[]);
        let all = of(&old, "ArtMesh54").iter().zip(of(&new, "ArtMesh54"));
        all.map(|(a, b)| far(*a, *b)).collect()
    };
    let moved = distances(&e);
    let (least, most) = moved
        .iter()
        .fold((f32::MAX, 0.0f32), |(a, b), v| (a.min(*v), b.max(*v)));
    assert!(
        least < 15.0 && (130.0..220.0).contains(&most),
        "{least} {most}"
    );
    // A line that stays moves nothing.
    let mut e = Editor::open(&data).unwrap();
    bend(&mut e, line.clone(), line);
    assert!(distances(&e).iter().all(|d| *d < 0.05));
}

#[test]
fn wrong_arguments_are_refused() {
    let Some(data) = sample(FREE) else { return };
    let e = Editor::open(&data).unwrap();
    let model = Project::read(&data).unwrap().model().unwrap();
    let (a, b) = (&model.meshes[0].id, &model.meshes[1].id);
    let joint = model
        .deformers
        .iter()
        .find(|d| d.id.contains("otation"))
        .map(|d| d.id.clone());
    for wrong in [
        json!({ "do": "bind_glue", "first": a, "second": a }),
        json!({ "do": "bind_glue", "first": a, "second": b, "first_vertices": [99999] }),
        json!({ "do": "bind_glue", "first": a, "second": b, "distance": 0 }),
        json!({ "do": "create_chain", "mesh": a, "line": [[1, 1]] }),
        json!({ "do": "create_chain", "mesh": a, "line": [[1, 1], [1, 1]] }),
        json!({ "do": "skin", "mesh": a, "deformers": [joint] }),
        json!({ "do": "bend", "object": a, "line": [[0, 0], [0, 9]], "to": [[0, 0]] }),
    ] {
        let mut e = Editor::open(&e.write()).unwrap();
        assert!(ops::run(&mut e, &wrong).is_err(), "{wrong}");
    }
}
