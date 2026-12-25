//! Copies of objects, and changes of the whole project.

mod common;

use std::collections::{HashMap, HashSet};

use common::{Canvas, FREE, REN, largest, sample};
use l2d_edit::{Editor, ops};
use l2d_project::Project;
use l2d_project::model::Model;
use serde_json::{Value, json};

fn run(e: &mut Editor, script: Value) -> Value {
    ops::run(e, &script).unwrap().remove(0)
}

fn model(e: &Editor) -> Model {
    Project::read(&e.write()).unwrap().model().unwrap()
}

/// Identities of objects and their forms, of all but the named objects.
fn identities(m: &Model, without: &[&str]) -> HashSet<String> {
    let parts = m.parts.iter().map(|p| (&p.id, &p.guid, &p.forms));
    let deformers = m.deformers.iter().map(|d| (&d.id, &d.guid, &d.forms));
    let meshes = m.meshes.iter().map(|d| (&d.id, &d.guid, &d.forms));
    let all = parts.chain(deformers).chain(meshes);
    let all = all.filter(|(id, ..)| !without.contains(&id.as_str()));
    let own = |(_, own, forms): (_, &std::rc::Rc<str>, &Vec<l2d_project::model::Form>)| {
        let forms = forms.iter().map(|f| f.guid.to_string());
        forms.chain([own.to_string()]).collect::<Vec<_>>()
    };
    all.flat_map(own).collect()
}

#[test]
fn copies_move_like_their_originals() {
    for (file, part) in [(FREE, None), (REN, Some("PartFace"))] {
        let Some(data) = sample(file) else { return };
        let mut e = Editor::open(&data).unwrap();
        let before = model(&e);
        // One of the parts, or all that is in the root part.
        let parts: Vec<&str> = match part {
            Some(p) if before.parts.iter().any(|x| x.id == p) => vec![p],
            _ => {
                let root = before.parts.iter().find(|p| p.guid == before.root_part);
                let inside = &root.unwrap().own.children;
                let all = before.parts.iter().filter(|p| inside.contains(&p.guid));
                all.map(|p| p.id.as_str()).collect()
            }
        };
        let answer = run(&mut e, json!({ "do": "duplicate", "objects": parts }));
        let ids: HashMap<String, String> =
            serde_json::from_value(answer["copies"].clone()).unwrap();
        let after = model(&e);
        let meshes = before
            .meshes
            .iter()
            .filter(|m| ids.contains_key(&m.id))
            .count();
        assert!(meshes > 20);
        assert_eq!(after.meshes.len(), before.meshes.len() + meshes);

        // Nothing is shared but pictures and parameters.
        let old: Vec<&str> = ids.keys().map(String::as_str).collect();
        let new: Vec<&str> = ids.values().map(String::as_str).collect();
        let originals = identities(&after, &new);
        let others: Vec<&str> = after
            .parts
            .iter()
            .map(|p| p.id.as_str())
            .chain(after.deformers.iter().map(|d| d.id.as_str()))
            .chain(after.meshes.iter().map(|m| m.id.as_str()))
            .filter(|id| !new.contains(id))
            .collect();
        let copies = identities(&after, &others);
        assert!(copies.len() > old.len());
        assert!(copies.is_disjoint(&originals));

        let c = Canvas::new(&e);
        for pose in c.player.poses(6) {
            let points: HashMap<String, _> = c.at(&pose).into_iter().collect();
            for (old, new) in &ids {
                if let (Some(a), Some(b)) = (points.get(old), points.get(new)) {
                    let (a, b) = (
                        vec![(old.clone(), a.clone())],
                        vec![(old.clone(), b.clone())],
                    );
                    assert_eq!(largest(&a, &b), 0.0, "{old} and {new}");
                }
            }
        }
        // Reading it again gives the same document.
        let again = Editor::open(&e.write()).unwrap();
        assert!(again.document().write() == e.document().write());

        // Without the copies the project is the old one.
        let new: Vec<&String> = ids.values().collect();
        run(
            &mut e,
            json!({ "do": "delete", "objects": new, "children": "delete" }),
        );
        assert!(e.document().write() == Editor::open(&data).unwrap().document().write());
    }
}

#[test]
fn a_copy_can_become_the_other_side() {
    let Some(data) = sample(FREE) else { return };
    let mut e = Editor::open(&data).unwrap();
    let id = model(&e).meshes[0].id.clone();
    run(
        &mut e,
        json!({ "do": "change_object", "object": id, "id": "EarL", "name": "Ear L" }),
    );
    let made = run(
        &mut e,
        json!({ "do": "duplicate", "objects": ["EarL"], "rename": ["L", "R"] }),
    );
    assert_eq!(made, json!({ "copies": { "EarL": "EarR" } }));
    let m = model(&e);
    let copy = m.meshes.iter().find(|m| m.id == "EarR").unwrap();
    assert_eq!(copy.name, "Ear R");
    // In front of the original, in the same part.
    let old = m.meshes.iter().find(|m| m.id == "EarL").unwrap();
    let children = m.parts.iter().map(|p| &p.own.children);
    let (at, all) = children
        .filter_map(|c| Some((c.iter().position(|g| *g == copy.guid)?, c)))
        .next()
        .unwrap();
    assert_eq!(all[at + 1], old.guid);
}

#[test]
fn a_new_size_moves_everything_in_every_pose() {
    let Some(data) = sample(FREE) else { return };
    let before = Canvas::new(&Editor::open(&data).unwrap());
    let size = [before.middle[0] * 2.0, before.middle[1] * 2.0];
    for (new, scale, anchor) in [
        (None, 0.4, [0.0, 0.0]),
        (Some([size[0] + 301.0, size[1] - 100.0]), 1.0, [0.5, 1.0]),
        (Some([1000.0, 1000.0]), 1.7, [1.0, 0.5]),
    ] {
        let mut e = Editor::open(&data).unwrap();
        let mut script = json!({ "do": "resize", "scale": scale, "anchor": anchor });
        if let Some(new) = new {
            script["size"] = json!(new);
        }
        run(&mut e, script);
        let after = Canvas::new(&e);
        let new = new.unwrap_or(size);
        for pose in before.player.poses(8) {
            let mut want = before.at(&pose);
            for p in want.iter_mut().flat_map(|(_, m)| m) {
                for i in 0..2 {
                    p[i] = (p[i] - anchor[i] * size[i]) * scale + anchor[i] * new[i];
                }
            }
            let most = largest(&after.at(&pose), &want);
            assert!(most < 0.05, "{new:?} {scale}: {most} pixels");
        }
    }
}

#[test]
fn ids_can_have_the_old_style() {
    let Some(data) = sample(FREE) else { return };
    let mut e = Editor::open(&data).unwrap();
    let first = e.document().write();
    let ids = run(&mut e, json!({ "do": "convert_ids", "style": "capitals" }));
    assert_eq!(ids["ids"]["ParamAngleX"], "PARAM_ANGLE_X");
    let old = |m: &Model| {
        m.parameters
            .iter()
            .any(|p| p.id.contains(|c: char| c.is_lowercase()))
    };
    assert!(!old(&model(&e)));
    // Random poses name parameters, too.
    let text = e.document().write();
    assert!(!text.contains("\"ParamAngleX\""));
    run(&mut e, json!({ "do": "convert_ids", "style": "words" }));
    let back = e.document().write();
    let changed = first.lines().zip(back.lines()).filter(|(a, b)| a != b);
    // Only names that were not in either style.
    let changed: Vec<_> = changed.collect();
    assert!(
        changed.iter().all(|(a, _)| a.contains("idstr")),
        "{changed:?}"
    );
}
