//! From an open project to a moc3, with some help where the project itself is
//! not ready.

use l2d_project::export::{Exported, Settings, moc3};
use l2d_project::{Model, Project};

use crate::{Atlas, Editor, Error};

fn told(e: l2d_project::Error) -> Error {
    Error(e.to_string())
}

/// What players do not know becomes something that they do: lines become
/// meshes, on an atlas of their own if one is needed.
pub fn ready(project: Project, export: bool) -> Result<(Project, Model, Vec<String>), Error> {
    let model = project.model().map_err(told)?;
    if model.lines.is_empty() {
        return Ok((project, model, Vec::new()));
    }
    let mut editor = Editor::open(&project.write())?;
    let lines = editor.line_ids();
    let mut notes = editor.lines_to_meshes(&lines)?;
    if (export || editor.has_atlases()) && !lines.is_empty() {
        let made = editor.create_atlas(&Atlas {
            scale: Some(1.0),
            rotate: false,
            objects: Some(lines.clone()),
            ..Atlas::default()
        })?;
        let lost = made.left_out.iter();
        notes.extend(lost.map(|n| format!("{n} has no room on an atlas")));
    }
    notes.push(format!("{} lines became meshes", lines.len()));
    let project = Project::read(&editor.write()).map_err(told)?;
    let model = project.model().map_err(told)?;
    Ok((project, model, notes))
}

/// Also returns the model that was used when it had to be prepared.
pub fn compile(
    project: &Project,
    model: &Model,
    s: &Settings,
) -> Result<(Exported, Option<Model>), Error> {
    let why = match moc3(model, s) {
        Err(l2d_project::Error::Unprepared(why)) => why,
        other => return Ok((other.map_err(told)?, None)),
    };
    let mut editor = Editor::open(&project.write())?;
    editor.prepare_export(s.hidden_parts, s.hidden_meshes, s.sketches)?;
    let model = Project::read(&editor.write()).and_then(|p| p.model());
    let model = model.map_err(told)?;
    let mut out = moc3(&model, s).map_err(told)?;
    let note = format!("{why}; its forms were moved to stay in place at its own keys");
    out.notes.insert(0, note);
    Ok((out, Some(model)))
}
