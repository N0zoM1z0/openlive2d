//! Modeling projects (`.cmo3`) and animation projects (`.can3`): what they
//! contain, and what can be made of them.
//!
//! [`Project`] keeps the archive and the document as they are. [`Model`] is a
//! typed copy of the parts that matter for the finished model, and
//! [`export::moc3`] turns it into the file that players load. [`Animation`]
//! and [`motion::motion3`] do the same for scenes.

pub mod affine;
pub mod animation;
pub mod controllers;
pub mod curves;
pub mod export;
pub mod forms;
pub mod model;
pub mod motion;
pub mod path;
pub mod place;
pub mod query;
pub mod reach;
mod read;
pub mod report;
pub mod settings;
pub mod texture;

use std::fmt;

use l2d_caff::Archive;
use l2d_xml::Document;

pub use animation::Animation;
pub use model::Model;
pub use read::Guid;

#[derive(Debug)]
pub enum Error {
    Archive(l2d_caff::Error),
    Document(l2d_xml::Error),
    Text,
    Moc3(l2d_moc3::Error),
    /// The document holds something else than a model.
    NotAModel,
    NotAnAnimation,
    /// An object of a class this library does not know.
    Class(String),
    Missing {
        class: String,
        field: &'static str,
    },
    Value {
        class: String,
        field: &'static str,
        value: String,
    },
    /// The model cannot be exported.
    Export(String),
    /// The same, but the crate `l2d-edit` can prepare the project so that it can.
    Unprepared(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Archive(e) => write!(f, "{e}"),
            Error::Document(e) => write!(f, "main document: {e}"),
            Error::Text => f.write_str("the main document is not UTF-8"),
            Error::Moc3(e) => write!(f, "{e}"),
            Error::NotAModel => f.write_str("not a modeling project"),
            Error::NotAnAnimation => f.write_str("not an animation project"),
            Error::Class(name) => write!(f, "unknown kind of object: {name}"),
            Error::Missing { class, field } => write!(f, "{class} without {field}"),
            Error::Value {
                class,
                field,
                value,
            } => write!(f, "{class}: {field} has the value \"{value}\""),
            Error::Export(message) | Error::Unprepared(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for Error {}

impl From<l2d_caff::Error> for Error {
    fn from(e: l2d_caff::Error) -> Self {
        Error::Archive(e)
    }
}

impl From<l2d_xml::Error> for Error {
    fn from(e: l2d_xml::Error) -> Self {
        Error::Document(e)
    }
}

impl From<l2d_moc3::Error> for Error {
    fn from(e: l2d_moc3::Error) -> Self {
        Error::Moc3(e)
    }
}

pub struct Project {
    pub archive: Archive,
    pub document: Document,
}

impl Project {
    pub fn read(data: &[u8]) -> Result<Self, Error> {
        let archive = Archive::read(data)?;
        let main = archive.main_xml().ok_or(Error::NotAModel)?;
        let text = std::str::from_utf8(&main.data).map_err(|_| Error::Text)?;
        let document = Document::parse(text)?;
        Ok(Project { archive, document })
    }

    /// The file again. Only the document can differ from what was read.
    pub fn write(&self) -> Vec<u8> {
        let mut archive = self.archive.clone();
        let mut entries = archive.entries.iter_mut();
        if let Some(main) = entries.find(|e| e.tag == l2d_caff::TAG_MAIN_XML) {
            main.data = self.document.write().into_bytes();
        }
        archive.write()
    }

    pub fn model(&self) -> Result<Model, Error> {
        Model::read(&self.document)
    }

    pub fn animation(&self) -> Result<Animation, Error> {
        Animation::read(&self.document)
    }
}
