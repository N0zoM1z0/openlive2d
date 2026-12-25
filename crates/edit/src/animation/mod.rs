//! Changes to animation projects (`.can3`).
//!
//! [`Animator`] holds the object graph of a project, like [`Editor`] does for
//! models. Rules: `docs/reverse-engineering/19-animation-editing.md`.

mod controllers;
mod create;
mod curves;
mod forms;
mod gaze;
mod generate;
mod nested;
pub mod ops;
pub mod sequence;
mod tracks;

use std::path::{Path, PathBuf};

use l2d_caff::Archive;
use l2d_project::animation::{Animation, Curve, short_id};
use l2d_project::place;
use l2d_xml::Node;

pub use controllers::{ControllerChange, Reach};
pub use create::{SceneChange, Target};
pub use curves::{Change, KeyFrame, Paste};
pub use forms::{Chosen, FrameForm};
pub use gaze::Look;
pub use generate::{Blinks, PhysicsBake, Shapes, Swinging};
pub use nested::{Film, Shown};
pub use tracks::TrackChange;

use crate::{Editor, Error, fail};

pub struct Animator {
    /// The graph; its main object is the animation here.
    e: Editor,
    /// Where the project lies.
    path: Option<PathBuf>,
}

impl Animator {
    /// Open a project. With the path of the file, models and sounds are also
    /// found when everything was moved together.
    pub fn open(data: &[u8], path: Option<&Path>) -> Result<Self, Error> {
        let e = Editor::open_kind(data, "CAnimation", "animation", CLASSES, false)?;
        let mut a = Animator { e, path: None };
        if let Some(path) = path {
            a.settle_files(path)?;
        }
        Ok(a)
    }

    fn of(archive: &Archive) -> Result<Self, Error> {
        let e = Editor::open_kind(&archive.write(), "CAnimation", "animation", CLASSES, true)?;
        Ok(Animator { e, path: None })
    }

    /// Follow all files from where the project was to where it is.
    fn settle_files(&mut self, path: &Path) -> Result<(), Error> {
        let path = std::path::absolute(path).map_err(|e| Error(e.to_string()))?;
        let e = &mut self.e;
        let old = e.text(e.model, "file").unwrap_or_default().to_owned();
        for file in self.files() {
            let e = &mut self.e;
            let stored = e.text(file, "srcFile").unwrap_or_default();
            if let Some(found) = place::find(&old, stored, &path) {
                let node = e.o.value("file", found.to_string_lossy());
                e.o.set_field(file, "srcFile", node);
            }
        }
        let e = &mut self.e;
        let node = e.o.value("file", path.to_string_lossy());
        e.o.set_field(e.model, "file", node);
        self.path = Some(path);
        Ok(())
    }

    /// The project as a file that will lie at a path.
    pub fn write(&mut self, path: Option<&Path>) -> Result<Vec<u8>, Error> {
        if let Some(path) = path {
            let path = std::path::absolute(path).map_err(|e| Error(e.to_string()))?;
            let e = &mut self.e;
            let node = e.o.value("file", path.to_string_lossy());
            e.o.set_field(e.model, "file", node);
        }
        Ok(self.e.write())
    }

    /// What is in the project now.
    pub fn view(&self) -> Result<Animation, Error> {
        Animation::read(&self.e.document()).map_err(|e| Error(e.to_string()))
    }

    // --- Finding things --------------------------------------------------------

    fn scenes(&self) -> Vec<Node> {
        self.e.items(self.e.model, "_scenes")
    }

    fn scene_name(&self, scene: Node) -> &str {
        self.e.text(scene, "sceneName").unwrap_or_default()
    }

    /// A scene by its name, or by its number as `#1`. Without either there
    /// has to be only one.
    fn scene(&self, wanted: Option<&str>) -> Result<Node, Error> {
        let all = self.scenes();
        let names = || {
            let names = all.iter().enumerate();
            let names = names.map(|(i, s)| format!("#{} {}", i + 1, self.scene_name(*s)));
            names.collect::<Vec<_>>().join(", ")
        };
        let Some(wanted) = wanted else {
            return match all[..] {
                [one] => Ok(one),
                _ => fail(format!("say which scene; there are {}", names())),
            };
        };
        if let Some(n) = wanted.strip_prefix('#').and_then(|n| n.parse().ok())
            && let Some(s) = usize::checked_sub(n, 1).and_then(|n| all.get(n))
        {
            return Ok(*s);
        }
        let mut found = all.iter().filter(|s| self.scene_name(**s) == wanted);
        match (found.next(), found.next()) {
            (Some(s), None) => Ok(*s),
            (None, _) => fail(format!("no scene {wanted:?}; there are {}", names())),
            _ => fail(format!(
                "more than one scene {wanted:?}; take the number: {}",
                names()
            )),
        }
    }

    /// Tracks of a scene without the root.
    fn tracks(&self, scene: Node) -> Vec<Node> {
        let set = self.e.get(scene, "trackSourceSet");
        let mut all = set.map(|s| self.e.items(s, "_sources")).unwrap_or_default();
        let root = self.e.get(scene, "rootTrack");
        all.retain(|t| Some(*t) != root);
        all
    }

    /// A track by its name; without one the only model of the scene.
    fn track(&self, scene: Node, wanted: Option<&str>) -> Result<Node, Error> {
        let all = self.tracks(scene);
        let name = |t: &Node| self.e.text(*t, "name").unwrap_or_default();
        let names = || all.iter().map(name).collect::<Vec<_>>().join(", ");
        let mut found: Vec<Node> = match wanted {
            Some(w) => all.iter().filter(|t| name(t) == w).copied().collect(),
            None => all.iter().filter(|t| self.is_model(**t)).copied().collect(),
        };
        match (found.pop(), found.is_empty()) {
            (Some(t), true) => Ok(t),
            (None, _) => fail(format!(
                "the scene has no {}; its tracks are: {}",
                wanted.map_or("model".to_owned(), |w| format!("track {w:?}")),
                names()
            )),
            _ => fail(format!("say which track; there are {}", names())),
        }
    }

    fn is_model(&self, track: Node) -> bool {
        &*self.e.o[track].tag == "CMvTrack_Live2DModel_Source"
    }

    /// All attributes of a track, but not the frames of forms, which have to
    /// stay with these.
    fn attributes(&self, track: Node) -> Vec<Node> {
        let e = &self.e;
        let manager = e.get(track, "effectManager");
        let effects = manager.map(|m| e.items(m, "effectList"));
        let effects = effects.unwrap_or_default().into_iter();
        let effects = effects.filter(|x| &*e.o[*x].tag != "CMvEffect_FormEdit");
        effects.flat_map(|x| e.items(x, "attrList")).collect()
    }

    /// The name of an attribute: the id of its parameter or part, or its own.
    fn curve_name(&self, attribute: Node) -> &str {
        short_id(self.e.id(attribute))
    }

    fn attribute(&self, track: Node, name: &str) -> Result<Node, Error> {
        let all = self.attributes(track);
        let mut found = all.iter().filter(|a| self.curve_name(**a) == name);
        found.next().copied().ok_or_else(|| {
            let track = self.e.text(track, "name").unwrap_or_default();
            Error(format!("the track {track} has no curve {name}"))
        })
    }

    /// Some curves of a track by name, or all of them.
    fn chosen(&self, track: Node, names: Option<&[String]>) -> Result<Vec<Node>, Error> {
        match names {
            None => Ok(self.attributes(track)),
            Some(names) => names.iter().map(|n| self.attribute(track, n)).collect(),
        }
    }

    // --- Small things ------------------------------------------------------------

    fn set_f64(&mut self, n: Node, name: &str, v: f64) {
        self.e.set_text(n, name, "d", l2d_xml::java_f64(v));
    }

    /// Texts at frames.
    fn texts(&self, n: Node, field: &str) -> Result<Vec<(i32, String)>, Error> {
        let e = &self.e;
        let entries = e.items(n, field).into_iter();
        let one = |x| {
            let text = e.text(x, "value").unwrap_or_default().to_owned();
            Ok((e.number(x, "key")?, text))
        };
        entries.map(one).collect()
    }

    fn set_texts(
        &mut self,
        n: Node,
        field: &str,
        mut all: Vec<(i32, String)>,
    ) -> Result<(), Error> {
        all.sort();
        let list = all.iter().map(|(frame, text)| {
            let text = crate::templates::escape(text);
            format!(r#"<entry><i xs.n="key">{frame}</i><s xs.n="value">{text}</s></entry>"#)
        });
        let list: String = list.collect();
        let kind = if all.is_empty() {
            r#" keyType="string""#
        } else {
            ""
        };
        let text = format!(r#"<hash_map count="{}"{kind}>{list}</hash_map>"#, all.len());
        let map = self.e.build(&text, &[])?;
        self.e.o.set_field(n, field, map);
        Ok(())
    }

    /// Set or take away a text at a frame.
    fn set_text_at(&mut self, n: Node, field: &str, frame: i32, text: &str) -> Result<(), Error> {
        let mut all = self.texts(n, field)?;
        all.retain(|(f, _)| *f != frame);
        if !text.is_empty() {
            all.push((frame, text.to_owned()));
        }
        self.set_texts(n, field, all)
    }
}

const CLASSES: &str = include_str!("classes.txt");

/// The name that the project stores for a kind of curve.
fn curve_name(c: Curve) -> &'static str {
    match c {
        Curve::Linear => "LINEAR",
        Curve::Step => "STEP",
        Curve::InverseStep => "INVERSE_STEP",
        Curve::Bezier => "BEZIER",
        Curve::Smooth => "SMOOTH",
    }
}

fn curve_of(name: &str) -> Option<Curve> {
    let all = [
        Curve::Linear,
        Curve::Step,
        Curve::InverseStep,
        Curve::Bezier,
        Curve::Smooth,
    ];
    let mut all = all.into_iter();
    all.find(|c| curve_name(*c).eq_ignore_ascii_case(name))
}
