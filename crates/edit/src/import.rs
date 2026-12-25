//! From a layered picture to a project: groups become parts, layers become
//! meshes. Rules: `docs/reverse-engineering/12-psd-import.md`.

use std::collections::{HashMap, HashSet};
use std::time::{SystemTime, UNIX_EPOCH};

use l2d_caff::{Archive, Entry, Method, TAG_MAIN_XML};
use l2d_project::model::ROOT_DEFORMER;
use l2d_project::texture::Picture;
use l2d_psd::{Content, Document, Layer};
use l2d_xml::{Node, Object, java_f32};

use crate::templates::{self, LOOK, base, escape, form_base};
use crate::{Editor, Error, is_valid_id, next_free, random_uuid};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Import {
    /// Name of the project.
    pub name: String,
    /// Name of the picture file.
    pub file: String,
    /// Layers that clip to the one below get it as a mask. The reference
    /// loses this.
    pub clipping: bool,
}

/// Id, name, range, default and description of the parameters that a new
/// project has.
const PARAMETERS: [(&str, &str, i32, i32, i32, &str); 27] = [
    (
        "ParamAngleX",
        "Angle X",
        -30,
        30,
        0,
        "+ faces the right side of the screen",
    ),
    (
        "ParamAngleY",
        "Angle Y",
        -30,
        30,
        0,
        "+ faces the upper side of the screen",
    ),
    (
        "ParamAngleZ",
        "Angle Z",
        -30,
        30,
        0,
        "+ tilts to the right side of the screen",
    ),
    ("ParamEyeLOpen", "EyeL Open", 0, 1, 1, "+ opens the eye"),
    ("ParamEyeLSmile", "EyeL Smile", 0, 1, 0, "+ smiling eye"),
    ("ParamEyeROpen", "EyeR Open", 0, 1, 1, "+ opens the eye"),
    ("ParamEyeRSmile", "EyeR Smile", 0, 1, 0, "+ smiling eye"),
    ("ParamEyeBallX", "Eyeball X", -1, 1, 0, "+ looks right"),
    ("ParamEyeBallY", "Eyeball Y", -1, 1, 0, "+ looks up"),
    ("ParamBrowLY", "BrowL Y", -1, 1, 0, "+ raises the eyebrow"),
    ("ParamBrowRY", "BrowR Y", -1, 1, 0, "+ raises the eyebrow"),
    (
        "ParamBrowLX",
        "BrowL X",
        -1,
        1,
        0,
        "- draws the eyebrows together",
    ),
    (
        "ParamBrowRX",
        "BrowR X",
        -1,
        1,
        0,
        "- draws the eyebrows together",
    ),
    (
        "ParamBrowLAngle",
        "BrowL Angle",
        -1,
        1,
        0,
        "- angry eyebrow",
    ),
    (
        "ParamBrowRAngle",
        "BrowR Angle",
        -1,
        1,
        0,
        "- angry eyebrow",
    ),
    ("ParamBrowLForm", "BrowL Form", -1, 1, 0, "- angry eyebrow"),
    ("ParamBrowRForm", "BrowR Form", -1, 1, 0, "- angry eyebrow"),
    (
        "ParamMouthForm",
        "Mouth Form",
        -1,
        1,
        0,
        "+ smiling mouth, - angry mouth",
    ),
    (
        "ParamMouthOpenY",
        "Mouth Open",
        0,
        1,
        0,
        "+ opens the mouth",
    ),
    ("ParamCheek", "Cheek", 0, 1, 0, "+ blushes"),
    (
        "ParamBodyAngleX",
        "Body X",
        -10,
        10,
        0,
        "+ faces the right side of the screen",
    ),
    (
        "ParamBodyAngleY",
        "Body Y",
        -10,
        10,
        0,
        "+ moves up on the screen",
    ),
    (
        "ParamBodyAngleZ",
        "Body Z",
        -10,
        10,
        0,
        "+ tilts to the right side of the screen",
    ),
    ("ParamBreath", "Breath", 0, 1, 0, "+ breathes in"),
    (
        "ParamHairFront",
        "Hair Move Front",
        -1,
        1,
        0,
        "+ moves to the right side of the screen",
    ),
    (
        "ParamHairSide",
        "Hair Move Side",
        -1,
        1,
        0,
        "+ moves to the right side of the screen",
    ),
    (
        "ParamHairBack",
        "Hair Move Back",
        -1,
        1,
        0,
        "+ moves to the right side of the screen",
    ),
];

/// Key of a blend mode, its class, and the mode of a mesh. Modes without one
/// are drawn like normal ones.
const BLENDS: [(&[u8; 4], &str, &str); 27] = [
    (b"norm", "Normal", "NORMAL"),
    (b"lddg", "LinearDodge", "ADD_R2_TSL"),
    (b"mul ", "Multiply", "MULTIPLY_R2"),
    (b"dark", "Darken", "DARKEN"),
    (b"idiv", "ColorBurn", "COLORBURN_TSL"),
    (b"lbrn", "LinearBurn", "LINEARBURN_TSL"),
    (b"lite", "Lighten", "LIGHTEN"),
    (b"scrn", "Screen", "SCREEN"),
    (b"div ", "ColorDodge", "COLORDODGE_TSL"),
    (b"over", "Overray", "OVERLAY"),
    (b"sLit", "SoftLight", "SOFTLIGHT"),
    (b"hLit", "HardLight", "HARDLIGHT"),
    (b"lLit", "LinearLight", "LINEARLIGHT_TSL"),
    (b"hue ", "Hue", "HSL_HUE"),
    (b"colr", "Color", "HSL_COLOR"),
    (b"diss", "Dissolve", ""),
    (b"dkCl", "DarkerColor", ""),
    (b"lgCl", "LighterColor", ""),
    (b"vLit", "VividLight", ""),
    (b"pLit", "PinLight", ""),
    (b"hMix", "HardMix", ""),
    (b"diff", "Difference", ""),
    (b"smud", "Exclusion", ""),
    (b"fsub", "Subtract", ""),
    (b"fdiv", "Divide", ""),
    (b"sat ", "Saturation", ""),
    (b"lum ", "Luminosity", ""),
];

/// Pixels around a layer that its first mesh covers, too.
const MARGIN: f32 = 1.0;

impl Editor {
    /// A project without any drawing, but with the usual parameters.
    pub fn new(name: &str, width: usize, height: usize) -> Result<Self, Error> {
        let mut e = Editor::bare(name, width, height)?;
        for (id, name, min, max, default, about) in PARAMETERS {
            let range = [min, max, default].map(|v| v as f32);
            e.plain_parameter(id, name, range, about)?;
        }
        e.sync_random_poses()?;
        Ok(e)
    }

    /// A project with nothing in it, not even parameters.
    pub(crate) fn bare(name: &str, width: usize, height: usize) -> Result<Self, Error> {
        let text = templates::project(name, width, height).replace('\n', "\r\n");
        let main = Entry {
            name: "main.xml".into(),
            tag: TAG_MAIN_XML.into(),
            method: Method::Fast,
            keyed: true,
            data: text.into_bytes(),
        };
        let archive = Archive {
            // Any number will do; the reference takes a random one.
            key: 0x4c32_4421,
            entries: vec![main],
            ..Archive::default()
        };
        let data = archive.write();
        Editor::open_kind(&data, "CModelSource", "modeling", crate::CLASSES, true)
    }

    /// A parameter at the end of the list: minimum, maximum and default.
    pub(crate) fn plain_parameter(
        &mut self,
        id: &str,
        name: &str,
        range: [f32; 3],
        about: &str,
    ) -> Result<Node, Error> {
        let group = self.need(self.model, "rootParameterGroup")?;
        let group_guid = self.need(group, "guid")?;
        let guid = self.new_guid("CParameterGuid");
        let [min, max, default] = range.map(java_f32);
        let (name, about) = (escape(name), escape(about));
        let text = format!(
            r#"<CParameterSource><i xs.n="decimalPlaces">3</i><CParameterGuid xs.n="guid" xs.ref="guid" />
<f xs.n="snapEpsilon">0.001</f><f xs.n="minValue">{min}</f><f xs.n="maxValue">{max}</f>
<f xs.n="defaultValue">{default}</f><b xs.n="isRepeat">false</b><CParameterId xs.n="id" idstr="{id}" />
<Type xs.n="paramType" v="NORMAL" /><s xs.n="name">{name}</s><s xs.n="description">{about}</s>
<b xs.n="combined">false</b><CParameterGroupGuid xs.n="parentGroupGuid" xs.ref="group" /></CParameterSource>"#
        );
        let p = self.build(&text, &[("guid", guid), ("group", group_guid)])?;
        let set = self.need(self.model, "parameterSourceSet")?;
        self.append(set, "_sources", p)?;
        self.append(group, "_childGuids", guid)?;
        Ok(p)
    }

    /// Store a file in the archive. Names get numbers when they are taken.
    pub(crate) fn add_file(&mut self, stem: &str, data: Vec<u8>) -> String {
        let taken: HashSet<&str> = self
            .archive
            .entries
            .iter()
            .map(|e| e.name.as_str())
            .collect();
        let more = (0..).map(|n| format!("{stem}_{n}.png"));
        let mut names = std::iter::once(format!("{stem}.png")).chain(more);
        let name = names.find(|n| !taken.contains(n.as_str()));
        let name = name.expect("there is always another number");
        // The document stays the last one.
        let at = self.archive.entries.len().saturating_sub(1);
        self.archive.entries.insert(
            at,
            Entry {
                name: name.clone(),
                tag: String::new(),
                method: Method::Raw,
                keyed: true,
                data,
            },
        );
        name
    }

    /// A picture as an object of its own.
    pub(crate) fn add_picture(&mut self, p: &Picture) -> Result<Node, Error> {
        let png = p.write_png().map_err(|e| Error(e.to_string()))?;
        let size = png.len();
        let name = self.add_file("imageFileBuf", png);
        self.build(
            &format!(
                r#"<CImageResource width="{}" height="{}" type="INT_ARGB" imageFileBuf_size="{size}" previewFileBuf_size="0">
<file xs.n="imageFileBuf" path="{name}" /></CImageResource>"#,
                p.width, p.height
            ),
            &[],
        )
    }

    /// A small version of a picture.
    pub(crate) fn add_icon(&mut self, p: &Picture, side: usize) -> Result<Node, Error> {
        let png = thumbnail(p, side)
            .write_png()
            .map_err(|e| Error(e.to_string()))?;
        let name = self.add_file("image", png);
        self.build(
            &format!(
                r#"<CImageIcon><CWritableImage xs.n="image" width="{side}" height="{side}" type="INT_ARGB">
<file xs.n="image" path="{name}" /></CWritableImage></CImageIcon>"#
            ),
            &[],
        )
    }
}

/// Fitted into a square, with its proportions, in the middle.
fn thumbnail(p: &Picture, side: usize) -> Picture {
    let mut out = Picture {
        width: side,
        height: side,
        pixels: vec![[0; 4]; side * side],
    };
    let longer = p.width.max(p.height).max(1);
    let (w, h) = (p.width * side / longer, p.height * side / longer);
    let (w, h) = (w.max(1), h.max(1));
    let (left, top) = ((side - w) / 2, (side - h) / 2);
    for y in 0..h {
        for x in 0..w {
            let range = |i: usize, n: usize, full: usize| {
                let a = i * full / n;
                a..((i + 1) * full / n).max(a + 1).min(full)
            };
            let (mut sum, mut count) = ([0u64; 4], 0);
            for row in range(y, h, p.height) {
                for &[r, g, b, a] in &p.pixels[row * p.width..][range(x, w, p.width)] {
                    let a = u64::from(a);
                    for (s, c) in sum.iter_mut().zip([r, g, b]) {
                        *s += u64::from(c) * a;
                    }
                    sum[3] += a;
                    count += 1;
                }
            }
            if sum[3] > 0 {
                let [r, g, b, a] = sum;
                let c = [r / a, g / a, b / a, a / count];
                out.pixels[(top + y) * side + left + x] = c.map(|v| v as u8);
            }
        }
    }
    out
}

/// What the layers of one picture file have in common.
pub(crate) struct Source {
    /// Model images that get the picture of a layer instead of a new mesh, by
    /// the number of the layer from front to back.
    pub partners: HashMap<usize, Vec<Node>>,
    pub next: usize,
    /// The `CLayeredImage` and its identity.
    pub image: Node,
    pub guid: Node,
    pub group: Node,
    blends: HashMap<[u8; 4], Node>,
    /// Groups and layers, a group before its content.
    pub entries: Vec<Node>,
    pub model_images: Vec<Node>,
    pub now: u128,
}

/// A mesh with what clipping needs to know about its layer.
pub(crate) enum Made {
    Mesh {
        node: Node,
        clipping: bool,
    },
    Part {
        node: Node,
        inside: Vec<Made>,
        clipping: bool,
    },
}

impl Made {
    fn node(&self) -> Node {
        match self {
            Made::Mesh { node, .. } | Made::Part { node, .. } => *node,
        }
    }

    pub(crate) fn meshes(&self, out: &mut Vec<Node>) {
        match self {
            Made::Mesh { node, .. } => out.push(*node),
            Made::Part { inside, .. } => inside.iter().for_each(|m| m.meshes(out)),
        }
    }
}

/// A new project from a layered picture. The notes say what was lost.
pub fn import_psd(psd: &Document, how: &Import) -> Result<(Editor, Vec<String>), Error> {
    if psd.width == 0 || psd.height == 0 {
        return Err(Error("the picture is empty".into()));
    }
    let mut e = Editor::new(&how.name, psd.width, psd.height)?;
    let mut notes = psd.notes.clone();

    let (mut source, root) = e.source()?;
    let made = e.layers(&mut source, root, &psd.layers, &mut notes)?;
    e.layered_image(&source, root, psd, how)?;
    e.image_group(&source, how)?;

    let part = e.root_part()?;
    e.settle_in(part, &made)?;
    if how.clipping {
        e.clip(&made, &mut notes)?;
    }
    e.pending.clear();
    e.sync_random_poses()?;
    Ok((e, notes))
}

impl Editor {
    /// The beginnings of a picture file, and its root group.
    pub(crate) fn source(&mut self) -> Result<(Source, Node), Error> {
        let now = SystemTime::now().duration_since(UNIX_EPOCH);
        let root = self.o.add(Object::new("CLayerGroup"));
        let mut s = Source {
            partners: HashMap::new(),
            next: 0,
            image: self.o.add(Object::new("CLayeredImage")),
            guid: self.new_guid("CLayeredImageGuid"),
            group: self.o.add(Object::new("CModelImageGroup")),
            blends: HashMap::new(),
            entries: vec![root],
            model_images: Vec::new(),
            now: now.map_or(0, |t| t.as_millis()),
        };
        let layer = Layer::new("root", Content::Group(Vec::new()));
        self.fill_layer_group(&mut s, root, None, &layer)?;
        Ok((s, root))
    }

    /// Overwrite an object that was only announced before.
    pub(crate) fn fill(
        &mut self,
        n: Node,
        text: &str,
        names: &[(&str, Node)],
    ) -> Result<(), Error> {
        let made = self.build(text, names)?;
        self.o[n] = self.o[made].clone();
        Ok(())
    }

    fn blend(&mut self, s: &mut Source, key: [u8; 4]) -> Result<Node, Error> {
        if let Some(n) = s.blends.get(&key) {
            return Ok(*n);
        }
        let text = match BLENDS.iter().find(|(k, ..)| **k == key) {
            Some((_, class, _)) => {
                format!(r#"<CBlend_{class}><ACBlend xs.n="super" /></CBlend_{class}>"#)
            }
            None => format!(
                r#"<CBlend_NotSupported><ACBlend xs.n="super" /><s xs.n="blendKey">{}</s></CBlend_NotSupported>"#,
                escape(&String::from_utf8_lossy(&key))
            ),
        };
        let n = self.build(&text, &[])?;
        s.blends.insert(key, n);
        Ok(n)
    }

    /// The fields that layers and groups share; needs `blend`, `image`,
    /// `options` and, for all but the root, `parent`.
    fn layer_entry(layer: &Layer, parent: bool) -> String {
        let parent = match parent {
            true => r#"<CLayerGroup xs.n="group" xs.ref="parent" />"#,
            false => r#"<null xs.n="group" />"#,
        };
        let uuid = random_uuid();
        format!(
            r#"<ACLayerEntry xs.n="super"><s xs.n="name">{}</s><s xs.n="memo" />
<b xs.n="isVisible">{}</b><b xs.n="isClipping">{}</b><any xs.n="blend" xs.ref="blend" />
<CLayerGuid xs.n="guid" uuid="{uuid}" note="(no debug info)" />{parent}
<i xs.n="opacity255">{}</i><b xs.n="isTransparencyShapesLayer">true</b>
<hash_map xs.n="_optionOfIOption" xs.ref="options" /><CLayeredImage xs.n="_layeredImage" xs.ref="image" /></ACLayerEntry>"#,
            escape(&layer.name),
            layer.visible,
            layer.clipping,
            layer.opacity,
        )
    }

    fn identifier(layer: &Layer) -> String {
        let (text, number) = match layer.id {
            Some(id) => {
                let text = id_text(id);
                (format!(r#"<s xs.n="layerId">{text}</s>"#), id as i32)
            }
            None => (r#"<null xs.n="layerId" />"#.to_owned(), -1),
        };
        format!(
            r#"<CLayerIdentifier xs.n="layerIdentifier"><s xs.n="layerName">{}</s>{text}
<i xs.n="layerIdValue_testImpl">{number}</i></CLayerIdentifier>"#,
            escape(&layer.name)
        )
    }

    fn options(&mut self) -> Result<Node, Error> {
        self.build(r#"<hash_map count="0" keyType="string" />"#, &[])
    }

    fn fill_layer_group(
        &mut self,
        s: &mut Source,
        n: Node,
        parent: Option<Node>,
        layer: &Layer,
    ) -> Result<(), Error> {
        let key = if parent.is_some() {
            layer.blend
        } else {
            *b"norm"
        };
        let blend = self.blend(s, key)?;
        let options = self.options()?;
        let identifier = match parent {
            Some(_) => Self::identifier(layer),
            None => r#"<null xs.n="layerIdentifier" />"#.to_owned(),
        };
        let text = format!(
            r#"<CLayerGroup><ACLayerGroup xs.n="super">{}<carray_list xs.n="_children" count="0" /></ACLayerGroup>{identifier}</CLayerGroup>"#,
            Self::layer_entry(layer, parent.is_some())
        );
        let mut names = vec![("blend", blend), ("options", options), ("image", s.image)];
        names.extend(parent.map(|p| ("parent", p)));
        self.fill(n, &text, &names)
    }

    /// Meshes and parts for layers, the front one first.
    pub(crate) fn layers(
        &mut self,
        s: &mut Source,
        parent: Node,
        layers: &[Layer],
        notes: &mut Vec<String>,
    ) -> Result<Vec<Made>, Error> {
        let mut out = Vec::new();
        for layer in layers {
            match &layer.content {
                Content::Group(inside) => {
                    let n = self.o.add(Object::new("CLayerGroup"));
                    self.fill_layer_group(s, n, Some(parent), layer)?;
                    self.append(parent, "_children", n)?;
                    s.entries.push(n);
                    let lost = [
                        (!matches!(layer.opacity, 0 | 255), "opacity"),
                        (!matches!(&layer.blend, b"pass" | b"norm"), "blend mode"),
                    ];
                    for (_, what) in lost.iter().filter(|(lost, _)| *lost) {
                        notes.push(format!(
                            "the {what} of the group {} is not used",
                            layer.name
                        ));
                    }

                    let id = self.id_from(&layer.name, "Part", "id");
                    let owner = self.o.add(Object::new("CPartSource"));
                    let (form, guid) = (self.new_guid("CFormGuid"), self.new_guid("CPartGuid"));
                    let visible = layer.visible && layer.opacity > 0;
                    let text = templates::part(&layer.name, &id, visible);
                    // The id counts as used before the part is in its table.
                    let part = self.settle(owner, &text, form, guid, None)?;
                    self.pending.push(id);
                    let made = self.layers(s, n, inside, notes)?;
                    // Groups with nothing but empty layers make no part.
                    if made.is_empty() && !inside.is_empty() {
                        let id = self.id(part).to_owned();
                        self.pending.retain(|p| *p != id);
                        continue;
                    }
                    self.settle_in(part, &made)?;
                    out.push(Made::Part {
                        node: part,
                        inside: made,
                        clipping: layer.clipping,
                    });
                }
                Content::Picture(p) if p.width > 0 && p.height > 0 => {
                    let number = s.next;
                    s.next += 1;
                    let (n, resource, picture) = self.layer(s, parent, layer, p)?;
                    if let Some(images) = s.partners.remove(&number) {
                        for image in images {
                            self.new_picture(s, image, n, p, resource, &picture)?;
                        }
                        continue;
                    }
                    let guid = self.model_image(s, layer, p, n, resource, &picture)?;
                    let mode = blend_mode(layer, notes);
                    let node = self.mesh(layer, p, mode, guid, resource, &picture)?;
                    out.push(Made::Mesh {
                        node,
                        clipping: layer.clipping,
                    });
                }
                Content::Picture(_) => {}
            }
        }
        Ok(out)
    }

    /// Put finished objects into a part and into their tables.
    pub(crate) fn settle_in(&mut self, part: Node, made: &[Made]) -> Result<(), Error> {
        for m in made {
            let table = match m {
                Made::Mesh { .. } => "drawableSourceSet",
                Made::Part { .. } => "partSourceSet",
            };
            self.add_source(table, m.node())?;
            self.put_in_part(m.node(), part, usize::MAX)?;
        }
        Ok(())
    }

    /// An id from the name of a layer.
    pub(crate) fn id_from(&self, name: &str, stem: &str, last: &str) -> String {
        let mut used = self.used_ids();
        used.extend(self.pending.iter().cloned());
        let usable = match stem {
            "Part" => is_valid_id(name),
            _ => name.is_ascii() && !name.is_empty(),
        };
        let wanted = if usable { name } else { stem };
        // Names that cannot be ids at all count from another start.
        if is_valid_id(wanted) {
            return next_free(wanted, &used);
        }
        let more = (0..).map(|n| format!("{last}{n}"));
        let mut all = std::iter::once(last.to_owned()).chain(more);
        all.find(|id| !used.contains(id))
            .expect("there is always another number")
    }

    /// The layer itself; also returns the object of its picture.
    pub(crate) fn layer(
        &mut self,
        s: &mut Source,
        parent: Node,
        layer: &Layer,
        p: &l2d_psd::Picture,
    ) -> Result<(Node, Node, Picture), Error> {
        let picture = Picture {
            width: p.width,
            height: p.height,
            pixels: p.pixels.clone(),
        };
        let resource = self.add_picture(&picture)?;
        let blend = self.blend(s, layer.blend)?;
        let options = self.options()?;
        let (small, large) = (self.add_icon(&picture, 16)?, self.add_icon(&picture, 64)?);
        let names = [
            ("blend", blend),
            ("options", options),
            ("image", s.image),
            ("parent", parent),
            ("resource", resource),
            ("small", small),
            ("large", large),
        ];
        let text = format!(
            r#"<CLayer><ACImageLayer xs.n="super">{}</ACImageLayer><CImageResource xs.n="imageResource" xs.ref="resource" />
<CRect xs.n="boundsOnImageDoc"><i xs.n="x">{}</i><i xs.n="y">{}</i><i xs.n="width">{}</i><i xs.n="height">{}</i></CRect>
{}<CImageIcon xs.n="icon16" xs.ref="small" /><CImageIcon xs.n="icon64" xs.ref="large" />
<linked_map xs.n="layerInfo" count="0" keyType="string" /><hash_map xs.n="_optionOfIOption" xs.ref="options" /></CLayer>"#,
            Self::layer_entry(layer, true),
            p.x,
            p.y,
            p.width,
            p.height,
            Self::identifier(layer),
        );
        let n = self.build(&text, &names)?;
        self.append(parent, "_children", n)?;
        s.entries.push(n);
        Ok((n, resource, picture))
    }

    /// The picture of a layer the way meshes use it: with a small filter that
    /// picks the layer from the file that was imported last.
    pub(crate) fn model_image(
        &mut self,
        s: &mut Source,
        layer: &Layer,
        p: &l2d_psd::Picture,
        node: Node,
        resource: Node,
        picture: &Picture,
    ) -> Result<Node, Error> {
        let guid = self.new_guid("CModelImageGuid");
        let set = self.o.add(Object::new("ModelImageFilterSet"));
        let selector = self.o.add(Object::new("FilterInstance"));
        let filter = self.o.add(Object::new("FilterInstance"));
        let connector = self.o.add(Object::new("FilterOutputValueConnector"));
        let instance = |n: u8| format!(r#"<FilterInstanceId idstr="filter{n}" />"#);
        let (id0, id1) = (
            self.build(&instance(0), &[])?,
            self.build(&instance(1), &[])?,
        );
        let id =
            |field: &str, id: &str| format!(r#"<FilterValueId xs.n="{field}" idstr="{id}" />"#);
        let value = |field: &str, key: &str, name: &str| {
            format!(
                r#"<FilterValue xs.n="{field}"><s xs.n="name">{name}</s>{}<null xs.n="defaultValueInitializer" /></FilterValue>"#,
                id("id", key)
            )
        };
        let names = [
            ("set", set),
            ("selector", selector),
            ("filter", filter),
            ("connector", connector),
            ("id0", id0),
            ("id1", id1),
        ];
        let text = format!(
            r#"<FilterOutputValueConnector><AValueConnector xs.n="super" /><FilterInstance xs.n="instance" xs.ref="selector" />
{}{}</FilterOutputValueConnector>"#,
            id("id", "ilf_outputLayerData"),
            value("valueDef", "ilf_outputLayerData", "Select Layer"),
        );
        self.fill(connector, &text, &names)?;

        let input = |key: &str, from: &str| {
            format!(
                r#"<entry>{}<EnvValueConnector xs.n="value"><AValueConnector xs.n="super" />{}</EnvValueConnector></entry>"#,
                id("key", key),
                id("envValueId", from)
            )
        };
        let text = format!(
            r#"<FilterInstance filterName="CLayerSelector">
<StaticFilterDefGuid xs.n="filterDefGuid" uuid="5e9fe1ea-0ec3-4d68-a5fa-018fc7abe301" note="CLayerSelector" />
<null xs.n="filterDef" /><FilterInstanceId xs.n="filterId" xs.ref="id0" />
<hash_map xs.n="inputConnectors" count="2">{}{}</hash_map>
<hash_map xs.n="outputConnectors" count="1"><entry>{}<FilterOutputValueConnector xs.n="value" xs.ref="connector" /></entry></hash_map>
<ModelImageFilterSet xs.n="ownerFilterSet" xs.ref="set" /></FilterInstance>"#,
            input("ilf_inputLayerData", "mi_input_layerInputData"),
            input("ilf_currentImageGuid", "mi_currentImageGuid"),
            id("key", "ilf_outputLayerData"),
        );
        self.fill(selector, &text, &names)?;
        let text = format!(
            r#"<FilterInstance filterName="CLayerFilter">
<StaticFilterDefGuid xs.n="filterDefGuid" uuid="4083cd1f-40ba-4eda-8400-379019d55ed8" note="CLayerFilter" />
<null xs.n="filterDef" /><FilterInstanceId xs.n="filterId" xs.ref="id1" />
<hash_map xs.n="inputConnectors" count="1"><entry>{}<FilterOutputValueConnector xs.n="value" xs.ref="connector" /></entry></hash_map>
<hash_map xs.n="outputConnectors" count="0" keyType="string" />
<ModelImageFilterSet xs.n="ownerFilterSet" xs.ref="set" /></FilterInstance>"#,
            id("key", "ilf_inputLayer"),
        );
        self.fill(filter, &text, &names)?;

        let link = |key: &str, name: &str, to: &str, inner: &str, inner_name: &str| {
            format!(
                r#"<entry>{}<EnvConnection xs.n="value">{}<FilterInstance xs.n="filter" xs.ref="{to}" />{}</EnvConnection></entry>"#,
                id("key", key),
                value("_envValueDef", key, name),
                value("filterValueDef", inner, inner_name),
            )
        };
        let text = format!(
            r#"<ModelImageFilterSet><FilterSet xs.n="super">
<linked_map xs.n="filterMap" count="2">
<entry><FilterInstanceId xs.n="key" xs.ref="id0" /><FilterInstance xs.n="value" xs.ref="selector" /></entry>
<entry><FilterInstanceId xs.n="key" xs.ref="id1" /><FilterInstance xs.n="value" xs.ref="filter" /></entry></linked_map>
<linked_map xs.n="_externalInputs" count="2">{}{}</linked_map>
<linked_map xs.n="_externalOutputs" count="2">{}{}</linked_map>
</FilterSet></ModelImageFilterSet>"#,
            link(
                "mi_input_layerInputData",
                "Import Layer",
                "selector",
                "ilf_inputLayerData",
                "Import Layer selection"
            ),
            link(
                "mi_currentImageGuid",
                "Current GUID",
                "selector",
                "ilf_currentImageGuid",
                "GUID of Selected Source Image"
            ),
            link(
                "mi_output_image",
                "Output image",
                "filter",
                "ilf_outputImageRes",
                "Output Image (Resource Format)"
            ),
            link(
                "mi_output_transform",
                "Layer to canvas",
                "filter",
                "ilf_outputTransform",
                "Layer to canvas"
            ),
        );
        self.fill(set, &text, &names)?;

        let icon = self.add_icon(picture, 16)?;
        let now = s.now;
        let text = format!(
            r#"<CModelImage modelImageVersion="0"><CModelImageGuid xs.n="guid" xs.ref="guid" /><s xs.n="name">{}</s>
<ModelImageFilterSet xs.n="inputFilter" xs.ref="set" />
<ModelImageFilterEnv xs.n="inputFilterEnv"><FilterEnv xs.n="super"><null xs.n="parentEnv" />
<hash_map xs.n="envValues" count="2">
<entry>{}<EnvValueSet xs.n="value">{}<CLayeredImageGuid xs.n="value" xs.ref="file" /><l xs.n="updateTimeMs">{now}</l></EnvValueSet></entry>
<entry>{}<EnvValueSet xs.n="value">{}<CLayerSelectorMap xs.n="value"><linked_map xs.n="_imageToLayerInput" count="1">
<entry><CLayeredImageGuid xs.n="key" xs.ref="file" /><array_list xs.n="value" count="1"><CLayerInputData>
<CLayer xs.n="layer" xs.ref="layer" />{IDENTITY_AFFINE}<null xs.n="clippingOnTexturePx" /></CLayerInputData></array_list></entry>
</linked_map></CLayerSelectorMap><l xs.n="updateTimeMs">{now}</l></EnvValueSet></entry>
</hash_map></FilterEnv></ModelImageFilterEnv>
<CImageResource xs.n="_filteredImage" xs.ref="resource" /><CImageIcon xs.n="icon16" xs.ref="icon" />
<CAffine xs.n="_materialLocalToCanvasTransform" m00="1.0" m01="0.0" m02="{}" m10="0.0" m11="1.0" m12="{}" />
<CModelImageGroup xs.n="_group" xs.ref="group" />
<carray_list xs.n="linkedRawImageGuids" count="1"><CLayeredImageGuid xs.ref="file" /></carray_list>
<CCachedImageManager xs.n="cachedImageManager"><CachedImageType xs.n="defaultCacheType" v="SCALE_1" />
<CImageResource xs.n="rawImage" xs.ref="resource" /><array_list xs.n="cachedImages" count="0" /><i xs.n="requiredMipmapLevel">64</i></CCachedImageManager>
<s xs.n="memo" /></CModelImage>"#,
            escape(&layer.name),
            id("key", "mi_currentImageGuid"),
            id("id", "mi_currentImageGuid"),
            id("key", "mi_input_layerInputData"),
            id("id", "mi_input_layerInputData"),
            java_f32(p.x as f32),
            java_f32(p.y as f32),
        );
        let names = [
            ("guid", guid),
            ("set", set),
            ("file", s.guid),
            ("layer", node),
            ("resource", resource),
            ("icon", icon),
            ("group", s.group),
        ];
        let n = self.build(&text, &names)?;
        s.model_images.push(n);
        Ok(guid)
    }

    /// A texture for a picture that fills a part of it.
    pub(crate) fn texture(
        &mut self,
        name: &str,
        resource: Node,
        [x, y]: [f32; 2],
    ) -> Result<Node, Error> {
        let texture = self.o.add(Object::new("GTexture2D"));
        let text = format!(
            r#"<GTexture2D><GTexture xs.n="super"><s xs.n="name">{}</s><WrapMode xs.n="wrapMode" v="CLAMP_TO_BORDER" />
<FilterMode xs.n="filterMode"><GTexture2D xs.n="owner" xs.ref="texture" /><MinFilter xs.n="minFilter" v="LINEAR_MIPMAP_LINEAR" />
<MagFilter xs.n="magFilter" v="LINEAR" /></FilterMode><GTextureGuid xs.n="guid" uuid="{}" note="(no debug info)" />
<Anisotropy xs.n="anisotropy" v="ON" /></GTexture><CImageResource xs.n="srcImageResource" xs.ref="resource" />
<CAffine xs.n="transformImageResource01toLogical01" m00="{}" m01="0.0" m02="0.0" m10="0.0" m11="{}" m12="0.0" />
<i xs.n="mipmapLevel">64</i><b xs.n="isPremultiplied">true</b></GTexture2D>"#,
            escape(name),
            random_uuid(),
            java_f32(x),
            java_f32(y),
        );
        self.fill(
            texture,
            &text,
            &[("texture", texture), ("resource", resource)],
        )?;
        Ok(texture)
    }

    /// The first mesh of a layer: a rectangle.
    pub(crate) fn mesh(
        &mut self,
        layer: &Layer,
        p: &l2d_psd::Picture,
        mode: &str,
        image: Node,
        resource: Node,
        picture: &Picture,
    ) -> Result<Node, Error> {
        let id = self.id_from(&layer.name, "ArtMesh", "ArtMesh");
        let (x0, y0) = (p.x as f32, p.y as f32);
        let (w, h) = (p.width as f32, p.height as f32);
        let (left, top) = (x0 - MARGIN, y0 - MARGIN);
        let (right, bottom) = (x0 + w + MARGIN, y0 + h + MARGIN);
        let points = [right, top, left, top, right, bottom, left, bottom];
        // Textures have sides that are multiples of 64.
        let full = |n: usize| n.next_multiple_of(64) as f32;
        let (cw, ch) = (full(p.width), full(p.height));
        let uvs = std::array::from_fn::<f32, 8, _>(|i| match i % 2 {
            0 => (points[i] - x0) / cw,
            _ => (points[i] - y0) / ch,
        });
        let words = |v: &[f32]| {
            let v: Vec<String> = v.iter().map(|v| java_f32(*v)).collect();
            v.join(" ")
        };
        let (points, uvs) = (words(&points), words(&uvs));
        let (form, guid) = (self.new_guid("CFormGuid"), self.new_guid("CDrawableGuid"));
        let owner = self.o.add(Object::new("CArtMeshSource"));
        let inputs = self.o.add(Object::new("CTextureInputExtension"));
        let input = self.o.add(Object::new("CTextureInput_ModelImage"));
        let (large, small) = (self.add_icon(picture, 32)?, self.add_icon(picture, 16)?);
        let texture = self.texture(&layer.name, resource, [w / cw, h / ch])?;
        let names = [
            ("form", form),
            ("guid", guid),
            ("owner", owner),
            ("inputs", inputs),
            ("input", input),
            ("texture", texture),
            ("resource", resource),
            ("modelImage", image),
            ("large", large),
            ("small", small),
        ];
        let extension = || {
            format!(
                r#"<ACExtension xs.n="super"><CExtensionGuid xs.n="guid" uuid="{}" note="(no debug info)" />
<CArtMeshSource xs.n="_owner" xs.ref="owner" /></ACExtension>"#,
                random_uuid()
            )
        };
        let text = format!(
            r#"<CTextureInputExtension>{}<carray_list xs.n="_textureInputs" count="1"><CTextureInput_ModelImage xs.ref="input" /></carray_list>
<CTextureInput_ModelImage xs.n="currentTextureInputData" xs.ref="input" /></CTextureInputExtension>"#,
            extension()
        );
        self.fill(inputs, &text, &names)?;
        let affine = IDENTITY_AFFINE.replace("\"affine\"", "\"optionalTransformOnCanvas\"");
        let text = format!(
            r#"<CTextureInput_ModelImage><ACTextureInput xs.n="super">{affine}<CTextureInputExtension xs.n="_owner" xs.ref="inputs" /></ACTextureInput>
<CModelImageGuid xs.n="_modelImageGuid" xs.ref="modelImage" /></CTextureInput_ModelImage>"#
        );
        self.fill(input, &text, &names)?;

        let extensions = format!(
            r#"<carray_list xs.n="_extensions" count="3">
<CEditableMeshExtension>{}<GEditableMesh2 xs.n="editableMesh" nextPointUid="4" useDelaunayTriangulation="true">
<float-array xs.n="point" count="8">{points}</float-array><byte-array xs.n="pointPriority" count="4">10 10 10 10</byte-array>
<short-array xs.n="edge" count="10">0 1 0 2 1 3 2 3 1 2</short-array><byte-array xs.n="edgePriority" count="5">30 30 30 30 10</byte-array>
<int-array xs.n="pointUid" count="4">0 1 2 3</int-array><GEditableMeshGuid xs.n="meshGuid" uuid="{}" note="(no debug info)" />
<CoordType xs.n="coordType"><s xs.n="coordName">Basic Coord</s></CoordType></GEditableMesh2><b xs.n="isLocked">false</b></CEditableMeshExtension>
<CTextureInputExtension xs.ref="inputs" />
<CMeshGeneratorExtension>{}<MeshGenerateSetting xs.n="meshGenerateSetting"><i xs.n="polygonOuterDensity">100</i>
<i xs.n="polygonInnerDensity">100</i><i xs.n="polygonMargin">20</i><i xs.n="polygonInnerMargin">20</i><i xs.n="polygonMinMargin">5</i>
<i xs.n="polygonMinBoundsPt">5</i><i xs.n="thresholdAlpha">0</i></MeshGenerateSetting></CMeshGeneratorExtension>
</carray_list>"#,
            extension(),
            random_uuid(),
            extension(),
        );
        let base = base(&layer.name)
            .replace(
                r#"<carray_list xs.n="_extensions" count="0" />"#,
                &extensions,
            )
            .replace(
                r#"<b xs.n="isVisible">true</b>"#,
                &format!(r#"<b xs.n="isVisible">{}</b>"#, layer.visible),
            );
        let opacity = java_f32(f32::from(layer.opacity) / 255.0);
        let look = LOOK.replacen("1.0", &opacity, 1);
        let text = format!(
            r#"<CArtMeshSource><ACDrawableSource xs.n="super">{base}<CDrawableId xs.n="id" idstr="{id}" />
<CDrawableGuid xs.n="guid" xs.ref="guid" /><CDeformerGuid xs.n="targetDeformerGuid" uuid="{ROOT_DEFORMER}" note="ROOT" />
<carray_list xs.n="clipGuidList" count="0" /><b xs.n="invertClippingMask">false</b>
<CImageIcon xs.n="icon32" xs.ref="large" /><CImageIcon xs.n="icon16" xs.ref="small" /></ACDrawableSource>
<int-array xs.n="indices" count="6">1 0 2 2 3 1</int-array>
<carray_list xs.n="keyforms" count="1"><CArtMeshForm><ACDrawableForm xs.n="super">{}<i xs.n="drawOrder">500</i>{look}
<CoordType xs.n="coordType"><s xs.n="coordName">Canvas</s></CoordType></ACDrawableForm>
<float-array xs.n="positions" count="8">{points}</float-array></CArtMeshForm></carray_list>
<float-array xs.n="positions" count="8">{points}</float-array><float-array xs.n="uvs" count="8">{uvs}</float-array>
<GTexture2D xs.n="texture" xs.ref="texture" /><ColorComposition xs.n="colorComposition" v="{mode}" />
<b xs.n="culling">false</b><TextureState xs.n="textureState" v="MODEL_IMAGE" /><s xs.n="userData" />
<AlphaComposition xs.n="alphaComposition" v="OVER" /></CArtMeshSource>"#,
            form_base("CArtMeshSource"),
        );
        self.fill(owner, &text, &names)?;
        self.pending.push(id);
        Ok(owner)
    }

    pub(crate) fn layered_image(
        &mut self,
        s: &Source,
        root: Node,
        psd: &Document,
        how: &Import,
    ) -> Result<(), Error> {
        let names = [("image", s.image), ("guid", s.guid), ("root", root)];
        let file = escape(&how.file);
        let text = format!(
            r#"<CLayeredImage><s xs.n="name">{file}</s><s xs.n="memo" /><i xs.n="width">{}</i><i xs.n="height">{}</i>
<file xs.n="psdFile">{file}</file><s xs.n="description" /><CLayeredImageGuid xs.n="guid" xs.ref="guid" /><null xs.n="psdBytes" />
<l xs.n="psdFileLastModified">{}</l><CLayerGroup xs.n="_rootLayer" xs.ref="root" />
<LayerSet xs.n="layerSet"><CLayeredImage xs.n="_layeredImage" xs.ref="image" /><carray_list xs.n="_layerEntryList" count="0" /></LayerSet>
<null xs.n="icon16" /><null xs.n="icon64" /></CLayeredImage>"#,
            psd.width, psd.height, s.now,
        );
        self.fill(s.image, &text, &names)?;
        let set = self.need(s.image, "layerSet")?;
        self.set_list(set, "_layerEntryList", s.entries.clone())?;
        let text = format!(
            r#"<LayeredImageWrapper><CLayeredImage xs.n="image" xs.ref="image" /><l xs.n="importedTimeMSec">{0}</l>
<l xs.n="lastModifiedTimeMSec">{0}</l><b xs.n="isReplaced">false</b></LayeredImageWrapper>"#,
            s.now
        );
        let wrapper = self.build(&text, &names)?;
        let textures = self.need(self.model, "textureManager")?;
        self.append(textures, "_rawImages", wrapper)
    }

    /// The group of the pictures that meshes use.
    pub(crate) fn image_group(&mut self, s: &Source, how: &Import) -> Result<(), Error> {
        let text = format!(
            r#"<CModelImageGroup><s xs.n="memo" /><s xs.n="groupName">{}</s>
<carray_list xs.n="_linkedRawImageGuids" count="1"><CLayeredImageGuid xs.ref="guid" /></carray_list>
<carray_list xs.n="_modelImages" count="0" /></CModelImageGroup>"#,
            escape(&how.name)
        );
        self.fill(s.group, &text, &[("guid", s.guid)])?;
        self.set_list(s.group, "_modelImages", s.model_images.clone())?;
        let textures = self.need(self.model, "textureManager")?;
        self.append(textures, "_modelImageGroups", s.group)
    }

    /// Give clipping layers the next one below as a mask that does not clip
    /// itself; for a group, all meshes in it.
    pub(crate) fn clip(&mut self, made: &[Made], notes: &mut Vec<String>) -> Result<(), Error> {
        for (i, m) in made.iter().enumerate() {
            let clipping = match m {
                Made::Mesh { clipping, .. } => *clipping,
                Made::Part {
                    inside, clipping, ..
                } => {
                    self.clip(inside, notes)?;
                    *clipping
                }
            };
            if !clipping {
                continue;
            }
            let below = made[i + 1..].iter().find(|b| {
                matches!(
                    b,
                    Made::Mesh {
                        clipping: false,
                        ..
                    } | Made::Part {
                        clipping: false,
                        ..
                    }
                )
            });
            let Some(below) = below else {
                let name = self.text(m.node(), "localName").unwrap_or_default();
                notes.push(format!("{name} has nothing below it to clip to"));
                continue;
            };
            let (mut masks, mut meshes) = (Vec::new(), Vec::new());
            below.meshes(&mut masks);
            m.meshes(&mut meshes);
            let guids: Vec<Node> = masks
                .into_iter()
                .map(|n| self.need(n, "guid"))
                .collect::<Result<_, _>>()?;
            for n in meshes {
                self.set_list(n, "clipGuidList", guids.clone())?;
            }
        }
        Ok(())
    }
}

/// The number of a layer the way projects write it.
pub(crate) fn id_text(id: u32) -> String {
    let [a, b, c, d] = id.to_be_bytes();
    format!("{a:02X}-{b:02X}-{c:02X}-{d:02X}")
}

/// How a mesh is drawn on what is below, from the blend mode of its layer.
fn blend_mode(layer: &Layer, notes: &mut Vec<String>) -> &'static str {
    let mode = BLENDS.iter().find(|(k, ..)| **k == layer.blend);
    match mode.map(|(.., m)| *m).filter(|m| !m.is_empty()) {
        Some(m) => m,
        None => {
            let key = String::from_utf8_lossy(&layer.blend);
            notes.push(format!(
                "the layer {} is drawn normally, not as {key}",
                layer.name
            ));
            "NORMAL"
        }
    }
}

const IDENTITY_AFFINE: &str =
    r#"<CAffine xs.n="affine" m00="1.0" m01="0.0" m02="0.0" m10="0.0" m11="1.0" m12="0.0" />"#;
