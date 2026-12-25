//! `l2d list`: the objects of a project.

use std::path::Path;

use l2d_edit::Editor;
use l2d_project::query::{Entry, Filter, Kind, find};
use l2d_project::{Model, Project};
use serde_json::{Map, Value, json};

use crate::Outcome;

pub fn run(file: &Path, options: &[&str]) -> Outcome<Value> {
    if file.extension().is_some_and(|e| e == "can3") {
        return crate::timeline::list(file, options);
    }
    let data = std::fs::read(file)?;
    let model = Project::read(&data)?.model()?;
    let mut f = Filter::default();
    let mut rest = options.iter();
    while let Some(&option) = rest.next() {
        let mut value = || {
            let v = rest.next().copied();
            v.ok_or_else(|| format!("{option} needs a value"))
        };
        match option {
            "--kind" => {
                let name = value()?;
                let kind = Kind::NAMES.iter().find(|(n, _)| *n == name);
                f.kind = Some(kind.map(|(_, k)| *k).ok_or_else(|| {
                    let names = Kind::NAMES.map(|(n, _)| n).join(", ");
                    format!("unknown kind {name}; one of {names}")
                })?);
            }
            "--text" => f.text = Some(value()?.to_owned()),
            "--part" => {
                let id = known(value()?, &model.parts, |p| &p.id, "part")?;
                f.part = Some(id);
            }
            "--deformer" => {
                let id = known(value()?, &model.deformers, |d| &d.id, "deformer")?;
                f.deformer = Some(id);
            }
            "--param" => {
                let v = value()?;
                let (id, key) = match v.split_once('=') {
                    Some((id, key)) => (id, Some(key.parse()?)),
                    None => (v, None),
                };
                let id = known(id, &model.parameters, |p| &p.id, "parameter")?;
                f.parameter = Some((id, key));
            }
            "--visible" => f.visible = Some(true),
            "--hidden" => f.visible = Some(false),
            other => return Err(format!("unknown option {other}").into()),
        }
    }
    let found = find(&model, &f);
    let ids: Vec<String> = found.iter().map(|e| e.id.clone()).collect();
    let boxes = Editor::open(&data)?.boxes(&ids)?;
    Ok(json!({
        "count": found.len(),
        "objects": found.iter().map(|e| entry(&model, e, boxes.get(&e.id))).collect::<Value>(),
    }))
}

/// Unknown ids are errors: an empty answer would look like a finding.
fn known<T>(id: &str, all: &[T], of: fn(&T) -> &String, what: &str) -> Outcome<String> {
    match all.iter().find(|o| of(o) == id) {
        Some(_) => Ok(id.to_owned()),
        None => Err(format!("there is no {what} {id}").into()),
    }
}

fn entry(model: &Model, e: &Entry, place: Option<&[f32; 4]>) -> Value {
    let keys = |list: &[(String, Vec<f32>)]| {
        let pairs = list.iter().map(|(id, keys)| (id.clone(), json!(keys)));
        Value::Object(pairs.collect::<Map<_, _>>())
    };
    let mut out = json!({
        "kind": e.kind.name(),
        "id": e.id,
        "name": e.name,
        "part": e.part,
    });
    if e.kind != Kind::Part && e.kind != Kind::Glue {
        out["deformer"] = json!(e.deformer);
    }
    out["visible"] = e.visible.into();
    if let Some(b) = place {
        // On the canvas at the default values: left, top, width, height.
        out["box"] = json!(b.map(|v| (f64::from(v) * 10.0).round() / 10.0));
    }
    out["keys"] = keys(&e.keys);
    if !e.blend_keys.is_empty() {
        out["blend_shapes"] = keys(&e.blend_keys);
    }
    out["forms"] = e.forms.into();
    if e.kind == Kind::Mesh
        && let Some(m) = model.meshes.iter().find(|m| m.guid == e.guid)
    {
        out["vertices"] = (m.own.positions.len() / 2).into();
        out["triangles"] = (m.own.indices.len() / 3).into();
    }
    if e.kind == Kind::Line
        && let Some(l) = model.lines.iter().find(|l| l.guid == e.guid)
    {
        out["points"] = l.own.points.into();
        out["closed"] = l.own.closed.into();
    }
    out
}
