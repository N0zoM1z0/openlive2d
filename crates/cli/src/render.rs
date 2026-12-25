//! `l2d render`: a picture of a model.

use std::fs::File;
use std::io::BufWriter;
use std::path::Path;
use std::time::Instant;

use l2d_eval::Pose;
use l2d_moc3::Sec;
use l2d_play::State;
use l2d_render::Image;
use serde_json::{Value, json};

use crate::Outcome;
use crate::output::sheet;
use crate::overlay::{Overlay, Painter};
use crate::scene::{Framing, Options, Scene, assignment};

/// A pose with other values: `ParamAngleX=30,ParamAngleY=-10`. An empty text
/// is the pose itself.
fn named(pose: &Pose, text: &str, ids: &[String]) -> Outcome<Pose> {
    let mut pose = pose.clone();
    for one in text.split(',').map(str::trim).filter(|t| !t.is_empty()) {
        let (i, v) = assignment("--pose", one, ids)?;
        pose.parameters[i] = v;
    }
    Ok(pose)
}

/// Write the values of a pose into its picture, as many in a line as fit.
fn write(image: &mut Image, text: &str) {
    let mut lines = vec![String::new()];
    for one in text.split(',').map(str::trim).filter(|t| !t.is_empty()) {
        let one = one.strip_prefix("Param").unwrap_or(one);
        let last = lines.last_mut().expect("there is a line");
        let both = format!("{last} {one}");
        if last.is_empty() {
            *last = one.to_owned();
        } else if Image::label_size(&both, 1)[0] <= image.width {
            *last = both;
        } else {
            lines.push(one.to_owned());
        }
    }
    let high = Image::label_size("", 1)[1];
    for (i, line) in lines.iter().enumerate().filter(|(_, l)| !l.is_empty()) {
        let (ink, ground) = ([20, 20, 20, 255], [255, 255, 255, 200]);
        image.label([0.0, (i * high) as f32], line, 1, ink, ground);
    }
}

pub fn run(model3: &Path, out: &Path, options: &[&str]) -> Outcome<Value> {
    let start = Instant::now();
    let scene = Scene::open(model3)?;
    let moc = scene.model.moc();
    let mut state = State::new(moc);
    if let Some(mut groups) = scene.pose_groups()? {
        groups.reset(&mut state);
    }
    let mut pose = state.pose();
    let (mut framing, mut overlay) = (Framing::default(), Overlay::default());
    let (mut poses, mut columns) = (Vec::new(), None);
    let mut options = Options::new(options);
    while let Some(name) = options.name() {
        let (ids, values) = match name {
            "--param" => (moc.ids(Sec::ParameterId), &mut pose.parameters),
            "--part" => (moc.ids(Sec::PartId), &mut pose.part_opacities),
            // Poses start from the values of the other options, which can still
            // come.
            "--pose" => {
                poses.push(options.value(name)?);
                continue;
            }
            "--columns" => {
                columns = Some(options.value(name)?.parse::<usize>()?.max(1));
                continue;
            }
            _ if framing.option(name, &mut options)? || overlay.option(name, &mut options)? => {
                continue;
            }
            _ => return Err(format!("unknown option {name}").into()),
        };
        let (i, v) = assignment(name, options.value(name)?, ids)?;
        values[i] = v;
    }
    let textures = scene.textures()?;
    let loaded = start.elapsed();
    let painter = Painter::new(&overlay, &scene, &textures)?;
    let single = poses.is_empty();
    let shown = match single {
        true => vec![pose],
        false => poses
            .iter()
            .map(|text| named(&pose, text, moc.ids(Sec::ParameterId)))
            .collect::<Outcome<_>>()?,
    };
    let frames: Vec<_> = shown.iter().map(|p| scene.model.evaluate(p)).collect();
    let view = framing.view(moc, &frames, if single { 800 } else { 300 });
    let mut pictures = Vec::new();
    for pose in &shown {
        let mut image = painter.render(pose, &painter.at_values(pose)?, &view)?;
        if let Some(Some(b)) = framing.background {
            image = image.on(b);
        }
        pictures.push(image);
    }
    for (image, text) in pictures.iter_mut().zip(&poses) {
        write(image, text);
    }
    let image = match single {
        true => pictures.remove(0),
        false => sheet(&pictures, columns),
    };
    let drawn = start.elapsed() - loaded;
    image.write_png(BufWriter::new(File::create(out)?))?;
    Ok(json!({
        "picture": out,
        "width": image.width,
        "height": image.height,
        "area": view.area,
        "drawables": frames[0].drawables.iter().filter(|d| d.visible).count(),
        "milliseconds": { "load": loaded.as_millis() as u64, "draw": drawn.as_millis() as u64 },
    }))
}
