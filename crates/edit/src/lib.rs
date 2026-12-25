//! Changes to modeling projects.
//!
//! [`Editor`] holds the object graph of a project. Every operation changes
//! what the reference would change and leaves the rest alone, down to the
//! byte. Rules: `docs/reverse-engineering/11-editing.md`.

pub mod animation;
mod atlas;
mod atlas_places;
pub mod auto;
pub mod bring;
mod brushes;
mod canvas;
pub mod compile;
mod copies;
mod draw;
pub mod face;
pub mod features;
mod fit;
mod forms;
pub mod glue;
pub mod hit;
mod import;
mod keys;
mod lattice;
mod layout;
mod lines;
mod mesh_edit;
mod meshing;
mod mirror;
mod motion_sync;
mod objects;
pub mod old_model;
pub mod ops;
mod parameters;
mod paths;
pub mod physics;
mod pose;
mod reimport;
pub mod runtime;
pub mod shapes;
pub mod skin;
pub mod sway;
mod tables;
mod template;
mod templates;
mod torn;
pub mod turn;
mod values;
mod view;

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::hash::{BuildHasher, Hasher, RandomState};

use l2d_caff::{Archive, TAG_MAIN_XML};
use l2d_xml::{Document, Node, Object, Objects};

pub use atlas::Atlas;
pub use atlas_places::{Move as AtlasMove, Spot as AtlasSpot};
pub use brushes::{BrushChange, BrushInfo, BrushKind};
pub use canvas::{Resize, Style};
pub use fit::{Fit, Fitted};
pub use forms::{FormChange, Movement};
pub use import::{Import, import_psd};
pub use keys::Keys;
pub use l2d_mesh::Settings as MeshSettings;
pub use l2d_mesh::stroke::Curve as LineCurve;
pub use lines::{LineChange, LinePoint, PointChange};
pub use mesh_edit::{MeshEdit, MeshView, Strip};
pub use mirror::{CORNERS, Corner, Mirror, Reflection};
pub use objects::{ObjectChange, Removal};
pub use parameters::{Change, Place};
pub use paths::DeformPath;
pub use reimport::{Replaced, Role};
pub use tables::Imported;
pub use template::{Applied, OrderFrom, Pair, Template};
pub use view::Outline;

/// Why something was not done. Nothing has changed then.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error(pub String);

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

impl From<l2d_play::Error> for Error {
    fn from(e: l2d_play::Error) -> Self {
        Error(e.0)
    }
}

/// Make all known classes available. A class that the document already has
/// keeps the version it is stored in, unless the document is `new`.
fn declare_classes(o: &mut Objects, classes: &str, new: bool) {
    let mut used: HashSet<String> = o.classes().into_iter().map(str::to_owned).collect();
    if new {
        used.clear();
    }
    let lines = classes.lines();
    for line in lines.filter(|l| !l.starts_with('#')) {
        let (name, version) = line.split_once(' ').unwrap_or((line, ""));
        let class = name.rsplit(['.', '$']).next().unwrap_or(name);
        let version = version.parse().ok().filter(|_| !used.contains(class));
        o.declare(name, version);
    }
}

const CLASSES: &str = include_str!("classes.txt");

fn fail<T>(message: impl Into<String>) -> Result<T, Error> {
    Err(Error(message.into()))
}

/// Tables of the model that hold objects with keys, in the order in which the
/// reference goes through "all objects".
const TABLES: [&str; 5] = [
    "drawableSourceSet",
    "deformerSourceSet",
    "affecterSourceSet",
    "partSourceSet",
    "aliasSourceSet",
];

pub struct Editor {
    archive: Archive,
    o: Objects,
    /// The model, a `CModelSource`; in an [`animation::Animator`] the animation.
    model: Node,
    /// Ids of objects that are being made and in no table yet.
    pending: Vec<String>,
    /// What an animation adds to objects while their looks are computed: in
    /// the space of the deformer above, and on the canvas.
    extra: [HashMap<Node, l2d_eval::Change>; 2],
}

impl Editor {
    pub fn open(data: &[u8]) -> Result<Self, Error> {
        Self::open_kind(data, "CModelSource", "modeling", CLASSES, false)
    }

    /// Open a document with some kind of main object.
    fn open_kind(
        data: &[u8],
        main_class: &str,
        kind: &str,
        classes: &str,
        new: bool,
    ) -> Result<Self, Error> {
        let bad = |e: &dyn fmt::Display| Error(e.to_string());
        let archive = Archive::read(data).map_err(|e| bad(&e))?;
        let main = archive
            .main_xml()
            .ok_or_else(|| Error("no document inside".into()))?;
        let text = std::str::from_utf8(&main.data).map_err(|e| bad(&e))?;
        let doc = Document::parse(text).map_err(|e| bad(&e))?;
        let mut o = Objects::read(doc).map_err(|e| bad(&e))?;
        declare_classes(&mut o, classes, new);
        let model = o.main();
        if &*o[model].tag != main_class {
            return fail(format!("not a project for {kind}"));
        }
        Ok(Editor {
            archive,
            o,
            model,
            pending: Vec::new(),
            extra: Default::default(),
        })
    }

    /// The project as a file.
    pub fn write(&self) -> Vec<u8> {
        let mut archive = self.archive.clone();
        // Pictures that nothing leads to any more are not part of the project.
        let nodes = self.o.reachable().into_iter();
        let files = nodes.filter(|n| &*self.o[*n].tag == "file");
        let used: HashSet<&str> = files.filter_map(|n| self.o[n].attr("path")).collect();
        archive
            .entries
            .retain(|e| !e.tag.is_empty() || used.contains(e.name.as_str()));
        if let Some(main) = archive.entries.iter_mut().find(|e| e.tag == TAG_MAIN_XML) {
            main.data = self.document().write().into_bytes();
        }
        archive.write()
    }

    pub fn document(&self) -> Document {
        self.o.document()
    }

    // --- Finding things ------------------------------------------------------

    /// Items of a list below the model: a table and its list.
    fn table(&self, table: &str, list: &str) -> Vec<Node> {
        let list = self.get(self.model, table).and_then(|t| self.get(t, list));
        list.map(|l| self.o.items(l).collect()).unwrap_or_default()
    }

    /// Everything with keys.
    fn things(&self) -> Vec<Node> {
        let tables = TABLES.iter();
        tables.flat_map(|t| self.table(t, "_sources")).collect()
    }

    /// An object with keys, by its id.
    fn thing(&self, id: &str) -> Result<Node, Error> {
        let mut all = self.things().into_iter();
        all.find(|n| self.id(*n) == id)
            .ok_or_else(|| Error(format!("there is no object {id}")))
    }

    fn parameter(&self, id: &str) -> Result<Node, Error> {
        let all = self.table("parameterSourceSet", "_sources");
        let mut all = all.into_iter();
        all.find(|n| self.id(*n) == id)
            .ok_or_else(|| Error(format!("there is no parameter {id}")))
    }

    fn id(&self, n: Node) -> &str {
        let id = self.get(n, "id").and_then(|i| self.o[i].attr("idstr"));
        id.unwrap_or_default()
    }

    /// The identity of an object, stored in one of its fields.
    fn guid(&self, n: Node, field: &str) -> &str {
        let guid = self.get(n, field).and_then(|g| self.o[g].attr("uuid"));
        guid.unwrap_or_default()
    }

    // --- New things ------------------------------------------------------------

    fn new_guid(&mut self, class: &str) -> Node {
        let mut o = Object::new(class);
        o.set_attr("uuid", random_uuid());
        o.set_attr("note", "(no debug info)");
        self.o.add(o)
    }

    /// New objects from a piece of XML, in the layout of version 5.3. Fields
    /// that other objects of the class do not have here are left out, because
    /// the project can be older.
    fn build(&mut self, text: &str, names: &[(&str, Node)]) -> Result<Node, Error> {
        let n = self.o.build(text, names);
        n.map_err(|e| Error(format!("inside: {e}")))
    }

    fn conform(&mut self, new: Node, sibling: Node) {
        let known: Vec<String> = {
            let names = self.o[sibling].children.iter();
            names
                .filter_map(|(k, _)| k.as_deref().map(str::to_owned))
                .collect()
        };
        let attrs: Vec<String> = {
            let attrs = self.o[sibling].attrs.iter();
            attrs.map(|(k, _)| k.to_string()).collect()
        };
        let has = |k: &str| known.iter().chain(&attrs).any(|x| x == k);
        let mut children = std::mem::take(&mut self.o[new].children);
        children.retain(|(k, _)| k.as_deref().is_none_or(has));
        self.o[new].children = children;
        let parent = |e: &Self, n: Node| {
            let mut all = e.o[n].children.iter();
            all.find(|(k, _)| k.as_deref() == Some("super"))
                .map(|(_, c)| *c)
        };
        if let (Some(a), Some(b)) = (parent(self, new), parent(self, sibling)) {
            self.conform(a, b);
        }
    }

    /// Every id in use. Parameters, groups and objects share one set of names.
    fn used_ids(&self) -> HashSet<String> {
        let mut all = self.things();
        all.extend(self.table("parameterSourceSet", "_sources"));
        all.extend(self.table("parameterGroupSet", "_groups"));
        all.extend(self.brushes());
        all.iter().map(|n| self.id(*n).to_owned()).collect()
    }

    /// `wanted`, or with the next free number behind it.
    fn free_id(&self, wanted: &str) -> String {
        next_free(wanted, &self.used_ids())
    }

    fn check_new_id(&self, id: &str) -> Result<(), Error> {
        if !is_valid_id(id) {
            return fail(format!(
                "{id:?} cannot be an id: letters, digits and _ only, no digit first, at most 63"
            ));
        }
        if self.used_ids().contains(id) {
            return fail(format!("the id {id} is in use"));
        }
        Ok(())
    }

    /// A copy of an object with everything that belongs to it. Things that are
    /// only mentioned (guids, owners, shared constants) stay the same ones.
    fn copy(&mut self, n: Node) -> Node {
        let mentioned = |tag: &str| {
            tag.ends_with("Guid") || tag.ends_with("Source") || matches!(tag, "CoordType")
        };
        let mut object = self.o[n].clone();
        for (_, c) in &mut object.children {
            if !mentioned(&self.o[*c].tag) {
                *c = self.copy(*c);
            }
        }
        self.o.add(object.without_number())
    }
}

/// The rule of the reference: keep the digits at the end and count up.
fn next_free(wanted: &str, used: &HashSet<String>) -> String {
    if is_valid_id(wanted) && !used.contains(wanted) {
        return wanted.to_owned();
    }
    let stem = wanted.trim_end_matches(|c: char| c.is_ascii_digit());
    let digits = &wanted[stem.len()..];
    let width = digits.len();
    let mut n: u64 = digits.parse().unwrap_or(2);
    loop {
        let id = format!("{stem}{n:0width$}");
        if !used.contains(&id) {
            return if is_valid_id(&id) {
                id
            } else {
                next_free("id", used)
            };
        }
        n += 1;
    }
}

fn is_valid_id(id: &str) -> bool {
    (1..64).contains(&id.len())
        && !id.starts_with(|c: char| c.is_ascii_digit())
        && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// A version 4 identifier. The hasher of the standard library is seeded by the
/// system, which is random enough to tell objects apart.
pub fn random_id() -> String {
    random_uuid().replace('-', "")
}

fn random_uuid() -> String {
    let bits = |salt: u64| {
        let mut h = RandomState::new().build_hasher();
        h.write_u64(salt);
        h.finish()
    };
    let (a, b) = (bits(1), bits(2));
    format!(
        "{:08x}-{:04x}-4{:03x}-{:04x}-{:012x}",
        a >> 32,
        (a >> 16) & 0xffff,
        a & 0xfff,
        (b >> 48) & 0x3fff | 0x8000,
        b & 0xffff_ffff_ffff
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn free_ids_count_up() {
        let used: HashSet<String> = ["Warp", "Warp2", "A09", "B99"].map(str::to_owned).into();
        assert_eq!(next_free("Part", &used), "Part");
        assert_eq!(next_free("Warp", &used), "Warp3");
        assert_eq!(next_free("A09", &used), "A10");
        assert_eq!(next_free("B99", &used), "B100");
        assert_eq!(next_free("9x", &used), "id");
    }

    #[test]
    fn guids_have_the_usual_form() {
        let (a, b) = (random_uuid(), random_uuid());
        assert_ne!(a, b);
        assert_eq!(a.len(), 36);
        assert_eq!(&a[14..15], "4");
        assert!("89ab".contains(&a[19..20]));
    }
}
