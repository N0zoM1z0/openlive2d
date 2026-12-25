//! Tables for spreadsheets, and reports about projects.

mod common;

use common::{FREE, REN, sample};
use l2d_edit::{Editor, ops};
use l2d_project::Project;
use l2d_project::report::{MaskTrouble, report};
use serde_json::json;

#[test]
fn a_table_that_was_not_changed_changes_nothing() {
    for file in [FREE, REN] {
        let Some(data) = sample(file) else { return };
        let mut e = Editor::open(&data).unwrap();
        let before = e.document().write();
        for table in [e.object_table().unwrap(), e.parameter_table().unwrap()] {
            let done = e.import_table(&table).unwrap();
            assert!(done.changed > 20 && done.created.is_empty());
        }
        assert!(e.document().write() == before, "{file}");
    }
}

#[test]
fn ids_can_change_places_and_parameters_can_be_new() {
    let Some(data) = sample(FREE) else { return };
    let mut e = Editor::open(&data).unwrap();
    let table = e.parameter_table().unwrap();
    let mut table = table
        .replace(",ParamAngleX,", ",?,")
        .replace(",ParamAngleY,", ",ParamAngleX,")
        .replace(",?,", ",ParamAngleY,");
    table.push_str(",PARAMETER_GROUP,Extra,\"More, of it\",,,,,,,\n");
    table.push_str(",PARAMETER,ParamTail,Tail,Extra,-5,0,5.5,false,\"wags\",\n");
    let done = e.import_table(&table).unwrap();
    assert_eq!(done.created, ["Extra", "ParamTail"]);
    let m = Project::read(&e.write()).unwrap().model().unwrap();
    let old = Project::read(&data).unwrap().model().unwrap();
    let guid = |m: &l2d_project::Model, id: &str| {
        let p = m.parameters.iter().find(|p| p.id == id);
        p.unwrap().guid.clone()
    };
    assert_eq!(guid(&m, "ParamAngleX"), guid(&old, "ParamAngleY"));
    assert_eq!(guid(&m, "ParamAngleY"), guid(&old, "ParamAngleX"));
    let tail = m.parameters.iter().find(|p| p.id == "ParamTail").unwrap();
    assert_eq!(
        (tail.min, tail.max, tail.description.as_str()),
        (-5.0, 5.5, "wags")
    );
    let group = m.groups.iter().find(|g| g.id == "Extra").unwrap();
    assert_eq!(
        (group.name.as_str(), &group.children),
        ("More, of it", &vec![tail.guid.clone()])
    );

    // Wrong rows are all named, and nothing happens.
    let before = e.document().write();
    let wrong = "a,b,c,d,e\n,PARAMETER_GROUP,1x,name,,,,,,,\n,PARAMETER,ParamTail,Tail,,x,0,1,false,,\n?,ARTMESH,a,b,\n";
    let error = e.import_table(wrong).unwrap_err().to_string();
    for what in [
        "row 2",
        "\"1x\"",
        "row 3",
        "\"x\"",
        "ParamTail is in use",
        "row 4",
    ] {
        assert!(error.contains(what), "{what}: {error}");
    }
    assert!(e.document().write() == before);
}

#[test]
fn a_report_names_what_goes_wrong() {
    let Some(data) = sample(FREE) else { return };
    let mut e = Editor::open(&data).unwrap();
    let look = |e: &Editor| report(&Project::read(&e.write()).unwrap().model().unwrap(), 0.0);
    let model = Project::read(&data).unwrap().model().unwrap();
    assert!(look(&e).masks.is_empty());
    let masked = model
        .meshes
        .iter()
        .find(|m| !m.own.compose.masks.is_empty())
        .unwrap();
    let mask = &masked.own.compose.masks[0];
    let mask = model.meshes.iter().find(|m| m.guid == *mask).unwrap();
    ops::run(
        &mut e,
        &json!([
            { "do": "change_object", "object": mask.id, "visible": false },
            { "do": "add_keys", "object": mask.id, "parameter": "ParamBodyAngleZ", "at": [0, 1] },
            { "do": "create_parameter", "id": "ParamIdle" },
        ]),
    )
    .unwrap();
    let r = look(&e);
    let hidden = MaskTrouble::Hidden {
        mask: mask.id.clone(),
        because: mask.id.clone(),
    };
    assert!(r.masks.contains(&hidden), "{:?}", r.masks);
    let vanishes = |t: &MaskTrouble| matches!(t, MaskTrouble::Vanishes { parameter, keys: [0.0, 1.0], .. } if parameter == "ParamBodyAngleZ");
    assert!(r.masks.iter().any(vanishes), "{:?}", r.masks);
    assert!(r.unused_parameters.contains(&"ParamIdle".to_owned()));
}
