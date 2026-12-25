//! `l2d report`: numbers about a project, and what may go wrong with it.

use std::path::Path;

use l2d_moc3::Sec;
use l2d_play::State;
use l2d_project::Project;
use l2d_project::report::{MaskTrouble, report};
use l2d_render::{Gap, View};
use serde_json::{Map, Value, json};

use crate::Outcome;
use crate::output::sheet;
use crate::scene::{Options, Scene, number};

/// Not more gaps than this are listed.
const MOST: usize = 24;

/// Gaps between meshes at the ends of the parameters, and pictures of them.
fn gaps(file: &Path, picture: Option<&str>) -> Outcome<Value> {
    let scene = Scene::open(file)?;
    let moc = scene.model.moc();
    let mut state = State::new(moc);
    if let Some(mut groups) = scene.pose_groups()? {
        groups.reset(&mut state);
    }
    let (pose, textures) = (state.pose(), scene.textures()?);
    let mut all = l2d_render::gaps(&scene.model, &textures, &pose)?;
    all.truncate(MOST);
    let (ids, meshes) = (moc.ids(Sec::ParameterId), moc.ids(Sec::MeshId));
    if let Some(out) = picture {
        let shown = all.iter().take(12).map(|g| {
            let mut pose = pose.clone();
            pose.parameters[g.at.0] = g.at.1;
            // The gap and something around it.
            let side = (1.6 * g.length.max(g.width)).max(0.1 * moc.canvas.width);
            let view = View {
                area: [g.place[0] - side / 2.0, g.place[1] - side / 2.0, side, side],
                scale: 320.0 / side,
                samples: 2,
            };
            let frame = scene.model.evaluate(&pose);
            let image = l2d_render::render(moc, &frame, &textures, &view)?;
            let mut image = image.on([255, 0, 255]);
            let lines = [
                format!("{} and {}", meshes[g.between[0]], meshes[g.between[1]]),
                format!("{}={}", ids[g.at.0], g.at.1),
            ];
            for (i, line) in lines.iter().enumerate() {
                let y = (i * l2d_render::Image::label_size("", 1)[1]) as f32;
                image.label([0.0, y], line, 1, [20, 20, 20, 255], [255, 255, 255, 220]);
            }
            Ok(image)
        });
        let shown = shown.collect::<Outcome<Vec<_>>>()?;
        if !shown.is_empty() {
            let file = std::fs::File::create(out)?;
            sheet(&shown, None).write_png(std::io::BufWriter::new(file))?;
        }
    }
    let round = |v: f32| (f64::from(v) * 10.0).round() / 10.0;
    let one = |g: &Gap| {
        json!({
            "between": g.between.map(|m| &meshes[m]),
            "shows": g.shows.map(|m| &meshes[m]),
            "at": { &ids[g.at.0]: g.at.1 },
            "also_at_ends_of": g.also.iter().map(|p| &ids[*p]).collect::<Vec<_>>(),
            "width": round(g.width),
            "length": round(g.length),
            "place": g.place.map(round),
        })
    };
    Ok(all.iter().map(one).collect())
}

pub fn run(file: &Path, options: &[&str]) -> Outcome<Value> {
    let (mut tolerance, mut with_gaps, mut picture) = (0.0, true, None);
    let mut options = Options::new(options);
    while let Some(name) = options.name() {
        match name {
            "--tolerance" => tolerance = number(name, options.value(name)?)?,
            "--no-gaps" => with_gaps = false,
            "--picture" => picture = Some(options.value(name)?),
            _ => return Err(format!("unknown option {name}").into()),
        }
    }
    let model = Project::read(&std::fs::read(file)?)?.model()?;
    let r = report(&model, tolerance);
    let s = &r.statistics;
    let masks = r.masks.iter().map(|m| match m {
        MaskTrouble::Missing { object } => json!({
            "trouble": "a mask of this object does not exist",
            "object": object,
        }),
        MaskTrouble::Hidden { mask, because } => json!({
            "trouble": "the mask is not exported, because this is hidden or a sketch",
            "mask": mask,
            "because": because,
        }),
        MaskTrouble::Vanishes {
            mask,
            because,
            parameter,
            keys,
        } => json!({
            "trouble": "the mask vanishes where this has no keys",
            "mask": mask,
            "because": because,
            "parameter": parameter,
            "keys": keys,
        }),
    });
    let outside = r.outside.iter().map(|o| {
        let at = o.at.iter().map(|(id, v)| (id.clone(), json!(v)));
        json!({
            "object": o.object,
            "deformer": o.deformer,
            "distance": o.distance,
            "worst_at": at.collect::<Map<String, Value>>(),
            "forms": o.forms,
            "by_blend_shapes": o.by_blend_shapes,
        })
    });
    let many = r
        .many_parameters
        .iter()
        .map(|(id, p)| (id.clone(), json!(p)));
    let mut answer = json!({
        "statistics": {
            "parameters": s.parameters,
            "parts": s.parts,
            "warp_deformers": s.warps,
            "rotation_deformers": s.rotations,
            "deformer_forms": s.deformer_forms,
            "deformers_with_one_mesh": s.deformers_with_one_mesh,
            "deformers_with_one_deformer": s.deformers_with_one_deformer,
            "empty_deformers": s.empty_deformers,
            "meshes": s.meshes,
            "mesh_forms": s.mesh_forms,
            "vertices": s.vertices,
            "triangles": s.triangles,
            "new_blend_modes": s.new_blend_modes,
            "line_art": s.line_art,
            "glues": s.glues,
            "masked": s.masked,
            "mask_sets": s.mask_sets,
            "offscreen_parts": s.offscreen_parts,
            "offscreen_blend_modes": s.offscreen_blend_modes,
            "offscreen_depth": s.offscreen_depth,
        },
        "masks": masks.collect::<Value>(),
        "outside_of_deformer": outside.collect::<Value>(),
        "many_parameters": many.collect::<Map<String, Value>>(),
        "unused_parameters": r.unused_parameters,
        "without_atlas": r.without_atlas,
    });
    if with_gaps {
        // The rest is worth something without it.
        match gaps(file, picture) {
            Ok(all) => answer["gaps"] = all,
            Err(e) => answer["notes"] = json!([format!("gaps: {e}")]),
        }
    }
    Ok(answer)
}
