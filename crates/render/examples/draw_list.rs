//! Writes everything needed to draw a pose of a model with another renderer.
//!
//!     cargo run --release -p l2d-render --example draw_list -- \
//!         MODEL.model3.json WIDTH POSES OUT_DIR [--mix]
//!
//! `scripts/gl-oracle.py` turns the lists into pictures, which
//! `tests/reference.rs` compares with ours. Pose 0 has the default values, the
//! others are random. `--mix` gives meshes and offscreens random blend modes and
//! turns some masks around; the changed models are written to OUT_DIR.

use l2d_eval::{Model, Pose};
use l2d_moc3::{Array, Moc3, Sec};
use l2d_render::View;
use serde_json::{Value, json};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let mix = args.last().is_some_and(|a| a == "--mix") && args.pop().is_some();
    let [file, width, poses, out] = args.as_slice() else {
        return Err("MODEL.model3.json WIDTH POSES OUT_DIR [--mix]".into());
    };
    let file = std::fs::canonicalize(file)?;
    let folder = file.parent().ok_or("the file is in a folder")?;
    let name = file.file_name().ok_or("the file has a name")?;
    let name = name.to_string_lossy().replace(".model3.json", "");
    let setup: Value = serde_json::from_slice(&std::fs::read(&file)?)?;
    let files = &setup["FileReferences"];
    let file = folder.join(files["Moc"].as_str().ok_or("the model has a moc3")?);
    let original = Moc3::read(&std::fs::read(&file)?)?;
    let view = View::canvas(&original, width.parse()?);
    let mut seed = 2026u64;
    let mut random = || {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (seed >> 40) as f32 / (1u64 << 24) as f32
    };
    std::fs::create_dir_all(out)?;
    let out = std::fs::canonicalize(out)?;
    for k in 0..poses.parse::<usize>()? {
        let (mut moc, mut file) = (original.clone(), file.clone());
        let mut name = format!("{name}-{k}");
        if mix {
            shuffle(&mut moc, &mut random);
            name.insert_str(name.len() - k.to_string().len(), "mix-");
            file = out.join(format!("{name}.moc3"));
            std::fs::write(&file, moc.write()?)?;
        }
        let model = Model::new(moc);
        let moc = model.moc();
        let mut pose = model.default_pose();
        if k > 0 {
            let (lo, hi) = (moc.f32(Sec::ParameterMin), moc.f32(Sec::ParameterMax));
            for (i, v) in pose.parameters.iter_mut().enumerate() {
                *v = lo[i] + (hi[i] - lo[i]) * random();
            }
        }
        let mut list = list(&model, &pose, &view);
        list["folder"] = json!(folder);
        list["moc"] = json!(file);
        list["textures"] = files["Textures"].clone();
        std::fs::write(out.join(format!("{name}.json")), list.to_string())?;
    }
    Ok(())
}

fn shuffle(moc: &mut Moc3, random: &mut impl FnMut() -> f32) {
    let mut modes = |sec| {
        let old = moc.i32(sec).iter();
        // Half of them stay as they are, or little of the picture is left.
        let new = old.map(|&m| match random() < 0.5 {
            true => m,
            false => (random() * 18.0) as i32 + 256 * ((random() * 8.0 - 3.0).max(0.0) as i32),
        });
        Array::I32(new.collect())
    };
    let (meshes, offscreens) = (modes(Sec::MeshBlendMode), modes(Sec::OffscreenBlendMode));
    moc.set(Sec::MeshBlendMode, meshes);
    moc.set(Sec::OffscreenBlendMode, offscreens);
    for sec in [Sec::MeshFlags, Sec::OffscreenFlags] {
        let old = moc.u8(sec).iter();
        let new = old
            .map(|f| if random() < 0.1 { f ^ 8 } else { *f })
            .collect();
        moc.set(sec, Array::U8(new));
    }
}

fn list(model: &Model, pose: &Pose, view: &View) -> Value {
    let moc = model.moc();
    let frame = model.evaluate(pose);
    let canvas = &moc.canvas;
    let size = [view.area[2], view.area[3]].map(|v| (v * view.scale).round());
    // The offscreen that takes in the content of a part.
    let into = |mut part: i32| {
        while part >= 0 {
            let p = part as usize;
            match moc.i32(Sec::PartOffscreen).get(p) {
                Some(&o) if o >= 0 => return o,
                _ => part = moc.i32(Sec::PartParent)[p],
            }
        }
        -1
    };
    let mode = |stored: i32| [stored & 255, stored >> 8 & 255];
    let masks = |begin: i32, len: i32| {
        let all = &moc.i32(Sec::Mask)[begin as usize..(begin + len) as usize];
        all.iter()
            .copied()
            .filter(|&m| m >= 0)
            .collect::<Vec<i32>>()
    };
    let drawables = frame.drawables.iter().enumerate();
    let meshes: Vec<Value> = drawables
        .map(|(i, d)| {
            let flags = moc.u8(Sec::MeshFlags)[i];
            let [color, alpha] = match moc.i32(Sec::MeshBlendMode).get(i) {
                Some(&m) => mode(m),
                None => [i32::from(flags & 3), 0],
            };
            let points: Vec<f32> = d
                .positions
                .chunks_exact(2)
                .flat_map(|p| {
                    let x = p[0] * canvas.pixels_per_unit + canvas.origin_x;
                    let y = canvas.origin_y - p[1] * canvas.pixels_per_unit;
                    [x * view.scale, y * view.scale]
                })
                .collect();
            let first = moc.i32(Sec::MeshUvBegin)[i] as usize;
            let begin = moc.i32(Sec::MeshIndexBegin)[i] as usize;
            let end = begin + moc.i32(Sec::MeshIndexLen)[i] as usize;
            json!({
                "parent": into(moc.i32(Sec::MeshPart)[i]),
                "order": frame.render_orders[i],
                "visible": d.visible,
                "opacity": d.opacity,
                "multiply": d.multiply,
                "screen": d.screen,
                "color": color,
                "alpha": alpha,
                "both_sides": flags & 4 != 0,
                "inverted": flags & 8 != 0,
                "masks": masks(moc.i32(Sec::MeshMaskBegin)[i], moc.i32(Sec::MeshMaskLen)[i]),
                "texture": moc.i32(Sec::MeshTexture)[i],
                "uv": moc.f32(Sec::Uv)[first..first + points.len()],
                "indices": moc.i16(Sec::Index)[begin..end],
                "points": points,
            })
        })
        .collect();
    let offscreens: Vec<Value> = frame
        .offscreens
        .iter()
        .enumerate()
        .map(|(i, o)| {
            let owner = moc.i32(Sec::OffscreenOwner)[i] as usize;
            let [color, alpha] = mode(moc.i32(Sec::OffscreenBlendMode)[i]);
            json!({
                "parent": into(moc.i32(Sec::PartParent)[owner]),
                "order": frame.render_orders[meshes.len() + i],
                "opacity": o.opacity,
                "multiply": o.multiply,
                "screen": o.screen,
                "color": color,
                "alpha": alpha,
                "inverted": moc.u8(Sec::OffscreenFlags)[i] & 8 != 0,
                "masks": masks(
                    moc.i32(Sec::OffscreenMaskBegin)[i],
                    moc.i32(Sec::OffscreenMaskLen)[i],
                ),
            })
        })
        .collect();
    json!({
        "size": size,
        "scale": view.scale,
        "parameters": pose.parameters,
        "meshes": meshes,
        "offscreens": offscreens,
    })
}
