//! Layered pictures from SVG files.
//!
//! Groups are what they are in a drawing program. A group with groups inside
//! is a folder if everything in it has an `id`; any other element with an `id`
//! is a layer, with all that is in it. Files of Inkscape say themselves what
//! their layers are. Later elements are in front.

use std::collections::HashMap;
use std::path::Path;

use l2d_psd::{Content, Document, Layer, Picture};
use resvg::tiny_skia::{Pixmap, Transform};
use resvg::usvg::{BlendMode, Group, Node, Options, Tree, roxmltree};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error(pub String);

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "SVG: {}", self.0)
    }
}

impl std::error::Error for Error {}

/// Longest side of a canvas.
const LARGEST: f32 = 16_384.0;

/// What the renderer does not keep of an element.
#[derive(Default)]
struct Notes {
    label: Option<String>,
    clipping: bool,
    hidden: bool,
    /// A layer of Inkscape, and whether it has others inside.
    layer: Option<bool>,
}

struct Reader {
    notes: HashMap<String, Notes>,
    /// Whether the file marks its layers.
    marked: bool,
    lost: Vec<String>,
}

fn is_layer(n: &roxmltree::Node) -> bool {
    let mut all = n.attributes();
    all.any(|a| a.name() == "groupmode" && a.value() == "layer")
}

fn notes(xml: &roxmltree::Document) -> HashMap<String, Notes> {
    let elements = xml
        .descendants()
        .filter_map(|n| Some((n, n.attribute("id")?)));
    let of = |n: roxmltree::Node| {
        let on = |key: &str| n.attribute(key).is_some_and(|v| v != "0" && v != "false");
        let mut all = n.attributes();
        let label = all.find(|a| a.name() == "label").map(|a| a.value());
        Notes {
            label: n.attribute("data-name").or(label).map(str::to_owned),
            clipping: on("data-clip"),
            hidden: on("data-hidden"),
            layer: is_layer(&n).then(|| n.children().any(|c| is_layer(&c))),
        }
    };
    elements.map(|(n, id)| (id.to_owned(), of(n))).collect()
}

/// Read a file. Pictures it links to are looked for in `dir`.
pub fn read(data: &[u8], dir: Option<&Path>) -> Result<Document, Error> {
    let text = std::str::from_utf8(data).map_err(|_| Error("not a text in UTF-8".into()))?;
    let bad = |e: &dyn std::fmt::Display| Error(e.to_string());
    let options = roxmltree::ParsingOptions {
        allow_dtd: true,
        ..roxmltree::ParsingOptions::default()
    };
    let xml = roxmltree::Document::parse_with_options(text, options).map_err(|e| bad(&e))?;
    let how = Options {
        resources_dir: dir.map(Path::to_owned),
        ..Options::default()
    };
    let tree = Tree::from_xmltree(&xml, &how).map_err(|e| bad(&e))?;
    let (width, height) = (tree.size().width(), tree.size().height());
    if width.max(height) > LARGEST {
        return Err(Error(format!("{width} x {height} pixels are too many")));
    }
    let notes = notes(&xml);
    let mut r = Reader {
        marked: notes.values().any(|n| n.layer.is_some()),
        notes,
        lost: Vec::new(),
    };
    if xml
        .descendants()
        .any(|n| n.has_tag_name(("http://www.w3.org/2000/svg", "text")))
    {
        r.lost
            .push("texts are left out; turn them into paths".into());
    }
    let size = [width, height];
    let mut layers = r.group(tree.root(), tree.root().transform(), size);
    layers.reverse();
    if layers.is_empty() {
        return Err(Error("nothing is drawn".into()));
    }
    Ok(Document {
        width: width.ceil() as usize,
        height: height.ceil() as usize,
        layers,
        notes: r.lost,
    })
}

/// Whether a group only holds others together.
fn is_plain(g: &Group) -> bool {
    g.opacity().get() == 1.0
        && g.clip_path().is_none()
        && g.mask().is_none()
        && g.filters().is_empty()
        && g.blend_mode() == BlendMode::Normal
}

fn first_id(node: &Node) -> Option<&str> {
    if !node.id().is_empty() {
        return Some(node.id());
    }
    match node {
        Node::Group(g) => g.children().iter().find_map(first_id),
        _ => None,
    }
}

fn blend(mode: BlendMode) -> [u8; 4] {
    *match mode {
        BlendMode::Normal => b"norm",
        BlendMode::Multiply => b"mul ",
        BlendMode::Screen => b"scrn",
        BlendMode::Overlay => b"over",
        BlendMode::Darken => b"dark",
        BlendMode::Lighten => b"lite",
        BlendMode::ColorDodge => b"div ",
        BlendMode::ColorBurn => b"idiv",
        BlendMode::HardLight => b"hLit",
        BlendMode::SoftLight => b"sLit",
        BlendMode::Difference => b"diff",
        BlendMode::Exclusion => b"smud",
        BlendMode::Hue => b"hue ",
        BlendMode::Saturation => b"sat ",
        BlendMode::Color => b"colr",
        BlendMode::Luminosity => b"lum ",
    }
}

impl Reader {
    fn is_folder(&self, g: &Group) -> bool {
        if self.marked {
            return self
                .notes
                .get(g.id())
                .is_some_and(|n| n.layer == Some(true));
        }
        let mut children = g.children().iter();
        let named = |n: &Node| match n {
            // Effects on a shape put a group around it.
            Node::Group(g) if g.id().is_empty() => first_id(n).is_some(),
            _ => !n.id().is_empty(),
        };
        g.children()
            .iter()
            .any(|n| matches!(n, Node::Group(g) if !g.id().is_empty()))
            && children.all(named)
    }

    /// What is in a group, the back one first. `outer` is the way from its
    /// inside to the canvas.
    fn group(&mut self, g: &Group, outer: Transform, size: [f32; 2]) -> Vec<Layer> {
        let mut out = Vec::new();
        for node in g.children() {
            match node {
                Node::Group(g) if g.id().is_empty() && is_plain(g) => {
                    out.extend(self.group(g, outer.pre_concat(g.transform()), size));
                }
                Node::Group(g) if self.is_folder(g) => {
                    if !is_plain(g) {
                        let id = g.id();
                        self.lost
                            .push(format!("effects on the whole folder {id} are left out"));
                    }
                    let mut inner = self.group(g, outer.pre_concat(g.transform()), size);
                    inner.reverse();
                    out.push(self.layer(g.id(), Content::Group(inner)));
                }
                node => {
                    let Some(picture) = draw(node, outer, size) else {
                        continue;
                    };
                    let id = first_id(node).unwrap_or("Shape").to_owned();
                    let mut layer = self.layer(&id, Content::Picture(picture));
                    if let Node::Group(g) = node {
                        layer.blend = blend(g.blend_mode());
                    }
                    out.push(layer);
                }
            }
        }
        out
    }

    fn layer(&self, id: &str, content: Content) -> Layer {
        let none = Notes::default();
        let n = self.notes.get(id).unwrap_or(&none);
        Layer {
            visible: !n.hidden,
            clipping: n.clipping,
            ..Layer::new(n.label.as_deref().unwrap_or(id), content)
        }
    }
}

/// The pixels of an element, without empty rows and columns around them.
fn draw(node: &Node, outer: Transform, [width, height]: [f32; 2]) -> Option<Picture> {
    let area = node.abs_layer_bounding_box()?;
    // Nothing far away from the canvas is of use.
    let [x, right] = [area.left(), area.right()].map(|v| v.clamp(-width, 2.0 * width));
    let [y, bottom] = [area.top(), area.bottom()].map(|v| v.clamp(-height, 2.0 * height));
    let (x, y) = (x.floor() - 1.0, y.floor() - 1.0);
    let [w, h] = [right.ceil() + 1.0 - x, bottom.ceil() + 1.0 - y].map(|v| v as u32);
    let mut map = Pixmap::new(w, h)?;
    // The renderer moves the element to its corner first; that is undone.
    let place = Transform::from_translate(-x, -y)
        .pre_concat(outer)
        .pre_translate(area.x(), area.y());
    resvg::render_node(node, place, &mut map.as_mut())?;
    let (w, h) = (w as usize, h as usize);
    let pixels = map.pixels();
    let seen = |x: usize, y: usize| pixels[y * w + x].alpha() > 0;
    let top = (0..h).find(|&y| (0..w).any(|x| seen(x, y)))?;
    let low = (0..h).rfind(|&y| (0..w).any(|x| seen(x, y)))?;
    let left = (0..w).find(|&x| (top..=low).any(|y| seen(x, y)))?;
    let right = (0..w).rfind(|&x| (top..=low).any(|y| seen(x, y)))?;
    let row = |y: usize| &pixels[y * w + left..=y * w + right];
    let straight = (top..=low).flat_map(row).map(|p| {
        let c = p.demultiply();
        [c.red(), c.green(), c.blue(), c.alpha()]
    });
    Some(Picture {
        x: x as i32 + left as i32,
        y: y as i32 + top as i32,
        width: right - left + 1,
        height: low - top + 1,
        pixels: straight.collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn svg(inside: &str) -> Document {
        let text = format!(
            "<svg xmlns='http://www.w3.org/2000/svg' width='100' height='80' \
             viewBox='0 0 50 40'>{inside}</svg>"
        );
        read(text.as_bytes(), None).unwrap()
    }

    fn area(l: &Layer) -> [i32; 4] {
        match &l.content {
            Content::Picture(p) => [p.x, p.y, p.width as i32, p.height as i32],
            Content::Group(_) => panic!("{} is a group", l.name),
        }
    }

    #[test]
    fn groups_are_folders_or_layers() {
        let d = svg("<rect id='Back' width='50' height='40' fill='#204060'/>
             <g id='Eyes' transform='translate(5 5)'>
               <g id='EyeL' transform='scale(2)'><path d='M1 1h4v3h-4z' fill='red'/></g>
               <circle id='Dot' data-name='The dot' data-clip='1' cx='10' cy='10' r='2'
                 opacity='.5'/>
             </g>
             <g id='Shade' style='mix-blend-mode:multiply'><rect id='a' x='1' y='1' width='3'
               height='3'/><rect x='2' y='2' width='4' height='3'/></g>");
        assert_eq!((d.width, d.height), (100, 80));
        // The front one first.
        let names: Vec<&str> = d.layers.iter().map(|l| l.name.as_str()).collect();
        assert_eq!(names, ["Shade", "Eyes", "Back"]);
        assert_eq!(d.layers[0].blend, *b"mul ");
        assert_eq!(area(&d.layers[0]), [2, 2, 10, 8]);
        assert_eq!(area(&d.layers[2]), [0, 0, 100, 80]);
        let Content::Group(eyes) = &d.layers[1].content else {
            panic!("Eyes is no group");
        };
        assert_eq!(eyes[0].name, "The dot");
        assert!(eyes[0].clipping && !eyes[1].clipping);
        // Twice for the view box, twice for the group, from 5 + 2 on.
        assert_eq!(area(&eyes[1]), [14, 14, 16, 12]);
        assert_eq!(area(&eyes[0]), [26, 26, 8, 8]);
        let Content::Picture(p) = &eyes[0].content else {
            unreachable!()
        };
        assert_eq!(p.pixels[4 * 8 + 4], [0, 0, 0, 128]);
        assert!(d.notes.is_empty(), "{:?}", d.notes);
    }

    #[test]
    fn inkscape_marks_its_layers() {
        let d = svg(
            "<g id='layer1' xmlns:i='http://www.inkscape.org/namespaces/inkscape'
                i:groupmode='layer' i:label='Head'>
               <g id='layer2' i:groupmode='layer' i:label='Nose'>
                 <g id='g1'><rect id='r1' width='3' height='3'/></g>
                 <g id='g2'><rect id='r2' x='4' width='3' height='3'/></g>
               </g>
             </g>",
        );
        assert_eq!((d.layers.len(), d.layers[0].name.as_str()), (1, "Head"));
        let Content::Group(inner) = &d.layers[0].content else {
            panic!("Head is no group");
        };
        assert_eq!((inner.len(), inner[0].name.as_str()), (1, "Nose"));
        assert_eq!(area(&inner[0]), [0, 0, 14, 6]);
    }

    #[test]
    fn nothing_and_nonsense_are_errors() {
        assert!(read(b"<svg", None).is_err());
        assert!(
            read(
                b"<svg xmlns='http://www.w3.org/2000/svg' width='9' height='9'/>",
                None
            )
            .is_err()
        );
    }
}
