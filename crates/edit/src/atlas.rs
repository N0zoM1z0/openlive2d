//! Texture atlases: which picture lies where, and the finished textures.

use std::collections::{HashMap, HashSet};

use l2d_project::affine::Affine;
use l2d_project::texture::Picture;
use l2d_xml::{Node, Object, java_f32};

use crate::draw::Sheet;
use crate::layout::{Item, Rules, layout};
use crate::templates::escape;
use crate::{Editor, Error, fail};

/// How to make a texture atlas.
#[derive(Debug, Clone, PartialEq)]
pub struct Atlas {
    pub name: Option<String>,
    /// Without a size: as large as needed, at most 4096.
    pub size: Option<[i32; 2]>,
    pub margin: i32,
    /// Size of the pictures on the atlas; without it they fill it.
    pub scale: Option<f32>,
    pub rotate: bool,
    /// Meshes and parts whose pictures go there; without them all that can be
    /// seen and is on no atlas yet.
    pub objects: Option<Vec<String>>,
}

impl Default for Atlas {
    fn default() -> Self {
        Atlas {
            name: None,
            size: None,
            margin: 3,
            scale: None,
            rotate: true,
            objects: None,
        }
    }
}

/// What came out.
#[derive(Debug, Clone, PartialEq)]
pub struct Made {
    pub name: String,
    pub size: [i32; 2],
    pub scale: f32,
    pub pictures: usize,
    /// Names of pictures that did not fit.
    pub left_out: Vec<String>,
}

/// The picture of a layer with what its meshes need of it.
struct Image {
    node: Node,
    guid: String,
    to_canvas: Affine,
    item: Item,
}

pub(crate) fn affine_text(name: &str, t: &Affine) -> String {
    let v = [t.m00, t.m01, t.m02, t.m10, t.m11, t.m12].map(|v| java_f32(v as f32));
    let [a, b, c, d, e, f] = v;
    format!(
        r#"<CAffine xs.n="{name}" m00="{a}" m01="{b}" m02="{c}" m10="{d}" m11="{e}" m12="{f}" />"#
    )
}

const SIZES: [i32; 10] = [32, 64, 128, 256, 512, 1024, 2048, 4096, 8192, 16384];

impl Editor {
    fn textures(&self) -> Result<Node, Error> {
        self.need(self.model, "textureManager")
    }

    pub fn has_atlases(&self) -> bool {
        !self.atlases().is_empty()
    }

    pub(crate) fn atlases(&self) -> Vec<Node> {
        self.table("textureManager", "_textureAtlases")
    }

    pub(crate) fn meshes(&self) -> Vec<Node> {
        let mut all = self.table("drawableSourceSet", "_sources");
        all.retain(|n| self.tag(*n) == "CArtMeshSource");
        all
    }

    /// Meshes that can be seen, outside of sketches.
    pub(crate) fn shown_meshes(&self) -> Vec<Node> {
        let parts: HashMap<&str, Node> = self
            .table("partSourceSet", "_sources")
            .into_iter()
            .map(|p| (self.guid(p, "guid"), p))
            .collect();
        let shown = |n: &Node| {
            let mut at = Some(*n);
            for _ in 0..=parts.len() {
                let Some(x) = at else { return true };
                if !self.flag(x, "isVisible") || self.flag(x, "isSketch") {
                    return false;
                }
                at = parts.get(self.guid(x, "parentGuid")).copied();
            }
            true
        };
        self.meshes().into_iter().filter(shown).collect()
    }

    /// Meshes among some objects, also inside of parts.
    pub(crate) fn meshes_in(&self, ids: &[String]) -> Result<Vec<Node>, Error> {
        let mut stack: Vec<Node> = Vec::new();
        for id in ids {
            stack.push(self.thing(id)?);
        }
        let mut inside: HashSet<String> = HashSet::new();
        while let Some(n) = stack.pop() {
            if !inside.insert(self.guid(n, "guid").to_owned()) {
                continue;
            }
            for c in self.items(n, "_childGuids") {
                let guid = self.o[c].attr("uuid").unwrap_or_default();
                let mut all = self.things().into_iter();
                stack.extend(all.find(|t| self.guid(*t, "guid") == guid));
            }
        }
        let mut all = self.meshes();
        all.retain(|m| inside.contains(self.guid(*m, "guid")));
        Ok(all)
    }

    fn used_images(&self, meshes: &[Node]) -> HashSet<String> {
        let inputs = meshes.iter().filter_map(|m| self.image_input(*m));
        inputs
            .map(|i| self.guid(i, "_modelImageGuid").to_owned())
            .collect()
    }

    /// The box of all meshes that use a picture, in pixels of the picture.
    pub(crate) fn area(
        &self,
        guid: &str,
        to_canvas: &Affine,
        size: [f64; 2],
    ) -> Result<[f32; 4], Error> {
        let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
        for m in self.meshes() {
            let Some(input) = self.image_input(m) else {
                continue;
            };
            if self.guid(input, "_modelImageGuid") != guid {
                continue;
            }
            let place = self
                .affine(input, "optionalTransformOnCanvas")?
                .after(to_canvas);
            let Some(back) = place.inverse() else {
                continue;
            };
            for p in self.floats(self.need(m, "positions")?).as_chunks::<2>().0 {
                let q = back.apply_f64(p.map(f64::from));
                for k in 0..2 {
                    lo[k] = lo[k].min(q[k]);
                    hi[k] = hi[k].max(q[k]);
                }
            }
        }
        if lo[0] > hi[0] {
            return Ok([0.0, 0.0, size[0] as f32, size[1] as f32]);
        }
        Ok([lo[0], lo[1], hi[0] - lo[0], hi[1] - lo[1]].map(|v| v as f32))
    }

    /// Put the pictures of meshes on a new texture, and let the meshes use it.
    pub fn create_atlas(&mut self, a: &Atlas) -> Result<Made, Error> {
        for v in a.size.into_iter().flatten() {
            if !SIZES.contains(&v) {
                return fail("the sides of an atlas are powers of two, 32 to 16384");
            }
        }
        if !(0..=50).contains(&a.margin) {
            return fail("the margin lies between 0 and 50");
        }
        if a.scale.is_some_and(|s| !(0.01..=1.0).contains(&s)) {
            return fail("the scale lies between 0.01 and 1");
        }
        let meshes = match &a.objects {
            Some(ids) => self.meshes_in(ids)?,
            None => self.shown_meshes(),
        };
        let used = self.used_images(&meshes);
        let mut elsewhere: HashSet<String> = HashSet::new();
        for atlas in self.atlases() {
            let entries = self.items(atlas, "modelImages").into_iter();
            elsewhere.extend(entries.map(|e| self.guid(e, "modelImageGuid").to_owned()));
        }
        let mut images = Vec::new();
        for node in self.model_images() {
            let guid = self.guid(node, "guid").to_owned();
            if !used.contains(&guid) || elsewhere.contains(&guid) {
                continue;
            }
            let picture = self.need(node, "_filteredImage")?;
            let size = [
                self.number(picture, "width")?,
                self.number(picture, "height")?,
            ];
            let to_canvas = self.affine(node, "_materialLocalToCanvasTransform")?;
            let area = self.area(&guid, &to_canvas, size)?;
            images.push(Image {
                node,
                guid,
                to_canvas,
                item: Item { size, area },
            });
        }
        if images.is_empty() {
            return fail("there is no picture to put on an atlas");
        }

        let (items, images): (Vec<Item>, Vec<_>) = images
            .into_iter()
            .map(|i| (i.item, (i.node, i.guid, i.to_canvas)))
            .unzip();
        let rules = |[w, h]: [i32; 2]| Rules {
            width: w.into(),
            height: h.into(),
            margin: a.margin.into(),
            scale: a.scale.map(f64::from),
            rotate: a.rotate,
        };
        let fits = |(places, scale): &(Vec<Option<Affine>>, f64)| {
            places.iter().all(Option::is_some) && (a.scale.is_some() || *scale == 1.0)
        };
        let sizes: Vec<[i32; 2]> = match a.size {
            Some(s) => vec![s],
            None => SIZES[4..8].iter().map(|s| [*s; 2]).collect(),
        };
        let mut found = None;
        for size in sizes {
            let made = layout(&items, &rules(size));
            let good = fits(&made);
            found = Some((size, made));
            if good {
                break;
            }
        }
        let ([width, height], (places, scale)) = found.ok_or_else(|| Error("no size".into()))?;

        // The picture, and a list of what is on it.
        let count = self.atlases().len();
        let name = a
            .name
            .clone()
            .unwrap_or_else(|| format!("Texture{}", count + 1));
        let mut sheet = Sheet::new(width as usize, height as usize);
        let mut entries = Vec::new();
        let mut left_out = Vec::new();
        for ((node, _, to_canvas), place) in images.iter().zip(places) {
            let Some(place) = place else {
                left_out.push(self.text(*node, "name").unwrap_or_default().to_owned());
                continue;
            };
            let picture = self.picture(self.need(*node, "_filteredImage")?)?;
            sheet.draw(&picture, &place);
            entries.push((self.need(*node, "guid")?, *to_canvas, place));
        }
        let pictures = entries.len();
        self.new_atlas(&name, &sheet.finish(), &entries, false)?;
        self.use_atlases(&HashSet::new(), None)?;
        Ok(Made {
            name,
            size: [width, height],
            scale: scale as f32,
            pictures,
            left_out,
        })
    }

    /// An atlas with a finished picture. `entries` are the guids of the pictures
    /// on it, their places on the canvas and on the atlas. A fixed one keeps its
    /// picture whatever changes. Meshes do not use it yet.
    pub(crate) fn new_atlas(
        &mut self,
        name: &str,
        picture: &Picture,
        entries: &[(Node, Affine, Affine)],
        fixed: bool,
    ) -> Result<(), Error> {
        let atlas = self.o.add(Object::new("CTextureAtlas"));
        let mut list = Vec::new();
        for (guid, to_canvas, place) in entries {
            list.push(self.atlas_entry(atlas, *guid, to_canvas, place)?);
        }
        let resource = self.add_picture(picture)?;
        let guid = self.new_guid("CTextureAtlasGuid");
        let text = format!(
            r#"<CTextureAtlas><s xs.n="name">{}</s><i xs.n="width">{}</i><i xs.n="height">{}</i>
<CImageResource xs.n="cachedAtlasImage" xs.ref="resource" /><b xs.n="lockCachedAtlasImage">{fixed}</b>
<CTextureAtlasGuid xs.n="guid" xs.ref="guid" /><carray_list xs.n="modelImages" count="0" />
<CCachedImageManager xs.n="cachedImageManager"><CachedImageType xs.n="defaultCacheType" v="SCALE_1" />
<CImageResource xs.n="rawImage" xs.ref="resource" /><array_list xs.n="cachedImages" count="0" />
<i xs.n="requiredMipmapLevel">64</i></CCachedImageManager></CTextureAtlas>"#,
            escape(name),
            picture.width,
            picture.height,
        );
        self.fill(atlas, &text, &[("resource", resource), ("guid", guid)])?;
        self.set_list(atlas, "modelImages", list)?;
        let textures = self.textures()?;
        self.append(textures, "_textureAtlases", atlas)
    }

    /// The picture of an atlas, drawn anew from the pictures on it.
    pub fn draw_atlas(&self, name: &str) -> Result<Picture, Error> {
        self.draw_entries(self.atlas(name)?)
    }

    fn draw_entries(&self, atlas: Node) -> Result<Picture, Error> {
        let size: [usize; 2] = [self.number(atlas, "width")?, self.number(atlas, "height")?];
        let images: HashMap<String, Node> = self
            .model_images()
            .into_iter()
            .map(|n| (self.guid(n, "guid").to_owned(), n))
            .collect();
        let mut sheet = Sheet::new(size[0], size[1]);
        for e in self.items(atlas, "modelImages") {
            // Some projects list pictures that were deleted.
            let Some(image) = images.get(self.guid(e, "modelImageGuid")) else {
                continue;
            };
            let to_canvas = self.affine(*image, "_materialLocalToCanvasTransform")?;
            let back = self.affine(e, "atlasLocalToCanvasTransform")?.inverse();
            let back = back.ok_or_else(|| Error("a picture on an atlas has no size".into()))?;
            let picture = self.picture(self.need(*image, "_filteredImage")?)?;
            sheet.draw(&picture, &back.after(&to_canvas));
        }
        Ok(sheet.finish())
    }

    /// Pictures have changed: draw the atlases they are on again, and let the
    /// meshes use them.
    pub(crate) fn pictures_changed(&mut self, changed: &HashSet<String>) -> Result<(), Error> {
        for atlas in self.atlases() {
            let entries = self.items(atlas, "modelImages").into_iter();
            let mut guids = entries.map(|e| self.guid(e, "modelImageGuid"));
            // A locked atlas was painted by hand.
            if self.flag(atlas, "lockCachedAtlasImage") || !guids.any(|g| changed.contains(g)) {
                continue;
            }
            self.redraw_atlas(atlas)?;
        }
        self.use_atlases(changed, None)
    }

    pub(crate) fn redraw_atlas(&mut self, atlas: Node) -> Result<(), Error> {
        let picture = self.draw_entries(atlas)?;
        let resource = self.add_picture(&picture)?;
        self.o.set_field(atlas, "cachedAtlasImage", resource);
        if let Some(cache) = self.get(atlas, "cachedImageManager") {
            self.o.set_field(cache, "rawImage", resource);
            self.set_list(cache, "cachedImages", Vec::new())?;
        }
        Ok(())
    }

    pub(crate) fn atlas(&self, name: &str) -> Result<Node, Error> {
        let mut all = self.atlases().into_iter();
        all.find(|a| self.text(*a, "name") == Some(name))
            .ok_or_else(|| Error(format!("there is no atlas {name}")))
    }

    pub(crate) fn atlas_entry(
        &mut self,
        atlas: Node,
        image: Node,
        to_canvas: &Affine,
        place: &Affine,
    ) -> Result<Node, Error> {
        let back = place
            .inverse()
            .ok_or_else(|| Error("a picture has no size".into()))?;
        let t = to_canvas.after(&back);
        // For older programs the same in another form.
        let single = |p: [f64; 2]| place.apply_f64(p).map(|v| v as f32);
        let (o, u, v) = (single([0.0, 0.0]), single([1.0, 0.0]), single([0.0, 1.0]));
        let long = |p: [f32; 2]| (p[0] - o[0]).hypot(p[1] - o[1]);
        let angle = (u[1] - o[1]).atan2(u[0] - o[0]).to_degrees();
        let [x, y, sx, sy, angle] = [o[0], o[1], long(u), long(v), angle].map(java_f32);
        let to_canvas = affine_text("atlasLocalToCanvasTransform", &t);
        let text = format!(
            r#"<ModelImageEntry><CTextureAtlas xs.n="atlas" xs.ref="atlas" /><CModelImageGuid xs.n="modelImageGuid" xs.ref="image" />
{to_canvas}
<GTransform2 xs.n="materialLocalToAtlasTransform"><GVector2 xs.n="position"><f xs.n="x">{x}</f><f xs.n="y">{y}</f></GVector2>
<GVector2 xs.n="scale"><f xs.n="x">{sx}</f><f xs.n="y">{sy}</f></GVector2><f xs.n="eulerAngle">{angle}</f></GTransform2></ModelImageEntry>"#
        );
        self.build(&text, &[("atlas", atlas), ("image", image)])
    }

    /// Let every mesh use the atlas its picture is on, or the picture itself.
    /// Meshes with a changed picture get a new texture in any case.
    /// Bind the meshes to the atlases that have their pictures; with `only`
    /// just one of them.
    pub(crate) fn use_atlases(
        &mut self,
        changed: &HashSet<String>,
        only: Option<Node>,
    ) -> Result<(), Error> {
        struct Place {
            atlas: Node,
            guid: Node,
            to_canvas: Affine,
        }
        let mut places: HashMap<String, Place> = HashMap::new();
        let atlases = self.atlases();
        for atlas in &atlases {
            let guid = self.need(*atlas, "guid")?;
            for e in self.items(*atlas, "modelImages") {
                let to_canvas = self.affine(e, "atlasLocalToCanvasTransform")?;
                let image = self.guid(e, "modelImageGuid").to_owned();
                places.entry(image).or_insert(Place {
                    atlas: *atlas,
                    guid,
                    to_canvas,
                });
            }
        }
        // Meshes on the same atlas share its texture.
        let mut made: HashMap<Node, Node> = HashMap::new();
        for m in self.meshes() {
            if only.is_some_and(|o| o != m) {
                continue;
            }
            let Some(extension) = self.extension(m, "CTextureInputExtension") else {
                continue;
            };
            let Some(input) = self.image_input(m) else {
                continue;
            };
            self.retain(extension, "_textureInputs", |e, i| {
                e.tag(i) != "CTextureInput_TextureAtlasRegion"
            });
            let image = self.guid(input, "_modelImageGuid").to_owned();
            let extra = self.affine(input, "optionalTransformOnCanvas")?;
            let Some(place) = places.get(&image) else {
                if changed.contains(&image) {
                    self.set_constant(m, "textureState", "TextureState", "NO_TEXTURE_ATLAS");
                }
                self.use_picture(m, extension, input, &image, &extra)?;
                continue;
            };
            let own = affine_text("inputImageLocalToCanvasTransform", &place.to_canvas);
            let moved = affine_text("optionalTransformOnCanvas", &extra);
            let text = format!(
                r#"<CTextureInput_TextureAtlasRegion><ACTextureInput xs.n="super">{moved}
<CTextureInputExtension xs.n="_owner" xs.ref="owner" /></ACTextureInput>
<CTextureAtlasGuid xs.n="textureAtlasGuid" xs.ref="guid" />{own}</CTextureInput_TextureAtlasRegion>"#
            );
            let region = self.build(&text, &[("owner", extension), ("guid", place.guid)])?;
            self.append(extension, "_textureInputs", region)?;
            self.o
                .set_field(extension, "currentTextureInputData", region);
            let resource = self.need(place.atlas, "cachedAtlasImage")?;
            let texture = match made.get(&place.atlas) {
                Some(t) => *t,
                None => {
                    let name = self
                        .text(place.atlas, "name")
                        .unwrap_or_default()
                        .to_owned();
                    let t = self.texture(&name, resource, [1.0, 1.0])?;
                    made.insert(place.atlas, t);
                    t
                }
            };
            self.o.set_field(m, "texture", texture);
            self.set_constant(m, "textureState", "TextureState", "TEXTURE_ATLAS");
            let size = [
                self.number(resource, "width")?,
                self.number(resource, "height")?,
            ];
            self.set_uvs(m, size, &extra.after(&place.to_canvas))?;
        }
        let textures = self.textures()?;
        self.set_flag(textures, "isTextureInputModelImageMode", atlases.is_empty());
        Ok(())
    }

    /// Texture coordinates for points on a picture of this size.
    fn set_uvs(&mut self, m: Node, size: [f64; 2], to_canvas: &Affine) -> Result<(), Error> {
        let back = to_canvas.inverse();
        let back = back.ok_or_else(|| Error(format!("{} has a flat texture", self.id(m))))?;
        let t = Affine::scale(1.0 / size[0], 1.0 / size[1]).after(&back);
        let points = self.floats(self.need(m, "positions")?);
        let uvs = points
            .as_chunks::<2>()
            .0
            .iter()
            .flat_map(|p| t.apply(p[0], p[1]));
        let uvs: Vec<f32> = uvs.collect();
        let uvs = self.new_floats(&uvs);
        self.o.set_field(m, "uvs", uvs);
        Ok(())
    }

    fn use_picture(
        &mut self,
        m: Node,
        extension: Node,
        input: Node,
        guid: &str,
        extra: &Affine,
    ) -> Result<(), Error> {
        self.o
            .set_field(extension, "currentTextureInputData", input);
        if self.constant(m, "textureState") == "MODEL_IMAGE" {
            return Ok(());
        }
        let mut images = self.model_images().into_iter();
        let Some(image) = images.find(|i| self.guid(*i, "guid") == guid) else {
            return Ok(());
        };
        let resource = self.need(image, "_filteredImage")?;
        let size: [usize; 2] = [
            self.number(resource, "width")?,
            self.number(resource, "height")?,
        ];
        let full = size.map(|v| v.next_multiple_of(64) as f64);
        let part = [0, 1].map(|k| (size[k] as f64 / full[k]) as f32);
        let name = self.text(image, "name").unwrap_or_default().to_owned();
        let texture = self.texture(&name, resource, part)?;
        self.o.set_field(m, "texture", texture);
        self.set_constant(m, "textureState", "TextureState", "MODEL_IMAGE");
        let place = extra.after(&self.affine(image, "_materialLocalToCanvasTransform")?);
        self.set_uvs(m, full, &place)
    }

    /// Take an atlas away; its meshes use the pictures of their layers again.
    pub fn delete_atlas(&mut self, name: &str) -> Result<(), Error> {
        let atlas = self.atlas(name)?;
        let textures = self.textures()?;
        self.retain(textures, "_textureAtlases", |_, a| a != atlas);
        self.use_atlases(&HashSet::new(), None)
    }

    /// Ids of everything drawn that can be seen, for scripts that want all.
    pub fn visible_meshes(&self) -> Vec<String> {
        let all = self.shown_meshes().into_iter();
        all.map(|n| self.id(n).to_owned()).collect()
    }
}
