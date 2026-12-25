//! Find objects of a model by what is known about them.

use std::collections::HashMap;

use crate::Guid;
use crate::model::{Deformer, Grid, Model, Object, ROOT_DEFORMER};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Part,
    Mesh,
    Line,
    Warp,
    Rotation,
    Glue,
}

impl Kind {
    pub const NAMES: [(&'static str, Kind); 6] = [
        ("part", Kind::Part),
        ("mesh", Kind::Mesh),
        ("line", Kind::Line),
        ("warp", Kind::Warp),
        ("rotation", Kind::Rotation),
        ("glue", Kind::Glue),
    ];

    pub fn name(self) -> &'static str {
        let mut all = Self::NAMES.iter();
        all.find(|(_, k)| *k == self).map_or("", |(n, _)| n)
    }
}

/// What all kinds of objects have in common, with ids in place of guids.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub kind: Kind,
    pub guid: Guid,
    pub id: String,
    pub name: String,
    /// The part it is in; nothing for those in the root part.
    pub part: Option<String>,
    /// What moves it; nothing for the canvas.
    pub deformer: Option<String>,
    /// Its own switch, whatever the parts around it say.
    pub visible: bool,
    /// Parameters with their keys.
    pub keys: Vec<(String, Vec<f32>)>,
    pub blend_keys: Vec<(String, Vec<f32>)>,
    pub forms: usize,
}

/// Conditions that all have to hold.
#[derive(Debug, Clone, Default)]
pub struct Filter {
    pub kind: Option<Kind>,
    /// A piece of the id or the name, in any case.
    pub text: Option<String>,
    /// Inside this part, at any depth.
    pub part: Option<String>,
    /// Below this deformer, at any depth.
    pub deformer: Option<String>,
    /// Has keys on this parameter, and at this value.
    pub parameter: Option<(String, Option<f32>)>,
    /// Can be seen, or cannot, with the parts around it.
    pub visible: Option<bool>,
}

pub fn find(model: &Model, filter: &Filter) -> Vec<Entry> {
    let ids = Ids::new(model);
    let mut out = Vec::new();
    for part in model.part_order() {
        let part = &model.parts[part];
        if part.guid != model.root_part {
            ids.push(&mut out, Kind::Part, part, filter);
        }
    }
    for d in &model.deformers {
        let kind = match d.own {
            Deformer::Warp { .. } => Kind::Warp,
            Deformer::Rotation { .. } => Kind::Rotation,
        };
        ids.push(&mut out, kind, d, filter);
    }
    for mesh in &model.meshes {
        ids.push(&mut out, Kind::Mesh, mesh, filter);
    }
    for line in &model.lines {
        ids.push(&mut out, Kind::Line, line, filter);
    }
    for glue in &model.glues {
        ids.push(&mut out, Kind::Glue, glue, filter);
    }
    out
}

struct Ids<'a> {
    parameters: HashMap<&'a Guid, &'a str>,
    /// Id, the thing above, and the own switch.
    parts: HashMap<&'a Guid, (&'a str, Option<&'a Guid>, bool)>,
    deformers: HashMap<&'a Guid, (&'a str, Option<&'a Guid>)>,
    root_part: &'a Guid,
}

impl<'a> Ids<'a> {
    fn new(m: &'a Model) -> Self {
        let parameters = m.parameters.iter().map(|p| (&p.guid, p.id.as_str()));
        let parts = m.parts.iter();
        let parts = parts.map(|p| (&p.guid, (p.id.as_str(), p.parent.as_ref(), p.visible)));
        let deformers = m.deformers.iter();
        let deformers = deformers.map(|d| (&d.guid, (d.id.as_str(), d.deformer.as_ref())));
        Ids {
            parameters: parameters.collect(),
            parts: parts.collect(),
            deformers: deformers.collect(),
            root_part: &m.root_part,
        }
    }

    /// The parts around something, the innermost first.
    fn parts_above(&self, parent: Option<&'a Guid>) -> Vec<(&'a str, bool)> {
        let mut out = Vec::new();
        let mut at = parent;
        while let Some(&(id, above, visible)) = at.and_then(|g| self.parts.get(g)) {
            if at == Some(self.root_part) || out.len() > self.parts.len() {
                break;
            }
            out.push((id, visible));
            at = above;
        }
        out
    }

    fn deformers_above(&self, deformer: Option<&'a Guid>) -> Vec<&'a str> {
        let mut out = Vec::new();
        let mut at = deformer.filter(|g| &***g != ROOT_DEFORMER);
        while let Some(&(id, above)) = at.and_then(|g| self.deformers.get(g)) {
            if out.len() > self.deformers.len() {
                break;
            }
            out.push(id);
            at = above;
        }
        out
    }

    fn keys(&self, grid: &Grid) -> Vec<(String, Vec<f32>)> {
        let name = |g: &Guid| self.parameters.get(g).copied().unwrap_or("?").to_owned();
        let bindings = grid.bindings.iter();
        bindings
            .map(|b| (name(&b.parameter), b.keys.clone()))
            .collect()
    }

    fn push<K>(&self, out: &mut Vec<Entry>, kind: Kind, o: &'a Object<K>, f: &Filter) {
        let parts = self.parts_above(o.parent.as_ref());
        let deformers = self.deformers_above(o.deformer.as_ref());
        let mut blend_keys: Vec<(String, Vec<f32>)> = Vec::new();
        for b in &o.blends {
            let id = self.parameters.get(&b.parameter).copied().unwrap_or("?");
            match blend_keys.iter_mut().find(|(k, _)| k == id) {
                Some((_, keys)) => keys.push(b.key),
                None => blend_keys.push((id.to_owned(), vec![b.key])),
            }
        }
        let entry = Entry {
            kind,
            guid: o.guid.clone(),
            id: o.id.clone(),
            name: o.name.clone(),
            part: parts.first().map(|(id, _)| (*id).to_owned()),
            deformer: deformers.first().map(|id| (*id).to_owned()),
            visible: o.visible,
            keys: self.keys(&o.grid),
            blend_keys,
            forms: o.forms.len(),
        };
        let has_text = |text: &String| {
            let text = text.to_lowercase();
            [&o.id, &o.name]
                .iter()
                .any(|s| s.to_lowercase().contains(&text))
        };
        let has_key = |(id, key): &(String, Option<f32>)| {
            let mut all = entry.keys.iter().chain(&entry.blend_keys);
            all.any(|(p, keys)| p == id && key.is_none_or(|k| keys.contains(&k)))
        };
        let shown = o.visible && parts.iter().all(|(_, v)| *v);
        if f.kind.is_none_or(|k| k == kind)
            && f.text.as_ref().is_none_or(has_text)
            && f.part
                .as_ref()
                .is_none_or(|p| parts.iter().any(|(id, _)| id == p))
            && f.deformer
                .as_ref()
                .is_none_or(|d| deformers.iter().any(|id| id == d))
            && f.parameter.as_ref().is_none_or(has_key)
            && f.visible.is_none_or(|v| v == shown)
        {
            out.push(entry);
        }
    }
}
