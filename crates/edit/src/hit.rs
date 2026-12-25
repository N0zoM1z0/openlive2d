//! Hit areas: invisible rectangles that programs ask about clicks. Rules:
//! `docs/reverse-engineering/18-mesh-editing-and-rotation.md`, 1.7.

use std::collections::HashSet;

use l2d_project::texture::Picture;
use l2d_psd::{Content, Layer};
use l2d_xml::{Node, Object};

use crate::{Editor, Error, fail, is_valid_id};

/// The transparent picture all hit areas share has the same guid everywhere.
const EMPTY: &str = "cbd7484e-a8f6-4780-a09f-9b612c2e9a9d";
const NAME: &str = "Image for collision detection.";
/// The side of that picture, and the square that a mesh cuts out of it.
const SIDE: usize = 16;
const CUT: [f32; 2] = [6.84, 9.16];
/// Class and constant of the filters that only hand a value on.
const FILTER: &str = "1f08a61a-881d-49ac-8a64-ac3f76837f73";

#[derive(Debug, Clone, Default, PartialEq)]
pub struct HitArea {
    /// Without one `HitArea` and a number. Viewers go by this beginning.
    pub id: Option<String>,
    pub name: Option<String>,
    /// Left, top, width and height on the canvas.
    pub frame: Option<[f32; 4]>,
    /// Without a frame: the box around these objects, or the middle of the
    /// canvas.
    pub around: Vec<String>,
    /// The deformer it moves with.
    pub deformer: Option<String>,
    pub part: Option<String>,
}

impl Editor {
    /// Add a hit area. Returns its id.
    pub fn create_hit_area(&mut self, h: &HitArea) -> Result<String, Error> {
        let [x, y, w, height] = self.hit_frame(h)?;
        if !(w > 0.0 && height > 0.0) {
            return fail("a hit area needs a width and a height");
        }
        if let Some(id) = &h.id {
            if !is_valid_id(id) {
                return fail(format!("{id:?} cannot be an id"));
            }
            if self.used_ids().contains(id) {
                return fail(format!("there is a {id} already"));
            }
        }
        let part = match &h.part {
            Some(p) => {
                let n = self.thing(p)?;
                if !self.is_part(n) {
                    return fail(format!("{p} is no part"));
                }
                n
            }
            None => self.root_part()?,
        };
        if let Some(d) = &h.deformer {
            self.deformer(d)?;
        }

        let empty = Picture {
            width: SIDE,
            height: SIDE,
            pixels: vec![[0; 4]; SIDE * SIDE],
        };
        let image = self.empty_image(&empty)?;
        let (guid, resource) = (
            self.need(image, "guid")?,
            self.need(image, "_filteredImage")?,
        );
        let picture = l2d_psd::Picture {
            x: 0,
            y: 0,
            width: SIDE,
            height: SIDE,
            pixels: empty.pixels.clone(),
        };
        let name = h.name.as_deref().unwrap_or(NAME);
        let layer = Layer::new(name, Content::Picture(picture.clone()));
        let mesh = self.mesh(&layer, &picture, "NORMAL", guid, resource, &empty)?;
        self.pending.clear();
        let id = match &h.id {
            Some(id) => id.clone(),
            None => self.id_from("HitArea", "HitArea", "HitArea"),
        };
        let node = self.need(mesh, "id")?;
        self.o[node].set_attr("idstr", &id);

        // The rectangle in the picture is a small piece of its middle.
        let [low, high] = CUT;
        let rest = [high, low, low, low, high, high, low, high];
        // Textures have sides that are multiples of 64.
        let uvs = rest.map(|v| v / SIDE.next_multiple_of(64) as f32);
        let (right, bottom) = (x + w, y + height);
        let place = [right, y, x, y, right, bottom, x, bottom];
        for (field, values) in [("positions", rest), ("uvs", uvs)] {
            let list = self.new_floats(&values);
            self.o.set_field(mesh, field, list);
        }
        let editable = self.editable_mesh(mesh)?;
        let list = self.new_floats(&rest);
        self.o.set_field(editable, "point", list);
        for form in self.items(mesh, "keyforms") {
            self.put_points(form, &place);
            self.set_i32(form, "drawOrder", 1000);
        }
        self.add_source("drawableSourceSet", mesh)?;
        self.put_in_part(mesh, part, 0)?;
        // An atlas may have the picture already.
        self.use_atlases(&HashSet::new(), Some(mesh))?;
        if h.deformer.is_some() {
            self.set_deformer(&id, h.deformer.as_deref())?;
        }
        Ok(id)
    }

    fn hit_frame(&self, h: &HitArea) -> Result<[f32; 4], Error> {
        if let Some(f) = h.frame {
            return Ok(f);
        }
        if h.around.is_empty() {
            let canvas = self.need(self.model, "canvas")?;
            let w: f32 = self.number(canvas, "pixelWidth")?;
            let h: f32 = self.number(canvas, "pixelHeight")?;
            return Ok([w / 4.0, h / 4.0, w / 2.0, h / 2.0]);
        }
        let boxes = self.boxes(&h.around)?;
        let mut all = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
        for id in &h.around {
            let Some([x, y, w, h]) = boxes.get(id) else {
                return fail(format!("{id} has no place on the canvas"));
            };
            all = [
                all[0].min(*x),
                all[1].min(*y),
                all[2].max(x + w),
                all[3].max(y + h),
            ];
        }
        Ok([all[0], all[1], all[2] - all[0], all[3] - all[1]])
    }

    /// The transparent picture; made when there is none yet.
    fn empty_image(&mut self, empty: &Picture) -> Result<Node, Error> {
        let textures = self.need(self.model, "textureManager")?;
        let groups = self.items(textures, "_modelImageGroups");
        for g in &groups {
            let mut images = self.items(*g, "_modelImages").into_iter();
            if let Some(i) = images.find(|i| self.guid(*i, "guid") == EMPTY) {
                return Ok(i);
            }
        }
        let system = groups
            .into_iter()
            .find(|g| self.text(*g, "groupName") == Some("System"));
        let group = match system {
            Some(g) => g,
            None => {
                let g = self.build(
                    r#"<CModelImageGroup><s xs.n="memo" /><s xs.n="groupName">System</s>
<carray_list xs.n="_linkedRawImageGuids" count="0" /><carray_list xs.n="_modelImages" count="0" /></CModelImageGroup>"#,
                    &[],
                )?;
                self.append(textures, "_modelImageGroups", g)?;
                g
            }
        };
        let resource = self.add_picture(empty)?;
        let icon = self.add_icon(empty, 16)?;
        let set = self.o.add(Object::new("ModelImageFilterSet"));
        let place = self.build(
            r#"<CAffine m00="1.0" m01="0.0" m02="0.0" m10="0.0" m11="1.0" m12="0.0" />"#,
            &[],
        )?;
        let mut names = vec![
            ("set", set),
            ("image", resource),
            ("place", place),
            ("icon", icon),
            ("group", group),
        ];
        // One filter for the picture and one for its place.
        for (i, (key, name, value)) in [
            ("mi_output_image", "Image", "CImageResource"),
            ("mi_output_transform", "Transform", "CAffine"),
        ]
        .into_iter()
        .enumerate()
        {
            let id = self.build(&format!(r#"<FilterInstanceId idstr="filter{i}" />"#), &[])?;
            let key = self.build(&format!(r#"<FilterValueId idstr="{key}" />"#), &[])?;
            let def = self.build(
                &format!(
                    r#"<FilterValue><s xs.n="name">{name}</s><FilterValueId xs.n="id" xs.ref="key" /><null xs.n="defaultValueInitializer" /></FilterValue>"#
                ),
                &[("key", key)],
            )?;
            let from = ["image", "place"][i];
            let filter = self.build(
                &format!(
                    r#"<FilterInstance filterName="EmptyFilter"><FilterDefGuid xs.n="filterDefGuid" uuid="{FILTER}" note="(no debug info)" />
<EmptyFilter xs.n="filterDef"><AFilterDef xs.n="super"><s xs.n="filterName">EmptyFilter</s>
<carray_list xs.n="inputDefs" count="1"><FilterValue xs.ref="def" /></carray_list>
<carray_list xs.n="outputDefs" count="1"><FilterValue xs.ref="def" /></carray_list></AFilterDef></EmptyFilter>
<FilterInstanceId xs.n="filterId" xs.ref="id" />
<hash_map xs.n="inputConnectors" count="1"><entry><FilterValueId xs.n="key" xs.ref="key" /><ConstValueConnector xs.n="value">
<AValueConnector xs.n="super" /><{value} xs.n="_value" xs.ref="{from}" /></ConstValueConnector></entry></hash_map>
<hash_map xs.n="outputConnectors" count="0" keyType="string" />
<ModelImageFilterSet xs.n="ownerFilterSet" xs.ref="set" /></FilterInstance>"#
                ),
                &[
                    ("def", def),
                    ("id", id),
                    ("key", key),
                    ("set", set),
                    (from, if i == 0 { resource } else { place }),
                ],
            )?;
            names.extend([
                (["id0", "id1"][i], id),
                (["key0", "key1"][i], key),
                (["def0", "def1"][i], def),
                (["filter0", "filter1"][i], filter),
            ]);
        }
        let entry = |i: usize| {
            format!(
                r#"<entry><FilterInstanceId xs.n="key" xs.ref="id{i}" /><FilterInstance xs.n="value" xs.ref="filter{i}" /></entry>"#
            )
        };
        let output = |i: usize, name: &str| {
            format!(
                r#"<entry><FilterValueId xs.n="key" xs.ref="key{i}" /><EnvConnection xs.n="value"><FilterValue xs.n="_envValueDef"><s xs.n="name">{name}</s>
<FilterValueId xs.n="id" xs.ref="key{i}" /><null xs.n="defaultValueInitializer" /></FilterValue><FilterInstance xs.n="filter" xs.ref="filter{i}" />
<FilterValue xs.n="filterValueDef" xs.ref="def{i}" /></EnvConnection></entry>"#
            )
        };
        let text = format!(
            r#"<ModelImageFilterSet><FilterSet xs.n="super"><linked_map xs.n="filterMap" count="2">{}{}</linked_map>
<linked_map xs.n="_externalInputs" count="0" keyType="string" />
<linked_map xs.n="_externalOutputs" count="2">{}{}</linked_map></FilterSet></ModelImageFilterSet>"#,
            entry(0),
            entry(1),
            output(0, "Output image"),
            output(1, "Layer to canvas"),
        );
        self.fill(set, &text, &names)?;
        let image = self.build(
            &format!(
                r#"<CModelImage modelImageVersion="0"><CModelImageGuid xs.n="guid" uuid="{EMPTY}" note="Empty Model Image" /><s xs.n="name">{NAME}</s>
<ModelImageFilterSet xs.n="inputFilter" xs.ref="set" />
<ModelImageFilterEnv xs.n="inputFilterEnv"><FilterEnv xs.n="super"><null xs.n="parentEnv" />
<hash_map xs.n="envValues" count="0" keyType="string" /></FilterEnv></ModelImageFilterEnv>
<CImageResource xs.n="_filteredImage" xs.ref="image" /><CImageIcon xs.n="icon16" xs.ref="icon" />
<CAffine xs.n="_materialLocalToCanvasTransform" xs.ref="place" /><CModelImageGroup xs.n="_group" xs.ref="group" />
<carray_list xs.n="linkedRawImageGuids" count="0" />
<CCachedImageManager xs.n="cachedImageManager"><CachedImageType xs.n="defaultCacheType" v="SCALE_1" />
<CImageResource xs.n="rawImage" xs.ref="image" /><array_list xs.n="cachedImages" count="0" /><i xs.n="requiredMipmapLevel">64</i></CCachedImageManager>
<s xs.n="memo" /></CModelImage>"#
            ),
            &names,
        )?;
        self.append(group, "_modelImages", image)?;
        Ok(image)
    }
}
