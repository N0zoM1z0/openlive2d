//! Shapes of objects at frames, without parameters. Rules:
//! `docs/reverse-engineering/25-form-animation.md`.

use std::path::Path;

use l2d_eval::Change;
use l2d_moc3::Sec;
use l2d_project::animation::{Curve, ModelTrack, Scene, Track, TrackKind, short_id};
use l2d_project::controllers::{self, Following};
use l2d_project::forms::{Fitted, Forms, PREFIXES};
use l2d_project::model::ROOT_DEFORMER;
use l2d_project::{Guid, Project};
use l2d_xml::{Node, Object, java_f32};

use super::Animator;
use super::create::New;
use super::curves::Data;
use crate::forms::{FormChange, Movement};
use crate::pose::{CHANNELS, Posed, Values};
use crate::shapes::{Brush, Distort};
use crate::templates::escape;
use crate::{Editor, Error, fail};

const EFFECT: (&str, &str) = ("CMvEffect_FormEdit", "live2DFormEdit_");
const MODEL: &str = "CMvTrack_Live2DModel_Source";
const NO_GUID: &str = "00000000-0000-0000-0000-000000000000";

/// What an object shall look like at a frame.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FrameForm {
    pub object: String,
    pub frame: i32,
    /// Back to what the parameters say, before anything else.
    pub reset: bool,
    pub change: FormChange,
    /// These three are on the canvas of the model, one after another.
    pub movement: Option<Movement>,
    pub distort: Option<Distort>,
    pub brush: Option<Brush>,
    /// Added on the canvas, not in the space of the deformer above: what that
    /// one does later does not turn or bend it.
    pub on_canvas: bool,
    /// The way to the next form.
    pub curve: Option<Curve>,
}

/// Which forms: of all objects and at all frames when nothing is said.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Chosen {
    pub objects: Option<Vec<String>>,
    pub frames: Option<[i32; 2]>,
}

impl Chosen {
    fn has(&self, frame: i32) -> bool {
        self.frames.is_none_or(|[a, b]| (a..=b).contains(&frame))
    }
}

fn model_of(t: &Track) -> Result<&ModelTrack, Error> {
    match &t.kind {
        TrackKind::Model(m) => Ok(m),
        _ => fail("only models have forms"),
    }
}

/// The class of the forms that belong to an object, and that of its guid.
fn classes(tag: &str) -> Option<[&'static str; 2]> {
    Some(match tag {
        "CArtMeshSource" => ["CArtMeshForm", "CDrawableGuid"],
        "CWarpDeformerSource" => ["CWarpDeformerForm", "CDeformerGuid"],
        "CRotationDeformerSource" => ["CRotationDeformerForm", "CDeformerGuid"],
        "CPartSource" => ["CPartForm", "CPartGuid"],
        _ => return None,
    })
}

impl Editor {
    /// Add a difference to a form.
    fn add_to_form(&mut self, form: Node, c: &Change) -> Result<(), Error> {
        let mut to = self.read_form(form)?;
        to.add(c);
        if self.has(form, "drawOrder") {
            let order: i32 = self.number(form, "drawOrder")?;
            self.set_i32(form, "drawOrder", order + c.order);
        }
        self.put_look(form, &to);
        Ok(())
    }

    fn put_look(&mut self, form: Node, to: &Posed) {
        for (name, v) in [
            ("opacity", to.opacity),
            ("angle", to.angle),
            ("originX", to.origin[0]),
            ("originY", to.origin[1]),
            ("scale", to.scale),
        ] {
            if self.has(form, name) {
                self.set_f32(form, name, v);
            }
        }
        for (name, v) in ["isReflectX", "isReflectY"].into_iter().zip(to.reflect) {
            if self.has(form, name) {
                self.set_flag(form, name, v);
            }
        }
        for (name, color) in [("multiplyColor", to.multiply), ("screenColor", to.screen)] {
            if let Some(node) = self.get(form, name) {
                for (channel, v) in CHANNELS.into_iter().zip(color) {
                    self.set_f32(node, channel, v);
                }
            }
        }
        if self.get(form, "positions").is_some() {
            self.put_points(form, &to.positions);
        }
    }

    /// Bring a form from the space of the deformer above to the canvas.
    fn form_to_canvas(&mut self, n: Node, form: Node, values: &Values) -> Result<(), Error> {
        let Some(parent) = self.parent_deformer(n) else {
            return Ok(());
        };
        let space = self.space(parent, values)?;
        let mut look = self.read_form(form)?;
        look.angle += space.turn(look.origin);
        space.to_canvas(&mut look.origin);
        space.to_canvas(&mut look.positions);
        self.put_look(form, &look);
        Ok(())
    }

    /// The text of a form as an animation stores it; wants `none` for its guid
    /// and `coordinates`.
    fn form_text(&self, form: Node, class: &str, field: &str) -> Result<String, Error> {
        let look = self.read_form(form)?;
        let color = |name: &str, c: [f32; 3]| {
            let [r, g, b] = c.map(java_f32);
            format!(r#"<CFloatColor xs.n="{name}" red="{r}" green="{g}" blue="{b}" alpha="1.0" />"#)
        };
        let base = r#"<ACForm xs.n="super"><CFormGuid xs.n="guid" xs.ref="none" />
<b xs.n="isAnimatedForm">false</b><b xs.n="isLocalAnimatedForm">false</b>
<null xs.n="_source" /><null xs.n="name" /><s xs.n="notes" /></ACForm>"#;
        let order = match self.has(form, "drawOrder") {
            true => format!(
                r#"<i xs.n="drawOrder">{}</i>"#,
                self.number::<i32>(form, "drawOrder")?
            ),
            false => String::new(),
        };
        let colors = format!(
            r#"<f xs.n="opacity">{}</f>{}{}"#,
            java_f32(look.opacity),
            color("multiplyColor", look.multiply),
            color("screenColor", look.screen)
        );
        let coordinates = r#"<CoordType xs.n="coordType" xs.ref="coordinates" />"#;
        let points: Vec<String> = look.positions.iter().map(|v| java_f32(*v)).collect();
        let points = format!(
            r#"<float-array xs.n="positions" count="{}">{}</float-array>"#,
            points.len(),
            points.join(" ")
        );
        Ok(match class {
            "CArtMeshForm" => format!(
                r#"<{class} xs.n="{field}"><ACDrawableForm xs.n="super">{base}{order}{colors}{coordinates}</ACDrawableForm>{points}</{class}>"#
            ),
            "CWarpDeformerForm" => format!(
                r#"<{class} xs.n="{field}"><ACDeformerForm xs.n="super">{base}{colors}{coordinates}</ACDeformerForm>{points}</{class}>"#
            ),
            "CRotationDeformerForm" => {
                let [angle, x, y, scale] =
                    [look.angle, look.origin[0], look.origin[1], look.scale].map(java_f32);
                let [flip_x, flip_y] = look.reflect;
                format!(
                    r#"<{class} xs.n="{field}" angle="{angle}" originX="{x}" originY="{y}" scale="{scale}" isReflectX="{flip_x}" isReflectY="{flip_y}"><ACDeformerForm xs.n="super">{base}{colors}{coordinates}</ACDeformerForm></{class}>"#
                )
            }
            _ => format!(r#"<{class} xs.n="{field}">{base}{order}{colors}</{class}>"#),
        })
    }
}

impl Animator {
    /// Give an object another look at a frame. Between such frames the
    /// difference to what the parameters say changes evenly; before the first
    /// and after the last one it stays.
    pub fn set_form(&mut self, scene: Node, track: Node, f: &FrameForm) -> Result<(), Error> {
        if !self.is_model(track) {
            return fail("only models have forms");
        }
        let last = self.last_frame(scene)?;
        if !(0..=last).contains(&f.frame) {
            return fail(format!("the frames of the scene are 0 to {last}"));
        }
        let view = self.whole(scene)?;
        let typed = self.whole_track(&view, track)?;
        let m = model_of(typed)?;
        let file = self.file_of(track)?;
        let bad = |e: &dyn std::fmt::Display| Error(format!("{file}: {e}"));
        let data = std::fs::read(&file).map_err(|e| bad(&e))?;
        let mut e = Editor::open(&data)?;
        let n = e.thing(&f.object)?;
        let id = &f.object;
        let Some([class, guid_class]) = classes(e.tag(n)) else {
            return fail(format!(
                "{id} cannot have forms at frames: only meshes, deformers and parts can"
            ));
        };
        let guid: Guid = e.guid(n, "guid").into();
        let local = !f.on_canvas;

        // What is there already, of this object and those above it.
        let mut own = m.forms.all.iter();
        let own = own.find(|o| o.object == guid && o.local == local);
        let own = own.filter(|o| !o.keys.is_empty());
        if let Some(own) = own {
            let model = Project::read(&data).and_then(|p| p.model());
            let one = Forms {
                active: true,
                all: vec![own.clone()],
            };
            let model = model.map_err(|e| bad(&e))?;
            if let Some(why) = Fitted::new(&one, &model, 1.0).notes.first() {
                return fail(format!("the {why}; delete_forms takes them away"));
            }
        }
        let held = typed.placement.as_ref();
        let held = held.map_or(f64::from(f.frame), |p| p.frame(f64::from(f.frame)));
        for o in m.forms.all.iter().filter(|_| m.forms.active) {
            if let (Some(node), Some(c)) = (e.by_guid(&o.object), o.at(held)) {
                e.extra[usize::from(!o.local)].insert(node, c);
            }
        }
        let values = self.values_at(scene, &view, typed, held, &e)?;

        // The same look twice; one of them changes.
        let terms = e.terms(n, &values)?;
        let mut looks = [n; 2];
        for look in &mut looks {
            *look = e.mix(n, &terms)?;
            if f.on_canvas {
                if let Some(c) = e.extra[0].get(&n).cloned() {
                    e.add_to_form(*look, &c)?;
                }
                e.form_to_canvas(n, *look, &values)?;
            }
        }
        let [from, to] = looks;
        if let Some(c) = own.and_then(|o| o.at(held)).filter(|_| !f.reset) {
            e.add_to_form(to, &c)?;
        }
        let space = match e.parent_deformer(n) {
            Some(d) if local => Some(e.space(d, &values)?),
            _ => None,
        };
        let space = space.as_ref();
        e.change_form(n, to, space, &f.change, f.movement.as_ref())?;
        if let Some(d) = &f.distort {
            e.bend_form(n, to, space, &mut |p| d.apply(p))?;
        }
        if let Some(b) = &f.brush {
            e.bend_form(n, to, space, &mut |p| b.apply(p))?;
        }

        let coordinates = e.get(from, "coordType").filter(|_| local);
        let coordinates = coordinates.and_then(|c| e.text(c, "coordName"));
        let coordinates = format!(
            r#"<CoordType><s xs.n="coordName">{}</s></CoordType>"#,
            coordinates.unwrap_or("Canvas")
        );
        let coordinates = self.e.build(&coordinates, &[])?;
        let none = self.known_guid("CFormGuid", NO_GUID);
        let text = format!(
            r#"<FramePosAndForm framePos="{}">{}{}</FramePosAndForm>"#,
            f.frame,
            e.form_text(to, class, "targetForm")?,
            e.form_text(from, class, "originalForm")?
        );
        let names = [("none", none), ("coordinates", coordinates)];
        let new = self.e.build(&text, &names)?;

        let effect = self.form_effect(track)?;
        self.e.set_flag(effect, "isApplyEditResult", true);
        self.name_parts(effect, &e, n)?;
        let known = self.forms_of(track, local).into_iter();
        let mut known = known.filter(|k| self.e.guid(*k, "guid") == &*guid);
        let forms = match known.next() {
            Some(k) => k,
            None => self.new_forms(track, effect, &e, n, guid_class, local)?,
        };
        let mut keys = self.form_keys(forms)?;
        keys.retain(|(at, _)| *at != f.frame);
        keys.push((f.frame, new));
        self.put_form_keys(forms, keys)?;

        let time = self.e.need(forms, "attrTimeRemapping")?;
        let rules = self.rules(scene, time)?;
        let Data::Curve(mut curve) = self.data(time)? else {
            return fail("the frames of the forms have no curve");
        };
        let old = curve.keys.iter().find(|k| k.frame == f.frame);
        let value = old.map_or(f64::from(f.frame), |k| k.value);
        curve.set(f.frame, value, f.curve, &rules);
        self.put_data(time, &Data::Curve(curve))
    }

    /// Take forms away. Gives back how many there were.
    pub fn delete_forms(&mut self, track: Node, which: &Chosen) -> Result<usize, Error> {
        let scene = self.scene_of(track)?;
        let mut count = 0;
        for forms in self.chosen_forms(track, which)? {
            let mut keys = self.form_keys(forms)?;
            let all = keys.len();
            keys.retain(|(f, _)| !which.has(*f));
            count += all - keys.len();
            if keys.is_empty() {
                self.drop_forms(track, forms)?;
                continue;
            }
            self.put_form_keys(forms, keys)?;
            let time = self.e.need(forms, "attrTimeRemapping")?;
            if let Data::Curve(mut curve) = self.data(time)? {
                let rules = self.rules(scene, time)?;
                curve.remove(|k| which.has(k.frame), &rules);
                self.put_data(time, &Data::Curve(curve))?;
            }
        }
        Ok(count)
    }

    /// Bring forms to other frames, or copies of them. Those that are there
    /// give way. Gives back how many were moved.
    pub fn move_forms(
        &mut self,
        track: Node,
        which: &Chosen,
        by: i32,
        copy: bool,
    ) -> Result<usize, Error> {
        let scene = self.scene_of(track)?;
        let mut count = 0;
        for forms in self.chosen_forms(track, which)? {
            let (moving, mut keys): (Vec<_>, Vec<_>) = self
                .form_keys(forms)?
                .into_iter()
                .partition(|(f, _)| which.has(*f));
            if moving.is_empty() || by == 0 {
                continue;
            }
            count += moving.len();
            if copy {
                keys.extend(moving.iter().copied());
            }
            for (frame, node) in moving {
                let node = match copy {
                    true => self.copy_graph(node, |_| false),
                    false => node,
                };
                self.e.set_i32(node, "framePos", frame + by);
                keys.retain(|(f, _)| *f != frame + by);
                keys.push((frame + by, node));
            }
            self.put_form_keys(forms, keys)?;
            let time = self.e.need(forms, "attrTimeRemapping")?;
            if let Data::Curve(mut curve) = self.data(time)? {
                let rules = self.rules(scene, time)?;
                let mut moved = curve.taken(|k| which.has(k.frame));
                for k in &mut moved {
                    k.move_by(f64::from(by), 1.0, f64::from(by));
                }
                curve.exchange(|k| !copy && which.has(k.frame), &moved, &rules);
                self.put_data(time, &Data::Curve(curve))?;
            }
        }
        Ok(count)
    }

    /// Forms of objects that a model does not have are of no use. Gives back
    /// their ids.
    pub(super) fn settle_forms(&mut self, track: Node, file: &Path) -> Result<Vec<String>, Error> {
        let all = self.all_forms(track);
        if all.is_empty() {
            return Ok(Vec::new());
        }
        let bad = |e: &dyn std::fmt::Display| Error(format!("{}: {e}", file.display()));
        let data = std::fs::read(file).map_err(|e| bad(&e))?;
        let model = Editor::open(&data)?;
        let mut lost = Vec::new();
        for forms in all {
            let guid = self.e.guid(forms, "guid");
            if model.by_guid(guid).is_none() {
                lost.push(self.formed_object(forms).to_owned());
                self.drop_forms(track, forms)?;
            }
        }
        lost.dedup();
        Ok(lost)
    }

    // --- Values ------------------------------------------------------------------

    /// Parameter values of a model at a frame, with what controllers do.
    fn values_at(
        &self,
        scene: Node,
        view: &Scene,
        track: &Track,
        frame: f64,
        e: &Editor,
    ) -> Result<Values, Error> {
        let m = model_of(track)?;
        let mut values = e.defaults()?;
        let mut put = |id: &str, v: f32| {
            if let Ok(p) = e.parameter(id) {
                values.insert(e.guid(p, "guid").to_owned(), v);
            }
        };
        for a in &m.parameters {
            put(short_id(&a.id), m.parameter(a, frame) as f32);
        }
        let involved = controllers::involved(view);
        if involved.contains(&track.guid) {
            let opened = self.open_all(scene, &involved)?;
            let models = opened.iter().map(|(g, o)| (g.clone(), &o.model));
            let mut following = Following::new(view, models.collect());
            let start = |t: &Track, frame: f64| opened[&t.guid].pose(t, frame);
            let moved = following.at(frame, &start).remove(&track.guid);
            let ids = opened[&track.guid].model.moc().ids(Sec::ParameterId);
            for (i, v) in moved.into_iter().flatten() {
                put(&ids[i], v);
            }
        }
        Ok(values)
    }

    // --- Reading and writing -----------------------------------------------------

    fn scene_of(&self, track: Node) -> Result<Node, Error> {
        self.e.need(track, "_sceneSource")
    }

    /// The forms of all objects, in one of the two tables.
    fn forms_of(&self, track: Node, local: bool) -> Vec<Node> {
        let table = if local {
            "formMapOnLocal"
        } else {
            "formMapOnGlobal"
        };
        let set = self.e.get(track, "formAnimationSet");
        let entries = set.map(|s| self.e.items(s, table)).unwrap_or_default();
        let entries = entries.into_iter();
        entries.filter_map(|x| self.e.get(x, "value")).collect()
    }

    fn all_forms(&self, track: Node) -> Vec<Node> {
        let mut all = self.forms_of(track, true);
        all.extend(self.forms_of(track, false));
        all
    }

    /// The id of the object that has these forms.
    fn formed_object(&self, forms: Node) -> &str {
        let time = self.e.get(forms, "attrTimeRemapping");
        let id = time.map(|a| self.e.id(a)).unwrap_or_default();
        let short = PREFIXES.iter().find_map(|p| id.strip_prefix(p));
        short.unwrap_or_default()
    }

    fn chosen_forms(&self, track: Node, which: &Chosen) -> Result<Vec<Node>, Error> {
        let mut all = self.all_forms(track);
        let Some(wanted) = &which.objects else {
            return Ok(all);
        };
        let ids: Vec<&str> = all.iter().map(|k| self.formed_object(*k)).collect();
        if let Some(w) = wanted.iter().find(|w| !ids.contains(&w.as_str())) {
            let mut ids = ids;
            ids.sort_unstable();
            ids.dedup();
            return fail(match ids.is_empty() {
                true => format!("{w} has no forms at frames; no object of the track has"),
                false => format!("{w} has no forms at frames; these do: {}", ids.join(", ")),
            });
        }
        all.retain(|k| wanted.iter().any(|w| w == self.formed_object(*k)));
        Ok(all)
    }

    fn form_keys(&self, forms: Node) -> Result<Vec<(i32, Node)>, Error> {
        let keys = self.e.items(forms, "framePosKeyformList").into_iter();
        let one = |k| Ok((self.e.number(k, "framePos")?, k));
        keys.map(one).collect()
    }

    /// The list of the forms, and the table that finds them by their frames.
    fn put_form_keys(&mut self, forms: Node, mut keys: Vec<(i32, Node)>) -> Result<(), Error> {
        keys.sort_by_key(|(f, _)| *f);
        let names: Vec<String> = keys.iter().map(|(f, _)| f.to_string()).collect();
        let names: Vec<(&str, Node)> = names
            .iter()
            .zip(&keys)
            .map(|(name, (_, n))| (name.as_str(), *n))
            .collect();
        let entries = names.iter().map(|(f, _)| {
            format!(
                r#"<entry><i xs.n="key">{f}</i><FramePosAndForm xs.n="value" xs.ref="{f}" /></entry>"#
            )
        });
        let text = format!(
            r#"<hash_map count="{}">{}</hash_map>"#,
            keys.len(),
            entries.collect::<String>()
        );
        let map = self.e.build(&text, &names)?;
        self.e.o.set_field(forms, "cached_framePosKeyformMap", map);
        let list = keys.into_iter().map(|(_, n)| n).collect();
        self.e.set_list(forms, "framePosKeyformList", list)
    }

    /// The effect that says whether forms are shown; a new one stands first.
    fn form_effect(&mut self, track: Node) -> Result<Node, Error> {
        if let Some(effect) = self.e.get(track, "formEditEffect")
            && &*self.e.o[effect].tag == EFFECT.0
        {
            return Ok(effect);
        }
        let s = self.shared(track)?;
        let more = r#"<b xs.n="isApplyEditResult">true</b><b xs.n="isLocalFormAnimation">true</b>
<b xs.n="isFlattenView">false</b><carray_list xs.n="partList" count="0" />"#;
        let effect = self.effect(s, MODEL, EFFECT, false, Vec::new(), more, &[])?;
        let manager = self.e.need(track, "effectManager")?;
        let mut effects = self.e.items(manager, "effectList");
        effects.insert(0, effect);
        self.e.set_list(manager, "effectList", effects)?;
        self.e.o.set_field(track, "formEditEffect", effect);
        Ok(effect)
    }

    /// The timeline groups forms by the parts of their objects.
    fn name_parts(&mut self, effect: Node, e: &Editor, n: Node) -> Result<(), Error> {
        let mut at = Some(n).filter(|n| e.is_part(*n));
        let above = |n: Node| e.place_of(n).ok().map(|(p, _)| p);
        at = at.or_else(|| above(n));
        let mut steps = 0;
        while let Some(part) = at.filter(|_| steps < 100) {
            let guid = e.guid(part, "guid");
            let known = self.e.items(effect, "partList").into_iter();
            let mut known = known.filter(|p| self.e.guid(*p, "guid") == guid);
            if known.next().is_none() {
                let node = self.known_guid("CPartGuid", guid);
                let text = format!(
                    r#"<CMvPart_FormEdit><CPartId xs.n="id" idstr="{}" /><CPartGuid xs.n="guid" xs.ref="guid" />
<b xs.n="isShyMode">false</b><b xs.n="isExpanded">true</b></CMvPart_FormEdit>"#,
                    e.id(part)
                );
                let new = self.e.build(&text, &[("guid", node)])?;
                self.e.append(effect, "partList", new)?;
            }
            at = above(part);
            steps += 1;
        }
        Ok(())
    }

    /// Room for the forms of an object, with the curve of their frames.
    fn new_forms(
        &mut self,
        track: Node,
        effect: Node,
        e: &Editor,
        n: Node,
        guid_class: &str,
        local: bool,
    ) -> Result<Node, Error> {
        let guid = self.known_guid(guid_class, e.guid(n, "guid"));
        let id = e.id(n);
        let name = e.text(n, "localName").filter(|t| !t.is_empty());
        let name = escape(name.unwrap_or(id));
        let s = self.shared(track)?;
        let time = self.curve(
            s,
            MODEL,
            &New {
                id: format!("{}{id}", PREFIXES[usize::from(!local)]),
                name: &name,
                guid: Some(guid),
                absolute: true,
                range: [0.0, f64::MAX],
                ..New::default()
            },
        )?;
        let mut list = self.e.items(effect, "attrList");
        list.push(time);
        self.set_attributes(effect, list)?;

        let above = e.parent_deformer(n);
        let parent = self.known_guid(
            "CDeformerGuid",
            above.map_or(ROOT_DEFORMER, |d| e.guid(d, "guid")),
        );
        let above = above.map_or("FA_ROOT_DEFORMER", |d| e.tag(d));
        // Parts have no deformer above them.
        let parent_field = match e.is_part(n) {
            true => r#"<null xs.n="parentDeformerGuid" />"#,
            false => r#"<CDeformerGuid xs.n="parentDeformerGuid" xs.ref="parent" />"#,
        };
        let base = |start: &str| {
            format!(
                r#"<KeyFormsForObject{start}><{guid_class} xs.n="guid" xs.ref="guid" /><s xs.n="nameForDebug">{name}</s>
<array_list xs.n="framePosKeyformList" count="0" /><hash_map xs.n="cached_framePosKeyformMap" count="0" keyType="string" />
<CMvAttrF xs.n="attrTimeRemapping" xs.ref="time" />{parent_field}
<s xs.n="parentDeformerTypeName">{above}</s></KeyFormsForObject>"#
            )
        };
        let inside = base(r#" xs.n="super""#);
        let text = match e.tag(n) {
            "CArtMeshSource" => {
                let indices = e.text(n, "indices").unwrap_or_default().trim();
                let count = indices.split_ascii_whitespace().count();
                format!(
                    r#"<KeyFormsForArtMesh>{inside}<int-array xs.n="indices" count="{count}">{indices}</int-array></KeyFormsForArtMesh>"#
                )
            }
            "CWarpDeformerSource" => format!(
                r#"<KeyFormsForWarpDeformer>{inside}<i xs.n="col">{}</i><i xs.n="row">{}</i></KeyFormsForWarpDeformer>"#,
                e.number::<i32>(n, "col")?,
                e.number::<i32>(n, "row")?
            ),
            _ => base(""),
        };
        let names = [("guid", guid), ("time", time), ("parent", parent)];
        let forms = self.e.build(&text, &names)?;

        let mut entry = Object::new("entry");
        entry.children = vec![(Some("key".into()), guid), (Some("value".into()), forms)];
        let entry = self.e.o.add(entry);
        let set = self.e.need(track, "formAnimationSet")?;
        let table = if local {
            "formMapOnLocal"
        } else {
            "formMapOnGlobal"
        };
        let mut entries = self.e.items(set, table);
        entries.push(entry);
        self.put_table(set, table, entries)?;
        Ok(forms)
    }

    fn put_table(&mut self, set: Node, table: &str, entries: Vec<Node>) -> Result<(), Error> {
        let kind = match entries.is_empty() {
            true => r#" keyType="string""#,
            false => "",
        };
        let map = format!(r#"<hash_map count="0"{kind} />"#);
        let map = self.e.build(&map, &[])?;
        self.e.o.set_items(map, entries);
        self.e.o.set_field(set, table, map);
        Ok(())
    }

    /// Take all forms of an object away; with the last ones goes the effect.
    fn drop_forms(&mut self, track: Node, forms: Node) -> Result<(), Error> {
        let set = self.e.need(track, "formAnimationSet")?;
        for table in ["formMapOnLocal", "formMapOnGlobal"] {
            let mut entries = self.e.items(set, table);
            let all = entries.len();
            entries.retain(|x| self.e.get(*x, "value") != Some(forms));
            if entries.len() < all {
                self.put_table(set, table, entries)?;
            }
        }
        let Some(effect) = self.e.get(track, "formEditEffect") else {
            return Ok(());
        };
        if self.all_forms(track).is_empty() {
            let manager = self.e.need(track, "effectManager")?;
            self.e.retain(manager, "effectList", |_, x| x != effect);
            let none = self.e.o.null();
            self.e.o.set_field(track, "formEditEffect", none);
            return Ok(());
        }
        let time = self.e.get(forms, "attrTimeRemapping");
        let mut list = self.e.items(effect, "attrList");
        list.retain(|a| Some(*a) != time);
        self.set_attributes(effect, list)
    }
}
