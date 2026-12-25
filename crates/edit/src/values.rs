//! Fields of objects as numbers and texts.

use std::str::FromStr;

use l2d_xml::{Node, java_f32};

use crate::{Editor, Error};

/// Where a field is stored: simple values can be attributes.
enum Slot {
    Attr(Node),
    Child(Node),
}

impl Editor {
    fn slot(&self, n: Node, name: &str) -> Option<Slot> {
        let mut at = n;
        loop {
            if self.o[at].attr(name).is_some() {
                return Some(Slot::Attr(at));
            }
            let mut parent = None;
            for (k, c) in &self.o[at].children {
                match k.as_deref() {
                    Some(k) if k == name => return Some(Slot::Child(*c)),
                    Some("super") => parent = Some(*c),
                    _ => {}
                }
            }
            at = parent?;
        }
    }

    /// The object in a field; nothing when it is null.
    pub(crate) fn get(&self, n: Node, name: &str) -> Option<Node> {
        let child = self.o.field(n, name)?;
        (&*self.o[child].tag != "null").then_some(child)
    }

    pub(crate) fn need(&self, n: Node, name: &str) -> Result<Node, Error> {
        self.get(n, name)
            .ok_or_else(|| Error(format!("{} without {name}", self.o[n].tag)))
    }

    pub(crate) fn items(&self, n: Node, name: &str) -> Vec<Node> {
        let list = self.get(n, name);
        list.map(|l| self.o.items(l).collect()).unwrap_or_default()
    }

    pub(crate) fn text(&self, n: Node, name: &str) -> Option<&str> {
        Some(match self.slot(n, name)? {
            Slot::Attr(at) => self.o[at].attr(name)?,
            Slot::Child(c) => &self.o[c].text,
        })
    }

    pub(crate) fn number<T: FromStr>(&self, n: Node, name: &str) -> Result<T, Error> {
        let text = self.text(n, name);
        text.and_then(|t| t.trim().parse().ok())
            .ok_or_else(|| Error(format!("{} without {name}", self.o[n].tag)))
    }

    pub(crate) fn flag(&self, n: Node, name: &str) -> bool {
        self.text(n, name).is_some_and(|t| t.trim() == "true")
    }

    /// The constant of an enum field.
    pub(crate) fn constant(&self, n: Node, name: &str) -> &str {
        let c = self.get(n, name).and_then(|c| self.o[c].attr("v"));
        c.unwrap_or_default()
    }

    pub(crate) fn has(&self, n: Node, name: &str) -> bool {
        self.slot(n, name).is_some()
    }

    /// Replace a simple value. A new field becomes a child with the tag.
    pub(crate) fn set_text(&mut self, n: Node, name: &str, tag: &str, value: impl Into<String>) {
        let value = value.into();
        match self.slot(n, name) {
            // Longer texts cannot be attributes.
            Some(Slot::Attr(at)) if value.len() < 66 => self.o[at].set_attr(name, value),
            Some(Slot::Attr(at)) => {
                self.o[at].attrs.retain(|(k, _)| &**k != name);
                let v = self.o.value(tag, value);
                self.o[at].children.push((Some(name.into()), v));
            }
            // Null and values are never shared, but arrays can be.
            _ => {
                let v = self.o.value(tag, value);
                self.o.set_field(n, name, v);
            }
        }
    }

    pub(crate) fn set_f32(&mut self, n: Node, name: &str, v: f32) {
        self.set_text(n, name, "f", java_f32(v));
    }

    pub(crate) fn set_i32(&mut self, n: Node, name: &str, v: i32) {
        self.set_text(n, name, "i", v.to_string());
    }

    pub(crate) fn set_flag(&mut self, n: Node, name: &str, v: bool) {
        self.set_text(n, name, "b", v.to_string());
    }

    pub(crate) fn set_constant(&mut self, n: Node, name: &str, class: &str, v: &str) {
        let v = self.o.constant(class, v);
        self.o.set_field(n, name, v);
    }

    /// Numbers of an array; of the points of a line their places.
    pub(crate) fn floats(&self, n: Node) -> Vec<f32> {
        if self.is_line_points(n) {
            let points = self.o.items(n);
            let places = points.filter_map(|p| self.line_place(p));
            let of = |v: Node, axis: &str| self.number(v, axis).unwrap_or(0.0);
            return places.flat_map(|v| [of(v, "x"), of(v, "y")]).collect();
        }
        let words = self.o[n].text.split_ascii_whitespace();
        words.filter_map(|w| w.parse().ok()).collect()
    }

    fn is_line_points(&self, n: Node) -> bool {
        let first = self.o.items(n).next();
        first.is_some_and(|p| &*self.o[p].tag == "CArtPathPoint")
    }

    fn line_place(&self, point: Node) -> Option<Node> {
        self.get(self.get(point, "curvePointPosition")?, "point")
    }

    /// Give a form other places for its points.
    pub(crate) fn put_points(&mut self, form: Node, places: &[f32]) {
        let old = self.get(form, "positions");
        if let Some(list) = old.filter(|n| self.is_line_points(*n)) {
            let points: Vec<Node> = self.o.items(list).collect();
            for (p, at) in points.into_iter().zip(places.as_chunks::<2>().0) {
                if let Some(v) = self.line_place(p) {
                    self.set_f32(v, "x", at[0]);
                    self.set_f32(v, "y", at[1]);
                }
            }
            return;
        }
        let new = self.new_floats(places);
        self.o.set_field(form, "positions", new);
    }

    pub(crate) fn new_floats(&mut self, v: &[f32]) -> Node {
        let words: Vec<String> = v.iter().map(|v| java_f32(*v)).collect();
        let n = self.o.value("float-array", words.join(" "));
        self.o[n].set_attr("count", v.len().to_string());
        n
    }

    /// Replace the items of the list in a field.
    pub(crate) fn set_list(&mut self, n: Node, name: &str, items: Vec<Node>) -> Result<(), Error> {
        let list = self.need(n, name)?;
        self.o.set_items(list, items);
        Ok(())
    }

    pub(crate) fn append(&mut self, n: Node, name: &str, item: Node) -> Result<(), Error> {
        let mut items = self.items(n, name);
        items.push(item);
        self.set_list(n, name, items)
    }

    /// Remove all items of the list in a field that do not pass.
    pub(crate) fn retain(&mut self, n: Node, name: &str, keep: impl Fn(&Self, Node) -> bool) {
        let items = self.items(n, name);
        let left: Vec<Node> = items.iter().copied().filter(|i| keep(self, *i)).collect();
        if left.len() < items.len()
            && let Some(list) = self.get(n, name)
        {
            self.o.set_items(list, left);
        }
    }
}
