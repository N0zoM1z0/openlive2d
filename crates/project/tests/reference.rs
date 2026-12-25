//! Exports sample projects and compares every section with the moc3 file that
//! came with them. The samples are not part of the repository; without them
//! the test does nothing.

use std::path::{Path, PathBuf};

use l2d_moc3::{Array, Kind, Moc3, SECTIONS, Sec};
use l2d_project::export::{Exported, Settings, moc3};
use l2d_project::settings::{self, Files};
use l2d_project::texture::Picture;
use l2d_project::{Model, Project};
use serde_json::Value;

fn cache() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../re-cache/samples")
}

/// One line for each section that differs.
fn differences(ours: &Moc3, theirs: &Moc3) -> Vec<String> {
    let mut out = Vec::new();
    for &(sec, _, kind, _) in &SECTIONS[2..] {
        if !theirs.has(sec) {
            break;
        }
        macro_rules! compare {
            ($get:ident, $same:expr) => {{
                let (a, b) = (ours.$get(sec), theirs.$get(sec));
                let same = $same;
                let wrong = a.iter().zip(b).filter(|(a, b)| !same(a, b)).count();
                if a.len() != b.len() || wrong > 0 {
                    let first = a.iter().zip(b).position(|(a, b)| !same(a, b));
                    let show = first.map(|i| format!("[{i}] {:?} for {:?}", a[i], b[i]));
                    out.push(format!(
                        "{sec:?}: {} for {} values, {wrong} differ {}",
                        a.len(),
                        b.len(),
                        show.unwrap_or_default()
                    ));
                }
            }};
        }
        match kind {
            Kind::Counts | Kind::Canvas | Kind::Pointers => {}
            Kind::Ids => compare!(ids, |a: &String, b: &String| a == b),
            Kind::I32 => compare!(i32, |a: &i32, b: &i32| a == b),
            Kind::F32 => compare!(f32, |a: &f32, b: &f32| a.to_bits() == b.to_bits()),
            Kind::I16 => compare!(i16, |a: &i16, b: &i16| a == b),
            Kind::U8 => compare!(u8, |a: &u8, b: &u8| a == b),
        }
    }
    out
}

#[track_caller]
fn same_text(ours: &str, theirs: &str) {
    let mut lines = ours.lines().zip(theirs.lines()).enumerate();
    if let Some((i, (a, b))) = lines.find(|(_, (a, b))| a != b) {
        panic!("line {}: {a} for {b}", i + 1);
    }
    assert_eq!(ours.len(), theirs.len());
}

/// Compares the settings files. The viewer adds motions, expressions and hit
/// areas to model3.json later, so only the rest of it is compared.
fn same_settings(model: &Model, result: &Exported, moc: &Path) {
    let name = moc.file_stem().unwrap().to_str().unwrap();
    let shipped = |ending: &str| std::fs::read_to_string(moc.with_extension(ending)).ok();
    let mut theirs = shipped("cdi3.json").unwrap();
    if name == "ren" {
        // This file was made when the project still had a sketch part.
        let sketch = "\t\t{\n\t\t\t\"Id\": \"PartSketch\",";
        let begin = theirs.find(sketch).unwrap();
        let len = theirs[begin..].find("\t\t},\n").unwrap() + 5;
        theirs.replace_range(begin..begin + len, "");
    }
    same_text(&settings::text(&settings::display_info(model)), &theirs);

    let physics = settings::physics(model);
    if let Some(theirs) = shipped("physics3.json") {
        let mut ours = physics.unwrap();
        if name != "hiyori_pro_t11" {
            // The others were made from the Japanese projects.
            let theirs: Value = serde_json::from_str(&theirs).unwrap();
            for (i, p) in ours["Meta"]["PhysicsDictionary"]
                .as_array_mut()
                .unwrap()
                .iter_mut()
                .enumerate()
            {
                p["Name"] = theirs["Meta"]["PhysicsDictionary"][i]["Name"].clone();
            }
        }
        same_text(&settings::text(&ours), &theirs);
    } else {
        assert_eq!(physics, None);
    }

    let theirs: Value = serde_json::from_str(&shipped("model3.json").unwrap()).unwrap();
    let ours = settings::model3(model, &Files::default());
    // Older editors wrote the two groups in the other order.
    let (ours, theirs_groups) = (&ours["Groups"], &theirs["Groups"]);
    let (ours, groups) = (ours.as_array().unwrap(), theirs_groups.as_array().unwrap());
    assert_eq!(ours.len(), groups.len());
    assert!(ours.iter().all(|g| groups.contains(g)), "{groups:?}");
    let textures = theirs["FileReferences"]["Textures"].as_array().unwrap();
    assert_eq!(textures.len(), result.textures.len());
}

/// Only the newest editor's way to color transparent pixels is known, so only
/// that sample has to be equal.
#[test]
fn ren_texture() {
    let dir = cache().join("proj/ren_en");
    let Ok(project) = std::fs::read(dir.join("ren_t01.cmo3")) else {
        eprintln!("no sample, skipped");
        return;
    };
    let project = Project::read(&project).unwrap();
    let model = project.model().unwrap();
    let mut ours = project.atlas(&model.atlases[0]).unwrap();
    ours.extend_edges();
    let theirs = std::fs::read(dir.join("runtime/ren.4096/texture_00.png")).unwrap();
    let theirs = Picture::read_png(&theirs).unwrap();
    assert_eq!((ours.width, ours.height), (theirs.width, theirs.height));
    let wrong = |(a, b): &(&[u8; 4], &[u8; 4])| a != b;
    let pairs = || ours.pixels.iter().zip(&theirs.pixels);
    let count = pairs().filter(wrong).count();
    let first = pairs().enumerate().find(|(_, p)| wrong(p));
    assert_eq!(count, 0, "first: {first:?}");
}

fn compare(project: &str, shipped: &str) {
    let (project, shipped) = (cache().join(project), cache().join(shipped));
    if !project.exists() || !shipped.exists() {
        eprintln!("no sample {}, skipped", project.display());
        return;
    }
    let file = std::fs::read(&shipped).unwrap();
    let theirs = Moc3::read(&file).unwrap();
    let project = Project::read(&std::fs::read(project).unwrap()).unwrap();
    let model = project.model().unwrap();
    let mut settings = Settings::of(&model);
    println!("stored settings: {settings:?}");
    settings.version = theirs.version;
    let mut result = moc3(&model, &settings).unwrap();
    println!("notes: {:?}", result.notes);
    // Older editors did not write the key lists of the parameters, which
    // follow all other keys.
    let (ours, old) = (result.moc.f32(Sec::Key), theirs.f32(Sec::Key).len());
    if settings.version < 4 && ours.len() > old {
        let keys = Array::F32(ours[..old].to_vec());
        result.moc.set(Sec::Key, keys);
    }
    let mut wrong = differences(&result.moc, &theirs);
    if result.moc.canvas != theirs.canvas {
        wrong.push(format!(
            "canvas: {:?} for {:?}",
            result.moc.canvas, theirs.canvas
        ));
    }
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
    assert!(result.moc.write().unwrap() == file, "the files differ");
    same_settings(&model, &result, &shipped);
}

#[test]
fn simple() {
    compare("simple/simple_t01.cmo3", "simple/runtime/simple.moc3");
}

#[test]
fn hiyori_free() {
    let dir = "proj/hiyori_en/hiyori_free";
    compare(
        &format!("{dir}/hiyori_free_t08.cmo3"),
        &format!("{dir}/runtime/hiyori_free_t08.moc3"),
    );
}

#[test]
fn hiyori_pro() {
    let dir = "proj/hiyori_en/hiyori_pro";
    compare(
        &format!("{dir}/hiyori_pro_t11.cmo3"),
        &format!("{dir}/runtime/hiyori_pro_t11.moc3"),
    );
}

#[test]
fn ren() {
    compare("proj/ren_en/ren_t01.cmo3", "proj/ren_en/runtime/ren.moc3");
}
