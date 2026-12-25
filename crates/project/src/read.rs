//! Typed access to the objects of a document.

use std::rc::Rc;
use std::str::FromStr;

use l2d_xml::{Element, Graph};

use crate::Error;

/// Identity of an object inside a project.
pub type Guid = Rc<str>;

pub(crate) struct Reader<'a> {
    pub graph: Graph<'a>,
}

impl<'a> Reader<'a> {
    pub fn object(&self, e: &'a Element, name: &str) -> Option<&'a Element> {
        self.graph.field(e, name)
    }

    pub fn need(&self, e: &'a Element, name: &'static str) -> Result<&'a Element, Error> {
        self.object(e, name).ok_or_else(|| missing(e, name))
    }

    /// A simple value: an attribute or a child element, also of a superclass.
    pub fn text(&self, e: &'a Element, name: &str) -> Option<&'a str> {
        let mut at = e;
        loop {
            if let Some(v) = at.attr(name) {
                return Some(v);
            }
            if let Some(f) = at.field(name) {
                return self.graph.resolve(f).map(|f| f.text.as_str());
            }
            at = at.field("super")?;
        }
    }

    pub fn string(&self, e: &'a Element, name: &str) -> String {
        self.text(e, name).unwrap_or_default().to_owned()
    }

    /// `None` when the field is not there; files of older versions lack some.
    pub fn value<T: FromStr>(
        &self,
        e: &'a Element,
        name: &'static str,
    ) -> Result<Option<T>, Error> {
        match self.text(e, name) {
            None => Ok(None),
            Some(v) => v.trim().parse().map(Some).map_err(|_| Error::Value {
                class: e.tag.to_string(),
                field: name,
                value: v.chars().take(40).collect(),
            }),
        }
    }

    pub fn number<T: FromStr>(&self, e: &'a Element, name: &'static str) -> Result<T, Error> {
        self.value(e, name)?.ok_or_else(|| missing(e, name))
    }

    pub fn numbers<T: FromStr>(&self, e: &'a Element, name: &'static str) -> Result<Vec<T>, Error> {
        let bad = |v: &str| Error::Value {
            class: e.tag.to_string(),
            field: name,
            value: v.chars().take(40).collect(),
        };
        self.text(e, name)
            .ok_or_else(|| missing(e, name))?
            .split_ascii_whitespace()
            .map(|v| v.parse().map_err(|_| bad(v)))
            .collect()
    }

    pub fn flag(&self, e: &'a Element, name: &str) -> bool {
        self.text(e, name).is_some_and(|v| v.trim() == "true")
    }

    /// The constant of an enum field.
    pub fn constant(&self, e: &'a Element, name: &str) -> Option<&'a str> {
        self.object(e, name)?.attr("v")
    }

    pub fn id(&self, e: &'a Element, name: &str) -> Option<String> {
        self.object(e, name)?.attr("idstr").map(str::to_owned)
    }

    pub fn guid(&self, e: &'a Element, name: &str) -> Option<Guid> {
        self.object(e, name)?.attr("uuid").map(Guid::from)
    }

    /// The objects of a list. A list that is not there is empty.
    pub fn list(&self, e: &'a Element, name: &str) -> impl Iterator<Item = &'a Element> {
        self.object(e, name)
            .into_iter()
            .flat_map(|l| &l.children)
            .filter_map(|c| self.graph.resolve(c))
    }

    pub fn guids(&self, e: &'a Element, name: &str) -> Vec<Guid> {
        self.list(e, name)
            .filter_map(|g| g.attr("uuid").map(Guid::from))
            .collect()
    }
}

pub(crate) fn missing(e: &Element, field: &'static str) -> Error {
    Error::Missing {
        class: e.tag.to_string(),
        field,
    }
}
