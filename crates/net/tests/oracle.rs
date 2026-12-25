//! The networks of the reference, against what onnxruntime makes of the same
//! numbers. `scripts/net-oracle.py` writes these; without them nothing is
//! tested.

use std::path::Path;

use l2d_net::{Network, Tensor};

fn floats(path: &Path) -> Vec<f32> {
    let data = std::fs::read(path).unwrap();
    let (four, _) = data.as_chunks::<4>();
    four.iter().map(|b| f32::from_le_bytes(*b)).collect()
}

#[test]
fn results_equal_those_of_onnxruntime() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../re-cache/ai");
    for name in [
        "face_deformer_xy",
        "face_deformer_4corner",
        "classifier_for_auto_deformer",
    ] {
        let file = |end: &str| dir.join(format!("{name}.{end}"));
        if !file("out.bin").exists() {
            eprintln!("no results for {name}, skipped");
            continue;
        }
        let net = Network::read(&std::fs::read(file("onnx")).unwrap()).unwrap();
        let input = Tensor::new(net.shape(), floats(&file("in.bin"))).unwrap();
        let out = net.run(input).unwrap().data;
        let want = floats(&file("out.bin"));
        assert_eq!(out.len(), want.len());
        let apart = out.iter().zip(&want).map(|(a, b)| (a - b).abs());
        let most = apart.fold(0.0, f32::max);
        assert!(most < 2e-5, "{name}: {most}");
    }
}
