//! A document as the graph it describes: one node per object, and no
//! difference between objects used once and more often.
//!
//! Writing follows the reference's serializer, which decides what is shared
//! and numbers it while it walks through the graph. So a document that was
//! not edited is written back byte for byte, and an edited one looks the way
//! the reference would have written it.

use std::collections::{HashMap, HashSet};
use std::ops::{Index, IndexMut};
use std::rc::Rc;

use crate::{Document, Element, Error, ID, INDEX, Instruction, NAME, REF};

/// A node of an [`Objects`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Node(u32);

/// An object, a value, or the part of an object that belongs to a superclass.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Object {
    pub tag: Rc<str>,
    /// Without those of the format itself (`xs.…`).
    pub attrs: Vec<(Rc<str>, String)>,
    pub text: String,
    /// Fields with their names, or items without.
    pub children: Vec<(Option<Rc<str>>, Node)>,
    /// Where the number of a shared object stands among the attributes.
    id_at: Option<usize>,
}

impl Object {
    pub fn new(tag: &str) -> Self {
        Object {
            tag: tag.into(),
            ..Object::default()
        }
    }

    pub fn attr(&self, name: &str) -> Option<&str> {
        let mut all = self.attrs.iter();
        all.find(|(k, _)| &**k == name).map(|(_, v)| v.as_str())
    }

    pub fn set_attr(&mut self, name: &str, value: impl Into<String>) {
        let value = value.into();
        match self.attrs.iter_mut().find(|(k, _)| &**k == name) {
            Some((_, v)) => *v = value,
            None => self.attrs.push((name.into(), value)),
        }
    }

    /// For a copy: the number belongs to the original.
    pub fn without_number(mut self) -> Self {
        self.id_at = None;
        self
    }

    /// The constant of an enum: these are values, not objects.
    fn is_constant(&self) -> bool {
        self.children.is_empty()
            && self.text.is_empty()
            && matches!(self.attrs.as_slice(), [(k, _)] if &**k == "v")
    }

    /// Whether two fields can lead to it. Values are written every time.
    fn has_identity(&self) -> bool {
        !matches!(
            &*self.tag,
            "i" | "f"
                | "d"
                | "l"
                | "b"
                | "s"
                | "short"
                | "byte"
                | "char"
                | "null"
                | "file"
                | "entry"
        ) && !self.is_constant()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Objects {
    /// Full class names by their simple names, which are the tags.
    imports: HashMap<String, String>,
    /// Versions of the classes that have one.
    versions: Vec<(String, i32)>,
    nodes: Vec<Object>,
    main: Node,
    /// The document without its contents.
    frame: Document,
}

impl Index<Node> for Objects {
    type Output = Object;
    fn index(&self, n: Node) -> &Object {
        &self.nodes[n.0 as usize]
    }
}

impl IndexMut<Node> for Objects {
    fn index_mut(&mut self, n: Node) -> &mut Object {
        &mut self.nodes[n.0 as usize]
    }
}

impl Objects {
    pub fn read(mut doc: Document) -> Result<Self, Error> {
        let fail = |message| Error { offset: 0, message };
        let take = |doc: &mut Document, tag: &str| {
            let part = doc.root.children.iter_mut().find(|c| &*c.tag == tag);
            part.map(|p| std::mem::take(&mut p.children))
        };
        let shared = take(&mut doc, "shared").unwrap_or_default();
        let mut main = take(&mut doc, "main").unwrap_or_default();
        if main.len() != 1 {
            return Err(fail("the document stores no object"));
        }

        let mut imports = HashMap::new();
        let mut versions = Vec::new();
        doc.prolog.retain(|i| {
            match &*i.target {
                "import" => {
                    imports.insert(simple(&i.data).to_owned(), i.data.clone());
                }
                "version" => {
                    let Some((class, n)) = i.data.split_once(':') else {
                        return true;
                    };
                    let Ok(n) = n.parse() else { return true };
                    versions.push((class.to_owned(), n));
                }
                _ => return true,
            }
            false
        });
        let mut out = Objects {
            imports,
            versions,
            nodes: Vec::new(),
            main: Node(0),
            frame: doc,
        };
        // References can lead forward, so the shared objects come first.
        let mut ids = HashMap::new();
        for e in &shared {
            let id = e.attr(ID).ok_or(fail("a shared object without a number"))?;
            ids.insert(id.to_owned(), out.add(Object::default()));
        }
        for e in shared {
            let at = ids[e.attr(ID).unwrap_or_default()];
            let object = out.object(e, &ids)?;
            out[at] = object;
        }
        out.main = out.node(main.remove(0), &ids)?;
        Ok(out)
    }

    /// New objects from a piece of a document. `xs.ref` leads to the given
    /// objects by their names.
    pub fn build(&mut self, text: &str, names: &[(&str, Node)]) -> Result<Node, Error> {
        let doc = Document::parse(text)?;
        let names = names.iter().map(|(k, n)| ((*k).to_owned(), *n)).collect();
        self.node(doc.root, &names)
    }

    fn node(&mut self, e: Element, ids: &HashMap<String, Node>) -> Result<Node, Error> {
        if let Some(id) = e.attr(REF) {
            return ids.get(id).copied().ok_or(Error {
                offset: 0,
                message: "a reference leads nowhere",
            });
        }
        let object = self.object(e, ids)?;
        Ok(self.add(object))
    }

    fn object(&mut self, e: Element, ids: &HashMap<String, Node>) -> Result<Object, Error> {
        let mut children = Vec::with_capacity(e.children.len());
        for c in e.children {
            let name = c.attr(NAME).map(Rc::from);
            children.push((name, self.node(c, ids)?));
        }
        let mut id_at = None;
        let mut attrs = Vec::with_capacity(e.attrs.len());
        for (k, v) in e.attrs {
            match &*k {
                ID => id_at = Some(attrs.len()),
                NAME | INDEX => {}
                _ => attrs.push((k, v)),
            }
        }
        Ok(Object {
            tag: e.tag,
            attrs,
            text: e.text,
            children,
            id_at,
        })
    }

    pub fn main(&self) -> Node {
        self.main
    }

    /// Make a class known that new objects have. The document only mentions
    /// classes that it uses.
    pub fn declare(&mut self, full_name: &str, version: Option<i32>) {
        let class = simple(full_name).to_owned();
        if let Some(version) = version
            && !self.versions.iter().any(|(c, _)| *c == class)
        {
            self.versions.push((class.clone(), version));
        }
        self.imports
            .entry(class)
            .or_insert_with(|| full_name.to_owned());
    }

    /// The version of a class in this document.
    pub fn version(&self, class: &str) -> Option<i32> {
        let mut all = self.versions.iter();
        all.find(|(c, _)| c == class).map(|(_, v)| *v)
    }

    fn prolog(&self) -> Vec<Instruction> {
        let used = self.classes();
        let mut versions: Vec<&(String, i32)> = self
            .versions
            .iter()
            .filter(|(c, _)| {
                // Two names have an ending, one has the package in front.
                let class = c.strip_suffix("_version").unwrap_or(c);
                c == FORMAT || used.contains(simple(class))
            })
            .collect();
        // The order of a Java hash map, which grows when it is three quarters
        // full.
        let mut slots = 16;
        while versions.len() * 4 > slots * 3 {
            slots *= 2;
        }
        versions.sort_by_key(|(c, _)| {
            let hash = c
                .encode_utf16()
                .fold(0u32, |h, c| h.wrapping_mul(31).wrapping_add(u32::from(c)));
            (hash ^ (hash >> 16)) as usize & (slots - 1)
        });
        let mut imports: Vec<&String> = self
            .imports
            .iter()
            .filter(|(c, _)| used.contains(&***c))
            .map(|(_, full)| full)
            .collect();
        imports.sort();

        let mut prolog = self.frame.prolog.clone();
        let versions = versions.into_iter().map(|(c, v)| Instruction {
            target: "version".into(),
            data: format!("{c}:{v}"),
        });
        prolog.extend(versions);
        prolog.extend(imports.into_iter().map(|full| Instruction {
            target: "import".into(),
            data: full.clone(),
        }));
        prolog
    }

    /// A new object, which belongs to the document once a field leads to it.
    pub fn add(&mut self, object: Object) -> Node {
        self.nodes.push(object);
        Node(self.nodes.len() as u32 - 1)
    }

    pub fn value(&mut self, tag: &str, text: impl Into<String>) -> Node {
        self.add(Object {
            text: text.into(),
            ..Object::new(tag)
        })
    }

    pub fn null(&mut self) -> Node {
        self.add(Object::new("null"))
    }

    pub fn constant(&mut self, class: &str, name: &str) -> Node {
        let mut o = Object::new(class);
        o.set_attr("v", name);
        self.add(o)
    }

    /// Every node that belongs to the document, in the order of writing.
    pub fn reachable(&self) -> Vec<Node> {
        let mut seen = vec![false; self.nodes.len()];
        let mut out = Vec::new();
        let mut stack = vec![self.main];
        while let Some(n) = stack.pop() {
            if std::mem::replace(&mut seen[n.0 as usize], true) {
                continue;
            }
            out.push(n);
            stack.extend(self[n].children.iter().rev().map(|(_, c)| *c));
        }
        out
    }

    /// The field of an object, also of a superclass. A null field is a node
    /// with the tag `null`.
    pub fn field(&self, n: Node, name: &str) -> Option<Node> {
        let mut at = n;
        loop {
            let named = |want: &str| {
                let mut all = self[at].children.iter();
                all.find(|(k, _)| k.as_deref() == Some(want))
                    .map(|(_, c)| *c)
            };
            if let Some(c) = named(name) {
                return Some(c);
            }
            at = named("super")?;
        }
    }

    /// Let a field lead to another node. A field that is not there yet is
    /// added to the object itself.
    pub fn set_field(&mut self, n: Node, name: &str, value: Node) {
        let mut at = Some(n);
        while let Some(o) = at {
            let mut parent = None;
            for (k, c) in &mut self[o].children {
                match k.as_deref() {
                    Some(k) if k == name => {
                        *c = value;
                        return;
                    }
                    Some("super") => parent = Some(*c),
                    _ => {}
                }
            }
            at = parent;
        }
        self[n].children.push((Some(name.into()), value));
    }

    /// The items of a list, an array or a set.
    pub fn items(&self, list: Node) -> impl Iterator<Item = Node> {
        self[list].children.iter().map(|(_, c)| *c)
    }

    /// Replace the items of a list and its count.
    pub fn set_items(&mut self, list: Node, items: Vec<Node>) {
        let o = &mut self[list];
        o.set_attr("count", items.len().to_string());
        o.children = items.into_iter().map(|c| (None, c)).collect();
    }

    /// The document as the reference writes it.
    pub fn document(&self) -> Document {
        // Which objects are met again, in the order in which that happens, and
        // where each object stands in the order of the first meeting.
        const NEW: u32 = u32::MAX;
        let mut index = vec![NEW; self.nodes.len()];
        let mut number = vec![NEW; self.nodes.len()];
        let mut shared = Vec::new();
        let mut met = 0;
        // Superclass parts belong to their object and are never shared.
        let mut stack = vec![(self.main, false)];
        while let Some((n, part)) = stack.pop() {
            let i = n.0 as usize;
            if !part && self[n].has_identity() {
                if index[i] != NEW {
                    if number[i] == NEW {
                        number[i] = shared.len() as u32;
                        shared.push(n);
                    }
                    continue;
                }
                index[i] = met;
                met += 1;
            }
            let children = self[n].children.iter().rev();
            stack.extend(children.map(|(k, c)| (*c, k.as_deref() == Some("super"))));
        }

        let mut doc = self.frame.clone();
        doc.prolog = self.prolog();
        let main = vec![self.element(self.main, None, &number)];
        let shared = shared.iter().map(|&n| {
            let mut e = self.contents(n, &number);
            let id = (ID.into(), format!("#{}", number[n.0 as usize]));
            let at = self[n].id_at.unwrap_or(e.attrs.len());
            e.attrs.insert(at.min(e.attrs.len()), id);
            e.set_attr(INDEX, index[n.0 as usize].to_string());
            e
        });
        let shared: Vec<Element> = shared.collect();
        for (tag, list) in [("shared", shared), ("main", main)] {
            match doc.root.children.iter_mut().find(|c| &*c.tag == tag) {
                Some(part) => part.children = list,
                None => doc.root.children.push(Element {
                    children: list,
                    ..Element::new(tag)
                }),
            }
        }
        doc
    }

    fn element(&self, n: Node, name: Option<&Rc<str>>, number: &[u32]) -> Element {
        let mut e = match number[n.0 as usize] {
            u32::MAX => self.contents(n, number),
            id => Element {
                tag: self[n].tag.clone(),
                attrs: vec![(REF.into(), format!("#{id}"))],
                ..Element::default()
            },
        };
        if let Some(name) = name {
            e.attrs.insert(0, (NAME.into(), name.to_string()));
        }
        e
    }

    fn contents(&self, n: Node, number: &[u32]) -> Element {
        let o = &self[n];
        let children = o.children.iter();
        Element {
            tag: o.tag.clone(),
            attrs: o.attrs.clone(),
            text: o.text.clone(),
            children: children
                .map(|(name, c)| self.element(*c, name.as_ref(), number))
                .collect(),
        }
    }

    /// Simple names of all classes in the document.
    pub fn classes(&self) -> HashSet<&str> {
        let mut out = HashSet::new();
        for n in self.reachable() {
            out.insert(&*self[n].tag);
            if &*self[n].tag == "array" {
                out.extend(self[n].attr("type"));
            }
        }
        out
    }
}

/// Not a class, but the version of the format itself.
const FORMAT: &str = "SerializeFormatVersion";

fn simple(full: &str) -> &str {
    full.rsplit(['.', '$']).next().unwrap_or(full)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DOC: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<root>\n<shared>\n\
        <Bar name=\"b\" xs.id=\"#0\" xs.idx=\"2\">\n<Foo xs.n=\"owner\" xs.ref=\"#1\" />\n</Bar>\n</shared>\n\
        <main>\n<Foo xs.ref=\"#1\" />\n</main>\n</root>\n\n";

    fn read(s: &str) -> Objects {
        Objects::read(Document::parse(s).unwrap()).unwrap()
    }

    #[test]
    fn sharing_follows_the_uses() {
        let s = "<root>\n<shared />\n<main>\n<Foo>\n<Base xs.n=\"super\">\n<s xs.n=\"name\">f</s>\n\
            </Base>\n<list xs.n=\"all\" count=\"1\">\n<Bar name=\"b\" />\n</list>\n</Foo>\n</main>\n</root>\n";
        let mut o = read(s);
        assert_eq!(o.document().write(), s);

        // Two more uses: of the only item, and of the main object itself.
        let main = o.main();
        let list = o.field(main, "all").unwrap();
        let bar = o.items(list).next().unwrap();
        o.set_field(main, "last", bar);
        o[bar].children.push((Some("owner".into()), main));
        let expected = "<root>\n<shared>\n\
            <Foo xs.id=\"#0\" xs.idx=\"0\">\n<Base xs.n=\"super\">\n<s xs.n=\"name\">f</s>\n</Base>\n\
            <list xs.n=\"all\" count=\"1\">\n<Bar xs.ref=\"#1\" />\n</list>\n<Bar xs.n=\"last\" xs.ref=\"#1\" />\n</Foo>\n\
            <Bar name=\"b\" xs.id=\"#1\" xs.idx=\"2\">\n<Foo xs.n=\"owner\" xs.ref=\"#0\" />\n</Bar>\n\
            </shared>\n<main>\n<Foo xs.ref=\"#0\" />\n</main>\n</root>\n";
        assert_eq!(o.document().write(), expected);
        assert_eq!(read(expected).document().write(), expected);

        // And back.
        o[bar].children.clear();
        o[main].children.pop();
        assert_eq!(o.document().write(), s);
    }

    #[test]
    fn fields_of_superclasses_are_found_and_set() {
        let mut o = read(
            "<root>\n<main>\n<A>\n<B xs.n=\"super\">\n<i xs.n=\"n\">5</i>\n</B>\n</A>\n</main>\n</root>\n",
        );
        let seven = o.value("i", "7");
        o.set_field(o.main(), "n", seven);
        assert_eq!(o.field(o.main(), "n"), Some(seven));
        assert_eq!(o[o.main()].children.len(), 1);
    }

    #[test]
    fn the_prolog_names_the_classes_in_use() {
        let head = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<?version Foo:3?>\n";
        let import = "<?import a.b.Foo?>\n";
        let body = "<root>\n<shared />\n<main>\n<Foo />\n</main>\n</root>\n";
        let mut o = read(&format!("{head}{import}{body}"));
        assert_eq!(o.document().write(), format!("{head}{import}{body}"));
        o.declare("a.Outer$Bar", Some(1));
        assert_eq!(o.document().write(), format!("{head}{import}{body}"));
        let bar = o.add(Object::new("Bar"));
        o.set_field(o.main(), "bar", bar);
        let doc = o.document();
        assert_eq!(doc.version("Bar"), Some(1));
        let last = &doc.prolog[doc.prolog.len() - 2..];
        assert_eq!(last[0].data, "a.Outer$Bar");
        assert_eq!(last[1].data, "a.b.Foo");
    }

    #[test]
    fn a_missing_shared_object_is_an_error() {
        let doc = Document::parse(DOC).unwrap();
        assert!(Objects::read(doc).is_err());
    }
}
