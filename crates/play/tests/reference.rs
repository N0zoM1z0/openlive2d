//! Plays the same scripts as the reference and compares every frame.
//!
//! `scripts/play-oracle.sh` makes them; without them the test does nothing.

use std::path::Path;
use std::rc::Rc;

use l2d_moc3::Moc3;
use l2d_play::{
    Blink, Breath, Expression, Motion, Physics, PhysicsFile, Player, PoseGroups, State,
};

/// Largest accepted difference, as a part of the parameter's range.
const TOLERANCE: f32 = 1e-4;

#[derive(Default)]
struct Differences {
    max: f32,
    frames: usize,
    values: usize,
    bad: usize,
    first: Option<String>,
}

fn play(cache: &Path, script: &str, theirs: &[f32]) -> Differences {
    let file = |name: &str| std::fs::read(cache.join(name)).expect("the file exists");
    let mut d = Differences::default();
    let mut theirs = theirs.iter();
    let mut moc = None;
    let mut player: Option<Player> = None;
    let mut names = Vec::new();
    let mut last = "";
    for line in script.lines() {
        let words: Vec<&str> = line.split('\t').collect();
        if words[0] == "model" {
            let m = Moc3::read(&file(words[1])).unwrap();
            names = m.ids(l2d_moc3::Sec::ParameterId).to_vec();
            names.extend_from_slice(m.ids(l2d_moc3::Sec::PartId));
            names.extend(["opacity".into(), "events".into()]);
            moc = Some(m);
            continue;
        }
        if words[0] == "begin" {
            player = Some(Player::new(State::new(moc.as_ref().unwrap())));
            continue;
        }
        let p = player.as_mut().unwrap();
        match words[0] {
            "eyes" | "lips" => {
                let ids = words[1..].iter().map(|id| p.state.parameter(id)).collect();
                if words[0] == "eyes" {
                    p.effects.eye_blink = ids;
                } else {
                    p.effects.lip_sync = ids;
                }
            }
            "physics" => {
                let f = PhysicsFile::read(&file(words[1])).unwrap();
                p.physics = Some(Physics::new(&f, &p.state));
            }
            "pose" => p.pose = Some(PoseGroups::read(&file(words[1])).unwrap()),
            "breath" => p.breath = Some(Breath::new(&mut p.state)),
            "blink" => p.blink = Some(Blink::new(p.effects.eye_blink.clone(), || 0.25)),
            "motion" => {
                let mut m = Motion::read(&file(words[1])).unwrap();
                let time = |w: &str| w.parse::<f32>().ok().filter(|&t| t >= 0.0);
                m.fade_in = time(words[3]).unwrap_or(m.fade_in);
                m.fade_out = time(words[4]).unwrap_or(m.fade_out);
                p.start_motion(Rc::new(m), words[2] == "loop");
                last = words[1];
            }
            "expression" => {
                p.start_expression(Rc::new(Expression::read(&file(words[1])).unwrap()));
            }
            "step" => {
                for k in 0..words[2].parse().unwrap() {
                    let events = p.advance(words[1].parse().unwrap());
                    let pose = p.state.pose();
                    let parameters = pose.parameters.len();
                    let rest = [p.state.opacity, events.len() as f32];
                    let ours = pose.parameters.iter().chain(&pose.part_opacities);
                    for (i, &a) in ours.chain(&rest).enumerate() {
                        let b = *theirs.next().expect("the result has every frame");
                        let size = if i < parameters {
                            let [lo, hi, _] = p.state.range(i);
                            (hi - lo).max(1e-6)
                        } else {
                            1.0
                        };
                        let e = (a - b).abs() / size;
                        let e = if e.is_nan() { f32::INFINITY } else { e };
                        d.max = d.max.max(e);
                        d.values += 1;
                        if e > TOLERANCE {
                            d.bad += 1;
                            d.first.get_or_insert_with(|| {
                                format!(
                                    "frame {} ({k} of its step) {} ours {a} reference {b}, {last}",
                                    d.frames, names[i]
                                )
                            });
                        }
                    }
                    d.frames += 1;
                }
            }
            other => panic!("unknown line {other}"),
        }
    }
    assert!(theirs.next().is_none(), "the result has more frames");
    d
}

#[test]
fn every_frame_equals_the_reference() {
    let cache = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../re-cache");
    let Ok(found) = std::fs::read_dir(cache.join("oracle/play")) else {
        eprintln!("skipped: no results, run scripts/play-oracle.sh");
        return;
    };
    let mut results: Vec<_> = found.flatten().map(|e| e.path()).collect();
    results.retain(|p| p.extension().is_some_and(|e| e == "bin"));
    results.sort();
    let mut failed = false;
    for path in results {
        let script = std::fs::read_to_string(path.with_extension("txt")).unwrap();
        let data = std::fs::read(&path).unwrap();
        let values: Vec<f32> = data
            .chunks_exact(4)
            .map(|b| f32::from_le_bytes(b.try_into().unwrap()))
            .collect();
        let d = play(&cache, &script, &values);
        println!(
            "{:22} {:5} frames, {:4} of {:6} values differ, max {:.1e} {}",
            path.file_stem().unwrap().to_string_lossy(),
            d.frames,
            d.bad,
            d.values,
            d.max,
            d.first.as_deref().unwrap_or("")
        );
        failed |= d.bad > 0;
    }
    assert!(!failed, "playback differs from the reference");
}
