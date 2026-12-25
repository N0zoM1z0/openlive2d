//! Layered pictures: from a model, and into a project.

use std::path::Path;

use l2d_edit::{Editor, Role};
use l2d_eval::Frame;
use l2d_moc3::{Array, Moc3, Sec};
use l2d_play::State;
use l2d_psd::{Content, Document, Layer, Picture};
use l2d_render::View;
use serde_json::{Value, json};

use crate::Outcome;
use crate::scene::{Options, Scene, assignment, number};

/// Blend modes of meshes by number, as programs for painting name them.
const BLENDS: [&[u8; 4]; 18] = [
    b"norm", b"lddg", b"mul ", b"lddg", b"lddg", b"dark", b"mul ", b"idiv", b"lbrn", b"lite",
    b"scrn", b"div ", b"over", b"sLit", b"hLit", b"lLit", b"hue ", b"colr",
];

/// The box around a mesh in canvas pixels: left, top, right, bottom.
fn bounds(moc: &Moc3, positions: &[f32]) -> [f32; 4] {
    let c = &moc.canvas;
    let mut out = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    for p in positions.chunks_exact(2) {
        let x = p[0] * c.pixels_per_unit + c.origin_x;
        let y = c.origin_y - p[1] * c.pixels_per_unit;
        out = [out[0].min(x), out[1].min(y), out[2].max(x), out[3].max(y)];
    }
    out
}

/// Every visible mesh becomes a layer, with its masks and colors drawn in.
/// Opacity and blend mode become those of the layer.
pub fn write(model: &Path, out: &Path, options: &[&str]) -> Outcome<Value> {
    let scene = Scene::open(model)?;
    let mut moc = scene.model.moc().clone();
    let mut state = State::new(&moc);
    if let Some(mut groups) = scene.pose_groups()? {
        groups.reset(&mut state);
    }
    let mut pose = state.pose();
    let (mut scale, mut grouped) = (1.0, false);
    let mut options = Options::new(options);
    while let Some(name) = options.name() {
        match name {
            "--param" | "--part" => {
                let (ids, values) = match name {
                    "--param" => (moc.ids(Sec::ParameterId), &mut pose.parameters),
                    _ => (moc.ids(Sec::PartId), &mut pose.part_opacities),
                };
                let (i, v) = assignment(name, options.value(name)?, ids)?;
                values[i] = v;
            }
            "--scale" => {
                scale = number(name, options.value(name)?)?;
                if !(0.01..=4.0).contains(&scale) {
                    return Err("--scale has to be from 0.01 to 4".into());
                }
            }
            "--groups" => grouped = true,
            _ => return Err(format!("unknown option {name}").into()),
        }
    }
    let frame = scene.model.evaluate(&pose);
    let textures = scene.textures()?;

    // Blend modes belong to the layers, not into their pictures.
    let mesh_modes: Vec<usize> = match moc.has(Sec::MeshBlendMode) {
        true => moc
            .i32(Sec::MeshBlendMode)
            .iter()
            .map(|m| (m & 0xff) as usize)
            .collect(),
        false => moc
            .u8(Sec::MeshFlags)
            .iter()
            .map(|f| usize::from(f & 3))
            .collect(),
    };
    let flags = moc.u8(Sec::MeshFlags).iter().map(|f| f & !3).collect();
    moc.set(Sec::MeshFlags, Array::U8(flags));
    for sec in [Sec::MeshBlendMode, Sec::OffscreenBlendMode] {
        if moc.has(sec) {
            let none = vec![0; moc.i32(sec).len()];
            moc.set(sec, Array::I32(none));
        }
    }

    let (width, height) = (moc.canvas.width * scale, moc.canvas.height * scale);
    let mut order: Vec<usize> = (0..frame.drawables.len()).collect();
    order.sort_by_key(|i| std::cmp::Reverse(frame.render_orders[*i]));
    let mut layers: Vec<(i32, Layer)> = Vec::new();
    for i in order {
        let d = &frame.drawables[i];
        let [l, t, r, b] = bounds(&moc, &d.positions);
        // Whole pixels of the picture, one more on each side.
        let [l, t] = [l, t].map(|v| (v * scale).floor() - 1.0);
        let [r, b] = [r, b].map(|v| (v * scale).ceil() + 1.0);
        if !d.visible || r <= l || b <= t {
            continue;
        }
        let mut alone: Frame = frame.clone();
        for (k, other) in alone.drawables.iter_mut().enumerate() {
            other.visible = k == i;
        }
        alone.drawables[i].opacity = 1.0;
        let view = View {
            area: [l, t, r - l, b - t].map(|v| v / scale),
            scale,
            samples: if scale < 1.0 { 2 } else { 1 },
        };
        let image = l2d_render::render(&moc, &alone, &textures, &view)?;
        let straight = image.straight();
        let picture = Picture {
            x: l as i32,
            y: t as i32,
            width: image.width,
            height: image.height,
            pixels: straight.as_chunks::<4>().0.to_vec(),
        };
        let Some(picture) = cropped(picture) else {
            continue;
        };
        let layer = Layer {
            opacity: (d.opacity * 255.0).round().clamp(0.0, 255.0) as u8,
            blend: **BLENDS.get(mesh_modes[i]).unwrap_or(&b"norm"),
            // Lets `import` find the layer again after it was renamed.
            id: Some(i as u32 + 1),
            ..Layer::new(&moc.ids(Sec::MeshId)[i], Content::Picture(picture))
        };
        layers.push((moc.i32(Sec::MeshPart)[i], layer));
    }
    let count = layers.len();

    let mut doc = Document {
        width: width.round() as usize,
        height: height.round() as usize,
        ..Document::default()
    };
    let parts = moc.ids(Sec::PartId);
    let mut last = None;
    for (part, layer) in layers {
        // Only neighbours can share a group, because the order has to stay.
        if grouped && let Some(id) = usize::try_from(part).ok().and_then(|p| parts.get(p)) {
            if last != Some(part) {
                doc.layers.push(Layer::new(id, Content::Group(Vec::new())));
                last = Some(part);
            }
            if let Some(Content::Group(inside)) = doc.layers.last_mut().map(|l| &mut l.content) {
                inside.push(layer);
                continue;
            }
        }
        doc.layers.push(layer);
    }
    std::fs::write(out, l2d_psd::write(&doc))?;
    Ok(json!({
        "picture": out,
        "width": doc.width,
        "height": doc.height,
        "layers": count,
    }))
}

/// Without the transparent border; nothing for an empty picture.
fn cropped(p: Picture) -> Option<Picture> {
    let seen = |i: usize| p.pixels[i][3] > 0;
    let rows = 0..p.height;
    let row = |y: usize| (0..p.width).any(|x| seen(y * p.width + x));
    let (top, bottom) = (
        rows.clone().find(|y| row(*y))?,
        rows.rev().find(|y| row(*y))?,
    );
    let column = |x: usize| (top..=bottom).any(|y| seen(y * p.width + x));
    let left = (0..p.width).find(|x| column(*x))?;
    let right = (0..p.width).rev().find(|x| column(*x))?;
    let lines = (top..=bottom).map(|y| &p.pixels[y * p.width + left..=y * p.width + right]);
    Some(Picture {
        x: p.x + left as i32,
        y: p.y + top as i32,
        width: right - left + 1,
        height: bottom - top + 1,
        pixels: lines.flatten().copied().collect(),
    })
}

/// Meshes for new layers. One picture without anything to see must not stop
/// the others.
fn new_meshes(
    editor: &mut Editor,
    ids: &[String],
    preset: &str,
    notes: &mut Vec<String>,
) -> Outcome<()> {
    if preset == "none" {
        return Ok(());
    }
    if !["standard", "coarse", "fine"].contains(&preset) {
        return Err(format!("unknown preset {preset}: standard, coarse, fine or none").into());
    }
    for id in ids {
        let script = json!({ "do": "generate_mesh", "objects": [id], "preset": preset });
        if let Err(e) = l2d_edit::ops::run(editor, &script) {
            notes.push(format!("a rectangle stays the mesh: {e}"));
        }
    }
    Ok(())
}

/// A new project from a layered picture, or a changed picture for a project.
pub fn import(file: &Path, out: &Path, options: &[&str]) -> Outcome<Value> {
    let text = |s: Option<&std::ffi::OsStr>| s.unwrap_or_default().to_string_lossy().into_owned();
    let mut how = l2d_edit::Import {
        name: text(file.file_stem()),
        file: text(file.file_name()),
        clipping: true,
    };
    let (mut replace, mut atlas) = (false, true);
    let mut mesh = "standard".to_owned();
    let (mut into, mut old, mut another) = (None, None, false);
    let mut options = Options::new(options);
    while let Some(name) = options.name() {
        match name {
            "--into" => into = Some(options.value(name)?.to_owned()),
            "--old" => old = Some(options.value(name)?.to_owned()),
            "--add" => another = true,
            "--mesh" => mesh = options.value(name)?.to_owned(),
            "--no-atlas" => atlas = false,
            "--name" => how.name = options.value(name)?.to_owned(),
            "--no-clipping" => how.clipping = false,
            "--replace" => replace = true,
            _ => return Err(format!("unknown option {name}").into()),
        }
    }
    if out.exists() && !replace {
        return Err(format!("{} exists; allow replacing it", out.display()).into());
    }
    if into.is_none() && (old.is_some() || another) {
        return Err("--old and --add are about the project given with --into".into());
    }
    let role = match (&old, another) {
        (Some(_), true) => return Err("--old and --add exclude each other".into()),
        (_, true) => Role::Another,
        (Some(name), _) => Role::ChangedFrom(name),
        (None, _) => Role::Changed,
    };
    let data = std::fs::read(file)?;
    let psd = if data.starts_with(b"8BPS") {
        l2d_psd::read(&data)?
    } else if text(file.extension()).eq_ignore_ascii_case("svg") {
        l2d_svg::read(&data, file.parent())?
    } else {
        return Err(format!("{} is no .psd, .psb or .svg file", file.display()).into());
    };
    let mut answer = json!({ "project": out, "canvas": [psd.width, psd.height] });
    let (mut editor, mut notes, fresh) = match into {
        None => {
            let (editor, notes) = l2d_edit::import_psd(&psd, &how)?;
            let fresh = editor.visible_meshes();
            (editor, notes, fresh)
        }
        Some(project) => {
            let mut editor = Editor::open(&std::fs::read(project)?)?;
            let atlases = editor.has_atlases();
            let done = editor.reimport_psd(&psd, &how, role)?;
            // Projects without atlases get none.
            atlas &= atlases;
            let seen = editor.visible_meshes();
            answer["canvas"] = json!(editor.canvas()?);
            answer["replaced"] = done.replaced.into();
            answer["new_layers"] = done.added.into();
            answer["missing_layers"] = done.missing.into();
            let mut fresh = done.meshes;
            fresh.retain(|m| seen.contains(m));
            (editor, done.notes, fresh)
        }
    };
    new_meshes(&mut editor, &fresh, &mesh, &mut notes)?;
    notes.extend(editor.torn_layers(&fresh)?);
    let mut texture = Value::Null;
    if atlas && !fresh.is_empty() {
        let script = json!({ "do": "create_atlas", "objects": fresh });
        let made = l2d_edit::ops::run(&mut editor, &script)?;
        texture = made.into_iter().next().unwrap_or_default();
    }
    let data = editor.write();
    // First a new file, so that a full disk does not cost the old one.
    let temporary = out.with_extension("cmo3.part");
    std::fs::write(&temporary, &data)?;
    std::fs::rename(&temporary, out)?;
    let model = l2d_project::Project::read(&data)?.model()?;
    let points = model.meshes.iter().map(|m| m.own.positions.len() / 2);
    answer["meshes"] = model.meshes.len().into();
    answer["parts"] = (model.parts.len() - 1).into();
    answer["points"] = points.sum::<usize>().into();
    answer["atlas"] = texture;
    answer["notes"] = notes.into();
    Ok(answer)
}
