//! Compares pictures with those of the reference's shaders, pixel by pixel.
//!
//! `examples/draw_list.rs` and `scripts/gl-oracle.py` make them in
//! `re-cache/oracle/gl`; without them the test does nothing. With `L2D_SHOW`
//! set, our pictures and the differences are written there, too.

use std::path::Path;

use l2d_eval::{Model, Pose};
use l2d_moc3::Moc3;
use l2d_render::{Image, Texture, View, render};
use serde_json::Value;

/// Shares of the drawn pixels whose worst channel is off by more than this.
const STEPS: [u8; 4] = [1, 4, 16, 64];

#[test]
fn pictures_equal_those_of_the_reference() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../re-cache/oracle/gl");
    let Ok(files) = std::fs::read_dir(&dir) else {
        eprintln!("skipped: no pictures of the reference, run scripts/gl-oracle.py");
        return;
    };
    let mut lists: Vec<_> = files.flatten().map(|f| f.path()).collect();
    lists.retain(|p| p.extension().is_some_and(|e| e == "json"));
    lists.sort();
    let mut failed = Vec::new();
    for path in lists {
        let Ok(theirs) = std::fs::read(path.with_extension("rgba")) else {
            continue;
        };
        let name = path.file_stem().unwrap().to_string_lossy().into_owned();
        let list: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        let ours = draw(&list);
        let theirs = theirs.as_chunks::<4>().0;
        assert_eq!(ours.data.len(), theirs.len(), "{name}");
        let mut off = [0usize; STEPS.len()];
        let (mut drawn, mut sum) = (0usize, 0u64);
        let mut picture = Image::new(ours.width, ours.height);
        for ((a, b), p) in ours.data.iter().zip(theirs).zip(&mut picture.data) {
            let d = [0, 1, 2, 3].map(|i| a[i].abs_diff(b[i]));
            let worst = d.into_iter().max().unwrap();
            drawn += usize::from(a[3] > 0 || b[3] > 0);
            sum += u64::from(worst);
            (0..STEPS.len()).for_each(|i| off[i] += usize::from(worst > STEPS[i]));
            let shade = 255 - worst.saturating_mul(4);
            *p = [255, shade, shade, 255];
        }
        let share = off.map(|n| n as f64 / drawn.max(1) as f64);
        let mean = sum as f64 / drawn.max(1) as f64;
        println!(
            "{name:24} mean {mean:6.3}  off by more than 1: {:7.4}%  4: {:7.4}%  16: {:7.4}%  64: {:7.4}%",
            share[0] * 100.0,
            share[1] * 100.0,
            share[2] * 100.0,
            share[3] * 100.0
        );
        if std::env::var_os("L2D_SHOW").is_some() {
            let raw = ours.data.as_flattened();
            std::fs::write(path.with_extension("ours.rgba"), raw).unwrap();
            for (what, image) in [("ours", ours.on([255; 3])), ("diff", picture)] {
                let file = path.with_extension(format!("{what}.png"));
                image
                    .write_png(std::fs::File::create(file).unwrap())
                    .unwrap();
            }
        }
        // How textures are filtered is up to the graphics driver, so fine detail
        // may differ. Some blend modes jump between black and white, too.
        if mean > 2.5 || share[2] > 0.01 || share[3] > 0.004 {
            failed.push(name);
        }
    }
    assert!(failed.is_empty(), "{failed:?}");
}

fn draw(list: &Value) -> Image {
    let folder = Path::new(list["folder"].as_str().unwrap());
    // `join` takes a full path as it is.
    let read = |name: &Value| std::fs::read(folder.join(name.as_str().unwrap())).unwrap();
    let model = Model::new(Moc3::read(&read(&list["moc"])).unwrap());
    let textures: Vec<Texture> = list["textures"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| Texture::new(Image::read_png(std::io::Cursor::new(read(t))).unwrap()))
        .collect();
    let numbers = |v: &Value| -> Vec<f32> {
        let all = v.as_array().unwrap().iter();
        all.map(|v| v.as_f64().unwrap() as f32).collect()
    };
    let pose = Pose {
        parameters: numbers(&list["parameters"]),
        ..model.default_pose()
    };
    let moc = model.moc();
    let view = View {
        scale: list["scale"].as_f64().unwrap() as f32,
        samples: 1,
        ..View::canvas(moc, 1)
    };
    render(moc, &model.evaluate(&pose), &textures, &view).unwrap()
}
