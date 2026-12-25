//! What the page gets is what the evaluator says. Without `re-cache/samples` nothing is tested.

use l2d_eval::Model;
use l2d_moc3::{Count, Moc3, Sec};
use l2d_play::State;
use l2d_web::{FACTS, Stage};
use std::path::{Path, PathBuf};

fn models(folder: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            models(&path, out);
        } else if path.extension().is_some_and(|e| e == "moc3") {
            out.push(path);
        }
    }
}

fn some_models() -> Vec<Vec<u8>> {
    let mut paths = Vec::new();
    models(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../re-cache/samples"),
        &mut paths,
    );
    paths.sort();
    if paths.is_empty() {
        eprintln!("skipped: no samples");
    }
    paths
        .iter()
        .step_by(7)
        .map(|p| std::fs::read(p).unwrap())
        .collect()
}

#[test]
fn vertices_lie_where_the_evaluator_puts_them() {
    for file in some_models() {
        let mut stage = Stage::open(&file, &[], 1).unwrap();
        let moc = Moc3::read(&file).unwrap();
        let c = moc.canvas;
        // Everything a quarter of the way up
        let mut state = State::new(&moc);
        for (i, wanted) in stage.wanted.iter_mut().enumerate() {
            let low = moc.f32(Sec::ParameterMin)[i];
            *wanted = low + (moc.f32(Sec::ParameterMax)[i] - low) / 4.0;
            state.set(i, *wanted, 1.0);
        }
        stage.step(0.0);
        let model = Model::new(moc);
        let frame = model.evaluate(&state.pose());
        assert_eq!(stage.meshes.len(), FACTS * frame.drawables.len());
        for (i, d) in frame.drawables.iter().enumerate() {
            let first = 2 * stage.meshes[FACTS * i + 1] as usize;
            for (k, p) in d.positions.chunks_exact(2).enumerate() {
                let at = &stage.points[first + 2 * k..];
                assert!((at[0] - (p[0] * c.pixels_per_unit + c.origin_x)).abs() < 0.01);
                assert!((at[1] - (c.origin_y - p[1] * c.pixels_per_unit)).abs() < 0.01);
            }
            assert_eq!(stage.looks[8 * i + 1], d.opacity);
        }
        // From back to front, and every mesh once
        let places: Vec<i32> = stage
            .order
            .iter()
            .map(|&i| frame.render_orders[i as usize])
            .collect();
        assert!(places.is_sorted());
        let mut all = stage.order.clone();
        all.sort_unstable();
        assert!(all.iter().enumerate().all(|(i, &v)| i == v as usize));
        assert_eq!(stage.moc().count(Count::Meshes), all.len());
    }
}

#[test]
fn a_motion_plays_and_ends_and_the_page_adds_to_it() {
    for file in some_models() {
        let mut stage = Stage::open(&file, &[], 1).unwrap();
        let ids = stage.moc().ids(Sec::ParameterId).to_vec();
        let Some(i) = ids.iter().position(|id| id == "ParamAngleX") else {
            continue;
        };
        let motion = r#"{"Version":3,"Meta":{"Duration":0.5,"Fps":30,"Loop":false,"FadeInTime":0,"FadeOutTime":0,
            "CurveCount":1,"TotalSegmentCount":1,"TotalPointCount":2,"UserDataCount":0,"TotalUserDataSize":0},
            "Curves":[{"Target":"Parameter","Id":"ParamAngleX","Segments":[0,10,0,0.5,10]}]}"#;
        assert!(!stage.busy());
        assert!(stage.motion(motion.as_bytes(), false));
        stage.added[i] = 5.0;
        for _ in 0..3 {
            stage.step(0.1);
        }
        assert!(stage.busy());
        assert!(
            (stage.values()[i] - 15.0).abs() < 1e-3,
            "{}",
            stage.values()[i]
        );
        for _ in 0..6 {
            stage.step(0.1);
        }
        assert!(!stage.busy());
        assert!(!stage.motion(b"{", false));
    }
}
