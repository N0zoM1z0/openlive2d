//! Hit areas, limits of blend shapes, objects from other projects, swinging.

mod common;

use common::{Canvas, FREE, Points, REN, largest, sample};
use l2d_edit::{Editor, Error, ops};
use l2d_project::Project;
use serde_json::{Value, json};

fn run(e: &mut Editor, op: Value) -> Result<Value, Error> {
    ops::run(e, &op).map(|mut v| v.remove(0))
}

fn of<'a>(points: &'a Points, id: &str) -> &'a [[f32; 2]] {
    let found = points.iter().find(|(i, _)| i == id);
    &found.unwrap_or_else(|| panic!("no {id}")).1
}

fn worst(a: &[[f32; 2]], b: &[[f32; 2]]) -> f32 {
    assert_eq!(a.len(), b.len());
    let pairs = a.iter().zip(b);
    pairs
        .map(|(a, b)| (a[0] - b[0]).hypot(a[1] - b[1]))
        .fold(0.0, f32::max)
}

#[test]
fn hit_areas_are_exported_and_move_along() {
    let Some(data) = sample(FREE) else { return };
    let mut e = Editor::open(&data).unwrap();
    let old = Canvas::new(&e);
    let head = json!({"do": "create_hit_area", "frame": [1250, 450, 450, 520],
        "deformer": "Warp9", "id": "HitAreaHead", "name": "Head"});
    assert_eq!(run(&mut e, head.clone()).unwrap()["id"], "HitAreaHead");
    let body = json!({"do": "create_hit_area", "around": ["ArtMesh67"]});
    let id = run(&mut e, body).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(id.starts_with("HitArea") && id != "HitAreaHead", "{id}");
    assert!(run(&mut e, head).is_err());
    // This sample has their picture on its atlas.
    assert!(run(&mut e, json!({"do": "create_atlas", "name": "hit"})).is_err());
    // One picture for all of them.
    let model = Project::read(&e.write()).unwrap().model().unwrap();
    let empty = |n: &&l2d_project::model::Atlas| n.name.contains("collision");
    assert!(model.images.iter().filter(empty).count() <= 1);

    let new = Canvas::new(&e);
    let rest = new.pose(&[]);
    let corners = of(&rest, "HitAreaHead");
    let want = [
        [1700.0, 450.0],
        [1250.0, 450.0],
        [1700.0, 970.0],
        [1250.0, 970.0],
    ];
    assert!(worst(corners, &want) < 0.5, "{corners:?}");
    let turned = new.pose(&[("ParamAngleX", 30.0)]);
    assert!(worst(corners, of(&turned, "HitAreaHead")) > 10.0);
    for (id, points) in old.pose(&[]) {
        assert!(worst(&points, of(&rest, &id)) < 0.01, "{id}");
    }
}

#[test]
fn limits_scale_blend_shapes() {
    let Some(data) = sample(REN) else { return };
    let mut e = Editor::open(&data).unwrap();
    // The other parameter moves nothing itself.
    run(
        &mut e,
        json!({"do": "create_parameter", "id": "ParamLimit", "min": 0, "max": 10, "default": 10}),
    )
    .unwrap();
    let old = Canvas::new(&e);
    let all = ["Warp", "Warp79", "Warp83", "Warp126", "Warp127"];
    let limit = json!({"do": "limit_blend_shape", "objects": ["Warp", "Rotation13"],
        "parameter": "ParamBodyCenter2", "by": "ParamLimit", "weights": [[0, 0], [5, 0.5], [10, 1]]});
    assert!(run(&mut e, limit).is_err(), "Rotation13 has no such shape");
    let limit = json!({"do": "limit_blend_shape", "objects": all,
        "parameter": "ParamBodyCenter2", "by": "ParamLimit", "weights": [[10, 1], [0, 0], [5, 0.5]]});
    run(&mut e, limit).unwrap();
    let new = Canvas::new(&e);
    let at = |c: &Canvas, blend: f32, limit: f32| {
        c.pose(&[("ParamBodyCenter2", blend), ("ParamLimit", limit)])
    };
    let rest = at(&old, 0.0, 10.0);
    let full = at(&old, 10.0, 10.0);
    assert!(largest(&rest, &full) > 10.0);
    assert!(largest(&at(&new, 10.0, 10.0), &full) < 0.01);
    assert!(largest(&at(&new, 10.0, 0.0), &rest) < 0.01);
    assert!(largest(&at(&new, 10.0, 5.0), &at(&old, 5.0, 10.0)) < 0.05);
    let none = json!({"do": "limit_blend_shape", "objects": all,
        "parameter": "ParamBodyCenter2", "by": "ParamLimit", "weights": []});
    run(&mut e, none).unwrap();
    assert!(largest(&at(&Canvas::new(&e), 10.0, 0.0), &full) < 0.01);
    let same = json!({"do": "limit_blend_shape", "objects": all,
        "parameter": "ParamBodyCenter2", "by": "ParamBodyCenter2", "weights": [[0, 1]]});
    assert!(run(&mut e, same).is_err());
}

/// Objects of a sample in another one, in both directions between versions.
#[test]
fn objects_come_from_other_projects() {
    for (from, to, part, meshes) in [
        (FREE, REN, "PartHairSide", ["ArtMesh47", "ArtMesh48"]),
        (REN, FREE, "PartArmL", ["ArtMesh124", "ArtMesh124"]),
    ] {
        let (Some(a), Some(b)) = (sample(from), sample(to)) else {
            return;
        };
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../re-cache/samples");
        let mut e = Editor::open(&b).unwrap();
        let mut from_there = Editor::open(&a).unwrap();
        let old = Canvas::new(&e);
        let bring = json!({"do": "bring", "project": format!("{path}/{from}"), "objects": [part]});
        let got = run(&mut e, bring.clone()).unwrap();
        let ids = got["objects"].as_array().unwrap();
        assert!(ids.len() > 1, "{got}");
        let new_id = |id: &str| {
            let found = ids.iter().find(|o| o["from"] == id);
            found.unwrap()["id"].as_str().unwrap().to_owned()
        };
        run(&mut e, json!({"do": "create_atlas", "name": "brought"})).unwrap();
        // The old objects stay as they are, the new ones lie where they were.
        let new = Canvas::new(&e);
        let rest = new.pose(&[]);
        for (id, points) in old.pose(&[]) {
            assert!(worst(&points, of(&rest, &id)) < 0.01, "{id}");
        }
        for id in meshes {
            let there = from_there.mesh_view(id).unwrap().points;
            let here = e.mesh_view(&new_id(id)).unwrap().points;
            assert!(worst(&there, &here) < 0.5, "{id}");
        }
        // Twice is no problem either.
        let again = run(&mut e, bring).unwrap();
        assert_eq!(again["objects"].as_array().unwrap().len(), ids.len());
        assert_eq!(again["parameters"].as_array().unwrap().len(), 0);
        let written = Editor::open(&e.write()).unwrap();
        assert!(written.mesh_view(&new_id(meshes[0])).is_ok());
        let _ = &mut from_there;
    }
}

#[test]
fn swinging_leaves_the_root_and_the_middle() {
    let Some(data) = sample(FREE) else { return };
    let mut e = Editor::open(&data).unwrap();
    let old = Canvas::new(&e).pose(&[]);
    run(&mut e, json!({"do": "create_parameter", "id": "ParamSway"})).unwrap();
    let id = run(
        &mut e,
        json!({"do": "create_warp", "objects": ["ArtMesh57"], "id": "WarpSway"}),
    )
    .unwrap();
    assert_eq!(id["id"], "WarpSway");
    let sway = json!({"do": "sway", "warp": "WarpSway", "parameter": "ParamSway", "side": 10});
    assert_eq!(
        run(&mut e, sway).unwrap()["keys"],
        json!([-30.0, 0.0, 30.0])
    );
    let c = Canvas::new(&e);
    let hair = "ArtMesh57";
    assert!(worst(of(&c.pose(&[]), hair), of(&old, hair)) < 0.5);
    let ends = [-30.0, 30.0].map(|v| c.pose(&[("ParamSway", v)]));
    let a = of(&old, hair);
    let low = (0..a.len())
        .max_by(|i, j| a[*i][1].total_cmp(&a[*j][1]))
        .unwrap();
    let high = (0..a.len())
        .min_by(|i, j| a[*i][1].total_cmp(&a[*j][1]))
        .unwrap();
    let way = ends.each_ref().map(|p| of(p, hair)[low][0] - a[low][0]);
    assert!(
        way[0] * way[1] < 0.0 && way.iter().all(|w| w.abs() > 40.0),
        "{way:?}"
    );
    assert!(
        ends.iter()
            .all(|p| (of(p, hair)[high][0] - a[high][0]).abs() < 3.0)
    );
}
