//! Changes to the folders of runtime models.

mod common;

use std::path::{Path, PathBuf};

use l2d_edit::Error;
use l2d_edit::runtime::{self, Folder};
use l2d_play::Expression;
use serde_json::{Value, json};

/// A copy of a sample folder that can be written to.
fn copy_of(name: &str) -> Option<PathBuf> {
    let from = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../re-cache/samples")
        .join(name);
    if !from.exists() {
        return None;
    }
    let to =
        std::env::temp_dir().join(format!("l2d-runtime-{}-{}", std::process::id(), name.len()));
    fn copy(from: &Path, to: &Path) {
        std::fs::create_dir_all(to).unwrap();
        for e in std::fs::read_dir(from).unwrap() {
            let e = e.unwrap();
            let there = to.join(e.file_name());
            match e.file_type().unwrap().is_dir() {
                true => copy(&e.path(), &there),
                false => drop(std::fs::copy(e.path(), there).unwrap()),
            }
        }
    }
    let _ = std::fs::remove_dir_all(&to);
    copy(&from, &to);
    Some(to)
}

fn settings(dir: &Path) -> PathBuf {
    let mut all = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path());
    all.find(|p| p.to_string_lossy().ends_with(".model3.json"))
        .unwrap()
}

fn run(f: &mut Folder, script: Value) -> Result<Vec<Value>, Error> {
    runtime::run(f, &script)
}

fn read(path: &Path) -> Value {
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

#[test]
fn a_model_gets_expressions_motions_and_a_pose() {
    let Some(dir) = copy_of(common::RUNTIME) else {
        return;
    };
    let file = settings(&dir);
    let before = read(&file);
    let mut f = Folder::open(&file).unwrap();
    // Nothing changes but the layout of the text.
    f.write(None).unwrap();
    assert_eq!(read(&file), before);

    let motions = before["FileReferences"]["Motions"].as_object().unwrap();
    let (group, first) = motions.iter().next().unwrap();
    let motion = first[0]["File"].as_str().unwrap();
    let count = first.as_array().unwrap().len();
    let answers = run(
        &mut f,
        json!([
            {"do": "set_expression", "name": "Smile", "fade_in": 0.25,
                "parameters": {"ParamMouthForm": 1, "ParamEyeLOpen": 0.2}},
            {"do": "set_expression", "name": "Smile", "parameters": {"ParamMouthForm": null}},
            {"do": "set_expression", "name": "Smile", "blend": "Multiply",
                "parameters": {"ParamEyeROpen": 0.5}},
            {"do": "expression_from_motion", "motion": motion, "name": "First"},
            {"do": "add_motion", "file": motion, "group": "Tap", "fade_in": 0.5, "fade_out": 1},
            {"do": "change_motion", "group": "Tap", "index": 0, "fade_out": null, "to_group": "Poke"},
            {"do": "rename_group", "group": "Poke", "name": group},
            {"do": "set_fades", "of": "motions", "fade_in": 2, "only": 0.5},
            {"do": "set_hit_areas"},
        ]),
    )
    .unwrap();
    assert_eq!(answers[0]["file"], "expressions/Smile.exp3.json");
    f.write(None).unwrap();
    let smile = read(&dir.join("expressions/Smile.exp3.json"));
    assert_eq!(
        smile,
        json!({"Version": 3, "Type": "Live2D Expression", "FadeInTime": 0.25, "Parameters": [
            {"Id": "ParamEyeLOpen", "Value": -0.8, "Blend": "Add"},
            {"Id": "ParamEyeROpen", "Value": 0.5, "Blend": "Multiply"},
        ]})
    );
    let player = Expression::read(smile.to_string().as_bytes()).unwrap();
    assert_eq!(player.fade_out, 1.0);
    let after = read(&file);
    let list = &after["FileReferences"]["Motions"];
    assert!(list.get("Tap").is_none() && list.get("Poke").is_none());
    let last = &list[group.as_str()][count];
    assert_eq!(*last, json!({"File": motion, "FadeInTime": 2}));
    // Keys that were there stay in their order, new ones have their place.
    let keys: Vec<&String> = after["FileReferences"]
        .as_object()
        .unwrap()
        .keys()
        .collect();
    let place = |k: &str| keys.iter().position(|x| *x == k).unwrap();
    assert!(place("Expressions") < place("Motions") && place("Textures") < place("Expressions"));

    // A motion of Cubism 2 comes in as one of today.
    let old = dir.join("../old motion.mtn");
    std::fs::write(&old, "$fps=30\nPARAM_ANGLE_X=0,10,20,10,0\n").unwrap();
    let script = json!({"do": "add_files", "files": [old], "group": "Old"});
    let made = run(&mut f, script.clone()).unwrap();
    assert_eq!(made[0][0]["motion"], "Old/0");
    assert!(run(&mut f, script).is_err(), "it is there already");
    f.write(None).unwrap();
    let motion = std::fs::read(dir.join("motions/old motion.motion3.json")).unwrap();
    let motion = l2d_play::Motion::read(&motion).unwrap();
    assert_eq!(motion.curves[0].id, "ParamAngleX");
    assert_eq!(motion.curves[0].segments.len(), 2);
    std::fs::remove_file(&old).unwrap();

    let bad = [
        json!({"do": "set_expression", "name": "a/b"}),
        json!({"do": "set_expression", "name": "x", "parameters": {"Nope": 1}}),
        json!({"do": "set_expression", "name": "x", "parameters": {"ParamAngleX": 99}}),
        json!({"do": "set_expression", "name": "x", "blend": "Multiply", "parameters": {"ParamAngleX": 9}}),
        json!({"do": "delete_motion", "group": "Tap", "index": 0}),
        json!({"do": "set_pose", "groups": [["NoPart"]]}),
        json!({"do": "set_hit_areas", "names": {"Nope": "Head"}}),
        json!({"do": "add_files", "files": ["nothing.motion3.json"]}),
    ];
    for op in bad {
        assert!(run(&mut f, op.clone()).is_err(), "{op}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn hit_areas_are_those_of_the_samples() {
    let samples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../re-cache/samples");
    let mut stack = vec![samples];
    let mut count = 0;
    while let Some(dir) = stack.pop() {
        for e in std::fs::read_dir(&dir).into_iter().flatten() {
            let path = e.unwrap().path();
            if path.is_dir() {
                stack.push(path);
            } else if path.to_string_lossy().ends_with(".model3.json") {
                let Ok(mut f) = Folder::open(&path) else {
                    continue;
                };
                let old = read(&path);
                let made = run(&mut f, json!({"do": "set_hit_areas"})).unwrap();
                let old = old.get("HitAreas").cloned().unwrap_or(json!([]));
                assert_eq!(made[0], old, "{}", path.display());
                count += 1;
            }
        }
    }
    println!("{count} models");
}
