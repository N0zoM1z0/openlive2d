//! Projects from layered pictures.

use l2d_edit::{Editor, Import, import_psd, ops};
use l2d_project::Project;
use l2d_project::export::{Settings, moc3};
use l2d_psd::{Content, Document, Layer, Picture};
use serde_json::json;

fn picture(x: i32, y: i32, width: usize, height: usize) -> Content {
    Content::Picture(Picture {
        x,
        y,
        width,
        height,
        pixels: vec![[10, 200, 30, 255]; width * height],
    })
}

fn psd() -> Document {
    let shine = Layer {
        clipping: true,
        blend: *b"lddg",
        opacity: 128,
        ..Layer::new("shine", picture(12, 12, 4, 4))
    };
    let hidden = Layer {
        visible: false,
        ..Layer::new("eye", picture(30, 10, 5, 5))
    };
    Document {
        width: 100,
        height: 80,
        layers: vec![
            Layer::new(
                "Face",
                Content::Group(vec![
                    shine,
                    Layer::new("eye", picture(10, 10, 9, 7)),
                    hidden,
                ]),
            ),
            Layer::new(
                "Nothing",
                Content::Group(vec![Layer::new("empty", picture(0, 0, 0, 0))]),
            ),
            Layer::new("体", picture(-5, 20, 70, 60)),
            Layer::new("Front Hair", picture(1, 1, 8, 8)),
        ],
        notes: Vec::new(),
    }
}

fn import() -> (Editor, Vec<String>) {
    let how = Import {
        name: "girl".into(),
        file: "girl.psd".into(),
        clipping: true,
    };
    import_psd(&psd(), &how).unwrap()
}

#[test]
fn groups_become_parts_and_layers_become_meshes() {
    let (e, notes) = import();
    assert!(notes.is_empty(), "{notes:?}");
    let m = Project::read(&e.write()).unwrap().model().unwrap();
    assert_eq!((m.name.as_str(), m.width, m.height), ("girl", 100, 80));
    assert_eq!(m.parameters.len(), 27);
    let ids: Vec<&str> = m.meshes.iter().map(|x| x.id.as_str()).collect();
    assert_eq!(ids, ["shine", "eye", "eye2", "ArtMesh", "ArtMesh0"]);
    let names: Vec<&str> = m.parts.iter().map(|x| x.id.as_str()).collect();
    assert_eq!(names, ["__RootPart__", "Face"]);
    assert_eq!(m.parts[1].own.children.len(), 3);
    assert_eq!(m.meshes[3].name, "体");
    assert!(!m.meshes[2].visible && m.meshes[1].visible);

    let shine = &m.meshes[0];
    assert_eq!(shine.own.compose.color, "ADD_R2_TSL");
    assert_eq!(shine.own.compose.masks, [m.meshes[1].guid.clone()]);
    assert_eq!(shine.forms[0].opacity, 128.0 / 255.0);
    // One pixel more on every side.
    assert_eq!(
        shine.own.positions,
        [17.0, 11.0, 11.0, 11.0, 17.0, 17.0, 11.0, 17.0]
    );
    assert_eq!(m.images.len(), 5);
}

#[test]
fn a_new_project_can_be_looked_at_and_edited() {
    let (mut e, _) = import();
    let first = e.document().write();
    // Without versions the reference takes a project for one of a very old
    // program and refuses it.
    let doc = e.document();
    assert_eq!(doc.version("CModelSource"), Some(15));
    assert_eq!(doc.version("KeyformGridSource"), Some(1));
    // The document is complete: it is the same after reading it again.
    let again = Editor::open(&e.write()).unwrap();
    assert!(again.document().write() == first);

    let script = json!([
        { "do": "create_warp", "objects": ["eye", "shine"], "id": "WarpEye" },
        { "do": "add_keys", "object": "WarpEye", "parameter": "ParamAngleX", "count": 3 },
        { "do": "change_forms", "object": "WarpEye", "at": { "ParamAngleX": 30 }, "move": [5, 0] },
    ]);
    ops::run(&mut e, &script).unwrap();
    let project = Project::read(&e.write()).unwrap();
    let model = project.model().unwrap();
    let look = Settings {
        images: true,
        ..Settings::of(&model)
    };
    let made = moc3(&model, &look).unwrap();
    // The hidden mesh is left out.
    assert_eq!(made.textures.len(), 4);
    assert_eq!(
        project.atlas(&made.textures[0]).unwrap().pixels[0],
        [10, 200, 30, 255]
    );
    let plain = moc3(&model, &Settings::of(&model)).unwrap();
    assert!(
        plain.textures.is_empty() && plain.notes.len() == 5,
        "{:?}",
        plain.notes
    );
}
