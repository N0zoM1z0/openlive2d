//! The object graph documents inside CAFF archives (`main.xml`).
//!
//! A document is a tree of elements. Elements that are used more than once
//! live under `<shared>` with an `xs.id`; the places that use them carry
//! `xs.ref`. [`Document`] keeps the tree as it is, so reading and writing a
//! file changes nothing that was not edited. [`Objects`] is the graph behind
//! it, made for editing.
//!
//! Format notes: `docs/reverse-engineering/03-object-graph.md`.

mod number;
mod objects;

use std::borrow::Cow;
use std::collections::HashMap;
use std::fmt;
use std::rc::Rc;

pub use number::{java_f32, java_f64};
pub use objects::{Node, Object, Objects};

/// Name of an element in its parent object.
pub const NAME: &str = "xs.n";
pub const ID: &str = "xs.id";
pub const REF: &str = "xs.ref";
pub const INDEX: &str = "xs.idx";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    pub offset: usize,
    pub message: &'static str,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} at byte {}", self.message, self.offset)
    }
}

impl std::error::Error for Error {}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Element {
    pub tag: Rc<str>,
    pub attrs: Vec<(Rc<str>, String)>,
    pub text: String,
    pub children: Vec<Element>,
}

impl Element {
    pub fn new(tag: &str) -> Self {
        Element {
            tag: tag.into(),
            ..Element::default()
        }
    }

    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(k, _)| &**k == name)
            .map(|(_, v)| v.as_str())
    }

    pub fn set_attr(&mut self, name: &str, value: impl Into<String>) {
        let value = value.into();
        match self.attrs.iter_mut().find(|(k, _)| &**k == name) {
            Some((_, v)) => *v = value,
            None => self.attrs.push((name.into(), value)),
        }
    }

    /// The child stored under a field name.
    pub fn field(&self, name: &str) -> Option<&Element> {
        self.children.iter().find(|c| c.attr(NAME) == Some(name))
    }

    pub fn field_mut(&mut self, name: &str) -> Option<&mut Element> {
        self.children
            .iter_mut()
            .find(|c| c.attr(NAME) == Some(name))
    }

    /// Every element below this one, this one included, parents first.
    pub fn walk<'a>(&'a self, visit: &mut impl FnMut(&'a Element)) {
        visit(self);
        self.children.iter().for_each(|c| c.walk(visit));
    }
}

/// A processing instruction of the prolog: `<?target data?>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Instruction {
    pub target: String,
    pub data: String,
}

/// How the file separates elements. Archives use [`Layout::Lines`]; settings
/// files are indented with tabs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Layout {
    #[default]
    Lines,
    Tabs,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Document {
    pub prolog: Vec<Instruction>,
    pub root: Element,
    pub layout: Layout,
    /// Line ending of the file, and what follows the root element.
    newline: &'static str,
    tail: String,
}

struct Parser<'a> {
    src: &'a str,
    pos: usize,
    names: HashMap<&'a str, Rc<str>>,
}

impl<'a> Parser<'a> {
    fn fail<T>(&self, message: &'static str) -> Result<T, Error> {
        Err(Error {
            offset: self.pos,
            message,
        })
    }

    fn rest(&self) -> &'a str {
        &self.src[self.pos..]
    }

    fn eat(&mut self, s: &str) -> bool {
        let hit = self.rest().starts_with(s);
        if hit {
            self.pos += s.len();
        }
        hit
    }

    fn space(&mut self) {
        let r = self.rest();
        self.pos += r.len() - r.trim_start_matches([' ', '\t', '\r', '\n']).len();
    }

    fn until(&mut self, end: &str, message: &'static str) -> Result<&'a str, Error> {
        let Some(n) = self.rest().find(end) else {
            return self.fail(message);
        };
        let s = &self.rest()[..n];
        self.pos += n + end.len();
        Ok(s)
    }

    fn name(&mut self) -> Result<Rc<str>, Error> {
        let r = self.rest();
        let n = r
            .find([' ', '\t', '\r', '\n', '=', '/', '>', '<', '"'])
            .unwrap_or(r.len());
        if n == 0 {
            return self.fail("a name is missing");
        }
        self.pos += n;
        let s = &r[..n];
        Ok(self.names.entry(s).or_insert_with(|| s.into()).clone())
    }

    fn element(&mut self, depth: usize) -> Result<Element, Error> {
        if depth > 512 {
            return self.fail("elements are nested too deeply");
        }
        if !self.eat("<") {
            return self.fail("an element is missing");
        }
        let mut e = Element {
            tag: self.name()?,
            ..Element::default()
        };
        loop {
            self.space();
            if self.eat("/>") {
                return Ok(e);
            }
            if self.eat(">") {
                break;
            }
            let key = self.name()?;
            self.space();
            if !self.eat("=") {
                return self.fail("an attribute has no value");
            }
            self.space();
            let quote = if self.eat("\"") {
                "\""
            } else if self.eat("'") {
                "'"
            } else {
                return self.fail("an attribute value is not quoted");
            };
            let at = self.pos;
            let raw = self.until(quote, "an attribute value does not end")?;
            e.attrs.push((key, unescape(raw, at)?.into_owned()));
        }
        loop {
            let at = self.pos;
            let raw = self.until("<", "an element does not end")?;
            self.pos -= 1;
            if self.rest().starts_with("<!--") {
                self.until("-->", "a comment does not end")?;
                continue;
            }
            let text = unescape(raw, at)?;
            // Line breaks between elements are layout, not content.
            let closing = self.rest().starts_with("</");
            let blank = text.trim_matches([' ', '\t', '\r', '\n']).is_empty();
            if !blank || (closing && e.children.is_empty() && !raw.is_empty()) {
                e.text.push_str(&text);
            }
            if closing {
                self.pos += 2;
                if self.name()? != e.tag {
                    return self.fail("an end tag does not match");
                }
                self.space();
                if !self.eat(">") {
                    return self.fail("an end tag does not end");
                }
                return Ok(e);
            }
            e.children.push(self.element(depth + 1)?);
        }
    }
}

fn unescape(raw: &str, offset: usize) -> Result<Cow<'_, str>, Error> {
    if !raw.contains('&') {
        return Ok(Cow::Borrowed(raw));
    }
    let bad = Error {
        offset,
        message: "an unknown character reference",
    };
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(n) = rest.find('&') {
        out.push_str(&rest[..n]);
        let end = rest[n..].find(';').ok_or(bad.clone())? + n;
        let name = &rest[n + 1..end];
        out.push(match name {
            "lt" => '<',
            "gt" => '>',
            "amp" => '&',
            "quot" => '"',
            "apos" => '\'',
            _ => {
                let code = match name.strip_prefix("#x") {
                    Some(hex) => u32::from_str_radix(hex, 16).ok(),
                    None => name.strip_prefix('#').and_then(|d| d.parse().ok()),
                };
                code.and_then(char::from_u32).ok_or(bad.clone())?
            }
        });
        rest = &rest[end + 1..];
    }
    out.push_str(rest);
    Ok(Cow::Owned(out))
}

fn escape(out: &mut String, s: &str, attr: bool, newline: &str) {
    for c in s.chars() {
        match c {
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '&' => out.push_str("&amp;"),
            '\r' => out.push_str("&#xD;"),
            '"' if attr => out.push_str("&quot;"),
            '\t' if attr => out.push_str("&#x9;"),
            '\n' if attr => out.push_str("&#xA;"),
            '\n' => out.push_str(newline),
            c => out.push(c),
        }
    }
}

impl Document {
    pub fn parse(src: &str) -> Result<Self, Error> {
        let src = src.strip_prefix('\u{feff}').unwrap_or(src);
        let newline = if src.contains("\r\n") { "\r\n" } else { "\n" };
        let normal: Cow<'_, str> = if newline == "\r\n" {
            src.replace("\r\n", "\n").into()
        } else {
            src.into()
        };
        let mut p = Parser {
            src: &normal,
            pos: 0,
            names: HashMap::new(),
        };
        let mut prolog = Vec::new();
        loop {
            p.space();
            if p.eat("<?") {
                let body = p.until("?>", "an instruction does not end")?;
                let (target, data) = body.split_once(' ').unwrap_or((body, ""));
                prolog.push(Instruction {
                    target: target.into(),
                    data: data.into(),
                });
            } else if p.eat("<!--") {
                p.until("-->", "a comment does not end")?;
            } else {
                break;
            }
        }
        let root = p.element(0)?;
        let tail = p.rest().to_owned();
        let layout = if normal.contains("\n\t<") {
            Layout::Tabs
        } else {
            Layout::Lines
        };
        Ok(Document {
            prolog,
            root,
            layout,
            newline,
            tail,
        })
    }

    pub fn write(&self) -> String {
        let mut out = String::new();
        for i in &self.prolog {
            out.push_str("<?");
            out.push_str(&i.target);
            if !i.data.is_empty() {
                out.push(' ');
                out.push_str(&i.data);
            }
            out.push_str("?>");
            out.push_str(self.newline);
        }
        self.write_element(&mut out, &self.root, 0);
        out.push_str(&self.tail.replace('\n', self.newline));
        out
    }

    fn write_element(&self, out: &mut String, e: &Element, depth: usize) {
        out.push('<');
        out.push_str(&e.tag);
        for (k, v) in &e.attrs {
            out.push(' ');
            out.push_str(k);
            out.push_str("=\"");
            escape(out, v, true, self.newline);
            out.push('"');
        }
        if e.children.is_empty() && e.text.is_empty() {
            out.push_str(" />");
            return;
        }
        out.push('>');
        escape(out, &e.text, false, self.newline);
        if !e.children.is_empty() {
            let line = |out: &mut String, depth: usize| {
                out.push_str(self.newline);
                if self.layout == Layout::Tabs {
                    out.extend(std::iter::repeat_n('\t', depth));
                }
            };
            for c in &e.children {
                line(out, depth + 1);
                self.write_element(out, c, depth + 1);
            }
            line(out, depth);
        }
        out.push_str("</");
        out.push_str(&e.tag);
        out.push('>');
    }

    /// The object the document stores.
    pub fn main(&self) -> Option<&Element> {
        self.root
            .children
            .iter()
            .find(|c| &*c.tag == "main")?
            .children
            .first()
    }

    pub fn shared(&self) -> &[Element] {
        self.root
            .children
            .iter()
            .find(|c| &*c.tag == "shared")
            .map_or(&[], |s| &s.children)
    }

    pub fn graph(&self) -> Graph<'_> {
        let ids = self
            .shared()
            .iter()
            .filter_map(|e| Some((e.attr(ID)?, e)))
            .collect();
        Graph { ids }
    }

    /// The version number the prolog declares for a class.
    pub fn version(&self, class: &str) -> Option<i32> {
        self.prolog
            .iter()
            .filter(|i| i.target == "version")
            .find_map(|i| i.data.strip_prefix(class)?.strip_prefix(':')?.parse().ok())
    }
}

/// Reference lookup for a document.
pub struct Graph<'a> {
    ids: HashMap<&'a str, &'a Element>,
}

impl<'a> Graph<'a> {
    /// The element itself, or the shared element it refers to. `None` for
    /// `<null/>` and for references that lead nowhere.
    pub fn resolve(&self, e: &'a Element) -> Option<&'a Element> {
        match e.attr(REF) {
            Some(id) => self.ids.get(id).copied(),
            None if &*e.tag == "null" => None,
            None => Some(e),
        }
    }

    /// A field of an object, looked up through its superclasses and references.
    pub fn field(&self, e: &'a Element, name: &str) -> Option<&'a Element> {
        let mut at = e;
        loop {
            if let Some(f) = at.field(name) {
                return self.resolve(f);
            }
            at = at.field("super")?;
        }
    }

    /// References that lead nowhere.
    pub fn dangling(&self, doc: &'a Document) -> Vec<&'a str> {
        let mut out = Vec::new();
        doc.root.walk(&mut |e| {
            if let Some(id) = e.attr(REF)
                && !self.ids.contains_key(id)
            {
                out.push(id);
            }
        });
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DOC: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<?version Foo:3?>\n<root>\n\
        <shared>\n<Bar xs.id=\"#0\" xs.idx=\"4\">\n<s xs.n=\"name\">a &lt;b&gt; &amp; \"c\"\n  d&#xD;</s>\n</Bar>\n</shared>\n\
        <main>\n<Foo note=\"x&quot;&#xA;y\">\n<Base xs.n=\"super\">\n<i xs.n=\"n\">5</i>\n<s xs.n=\"blank\">  </s>\n</Base>\n\
        <Bar xs.n=\"bar\" xs.ref=\"#0\" />\n<null xs.n=\"none\" />\n</Foo>\n</main>\n</root>\n\n";

    #[test]
    fn a_document_is_written_back_unchanged() {
        let d = Document::parse(DOC).unwrap();
        assert_eq!(d.write(), DOC);
        let crlf = DOC.replace('\n', "\r\n");
        assert_eq!(Document::parse(&crlf).unwrap().write(), crlf);
        let tabs = "<root>\n\t<main>\n\t\t<a count=\"0\" />\n\t</main>\n</root>\n";
        assert_eq!(Document::parse(tabs).unwrap().write(), tabs);
    }

    #[test]
    fn fields_follow_superclasses_and_references() {
        let d = Document::parse(DOC).unwrap();
        let (g, foo) = (d.graph(), d.main().unwrap());
        assert_eq!(g.field(foo, "n").unwrap().text, "5");
        assert_eq!(g.field(foo, "blank").unwrap().text, "  ");
        let bar = g.field(foo, "bar").unwrap();
        assert_eq!(g.field(bar, "name").unwrap().text, "a <b> & \"c\"\n  d\r");
        assert!(g.field(foo, "none").is_none());
        assert_eq!(foo.attr("note"), Some("x\"\ny"));
        assert_eq!(d.version("Foo"), Some(3));
        assert!(g.dangling(&d).is_empty());
    }

    #[test]
    fn damaged_documents_are_errors() {
        for s in [
            "",
            "<a",
            "<a></b>",
            "<a>&nope;</a>",
            "<a b=c/>",
            "<a><b></a>",
        ] {
            assert!(Document::parse(s).is_err(), "{s}");
        }
    }
}
