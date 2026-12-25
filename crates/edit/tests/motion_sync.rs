//! Motion sync: settings in projects, their file, and keys from a voice.

mod common;

use common::{REN, sample};
use l2d_edit::animation::{Animator, Target, ops as moving};
use l2d_edit::{Editor, ops};
use l2d_play::MotionSync;
use l2d_project::{Project, settings};
use serde_json::{Value, json};

fn exported(e: &Editor) -> Option<Value> {
    settings::motion_sync(&Project::read(&e.write()).unwrap().model().unwrap())
}

fn run(e: &mut Editor, op: Value) -> Result<Value, l2d_edit::Error> {
    ops::run(e, &op).map(|v| v[0].clone())
}

#[test]
fn settings_are_made_changed_and_deleted() {
    let Some(data) = sample(REN) else { return };
    let mut e = Editor::open(&data).unwrap();
    let before = e.document().write();
    assert_eq!(exported(&e), None);
    let made = run(&mut e, json!({"do": "set_motion_sync", "name": "Lip"})).unwrap();
    assert_eq!(made["id"], "MotionSyncSetting");
    assert_eq!(made["missing"], json!([]));
    let changed = json!({
        "do": "set_motion_sync", "name": "Lip", "rename": "Voice", "blend": 0.2, "off": "E",
        "scales": {"A": 0.6}, "remove": ["ParamMouthForm"],
        "parameters": [{"parameter": "ParamMouthOpenY", "values": [0, 9, 0.5, 0.25, 0.75, 1],
            "smooth": 0}],
    });
    run(&mut e, changed).unwrap();
    let file = exported(&e).unwrap();
    let s = &file["Settings"][0];
    assert_eq!(file["Meta"]["Dictionary"][0]["Name"], "Voice");
    assert_eq!(s["CubismParameters"].as_array().unwrap().len(), 1);
    assert_eq!(s["CubismParameters"][0]["Smooth"], 0);
    // Values stay inside of the range.
    let most = s["CubismParameters"][0]["Max"].clone();
    assert_eq!(s["Mappings"][1]["Targets"][0]["Value"], most);
    assert_eq!(s["Mappings"][3]["Targets"][0]["Value"], 0.25);
    assert_eq!(s["AudioParameters"][4]["Enabled"], false);
    assert_eq!(s["PostProcessing"]["Smoothing"], 60);

    // A second one, and all of them again from the file.
    let second = json!({"do": "set_motion_sync", "name": "Other", "rate": 60});
    assert_eq!(run(&mut e, second).unwrap()["id"], "MotionSyncSetting2");
    let clash = json!({"do": "set_motion_sync", "name": "Other", "rename": "Voice"});
    assert!(run(&mut e, clash).is_err());
    let file = exported(&e).unwrap();
    let mut other = Editor::open(&data).unwrap();
    run(
        &mut other,
        json!({"do": "import_motion_sync", "motion_sync": file}),
    )
    .unwrap();
    assert_eq!(exported(&other), Some(file));

    let bad = json!({"do": "set_motion_sync", "name": "Third", "blend": 7});
    assert!(run(&mut e, bad).is_err());
    run(
        &mut e,
        json!({"do": "delete_motion_sync", "names": ["Voice", "Other"]}),
    )
    .unwrap();
    assert!(e.document().write() == before);
}

#[test]
fn shaping_one_parameter_keeps_the_mouth_open() {
    let Some(data) = sample(REN) else { return };
    let mut e = Editor::open(&data).unwrap();
    let values = [0.6, 0.5, 0.8, -0.6, 0.4, -0.4];
    let made = json!({"do": "set_motion_sync", "name": "Voice",
        "parameters": [{"parameter": "ParamMouthForm", "values": values}]});
    run(&mut e, made).unwrap();
    let s = &exported(&e).unwrap()["Settings"][0];
    let ids = s["CubismParameters"].as_array().unwrap().iter();
    let ids: Vec<_> = ids.map(|p| p["Id"].as_str().unwrap()).collect();
    assert_eq!(ids, ["ParamMouthForm", "ParamMouthOpenY"]);
    let of = |vowel: usize, id: &str| {
        let all = s["Mappings"][vowel]["Targets"].as_array().unwrap();
        all.iter().find(|t| t["Id"] == id).unwrap()["Value"].clone()
    };
    assert_eq!(
        of(3, "ParamMouthForm").as_f64().map(|v| v as f32),
        Some(-0.6)
    );
    assert!(of(1, "ParamMouthOpenY").as_f64() > Some(0.5));
}

/// Four fifths of a second of a pulse train through resonators.
fn vowel(formants: [f64; 4]) -> Vec<f64> {
    const RATE: f64 = 16_000.0;
    let turn = |i: i32| (f64::from(i) * 190.0 / RATE).floor();
    let mut x: Vec<f64> = (0..12_800).map(|i| turn(i) - turn(i - 1)).collect();
    for (f, width) in formants
        .into_iter()
        .chain([0.0])
        .zip([80.0, 100.0, 140.0, 220.0, 150.0])
    {
        let r = (-std::f64::consts::PI * width / RATE).exp();
        let a = 2.0 * r * (std::f64::consts::TAU * f / RATE).cos();
        let (mut y1, mut y2) = (0.0, 0.0);
        for v in &mut x {
            let y = *v * (1.0 - a + r * r) + a * y1 - r * r * y2;
            (y2, y1) = (y1, y);
            *v = y;
        }
    }
    let mut last = 0.0;
    x.iter_mut().for_each(|v| (*v, last) = (*v - last, *v));
    let power = (x.iter().map(|v| v * v).sum::<f64>() / x.len() as f64).sqrt();
    x.iter().map(|v| v * 0.1 / power).collect()
}

#[test]
fn a_mouth_follows_the_vowels() {
    if sample(REN).is_none() {
        return;
    }
    let samples = concat!(env!("CARGO_MANIFEST_DIR"), "/../../re-cache/samples");
    let model = format!("{samples}/{REN}");
    let mut samples = vec![0.0; 16_000];
    samples.extend(vowel([890.0, 1460.0, 3040.0, 4210.0]));
    samples.extend(vowel([340.0, 2630.0, 3510.0, 4330.0]));
    samples.extend(vowel([570.0, 995.0, 2925.0, 4100.0]));
    let body = samples
        .iter()
        .flat_map(|v| ((v * 32767.0) as i16).to_le_bytes());
    let body: Vec<u8> = body.collect();
    let mut wav = b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0".to_vec();
    wav.extend(16_000u32.to_le_bytes());
    wav.extend(32_000u32.to_le_bytes());
    wav.extend([2, 0, 16, 0]);
    wav.extend(b"data");
    wav.extend((body.len() as u32).to_le_bytes());
    wav.extend(body);
    let folder = std::env::temp_dir().join(format!("l2d-vowels-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let voice = folder.join("voice.wav");
    std::fs::write(&voice, wav).unwrap();

    for every in [false, true] {
        let mut a = Animator::new(Target::Unity).unwrap();
        let script = json!([
            {"do": "create_scene", "name": "talk", "model": model, "length": 151, "fps": 30},
            {"do": "add_sound", "file": voice, "start": 15},
            {"do": "motion_sync", "every_frame": every},
        ]);
        let answers = moving::run(&mut a, &script).unwrap();
        let count = answers[2]["keys"]["ParamMouthOpenY"].as_u64().unwrap();
        assert!(if every { count == 102 } else { count < 40 }, "{count}");
        let view = Project::read(&a.write(None).unwrap())
            .unwrap()
            .animation()
            .unwrap();
        let mut tracks = view.scenes[0].tracks.iter();
        let model = tracks.find_map(|t| match &t.kind {
            l2d_project::animation::TrackKind::Model(m) => Some(m),
            _ => None,
        });
        let model = model.unwrap();
        let value = |id: &str, frame: i32| {
            let all = &model.parameters;
            let a = all
                .iter()
                .find(|a| l2d_project::animation::short_id(&a.id) == id);
            model.parameter(a.unwrap(), f64::from(frame))
        };
        // Silence, a, i, o, silence; one second is 30 frames.
        let shapes = MotionSync::preset("basic").unwrap();
        for (frame, shape) in [(30, 0), (57, 1), (81, 2), (105, 5), (130, 0)] {
            for f in &shapes {
                let (got, want) = (value(&f.id, frame), f64::from(f.targets[shape]));
                assert!(
                    (got - want).abs() < 0.2,
                    "{} at {frame}: {got}, not {want}",
                    f.id
                );
            }
        }
    }
    // Drawn mouths: every shape stays for three frames at least.
    let mut a = Animator::new(Target::Unity).unwrap();
    let script = json!([
        {"do": "create_scene", "name": "talk", "model": model, "length": 151, "fps": 30},
        {"do": "add_sound", "file": voice, "start": 15},
        {"do": "motion_sync", "hold": 3},
    ]);
    moving::run(&mut a, &script).unwrap();
    let view = Project::read(&a.write(None).unwrap()).unwrap();
    let view = view.animation().unwrap();
    let mouth = view.scenes[0].tracks.iter().find_map(|t| match &t.kind {
        l2d_project::animation::TrackKind::Model(m) => m
            .parameters
            .iter()
            .find(|a| l2d_project::animation::short_id(&a.id) == "ParamMouthOpenY"),
        _ => None,
    });
    let keys = &mouth.unwrap().keys;
    assert!((10..36).contains(&keys.len()), "{}", keys.len());
    for k in keys.windows(2) {
        assert!(k[1].frame - k[0].frame >= 3 || k[1].value == 0.0, "{k:?}");
        assert_ne!(k[0].value, k[1].value);
        assert_eq!(k[0].curve, l2d_project::animation::Curve::Step);
    }
    assert!(keys.iter().any(|k| k.value > 0.6));
    for wrong in [json!({"hold": 0}), json!({"hold": 2, "every_frame": true})] {
        let mut one = json!({"do": "motion_sync"});
        one.as_object_mut()
            .unwrap()
            .extend(wrong.as_object().unwrap().clone());
        assert!(moving::run(&mut a, &json!([one])).is_err(), "{wrong}");
    }

    // The second vowel is made quiet like breath: it only moves the mouth without a limit.
    let mut wav = std::fs::read(&voice).unwrap();
    let second = 44 + 2 * (16_000 + 12_800);
    for v in wav[second..second + 2 * 12_800].chunks_exact_mut(2) {
        let soft = i16::from_le_bytes([v[0], v[1]]) / 8;
        v.copy_from_slice(&soft.to_le_bytes());
    }
    std::fs::write(&voice, wav).unwrap();
    let mouth = |quiet: Option<f64>| {
        let mut a = Animator::new(Target::Unity).unwrap();
        let script = json!([
            {"do": "create_scene", "name": "talk", "model": model, "length": 151, "fps": 30},
            {"do": "add_sound", "file": voice, "start": 15},
            {"do": "motion_sync", "quiet": quiet},
        ]);
        moving::run(&mut a, &script)?;
        let view = Project::read(&a.write(None).unwrap()).unwrap();
        let view = view.animation().unwrap();
        let model = view.scenes[0].tracks.iter().find_map(|t| match &t.kind {
            l2d_project::animation::TrackKind::Model(m) => Some(m),
            _ => None,
        });
        let model = model.unwrap();
        let form = model
            .parameters
            .iter()
            .find(|a| l2d_project::animation::short_id(&a.id) == "ParamMouthForm");
        let value = |frame: f64| model.parameter(form.unwrap(), frame);
        Ok::<_, l2d_edit::Error>([value(30.0), value(57.0), value(81.0), value(105.0)])
    };
    let (all, calm) = (mouth(None).unwrap(), mouth(Some(16.0)).unwrap());
    assert!((all[2] - all[0]).abs() > 0.2, "{all:?}");
    assert!((calm[2] - calm[0]).abs() < 0.01, "{calm:?}");
    for i in [1, 3] {
        assert!((all[i] - calm[i]).abs() < 0.05, "{all:?} {calm:?}");
    }
    assert!(mouth(Some(0.0)).is_err());
    std::fs::remove_dir_all(&folder).unwrap();
}
