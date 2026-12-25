//! A few meshes alone are where they are in the whole model.

use std::path::{Path, PathBuf};

use l2d_eval::Model;
use l2d_moc3::{Moc3, Sec};

fn models(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for path in entries.flatten().map(|e| e.path()) {
        if path.is_dir() {
            models(&path, out);
        } else if path.extension().is_some_and(|e| e == "moc3") {
            out.push(path);
        }
    }
}

#[test]
fn few_meshes_are_where_the_whole_model_has_them() {
    let mut files = Vec::new();
    let samples = concat!(env!("CARGO_MANIFEST_DIR"), "/../../re-cache/samples");
    models(Path::new(samples), &mut files);
    for file in files {
        let model = Model::new(Moc3::read(&std::fs::read(&file).unwrap()).unwrap());
        let m = model.moc();
        let mut pose = model.default_pose();
        for (i, v) in pose.parameters.iter_mut().enumerate() {
            let (low, high) = (m.f32(Sec::ParameterMin)[i], m.f32(Sec::ParameterMax)[i]);
            *v = low + (high - low) * (i * 7 % 11) as f32 / 10.0;
        }
        let whole = model.evaluate(&pose);
        for mesh in (0..whole.drawables.len()).step_by(9) {
            let few = model.few(&[mesh]);
            let some = model.positions(&pose, &few);
            assert_eq!(some[mesh], whole.drawables[mesh].positions);
            // The other parameters do not matter.
            let mut other = model.default_pose();
            for p in &few.parameters {
                other.parameters[*p] = pose.parameters[*p];
            }
            assert_eq!(some[mesh], model.positions(&other, &few)[mesh]);
        }
    }
}
