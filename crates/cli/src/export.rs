//! `l2d export`: from a project to the files players load.

use std::fs;
use std::path::Path;

use l2d_edit::compile::{compile, ready};
use l2d_moc3::Count;
use l2d_project::animation::{Scene, TrackKind};
use l2d_project::export::Settings;
use l2d_project::motion::{self, Keep};
use l2d_project::settings::{self, Files};
use l2d_project::{Animation, Model, Project};
use serde_json::{Value, json};

use crate::Outcome;

/// moc3 versions by the name of the SDK that introduced them.
const TARGETS: [&str; 6] = ["3.0", "3.3", "4.0", "4.2", "5.0", "5.3"];

/// Version of moc3 files of Cubism 5.0.
const FIRST_WITH_SYNC: u8 = 5;

pub fn run(file: &Path, dir: &Path, options: &[&str]) -> Outcome<Value> {
    let project = Project::read(&fs::read(file)?)?;
    match project.model() {
        Err(l2d_project::Error::NotAModel) => motions(file, &project.animation()?, dir, options),
        Err(e) => Err(e.into()),
        Ok(_) => {
            let (project, model, notes) = ready(project, true)?;
            export_model(file, &project, &model, &notes, dir, options)
        }
    }
}

/// Every scene that is marked for export becomes a motion.
fn motions(file: &Path, animation: &Animation, dir: &Path, options: &[&str]) -> Outcome<Value> {
    let mut s = motion::Settings::default();
    let mut wanted: Vec<&str> = Vec::new();
    let mut rest = options.iter();
    while let Some(&option) = rest.next() {
        let mut value = || {
            let v = rest.next().copied();
            v.ok_or_else(|| format!("{option} needs a value"))
        };
        let keep = |name: &str| {
            let found = Keep::NAMES.iter().find(|(n, _)| *n == name);
            found.map(|(_, k)| *k).ok_or_else(|| {
                let names = Keep::NAMES.map(|(n, _)| n).join(", ");
                format!("unknown choice {name}; one of {names}")
            })
        };
        match option {
            "--scene" => wanted.push(value()?),
            "--whole" => s.workspace = false,
            "--parameters" => s.parameters = keep(value()?)?,
            "--parts" => s.parts = keep(value()?)?,
            "--no-events" => s.events = false,
            other => return Err(format!("unknown option for animations {other}").into()),
        }
    }
    let scenes: Vec<&Scene> = if wanted.is_empty() {
        animation.scenes.iter().filter(|s| s.export).collect()
    } else {
        let find = |name: &&str| {
            let found = animation.scenes.iter().find(|s| s.name == *name);
            found.ok_or_else(|| format!("there is no scene {name}"))
        };
        wanted.iter().map(find).collect::<Result<_, _>>()?
    };

    let mut used = std::collections::HashSet::new();
    let mut written = Vec::new();
    for scene in scenes {
        let models = scene
            .tracks
            .iter()
            .filter(|t| matches!(t.kind, TrackKind::Model(_)));
        for (i, track) in models.enumerate() {
            let mut name = scene.name.clone();
            if i > 0 {
                name = format!("{name}_{}", track.name);
            }
            let name = name.replace(|c: char| c.is_control() || "/\\:*?\"<>|".contains(c), "_");
            let names = std::iter::once(name.clone()).chain((2..).map(|n| format!("{name}_{n}")));
            let mut free = names.skip_while(|n| used.contains(n));
            let name = free.next().expect("there is always another number");
            let result = motion::motion3(scene, track, &s)?;
            let file = format!("{name}.motion3.json");
            fs::create_dir_all(dir)?;
            fs::write(dir.join(&file), settings::text(&result.value))?;
            used.insert(name);
            written.push(json!({
                "scene": scene.name,
                "file": file,
                "seconds": result.value["Meta"]["Duration"],
                "curves": result.curves,
                "notes": result.notes,
            }));
        }
    }
    Ok(json!({ "project": file, "folder": dir, "motions": written }))
}

fn export_model(
    file: &Path,
    project: &Project,
    model: &Model,
    before: &[String],
    dir: &Path,
    options: &[&str],
) -> Outcome<Value> {
    let mut s = Settings::of(model);
    let stored = model.export.as_ref().map_or(1, |e| e.texture_scale);
    let mut scale = usize::try_from(stored).unwrap_or(1).max(1);
    let mut name = file
        .file_stem()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();

    let mut rest = options.iter();
    while let Some(&option) = rest.next() {
        let mut value = || {
            rest.next()
                .copied()
                .ok_or_else(|| format!("{option} needs a value"))
        };
        match option {
            "--name" => name = value()?.to_owned(),
            "--target" => {
                let target = value()?;
                let at = TARGETS.iter().position(|t| *t == target);
                s.version = at.ok_or_else(|| {
                    format!("unknown target {target}; one of {}", TARGETS.join(", "))
                })? as u8
                    + 1;
            }
            "--ppu" => {
                s.pixels_per_unit = value()?.parse()?;
                if !s.pixels_per_unit.is_finite() || s.pixels_per_unit < 1.0 {
                    return Err("--ppu has to be 1 or more".into());
                }
            }
            "--origin" => {
                let v = value()?;
                let (x, y) = v.split_once(',').ok_or("--origin needs X,Y")?;
                s.origin = [x.parse()?, y.parse()?];
            }
            "--hidden-parts" => s.hidden_parts = true,
            "--hidden-meshes" => s.hidden_meshes = true,
            "--sketches" => s.sketches = true,
            "--texture-scale" => {
                scale = value()?.parse()?;
                if !(1..=64).contains(&scale) {
                    return Err("--texture-scale has to be from 1 to 64".into());
                }
            }
            other => return Err(format!("unknown option {other}").into()),
        }
    }
    if name.is_empty() || name.contains(['/', '\\']) {
        return Err("--name has to be a file name".into());
    }

    let (result, _) = compile(project, model, &s)?;
    let mut written = Vec::new();
    let mut write = |name: &str, data: &[u8]| -> Outcome<()> {
        let path = dir.join(name);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(path, data)?;
        written.push(name.to_owned());
        Ok(())
    };

    let mut files = Files {
        moc: format!("{name}.moc3"),
        ..Files::default()
    };
    write(&files.moc, &result.moc.write()?)?;
    let folder = result.textures.first().map_or(0, |t| t.width as usize) / scale;
    for (i, atlas) in result.textures.iter().enumerate() {
        let mut picture = project.atlas(atlas)?;
        if scale > 1 {
            picture = picture.reduced(scale);
        }
        picture.extend_edges();
        let texture = format!("{name}.{folder}/texture_{i:02}.png");
        write(&texture, &picture.write_png()?)?;
        files.textures.push(texture);
    }
    let moc = &result.moc;
    let mut notes = [before, &result.notes].concat();
    let mut settings = |ending: &str, value: Option<Value>| -> Outcome<Option<String>> {
        let Some(value) = value else { return Ok(None) };
        let file = format!("{name}.{ending}.json");
        write(&file, settings::text(&value).as_bytes())?;
        Ok(Some(file))
    };
    files.physics = settings("physics3", settings::physics(model))?;
    files.user_data = settings("userdata3", settings::user_data(&result.model))?;
    files.display_info = settings("cdi3", Some(settings::display_info(model)))?;
    let bad = model.motion_sync.iter().filter_map(|s| s.check().err());
    let bad: Vec<String> = bad
        .map(|e| format!("{e}; the setting is left out"))
        .collect();
    if moc.version >= FIRST_WITH_SYNC {
        files.motion_sync = settings("motionsync3", settings::motion_sync(model))?;
    } else if !model.motion_sync.is_empty() {
        notes.push("motion sync needs the target 5.0 or later".into());
    }
    notes.extend(bad);
    settings("model3", Some(settings::model3(model, &files)))?;

    Ok(json!({
        "project": file,
        "folder": dir,
        "files": written,
        "target": TARGETS[usize::from(moc.version) - 1],
        "canvas": {
            "width": moc.canvas.width,
            "height": moc.canvas.height,
            "pixelsPerUnit": moc.canvas.pixels_per_unit,
            "origin": [moc.canvas.origin_x, moc.canvas.origin_y],
        },
        "meshes": moc.count(Count::Meshes),
        "deformers": moc.count(Count::Deformers),
        "parameters": moc.count(Count::Parameters),
        "parts": moc.count(Count::Parts),
        "notes": notes,
    }))
}
