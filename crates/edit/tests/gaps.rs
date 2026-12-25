//! Gaps between meshes that only touch, found in pictures of the poses.

use l2d_edit::{Import, import_psd, ops};
use l2d_eval::Model;
use l2d_moc3::Sec;
use l2d_project::Project;
use l2d_project::export::{Settings, moc3};
use l2d_render::{Gap, Image, Texture, gaps};
use serde_json::json;

/// A body, and an arm beside it that a parameter moves away. What is found, with
/// the names of meshes and parameters.
fn look(body: &str, by: f32) -> (Vec<Gap>, Vec<String>, Vec<String>) {
    let svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="600" height="600">
        <rect id="Wall" x="60" y="60" width="480" height="480" fill="#205080"/>
        <rect id="Body" {body} y="150" height="300" fill="#c04040"/>
        <rect id="Arm" x="300" y="150" width="90" height="300" fill="#e0a080"/></svg>"##
    );
    let picture = l2d_svg::read(svg.as_bytes(), None).unwrap();
    let how = Import {
        name: "gaps".into(),
        file: "gaps.svg".into(),
        clipping: true,
    };
    let (mut e, _) = import_psd(&picture, &how).unwrap();
    let all = e.visible_meshes();
    let script = json!([
        {"do": "generate_mesh", "objects": all, "preset": "standard"},
        {"do": "create_atlas", "objects": all},
        {"do": "create_parameter", "id": "ParamAway", "name": "Away", "min": 0, "max": 1, "default": 0},
        {"do": "add_keys", "object": "Arm", "parameter": "ParamAway", "at": [0, 1]},
        {"do": "change_forms", "object": "Arm", "at": {"ParamAway": 1}, "move": [by, 0]},
    ]);
    ops::run(&mut e, &script).unwrap();
    let project = Project::read(&e.write()).unwrap();
    let model = project.model().unwrap();
    let settings = Settings {
        images: true,
        ..Settings::of(&model)
    };
    let made = moc3(&model, &settings).unwrap();
    let textures: Vec<Texture> = made
        .textures
        .iter()
        .map(|t| {
            let p = project.atlas(t).unwrap();
            Texture::layer(Image::from_straight(p.width, p.height, p.pixels))
        })
        .collect();
    let model = Model::new(made.moc);
    let found = gaps(&model, &textures, &model.default_pose()).unwrap();
    let ids = |s| model.moc().ids(s).to_vec();
    (found, ids(Sec::MeshId), ids(Sec::ParameterId))
}

#[test]
fn a_cut_without_overlap_opens() {
    let (found, meshes, parameters) = look(r#"x="180" width="120""#, 40.0);
    assert_eq!(found.len(), 1, "{found:?}");
    let g = &found[0];
    assert_eq!(g.between.map(|m| meshes[m].as_str()), ["Arm", "Body"]);
    assert_eq!(g.shows.map(|m| meshes[m].as_str()), Some("Wall"));
    assert_eq!((parameters[g.at.0].as_str(), g.at.1), ("ParamAway", 1.0));
    assert!((g.width - 40.0).abs() < 4.0, "{g:?}");
    assert!((g.length - 300.0).abs() < 12.0, "{g:?}");
    assert!((g.place[0] - 320.0).abs() < 4.0, "{g:?}");
}

#[test]
fn what_goes_on_below_or_leaves_is_no_gap() {
    // The body goes on under the arm.
    assert_eq!(look(r#"x="180" width="180""#, 40.0).0, []);
    // They do not touch at all.
    assert_eq!(look(r#"x="180" width="100""#, 40.0).0, []);
    // The arm hardly moves.
    assert_eq!(look(r#"x="180" width="120""#, 1.0).0, []);
}
