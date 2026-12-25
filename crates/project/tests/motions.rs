//! Exports the scenes of the vendor's sample projects and compares them with
//! the motions shipped next to them.

use std::path::Path;

use l2d_project::Project;
use l2d_project::animation::{Track, TrackKind};
use l2d_project::motion::{Settings, motion3};
use l2d_project::settings;

/// Three shipped motions are older than their projects. The projects have
/// other numbers there: 1.0125000477 for 1.0125, and one curve that is 0
/// instead of 1. Scene and number of lines that differ.
const FREE: &[(&str, usize)] = &[("hiyori_m07", 4)];
const PRO: &[(&str, usize)] = &[("hiyori_m05", 2), ("hiyori_m06", 8)];

/// Lines that differ. Numbers may only do so in the last decimal, or in the
/// curve called ParamCheek.
fn differences(ours: &str, theirs: &str) -> usize {
    assert_eq!(ours.lines().count(), theirs.lines().count());
    let mut curve = "";
    let mut count = 0;
    for (i, (a, b)) in ours.lines().zip(theirs.lines()).enumerate() {
        if a.contains("\"Id\"") {
            curve = a;
        }
        if a != b {
            let number = |s: &str| s.trim().trim_end_matches(',').parse::<f64>();
            let near = match (number(a), number(b)) {
                (Ok(a), Ok(b)) => (a - b).abs() < 0.0011 || curve.contains("ParamCheek"),
                _ => false,
            };
            assert!(near, "line {}: {} for {}", i + 1, a.trim(), b.trim());
            count += 1;
        }
    }
    count
}

fn compare(project: &str, motions: &str, scenes: usize, known: &[(&str, usize)]) {
    let samples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../re-cache/samples");
    let Ok(data) = std::fs::read(samples.join(project)) else {
        eprintln!("no sample, skipped");
        return;
    };
    // Like the vendor, this exports the work area. In two of the projects it is
    // the whole scene.
    let settings = Settings::default();
    let animation = Project::read(&data).unwrap().animation().unwrap();
    let mut compared = 0;
    for scene in &animation.scenes {
        let file = samples
            .join(motions)
            .join(format!("{}.motion3.json", scene.name));
        let Ok(theirs) = std::fs::read_to_string(file) else {
            continue;
        };
        compared += 1;
        let is_model = |t: &&Track| matches!(&t.kind, TrackKind::Model(_));
        let track = scene.tracks.iter().find(is_model).unwrap();
        let ours = motion3(scene, track, &settings).unwrap();
        let ours = settings::text(&ours.value);
        match known.iter().find(|(name, _)| *name == scene.name) {
            Some((_, count)) => {
                assert_eq!(differences(&ours, &theirs), *count, "{}", scene.name);
            }
            None => {
                assert_eq!(differences(&ours, &theirs), 0, "{}", scene.name);
                assert_eq!(ours, theirs, "{}", scene.name);
            }
        }
    }
    assert_eq!(compared, scenes);
}

#[test]
fn simple() {
    compare("simple/simple_t01.can3", "simple/runtime/motion", 1, &[]);
}

#[test]
fn hiyori_free() {
    let dir = "proj/hiyori_en/hiyori_free";
    compare(
        &format!("{dir}/hiyori_free_t03.can3"),
        &format!("{dir}/runtime/motion"),
        8,
        FREE,
    );
}

#[test]
fn hiyori_pro() {
    let dir = "proj/hiyori_en/hiyori_pro";
    compare(
        &format!("{dir}/hiyori_pro_t04.can3"),
        &format!("{dir}/runtime/motion"),
        10,
        PRO,
    );
}

#[test]
fn ren() {
    let dir = "proj/ren_en";
    compare(
        &format!("{dir}/ren_t01.can3"),
        &format!("{dir}/runtime/motions"),
        3,
        &[],
    );
}
