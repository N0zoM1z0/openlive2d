//! Parts, deformers and meshes: their settings, their place, new ones, and
//! getting rid of them.

use l2d_eval::space::Space;
use l2d_project::export::{ALPHA_MODES, COLOR_MODES};
use l2d_project::model::ROOT_DEFORMER;
use l2d_xml::{Node, Object, java_f32};

use crate::pose::{CHANNELS, Posed, Values};
use crate::templates::{self, LOOK, base, form_base};
use crate::{Editor, Error, Keys, TABLES, fail};

/// What to set on an object; the rest stays.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ObjectChange {
    pub id: Option<String>,
    pub name: Option<String>,
    pub visible: Option<bool>,
    pub locked: Option<bool>,
    /// Draw order in all forms.
    pub order: Option<i32>,
    /// Only for parts: a drawing aid that is not exported.
    pub sketch: Option<bool>,
    /// Only for parts: its content is sorted by itself.
    pub group: Option<bool>,
    /// Only for parts: its content is drawn on a picture of its own.
    pub offscreen: Option<bool>,
    /// Meshes that clip it.
    pub masks: Option<Vec<String>>,
    pub invert_masks: Option<bool>,
    pub color_blend: Option<String>,
    pub alpha_blend: Option<String>,
    /// Only for meshes: the back cannot be seen.
    pub culling: Option<bool>,
    /// Only for meshes: a note for the program that shows the model.
    pub user_data: Option<String>,
}

/// What happens to the things below a deformer that goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Removal {
    /// They stay as they are at each of their own keys.
    #[default]
    Keep,
    /// They get the keys of the deformer and keep moving like before.
    Apply,
    /// They go, too.
    WithChildren,
}

fn is_deformer(tag: &str) -> bool {
    matches!(tag, "CWarpDeformerSource" | "CRotationDeformerSource")
}

fn is_drawn(tag: &str) -> bool {
    matches!(tag, "CArtMeshSource" | "CArtPathSource")
}

impl Editor {
    pub(crate) fn tag(&self, n: Node) -> &str {
        &self.o[n].tag
    }

    pub(crate) fn is_part(&self, n: Node) -> bool {
        self.tag(n) == "CPartSource"
    }

    pub(crate) fn root_part(&self) -> Result<Node, Error> {
        self.need(self.model, "rootPart")
    }

    pub(crate) fn part(&self, id: Option<&str>) -> Result<Node, Error> {
        let Some(id) = id else {
            return self.root_part();
        };
        let mut all = self.table("partSourceSet", "_sources").into_iter();
        all.find(|p| self.id(*p) == id)
            .ok_or_else(|| Error(format!("there is no part {id}")))
    }

    pub(crate) fn deformer(&self, id: &str) -> Result<Node, Error> {
        let mut all = self.table("deformerSourceSet", "_sources").into_iter();
        all.find(|d| self.id(*d) == id)
            .ok_or_else(|| Error(format!("there is no deformer {id}")))
    }

    pub(crate) fn by_guid(&self, guid: &str) -> Option<Node> {
        let mut all = self.things().into_iter();
        all.find(|n| self.guid(*n, "guid") == guid)
    }

    pub(crate) fn uuid(&self, guid: Node) -> &str {
        self.o[guid].attr("uuid").unwrap_or_default()
    }

    // --- Settings ----------------------------------------------------------------

    pub fn change_object(&mut self, id: &str, c: &ObjectChange) -> Result<(), Error> {
        let n = self.thing(id)?;
        let part = self.is_part(n);
        let mesh = self.tag(n) == "CArtMeshSource";
        let only = |given: bool, right: bool, what: &str| match given && !right {
            true => fail(format!("{id}: only {what}")),
            false => Ok(()),
        };
        let for_parts = c.sketch.or(c.group).or(c.offscreen).is_some();
        only(for_parts, part, "parts have sketch, group and offscreen")?;
        let for_meshes = c.culling.is_some() || c.user_data.is_some();
        only(for_meshes, mesh, "meshes have culling and user_data")?;
        let blended = c.color_blend.is_some() || c.alpha_blend.is_some();
        only(blended, part || mesh, "meshes and parts have blend modes")?;
        let drawn = part || is_drawn(self.tag(n));
        let masked = c.masks.is_some() || c.invert_masks.is_some();
        only(masked, drawn, "what is drawn has masks")?;
        only(c.order.is_some(), drawn, "what is drawn has a draw order")?;

        if let Some(new) = c.id.as_deref().filter(|new| *new != id) {
            if n == self.root_part()? {
                return fail("the root part keeps its id");
            }
            self.check_new_id(new)?;
            let class = self.need(n, "id")?;
            let mut o = Object::new(&self.o[class].tag.clone());
            o.set_attr("idstr", new);
            let o = self.o.add(o);
            self.o.set_field(n, "id", o);
        }
        if let Some(name) = &c.name {
            if name.trim().is_empty() {
                return fail("an object needs a name");
            }
            self.set_text(n, "localName", "s", name);
        }
        for (field, v) in [
            ("isVisible", c.visible),
            ("isLocked", c.locked),
            ("isSketch", c.sketch),
            ("invertClippingMask", c.invert_masks),
            ("culling", c.culling),
        ] {
            if let Some(v) = v {
                self.set_flag(n, field, v);
            }
        }
        if let Some(order) = c.order {
            if !(0..=1000).contains(&order) {
                return fail("a draw order lies between 0 and 1000");
            }
            for f in self.items(n, "keyforms") {
                self.set_i32(f, "drawOrder", order);
            }
            if part {
                self.set_i32(n, "defaultOrder_forEditor", order);
            }
        }
        if c.offscreen.is_some() && !self.has(n, "useOffscreen") {
            return fail("the project is from a version without offscreen drawing");
        }
        if let Some(v) = c.offscreen {
            self.set_flag(n, "useOffscreen", v);
            self.set_flag(n, "enableDrawOrderGroup", true);
        }
        if let Some(v) = c.group {
            if !v && self.flag(n, "useOffscreen") {
                return fail(format!("{id} is drawn offscreen and has to be a group"));
            }
            self.set_flag(n, "enableDrawOrderGroup", v);
        }
        for (field, class, names, v) in [
            (
                "colorComposition",
                "ColorComposition",
                &COLOR_MODES[..],
                &c.color_blend,
            ),
            (
                "alphaComposition",
                "AlphaComposition",
                &ALPHA_MODES[..],
                &c.alpha_blend,
            ),
        ] {
            let Some(v) = v else { continue };
            if !names.contains(&v.as_str()) {
                return fail(format!(
                    "{v} is no blend mode; there are {}",
                    names.join(", ")
                ));
            }
            if self.get(n, field).is_none() {
                return fail(format!("the project is from a version without {field}"));
            }
            self.set_constant(n, field, class, v);
        }
        if let Some(text) = &c.user_data {
            self.set_text(n, "userData", "s", text);
        }
        if let Some(masks) = &c.masks {
            let mut guids = Vec::new();
            for m in masks {
                let mask = self.thing(m)?;
                if mask == n || self.tag(mask) != "CArtMeshSource" {
                    return fail(format!("{m} cannot be a mask of {id}"));
                }
                guids.push(self.need(mask, "guid")?);
            }
            self.set_list(n, "clipGuidList", guids)?;
        }
        Ok(())
    }

    // --- Places in the part tree ---------------------------------------------------

    pub(crate) fn take_from_part(&mut self, n: Node) {
        let guid = self.guid(n, "guid").to_owned();
        for p in self.table("partSourceSet", "_sources") {
            self.retain(p, "_childGuids", |e, c| e.uuid(c) != guid);
        }
    }

    pub(crate) fn put_in_part(&mut self, n: Node, part: Node, index: usize) -> Result<(), Error> {
        let guid = self.need(n, "guid")?;
        let mut children = self.items(part, "_childGuids");
        children.insert(index.min(children.len()), guid);
        self.set_list(part, "_childGuids", children)?;
        let parent = self.need(part, "guid")?;
        self.o.set_field(n, "parentGuid", parent);
        Ok(())
    }

    /// The part an object is in, and its place there, 0 in front.
    pub(crate) fn place_of(&self, n: Node) -> Result<(Node, usize), Error> {
        let guid = self.guid(n, "guid");
        for p in self.table("partSourceSet", "_sources") {
            let children = self.items(p, "_childGuids");
            if let Some(i) = children.iter().position(|c| self.uuid(*c) == guid) {
                return Ok((p, i));
            }
        }
        fail(format!("{} is in no part", self.id(n)))
    }

    /// Put an object into a part, at a place counted from the front.
    pub fn move_object(&mut self, id: &str, part: Option<&str>, index: usize) -> Result<(), Error> {
        let n = self.thing(id)?;
        let part = self.part(part)?;
        let mut at = Some(part);
        while let Some(p) = at {
            if p == n {
                return fail(format!("{id} cannot be inside of itself"));
            }
            at = self.by_guid(self.guid(p, "parentGuid")).filter(|x| *x != p);
        }
        if n == self.root_part()? {
            return fail("the root part cannot move");
        }
        self.take_from_part(n);
        self.put_in_part(n, part, index)
    }

    /// Whichever id is free, or the wanted one if it is.
    pub(crate) fn choose_id(&self, wanted: Option<&str>, stem: &str) -> Result<String, Error> {
        match wanted {
            Some(id) => self.check_new_id(id).map(|()| id.to_owned()),
            None => Ok(self.free_id(stem)),
        }
    }

    pub(crate) fn first_of(&self, table: &str, class: &str) -> Option<Node> {
        let mut all = self.table(table, "_sources").into_iter();
        all.find(|n| self.tag(*n) == class)
    }

    /// A new part with some objects in it, at the place of the first one, or
    /// in front of everything.
    pub fn create_part(
        &mut self,
        name: &str,
        id: Option<&str>,
        parent: Option<&str>,
        objects: &[String],
    ) -> Result<String, Error> {
        let id = self.choose_id(id, "Part")?;
        let inside: Vec<Node> = objects
            .iter()
            .map(|o| self.thing(o))
            .collect::<Result<_, _>>()?;
        if inside.contains(&self.root_part()?) {
            return fail("the root part cannot move");
        }
        let (part, index) = match (parent, inside.first()) {
            (Some(p), _) => (self.part(Some(p))?, 0),
            (None, Some(o)) => self.place_of(*o)?,
            (None, None) => (self.root_part()?, 0),
        };
        let form = self.new_guid("CFormGuid");
        let guid = self.new_guid("CPartGuid");
        let owner = self.o.add(Object::new("CPartSource"));
        let root = self.root_part()?;
        let text = templates::part(name, &id, true);
        let n = self.settle(owner, &text, form, guid, Some(root))?;
        // Older projects give parts a deformer that is none.
        if let Some(none) = self.get(root, "targetDeformerGuid") {
            self.o.set_field(n, "targetDeformerGuid", none);
        }
        self.add_source("partSourceSet", n)?;
        self.put_in_part(n, part, index)?;
        for (i, o) in inside.into_iter().enumerate() {
            let o_id = self.id(o).to_owned();
            self.move_object(&o_id, Some(&id), i)?;
        }
        Ok(id)
    }

    /// Fill a new object from a template. It exists before, so that its forms
    /// can lead back to it.
    pub(crate) fn settle(
        &mut self,
        owner: Node,
        text: &str,
        form: Node,
        guid: Node,
        sibling: Option<Node>,
    ) -> Result<Node, Error> {
        let names = [("form", form), ("guid", guid), ("owner", owner)];
        let made = self.build(text, &names)?;
        self.o[owner] = self.o[made].clone();
        if let Some(sibling) = sibling {
            self.conform(owner, sibling);
            let (new, old) = (
                self.items(owner, "keyforms"),
                self.items(sibling, "keyforms"),
            );
            if let (Some(a), Some(b)) = (new.first(), old.first()) {
                self.conform(*a, *b);
            }
        }
        Ok(owner)
    }

    pub(crate) fn add_source(&mut self, table: &str, n: Node) -> Result<(), Error> {
        let set = self.need(self.model, table)?;
        self.append(set, "_sources", n)
    }

    // --- New deformers ---------------------------------------------------------------

    /// What a new deformer needs to know about the things below it.
    fn below(&self, objects: &[String]) -> Result<(Vec<Node>, Option<Node>), Error> {
        let nodes: Vec<Node> = objects
            .iter()
            .map(|o| self.thing(o))
            .collect::<Result<_, _>>()?;
        for n in &nodes {
            if !is_deformer(self.tag(*n)) && !is_drawn(self.tag(*n)) {
                return fail(format!("{} cannot be below a deformer", self.id(*n)));
            }
        }
        let Some(first) = nodes.first() else {
            return fail("a deformer needs objects to move");
        };
        let parent = self.guid(*first, "targetDeformerGuid");
        if let Some(other) = nodes
            .iter()
            .find(|n| self.guid(**n, "targetDeformerGuid") != parent)
        {
            return fail(format!(
                "{} and {} are below different deformers",
                self.id(*first),
                self.id(*other)
            ));
        }
        Ok((nodes.clone(), self.parent_deformer(*first)))
    }

    /// The box around objects in the space of their deformer, at the defaults:
    /// left, top, width, height.
    fn bounds(&self, nodes: &[Node], parent: Option<Node>) -> Result<[f32; 4], Error> {
        let values = self.defaults()?;
        let space = parent.map(|p| self.space(p, &values)).transpose()?;
        let mut all = Vec::new();
        for n in nodes {
            all.extend(self.outline(*n, &values)?);
        }
        if let Some(s) = &space {
            s.from_canvas(&mut all);
        }
        let side = |axis: usize| {
            let v = all.iter().skip(axis).step_by(2);
            v.fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(*v), b.max(*v)))
        };
        let ((l, r), (t, b)) = (side(0), side(1));
        Ok([l, t, r - l, b - t])
    }

    /// Name for a new deformer when none is given.
    fn deformer_name(&self, kind: &str, part: Node) -> String {
        match Ok(part) == self.root_part() {
            true => kind.to_owned(),
            false => format!(
                "{kind} of {}",
                self.text(part, "localName").unwrap_or_default()
            ),
        }
    }

    fn finish_deformer(
        &mut self,
        n: Node,
        nodes: &[Node],
        parent: Option<Node>,
    ) -> Result<(), Error> {
        let (part, index) = self.place_of(nodes[0])?;
        self.add_source("deformerSourceSet", n)?;
        self.put_in_part(n, part, index)?;
        self.set_target(n, parent)?;
        for o in nodes {
            self.reparent(*o, Some(n), false)?;
        }
        Ok(())
    }

    /// A lattice around objects. Nothing moves until a form is changed.
    pub fn create_warp(
        &mut self,
        objects: &[String],
        id: Option<&str>,
        name: Option<&str>,
        [cols, rows]: [i32; 2],
    ) -> Result<String, Error> {
        if !(2..=100).contains(&cols) || !(2..=100).contains(&rows) {
            return fail("a warp deformer has 2 to 100 columns and rows");
        }
        let id = self.choose_id(id, "Warp")?;
        let (nodes, parent) = self.below(objects)?;
        let [mut x, mut y, mut w, mut h] = self.bounds(&nodes, parent)?;
        let least = 0.002;
        if w < least && h < least {
            // A single rotation deformer: some room around its origin.
            let in_warp = parent.is_some_and(|p| self.tag(p) == "CWarpDeformerSource");
            let (down, room) = if in_warp { (0.1, 0.3) } else { (30.0, 100.0) };
            (x, y) = (x - room, y + down - room);
            (w, h) = (w + 2.0 * room, h + 2.0 * room);
        } else {
            (w, h) = (w.max(least), h.max(least));
            (x, y) = (x - w * 0.05, y - h * 0.05);
            (w, h) = (w + w * 0.05 * 2.0, h + h * 0.05 * 2.0);
        }
        let name = match name {
            Some(n) => n.to_owned(),
            None => self.deformer_name("Warp Deformer", self.place_of(nodes[0])?.0),
        };
        let n = self.even_warp(&id, &name, [x, y, w, h], [cols, rows], [2, 2])?;
        self.finish_deformer(n, &nodes, parent)?;
        Ok(id)
    }

    /// A warp deformer without a place in the project: an even lattice over a
    /// box, left, top, width and height. `grid` is that of its editing handles.
    pub(crate) fn even_warp(
        &mut self,
        id: &str,
        name: &str,
        [x, y, w, h]: [f32; 4],
        [cols, rows]: [i32; 2],
        grid: [i32; 2],
    ) -> Result<Node, Error> {
        let (dx, dy) = (w / cols as f32, h / rows as f32);
        let points = (0..=rows)
            .flat_map(|r| (0..=cols).flat_map(move |c| [x + c as f32 * dx, y + r as f32 * dy]));
        let points: Vec<String> = points.map(java_f32).collect();
        let (form, guid) = (self.new_guid("CFormGuid"), self.new_guid("CDeformerGuid"));
        let owner = self.o.add(Object::new("CWarpDeformerSource"));
        let old = self.first_of("deformerSourceSet", "CWarpDeformerSource");
        // Projects for the oldest players bend cells along a diagonal.
        let quad = old.is_none_or(|o| self.flag(o, "isQuadTransform"));
        let extension = |level: i32, c: i32, r: i32| {
            let uuid = crate::random_uuid();
            format!(
                r#"<CWarpDeformerBezierExtension><ACExtension xs.n="super">
<CExtensionGuid xs.n="guid" uuid="{uuid}" note="(no debug info)" />
<CWarpDeformerSource xs.n="_owner" xs.ref="owner" /></ACExtension>
<i xs.n="editLevel">{level}</i><i xs.n="bezierCol">{c}</i><i xs.n="bezierRow">{r}</i></CWarpDeformerBezierExtension>"#
            )
        };
        let base = base(name).replace(
            r#"<carray_list xs.n="_extensions" count="0" />"#,
            &format!(
                r#"<carray_list xs.n="_extensions" count="2">{}{}</carray_list>"#,
                extension(2, grid[0], grid[1]),
                extension(3, 1, 1)
            ),
        );
        let text = format!(
            r#"<CWarpDeformerSource><ACDeformerSource xs.n="super">{base}
<CDeformerGuid xs.n="guid" xs.ref="guid" /><CDeformerId xs.n="id" idstr="{id}" /><null xs.n="targetDeformerGuid" />
</ACDeformerSource><i xs.n="col">{cols}</i><i xs.n="row">{rows}</i><b xs.n="isQuadTransform">{quad}</b>
<carray_list xs.n="keyforms" count="1"><CWarpDeformerForm><ACDeformerForm xs.n="super">{}{LOOK}
<CoordType xs.n="coordType"><s xs.n="coordName">DeformerLocal</s></CoordType></ACDeformerForm>
<float-array xs.n="positions" count="{}">{}</float-array></CWarpDeformerForm></carray_list></CWarpDeformerSource>"#,
            form_base("CWarpDeformerSource"),
            points.len(),
            points.join(" "),
        );
        self.settle(owner, &text, form, guid, old)
    }

    /// A joint. Its origin is given on the canvas, or lies in the middle of
    /// the objects.
    pub fn create_rotation(
        &mut self,
        objects: &[String],
        id: Option<&str>,
        name: Option<&str>,
        origin: Option<[f32; 2]>,
    ) -> Result<String, Error> {
        let id = self.choose_id(id, "Rotation")?;
        let (nodes, parent) = self.below(objects)?;
        let origin = match origin {
            Some(mut p) => {
                if let Some(d) = parent {
                    self.space(d, &self.defaults()?)?.from_canvas(&mut p);
                }
                p
            }
            None => {
                let [x, y, w, h] = self.bounds(&nodes, parent)?;
                [x + w * 0.5, y + h * 0.5]
            }
        };
        let name = match name {
            Some(n) => n.to_owned(),
            None => self.deformer_name("Rotation Deformer", self.place_of(nodes[0])?.0),
        };
        let canvas = self.need(self.model, "canvas")?;
        let handle = self.number::<i32>(canvas, "pixelWidth")? as f32 / 10.0;
        let n = self.rotation(&id, &name, origin, 0.0, handle, handle / 3.0)?;
        self.finish_deformer(n, &nodes, parent)?;
        Ok(id)
    }

    /// A rotation deformer without a place in the project.
    pub(crate) fn rotation(
        &mut self,
        id: &str,
        name: &str,
        origin: [f32; 2],
        angle: f32,
        handle: f32,
        radius: f32,
    ) -> Result<Node, Error> {
        let [x, y] = origin.map(java_f32);
        let [angle, long, round] = [angle, handle, radius].map(java_f32);
        let (form, guid) = (self.new_guid("CFormGuid"), self.new_guid("CDeformerGuid"));
        let owner = self.o.add(Object::new("CRotationDeformerSource"));
        let old = self.first_of("deformerSourceSet", "CRotationDeformerSource");
        let text = format!(
            r#"<CRotationDeformerSource><ACDeformerSource xs.n="super">{}
<CDeformerGuid xs.n="guid" xs.ref="guid" /><CDeformerId xs.n="id" idstr="{id}" /><null xs.n="targetDeformerGuid" />
</ACDeformerSource><b xs.n="useBoneUi_testImpl">true</b>
<carray_list xs.n="keyforms" count="1">
<CRotationDeformerForm angle="{angle}" originX="{x}" originY="{y}" scale="1.0" isReflectX="false" isReflectY="false">
<ACDeformerForm xs.n="super">{}{LOOK}
<CoordType xs.n="coordType"><s xs.n="coordName">DeformerLocal</s></CoordType></ACDeformerForm>
</CRotationDeformerForm></carray_list>
<f xs.n="handleLengthOnCanvas">{long}</f><f xs.n="circleRadiusOnCanvas">{round}</f><f xs.n="baseAngle">0.0</f>
</CRotationDeformerSource>"#,
            base(name),
            form_base("CRotationDeformerSource"),
        );
        self.settle(owner, &text, form, guid, old)
    }

    // --- Another deformer ----------------------------------------------------------------

    pub(crate) fn set_target(&mut self, n: Node, deformer: Option<Node>) -> Result<(), Error> {
        let guid = match deformer {
            Some(d) => self.need(d, "guid")?,
            None => {
                let guids = self.things().into_iter();
                let guids = guids.filter_map(|t| self.get(t, "targetDeformerGuid"));
                let mut roots = guids.filter(|g| self.uuid(*g) == ROOT_DEFORMER);
                match roots.next() {
                    Some(g) => g,
                    None => {
                        let mut o = Object::new("CDeformerGuid");
                        o.set_attr("uuid", ROOT_DEFORMER);
                        o.set_attr("note", "ROOT");
                        self.o.add(o)
                    }
                }
            }
        };
        self.o.set_field(n, "targetDeformerGuid", guid);
        Ok(())
    }

    pub(crate) fn deformers_above(&self, n: Node) -> Vec<Node> {
        let mut out = Vec::new();
        let mut at = self.parent_deformer(n);
        while let Some(d) = at {
            if out.contains(&d) {
                break;
            }
            out.push(d);
            at = self.parent_deformer(d);
        }
        out
    }

    /// Hang an object below another deformer, or on the canvas. At each of its
    /// own keys it stays where it is.
    pub fn set_deformer(&mut self, id: &str, deformer: Option<&str>) -> Result<(), Error> {
        let n = self.thing(id)?;
        if !is_deformer(self.tag(n)) && !is_drawn(self.tag(n)) {
            return fail(format!("{id} cannot be below a deformer"));
        }
        let new = deformer.map(|d| self.deformer(d)).transpose()?;
        if let Some(d) = new
            && (d == n || self.deformers_above(d).contains(&n))
        {
            return fail(format!("{id} cannot be below itself"));
        }
        self.reparent(n, new, false)
    }

    fn total_scale(&self, d: Option<Node>, values: &Values) -> Result<f32, Error> {
        Ok(d.map(|d| self.space(d, values))
            .transpose()?
            .map_or(1.0, |s| s.scale))
    }

    /// With `bake`, opacity and colors of the deformers that are left out go
    /// into the forms.
    pub(crate) fn reparent(&mut self, n: Node, new: Option<Node>, bake: bool) -> Result<(), Error> {
        let old = self.parent_deformer(n);
        if old == new {
            return Ok(());
        }
        let defaults = self.defaults()?;
        // Forms with the values they stand for.
        let mut stands: Vec<(Node, Values)> = Vec::new();
        for (at, form) in self.cell_keys(n)? {
            let mut values = defaults.clone();
            values.extend(at);
            if !stands.iter().any(|(f, _)| *f == form) {
                stands.push((form, values));
            }
        }
        for t in self.blend_targets(n) {
            let mut values = defaults.clone();
            let key = self.number(t, "keyValue")?;
            values.insert(self.guid(t, "parameterGuid").to_owned(), key);
            stands.push((self.form(n, self.need(t, "keyformGuid")?)?, values));
        }
        let between: Vec<Node> = match bake {
            true => {
                let mut above = self.deformers_above(n);
                above.truncate(
                    above
                        .iter()
                        .position(|d| Some(*d) == new)
                        .unwrap_or(above.len()),
                );
                above.reverse();
                above
            }
            false => Vec::new(),
        };
        for (form, values) in stands {
            let from = old.map(|d| self.space(d, &values)).transpose()?;
            let to = new.map(|d| self.space(d, &values)).transpose()?;
            let look: Vec<Posed> = between
                .iter()
                .map(|d| self.posed(*d, &values))
                .collect::<Result<_, _>>()?;
            self.convert(form, from.as_ref(), to.as_ref(), &look)?;
        }

        let ratio = self.total_scale(old, &defaults)? / self.total_scale(new, &defaults)?;
        if (ratio - 1.0).abs() > 1e-6 {
            let mut joints = Vec::new();
            let mut stack = vec![n];
            while let Some(d) = stack.pop() {
                match self.tag(d) {
                    "CRotationDeformerSource" => joints.push(d),
                    "CWarpDeformerSource" => {
                        let all = self.table("deformerSourceSet", "_sources").into_iter();
                        stack.extend(all.filter(|x| self.parent_deformer(*x) == Some(d)));
                    }
                    _ => {}
                }
            }
            let forms = joints.into_iter().flat_map(|j| self.items(j, "keyforms"));
            for f in forms.collect::<Vec<_>>() {
                let scale: f32 = self.number(f, "scale")?;
                self.set_f32(f, "scale", scale * ratio);
            }
        }
        self.set_target(n, new)
    }

    fn convert(
        &mut self,
        form: Node,
        from: Option<&Space>,
        to: Option<&Space>,
        look: &[Posed],
    ) -> Result<(), Error> {
        if let Some(p) = self.get(form, "positions") {
            let mut points = self.floats(p);
            if let Some(s) = from {
                s.to_canvas(&mut points);
            }
            if let Some(s) = to {
                s.from_canvas(&mut points);
            }
            self.put_points(form, &points);
        } else {
            let mut origin = [self.number(form, "originX")?, self.number(form, "originY")?];
            let mut angle: f32 = self.number(form, "angle")?;
            if let Some(s) = from {
                angle += s.turn(origin);
                s.to_canvas(&mut origin);
            }
            if let Some(s) = to {
                s.from_canvas(&mut origin);
                angle -= s.turn(origin);
            }
            self.set_f32(form, "originX", origin[0]);
            self.set_f32(form, "originY", origin[1]);
            self.set_f32(form, "angle", angle);
        }
        if look.is_empty() || !self.has(form, "opacity") {
            return Ok(());
        }
        let mut own = self.read_form(form)?;
        for d in look {
            own.opacity *= d.opacity;
            for i in 0..3 {
                own.multiply[i] *= d.multiply[i];
                own.screen[i] = own.screen[i] + d.screen[i] - own.screen[i] * d.screen[i];
            }
        }
        self.set_f32(form, "opacity", own.opacity);
        for (field, color) in [("multiplyColor", own.multiply), ("screenColor", own.screen)] {
            if let Some(c) = self.get(form, field) {
                for (channel, v) in CHANNELS.into_iter().zip(color) {
                    self.set_f32(c, channel, v);
                }
            }
        }
        Ok(())
    }

    // --- Deleting --------------------------------------------------------------------------

    /// Delete objects: parts with everything in them, meshes with their glues,
    /// deformers alone or with what they move. Answers what is gone.
    pub fn delete_objects(&mut self, ids: &[String], how: Removal) -> Result<Vec<String>, Error> {
        let mut gone: Vec<Node> = Vec::new();
        for id in ids {
            let n = self.thing(id)?;
            if n == self.root_part()? {
                return fail("the root part cannot be deleted");
            }
            gone.push(n);
        }
        // Everything that goes along, until nothing new turns up.
        let mut i = 0;
        while i < gone.len() {
            let n = gone[i];
            i += 1;
            let guid = self.guid(n, "guid").to_owned();
            let mut more = Vec::new();
            if self.is_part(n) {
                let children = self.items(n, "_childGuids").into_iter();
                more.extend(children.filter_map(|c| self.by_guid(self.uuid(c))));
            } else if self.tag(n) == "CArtMeshSource" {
                let glues = self.table("affecterSourceSet", "_sources").into_iter();
                more.extend(glues.filter(|g| {
                    ["targetArtMeshA_guid", "targetArtMeshB_guid"]
                        .iter()
                        .any(|f| self.guid(*g, f) == guid)
                }));
            } else if is_deformer(self.tag(n)) && how == Removal::WithChildren {
                let all = self.things().into_iter();
                more.extend(all.filter(|t| self.guid(*t, "targetDeformerGuid") == guid));
            }
            for m in more {
                if !gone.contains(&m) {
                    gone.push(m);
                }
            }
        }

        // What hangs on a deformer that goes finds another one first.
        for n in self.things() {
            let Some(d) = self.parent_deformer(n) else {
                continue;
            };
            if gone.contains(&n) || !gone.contains(&d) {
                continue;
            }
            let above = self.deformers_above(n);
            let stays = above.iter().position(|d| !gone.contains(d));
            let lost = &above[..stays.unwrap_or(above.len())];
            if how == Removal::Apply {
                let id = self.id(n).to_owned();
                for d in lost {
                    for (parameter, keys) in self.keys_by_parameter(*d) {
                        self.add_keys(&id, &parameter, &Keys::At(keys))?;
                    }
                }
            }
            self.reparent(n, stays.map(|i| above[i]), how == Removal::Apply)?;
        }

        let names: Vec<String> = gone.iter().map(|n| self.id(*n).to_owned()).collect();
        let guids: Vec<String> = gone
            .iter()
            .map(|n| self.guid(*n, "guid").to_owned())
            .collect();
        for n in &gone {
            self.take_from_part(*n);
        }
        for t in TABLES {
            if let Some(set) = self.get(self.model, t) {
                self.retain(set, "_sources", |_, n| !gone.contains(&n));
            }
        }
        let is_gone = |e: &Self, g: Node| guids.iter().any(|x| x == e.uuid(g));
        for n in self.things() {
            self.retain(n, "clipGuidList", |e, g| !is_gone(e, g));
            for x in self.items(n, "_extensions") {
                self.retain(x, "subArtMeshGuids", |e, g| !is_gone(e, g));
            }
        }
        Ok(names)
    }

    /// Bring a project into a state that can be exported: objects that are not
    /// exported go, what they moved stays at its keys, and repeating
    /// parameters get keys at both ends. Answers what is gone.
    pub fn prepare_export(
        &mut self,
        hidden_parts: bool,
        hidden_meshes: bool,
        sketches: bool,
    ) -> Result<Vec<String>, Error> {
        let root = self.root_part()?;
        let drops = |e: &Self, n: &Node| {
            let visible = e.flag(*n, "isVisible");
            match e.tag(*n) {
                "CPartSource" if *n == root => false,
                "CPartSource" => {
                    (!hidden_parts && !visible) || (!sketches && e.flag(*n, "isSketch"))
                }
                "CArtMeshSource" => !hidden_meshes && !visible,
                _ => false,
            }
        };
        let gone: Vec<String> = {
            let all = self.things().into_iter().filter(|n| drops(self, n));
            all.map(|n| self.id(n).to_owned()).collect()
        };
        let gone = self.delete_objects(&gone, Removal::Keep)?;
        for p in self.table("parameterSourceSet", "_sources") {
            if !self.flag(p, "isRepeat") || self.is_blend(p) {
                continue;
            }
            let guid = self.guid(p, "guid").to_owned();
            let parameter = self.id(p).to_owned();
            for n in self.things() {
                if self.binding(n, &guid).is_some() {
                    let id = self.id(n).to_owned();
                    self.add_keys(&id, &parameter, &Keys::Two)?;
                }
            }
        }
        Ok(gone)
    }

    /// Parts without content and deformers that move nothing.
    pub fn delete_empty(&mut self) -> Result<Vec<String>, Error> {
        let mut names = Vec::new();
        loop {
            let root = self.root_part()?;
            let all = self.things();
            let empty = |n: &Node| {
                let guid = self.guid(*n, "guid");
                if self.is_part(*n) {
                    *n != root && self.items(*n, "_childGuids").is_empty()
                } else {
                    let mut others = all.iter();
                    is_deformer(self.tag(*n))
                        && !others.any(|o| self.guid(*o, "targetDeformerGuid") == guid)
                }
            };
            let found = all.iter().copied().filter(empty);
            let found: Vec<String> = found.map(|n| self.id(n).to_owned()).collect();
            if found.is_empty() {
                return Ok(names);
            }
            names.extend(self.delete_objects(&found, Removal::Keep)?);
        }
    }

    /// Ids of parameters with the keys an object has on them.
    pub(crate) fn keys_by_parameter(&self, n: Node) -> Vec<(String, Vec<f32>)> {
        let mut out = Vec::new();
        let name = |guid: &str| self.parameter_by_guid(guid).map(|p| self.id(p).to_owned());
        let grid = self.get(n, "keyformGridSource");
        let bindings = grid.map(|g| self.items(g, "keyformBindings"));
        for b in bindings.unwrap_or_default() {
            if let Some(id) = name(self.guid(b, "parameterGuid")) {
                out.push((id, self.keys_of(b)));
            }
        }
        for t in self.blend_targets(n) {
            if let (Some(id), Ok(v)) = (
                name(self.guid(t, "parameterGuid")),
                self.number(t, "keyValue"),
            ) {
                out.push((id, vec![v]));
            }
        }
        out
    }
}
