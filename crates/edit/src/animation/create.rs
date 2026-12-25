//! New projects, scenes and tracks, and the files they lead to.

use std::path::Path;

use l2d_caff::{Archive, Entry, Method, TAG_MAIN_XML};
use l2d_project::place::file_name;
use l2d_xml::{Node, Object, java_f32, java_f64};

use super::{Animator, curve_name};
use crate::templates::escape;
use crate::{Editor, Error, fail};

/// Where a motion is played. Only some players can use free handles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    /// All runtimes, also Unity: handles stay at a third.
    Unity,
    Sdk,
    AfterEffects,
    Movie,
}

impl Target {
    pub const NAMES: [(&'static str, Target); 4] = [
        ("unity", Target::Unity),
        ("sdk", Target::Sdk),
        ("after effects", Target::AfterEffects),
        ("movie", Target::Movie),
    ];

    fn stored(self) -> &'static str {
        match self {
            Target::Unity => "FOR_UNITY_SDK",
            Target::Sdk => "FOR_SDK",
            Target::AfterEffects => "FOR_AE_PLUGIN",
            Target::Movie => "FOR_MOVIE",
        }
    }
}

/// What can be set on a scene; the rest stays.
#[derive(Debug, Clone, Default)]
pub struct SceneChange {
    pub name: Option<String>,
    /// The group of the motion in the model's settings.
    pub tag: Option<String>,
    pub size: Option<[i32; 2]>,
    pub fps: Option<f64>,
    /// The number of frames.
    pub frames: Option<i32>,
    /// First and last frame that is worked on.
    pub work_area: Option<[i32; 2]>,
    /// Seconds; negative ones take the setting away.
    pub fade_in: Option<f64>,
    pub fade_out: Option<f64>,
    pub loops: Option<bool>,
    /// Keep copies of all keys before and behind the scene, so that curves
    /// run on smoothly when it repeats.
    pub loop_keys: Option<bool>,
    pub export: Option<bool>,
    pub target: Option<Target>,
    /// Place among the scenes, from 0.
    pub index: Option<usize>,
}

/// The guid of the root track in all scenes of all projects.
const ROOT: &str = "a769b6c2-a77d-4315-8545-66aa48c21cab";
const FREE: f64 = f64::MAX;

const MODEL: &str = "CMvTrack_Live2DModel_Source";

/// Effects of a model: classes and ids.
const EYES: (&str, &str) = ("CMvEffect_EyeBlink", "Effects:EyeBlink");
const MOUTH: (&str, &str) = ("CMvEffect_LipSync", "Effects:LipSync");
pub(super) const PARAMETERS: (&str, &str) = ("CMvEffect_Live2DParameter", "Effects:Live2DParam");
pub(super) const PARTS: (&str, &str) = ("CMvEffect_Live2DPartsVisible", "live2DPartsOpacity_");

/// Effects that a model track also has in a field.
const EFFECT_FIELDS: [(&str, &str); 4] = [
    (PARAMETERS.0, "keyParamEffect"),
    (PARTS.0, "partsVisibleEffect"),
    (MOUTH.0, "lipSyncEffect"),
    (EYES.0, "eyeBlinkEffect"),
];

/// The parts of a new track that differ.
#[derive(Clone, Copy)]
pub(super) struct NewTrack<'a> {
    pub class: &'a str,
    /// The name that was asked for.
    pub name: Option<&'a str>,
    /// The name of the file.
    pub stem: &'a str,
    pub length: i32,
    pub resource: Option<Node>,
    pub effects: &'a [Node],
    pub more: &'a str,
}

/// The parts of a new attribute that differ.
pub(super) struct New<'a> {
    pub id: String,
    pub name: &'a str,
    pub guid: Option<Node>,
    pub options: String,
    pub absolute: bool,
    pub base: f64,
    pub range: [f64; 2],
    pub repeat: Option<[f64; 2]>,
    /// Without keys.
    pub fixed: bool,
}

impl Default for New<'_> {
    fn default() -> Self {
        New {
            id: String::new(),
            name: "",
            guid: None,
            options: r#"<hash_map xs.n="optionParam" count="0" keyType="string" />"#.into(),
            absolute: false,
            base: 0.0,
            range: [-FREE, FREE],
            repeat: None,
            fixed: false,
        }
    }
}

/// Things that all attributes of a track share.
#[derive(Clone, Copy)]
pub(super) struct Shared {
    track: Node,
    absolute: Node,
    relative: Node,
}

/// Start of the text of an attribute.
fn attribute(id: &str, name: &str, guid: bool, options: &str, class: &str) -> String {
    let guid = match guid {
        true => r#"<Guid xs.n="guid" xs.ref="guid" />"#,
        false => r#"<null xs.n="guid" />"#,
    };
    format!(
        r#"<ICMvAttr xs.n="super"><b xs.n="isShyMode">false</b><b xs.n="isFreezeMode">false</b>
<CAttrId xs.n="id" idstr="{id}" /><s xs.n="name">{}</s>{guid}<b xs.n="isActive">true</b>
<AdaptType xs.n="adaptType" xs.ref="type" />{options}<{class} xs.n="track" xs.ref="track" /></ICMvAttr>"#,
        escape(name)
    )
}

/// Fields of a value sequence that has not been used yet.
fn sequence(class: &str, base: f64) -> String {
    format!(
        r#"<ACValueSequence xs.n="super"><d xs.n="curMin">4.9E-324</d><d xs.n="curMax">1.7976931348623157E308</d>
<i xs.n="posStart">0</i><null xs.n="keyPts2" /><i xs.n="keyMin">0</i><i xs.n="keyMax">0</i>
<d xs.n="lastValue">NaN</d><i xs.n="lastPos">-1</i><{class} xs.n="attr" xs.ref="self" />
<d xs.n="baseValue">{}</d></ACValueSequence>"#,
        java_f64(base)
    )
}

impl Animator {
    /// A project without scenes.
    pub fn new(target: Target) -> Result<Self, Error> {
        let blending = crate::random_uuid();
        let group = crate::random_uuid();
        let target = target.stored();
        let text = format!(
            r##"<?xml version="1.0" encoding="UTF-8"?>
<?version SerializeFormatVersion:2?>
<root fileFormatVersion="503000004">
<shared>
<CResourceManager xs.id="#manager"><CResourceGroup xs.n="rootGroup">
<ACResourceEntry xs.n="super"><null xs.n="parentGuid" /><CResourceManager xs.n="_resourceManager" xs.ref="#manager" /></ACResourceEntry>
<CResourceGroupGuid xs.n="guid" uuid="{group}" note="Root Resource Group" />
<carray_list xs.n="_childGuids" count="0" /><s xs.n="name">Resources</s></CResourceGroup>
<carray_list xs.n="_resourceRefList" count="0" /><hash_map xs.n="resourceGuidMap" count="0" keyType="string" />
<carray_list xs.n="_resourceGroupList" count="0" /><hash_map xs.n="resourceGroupGuidMap" count="0" keyType="string" />
<null xs.n="_sceneSource" /></CResourceManager>
</shared>
<main>
<CAnimation><s xs.n="name">Untitled Animation</s><null xs.n="file" /><carray_list xs.n="_scenes" count="0" />
<null xs.n="currentScene" /><CResourceManager xs.n="resourceManager" xs.ref="#manager" />
<EditorEdition xs.n="editorEdition"><i xs.n="edition">15</i></EditorEdition>
<CSceneBlendingSettingsSource xs.n="sceneBlendingSettings"><CSceneBlendingSettingsGuid xs.n="guid" uuid="{blending}" note="(no debug info)" />
<carray_list xs.n="playlists" count="0" /><carray_list xs.n="sceneGroups" count="0" /></CSceneBlendingSettingsSource>
<b xs.n="hideAbsolutePathIfLinkError">false</b><Animation xs.n="targetVersion" v="{target}" />
<b xs.n="isSmoothCurveLegacyMode">false</b></CAnimation>
</main>
</root>"##
        );
        let main = Entry {
            name: "main.xml".into(),
            tag: TAG_MAIN_XML.into(),
            method: Method::Fast,
            keyed: true,
            data: text.replace('\n', "\r\n").into_bytes(),
        };
        Self::of(&Archive {
            // Any number will do; the reference takes a random one.
            key: 0x4c32_4421,
            entries: vec![main],
            ..Archive::default()
        })
    }

    // --- Scenes ------------------------------------------------------------------

    /// A new scene at the end. With a model it gets its size and shows it.
    pub fn create_scene(
        &mut self,
        change: &SceneChange,
        model: Option<&Path>,
    ) -> Result<Node, Error> {
        let e = &mut self.e;
        let scene = e.o.add(Object::new("CSceneSource"));
        let guid = e.new_guid("CSceneGuid");
        let root = e.o.add(Object::new("CMvTrack_Group_Source"));
        // One node for all scenes, also when there is none yet.
        let old = e.items(e.model, "_scenes").into_iter();
        let old = old
            .filter_map(|s| e.get(e.get(s, "rootTrack")?, "guid"))
            .next();
        let root_guid = old.unwrap_or_else(|| {
            let mut o = Object::new("CTrackGuid");
            o.set_attr("uuid", ROOT);
            o.set_attr("note", "Root CMvTrack_Group_Source");
            e.o.add(o)
        });
        let animation = e.model;
        let target = e
            .get(animation, "targetVersion")
            .ok_or_else(|| Error("no target".into()));
        let target = target.map(|t| e.o[t].attr("v").unwrap_or("FOR_UNITY_SDK").to_owned());
        let target = target.unwrap_or_else(|_| "FOR_UNITY_SDK".to_owned());
        let restricted = target == "FOR_UNITY_SDK";
        let text = format!(
            r#"<CSceneSource exportMotionFile="true" loopMotionEditAssist="false"><s xs.n="sceneName">Scene</s>
<CImageCanvas xs.n="canvas"><i xs.n="pixelWidth">1280</i><i xs.n="pixelHeight">720</i><CColor xs.n="background" /></CImageCanvas>
<CSceneGuid xs.n="guid" xs.ref="guid" /><s xs.n="tag" />
<CTrackSourceSet xs.n="trackSourceSet"><carray_list xs.n="_sources" count="1"><CMvTrack_Group_Source xs.ref="root" /></carray_list></CTrackSourceSet>
<CMvTrack_Group_Source xs.n="rootTrack" xs.ref="root" />
<CMvMovieInfo xs.n="movieInfo" durationLock="false"><i xs.n="width">320</i><i xs.n="height">240</i>
<i xs.n="duration">99</i><d xs.n="fps">30.0</d><i xs.n="workspaceStart">0</i><i xs.n="workspaceEnd">99</i>
<CColor xs.n="background" /><i xs.n="fadeInMSec">-1</i><i xs.n="fadeOutMSec">-1</i>
<b xs.n="isBezierRestricted">{restricted}</b><b xs.n="isLoopMotion">false</b><i xs.n="startFrame">0</i>
<CFrameIndexType xs.n="frameIndexType" v="ZERO_INDEX" /></CMvMovieInfo>
<CAnimation xs.n="_animation" xs.ref="animation" /><hash_map xs.n="marker" count="0" keyType="string" />
<CCurveType xs.n="defaultParameterCurveType" v="SMOOTH" /><CCurveType xs.n="defaultPartCurveType" v="STEP" />
<b xs.n="fixAspect">true</b><Animation xs.n="targetVersion" v="{target}" /><b xs.n="lockMarker">false</b>
<array_list xs.n="onionSkinMarker" count="0" /><b xs.n="lockOnionSkinMarker">false</b>
<ParameterBookmarkLabelCarrierTrackSet xs.n="parameterBookmarkCarrierTrackSet"><CSceneSource xs.n="_owner" xs.ref="scene" />
<carray_list xs.n="_trackSortInfo" count="0" /></ParameterBookmarkLabelCarrierTrackSet></CSceneSource>"#
        );
        let names = [
            ("guid", guid),
            ("root", root),
            ("animation", animation),
            ("scene", scene),
        ];
        e.fill(scene, &text, &names)?;
        let bounds = [640.0, 480.0];
        let text = format!(
            r#"<CMvTrack_Group_Source>{}<carray_list xs.n="_childTrackGuids" count="0" />{}</CMvTrack_Group_Source>"#,
            track_base("CMvTrack_Group_Source", "Root", 50, false, false),
            rectangle(bounds)
        );
        let names = [("guid", root_guid), ("self", root), ("scene", scene)];
        e.fill(root, &text, &names)?;
        e.append(animation, "_scenes", scene)?;
        if e.get(animation, "currentScene").is_none() {
            e.o.set_field(animation, "currentScene", scene);
            let manager = e.need(animation, "resourceManager")?;
            e.o.set_field(manager, "_sceneSource", scene);
        }

        let mut change = change.clone();
        let model = model.map(Model::open).transpose()?;
        if let Some(m) = &model {
            change.size = change.size.or(Some(m.size.map(|v| v as i32)));
        }
        self.change_scene(scene, &change)?;
        if let Some(m) = &model {
            let track = self.add_model_track(scene, m, None)?;
            let size = self.scene_size(scene)?;
            self.fit_track(track, m.size, size)?;
        }
        Ok(scene)
    }

    pub(super) fn scene_size(&self, scene: Node) -> Result<[f32; 2], Error> {
        let canvas = self.e.need(scene, "canvas")?;
        Ok([
            self.e.number(canvas, "pixelWidth")?,
            self.e.number(canvas, "pixelHeight")?,
        ])
    }

    /// Number of the last frame.
    pub(super) fn last_frame(&self, scene: Node) -> Result<i32, Error> {
        self.e.number(self.e.need(scene, "movieInfo")?, "duration")
    }

    pub(super) fn fps(&self, scene: Node) -> Result<f64, Error> {
        self.e.number(self.e.need(scene, "movieInfo")?, "fps")
    }

    pub fn change_scene(&mut self, scene: Node, c: &SceneChange) -> Result<(), Error> {
        let info = self.e.need(scene, "movieInfo")?;
        let canvas = self.e.need(scene, "canvas")?;
        if let Some(name) = &c.name {
            if name.is_empty() {
                return fail("a scene needs a name");
            }
            self.e.set_text(scene, "sceneName", "s", name);
        }
        if let Some(tag) = &c.tag {
            self.e.set_text(scene, "tag", "s", tag);
        }
        if let Some([w, h]) = c.size {
            if ![w, h].iter().all(|v| (16..=10_000).contains(v)) {
                return fail("the sides of a scene are 16 to 10000 pixels long");
            }
            self.e.set_i32(canvas, "pixelWidth", w);
            self.e.set_i32(canvas, "pixelHeight", h);
        }
        if let Some(fps) = c.fps {
            if !(1.0..=120.0).contains(&fps) {
                return fail("1 to 120 frames per second");
            }
            self.set_f64(info, "fps", fps);
        }
        if let Some(frames) = c.frames {
            self.change_length(scene, frames - 1)?;
        }
        let last = self.last_frame(scene)?;
        if let Some([a, b]) = c.work_area {
            if a < 0 || b < a || b > last {
                return fail(format!("the work area lies between 0 and {last}"));
            }
            self.e.set_i32(info, "workspaceStart", a);
            self.e.set_i32(info, "workspaceEnd", b);
        }
        for (field, fade) in [("fadeInMSec", c.fade_in), ("fadeOutMSec", c.fade_out)] {
            if let Some(s) = fade {
                self.e.set_i32(info, field, milliseconds(s));
            }
        }
        if let Some(v) = c.loops {
            self.e.set_flag(info, "isLoopMotion", v);
        }
        if let Some(v) = c.loop_keys {
            self.e.o[scene].set_attr("loopMotionEditAssist", v.to_string());
        }
        if let Some(v) = c.export {
            self.e.o[scene].set_attr("exportMotionFile", v.to_string());
        }
        if let Some(t) = c.target {
            let node = self.e.o.constant("Animation", t.stored());
            self.e.o.set_field(scene, "targetVersion", node);
            self.e
                .set_flag(info, "isBezierRestricted", t == Target::Unity);
            self.update_scene(scene)?;
        }
        if let Some(i) = c.index {
            let mut all = self.scenes();
            all.retain(|s| *s != scene);
            all.insert(i.min(all.len()), scene);
            self.e.set_list(self.e.model, "_scenes", all)?;
        }
        if c.loop_keys == Some(true) {
            self.update_scene(scene)?;
        }
        Ok(())
    }

    /// Give a scene another length. The work area and tracks that filled the
    /// scene go along; keys stay.
    pub(super) fn change_length(&mut self, scene: Node, last: i32) -> Result<(), Error> {
        if !(0..=1_000_000).contains(&last) {
            return fail("a scene has at least one frame");
        }
        let info = self.e.need(scene, "movieInfo")?;
        let old = self.last_frame(scene)?;
        self.e.set_i32(info, "duration", last);
        let area: i32 = self.e.number(info, "workspaceEnd")?;
        if area == old || area > last {
            self.e.set_i32(info, "workspaceEnd", last);
        }
        let start: i32 = self.e.number(info, "workspaceStart")?;
        if start >= last {
            self.e.set_i32(info, "workspaceStart", (last - 1).max(0));
        }
        for t in self.tracks(scene) {
            let start: i32 = self.e.number(t, "start")?;
            let length: i32 = self.e.number(t, "duration")?;
            let end = start + length - 1;
            // The samples have tracks that end a frame earlier.
            let full = start == 0 && (end == old || end == old - 1);
            if full && !self.is_sound(t) {
                self.e.set_i32(t, "duration", last + 1);
            }
        }
        if self.loop_keys(scene) {
            self.repeat_keys(scene, old.min(last))?;
        }
        Ok(())
    }

    pub fn delete_scene(&mut self, scene: Node) -> Result<(), Error> {
        let mut all = self.scenes();
        if all.len() < 2 {
            return fail("a project needs at least one scene");
        }
        if let Some(s) = all.iter().find(|s| self.shown_in(**s).contains(&scene)) {
            return fail(format!("it is shown in the scene {}", self.scene_name(*s)));
        }
        all.retain(|s| *s != scene);
        let e = &mut self.e;
        let next = all[0];
        e.set_list(e.model, "_scenes", all)?;
        if e.get(e.model, "currentScene") == Some(scene) {
            e.o.set_field(e.model, "currentScene", next);
        }
        let manager = e.need(e.model, "resourceManager")?;
        if e.get(manager, "_sceneSource") == Some(scene) {
            e.o.set_field(manager, "_sceneSource", next);
        }
        let guid = e.guid(scene, "guid").to_owned();
        let blending = e.get(e.model, "sceneBlendingSettings");
        for list in blending
            .map(|b| e.items(b, "playlists"))
            .unwrap_or_default()
        {
            e.retain(list, "list", |e, i| e.guid(i, "guid") != guid);
        }
        self.drop_unused_files()
    }

    /// A copy of a scene at the end.
    pub fn copy_scene(&mut self, scene: Node, name: &str) -> Result<Node, Error> {
        let copy = self.copy_graph(scene, |tag| matches!(tag, "CSceneGuid" | "CTrackGuid"));
        self.e.set_text(copy, "sceneName", "s", name);
        // All scenes have the same root.
        let root = self.e.need(copy, "rootTrack")?;
        let old = self.e.need(self.e.need(scene, "rootTrack")?, "guid")?;
        let new = self.e.need(root, "guid")?;
        self.replace_everywhere(copy, new, old);
        // Scenes that it shows are the same ones.
        for (from, to) in self.tracks(scene).into_iter().zip(self.tracks(copy)) {
            if let Some(guid) = self.e.get(from, "resourceGuid") {
                self.e.o.set_field(to, "resourceGuid", guid);
            }
        }
        self.e.append(self.e.model, "_scenes", copy)?;
        Ok(copy)
    }

    // --- Tracks --------------------------------------------------------------------

    /// Show a model in a scene, for its whole length.
    pub fn add_model(
        &mut self,
        scene: Node,
        file: &Path,
        name: Option<&str>,
    ) -> Result<Node, Error> {
        let model = Model::open(file)?;
        let track = self.add_model_track(scene, &model, name)?;
        let size = self.scene_size(scene)?;
        self.fit_track(track, model.size, size)?;
        Ok(track)
    }

    /// Place something so that all of it can be seen in the middle.
    pub(super) fn fit_track(
        &mut self,
        track: Node,
        own: [f32; 2],
        scene: [f32; 2],
    ) -> Result<(), Error> {
        let scale = (scene[0] / own[0]).min(scene[1] / own[1]).min(1.0) * 100.0;
        for name in ["scalex", "scaley"] {
            let a = self.attribute(track, name)?;
            let data = self.e.need(a, "valueData")?;
            self.set_f64(
                data,
                "baseValue",
                f64::from((scale * 100.0).round() / 100.0),
            );
        }
        Ok(())
    }

    fn add_model_track(
        &mut self,
        scene: Node,
        m: &Model,
        name: Option<&str>,
    ) -> Result<Node, Error> {
        let resource = self.resource(&m.file, "CResource_Linked_Model")?;
        let track = self.e.o.add(Object::new(MODEL));
        let s = self.shared(track)?;
        let mut effects = Vec::new();
        effects.extend(self.eye_effect(s, &m.eyes)?);
        effects.extend(self.mouth_effect(s, &m.mouth)?);
        let list = m.parameters.iter().map(|p| self.parameter_curve(s, p));
        let list = list.collect::<Result<Vec<_>, _>>()?;
        let groups = parameter_groups(&m.groups);
        effects.push(self.effect(s, MODEL, PARAMETERS, false, list, &groups, &[])?);
        let list = m.parts.iter().map(|p| self.part_curve(s, p));
        let list = list.collect::<Result<Vec<_>, _>>()?;
        effects.push(self.effect(s, MODEL, PARTS, false, list, "", &[])?);
        let middle = m.size.map(|v| v / 2.0);
        effects.push(self.placement(s, MODEL, scene, middle)?);

        let field = |(class, field): &(&str, &str)| {
            let found = effects.iter().any(|x| &*self.e.o[*x].tag == *class);
            match found {
                true => format!(r#"<{class} xs.n="{field}" xs.ref="{class}" />"#),
                false => format!(r#"<null xs.n="{field}" />"#),
            }
        };
        let fields: String = EFFECT_FIELDS.iter().map(field).collect();
        let more = format!(
            r#"{fields}<null xs.n="formEditEffect" />
<FormAnimationSet xs.n="formAnimationSet"><hash_map xs.n="formMapOnGlobal" count="0" keyType="string" />
<hash_map xs.n="formMapOnLocal" count="0" keyType="string" /><{MODEL} xs.n="trackSource" xs.ref="self" /></FormAnimationSet>
{}<ParameterBookmarkLabelSet xs.n="parameterBookmarkLabelSet"><carray_list xs.n="labels" count="0" /></ParameterBookmarkLabelSet>"#,
            rectangle(m.size)
        );
        let stem = m.file.file_stem().unwrap_or_default().to_string_lossy();
        let length = self.last_frame(scene)? + 1;
        let new = NewTrack {
            class: MODEL,
            name,
            stem: &stem,
            length,
            resource: Some(resource),
            effects: &effects,
            more: &more,
        };
        self.finish_track(scene, track, &new)?;
        Ok(track)
    }

    fn eye_effect(&mut self, s: Shared, ids: &[String]) -> Result<Option<Node>, Error> {
        if ids.is_empty() {
            return Ok(None);
        }
        let list = vec![
            self.curve(s, MODEL, &relative("eyeOpen", "Eye Blink", 1.0, [0.0, 1.0]))?,
            self.curve(
                s,
                MODEL,
                &relative("effectLevel", "Effect", 100.0, [0.0, 100.0]),
            )?,
        ];
        let more = affected(ids) + r#"<b xs.n="invert">false</b><b xs.n="relative">true</b>"#;
        self.effect(s, MODEL, EYES, true, list, &more, &[])
            .map(Some)
    }

    fn mouth_effect(&mut self, s: Shared, ids: &[String]) -> Result<Option<Node>, Error> {
        if ids.is_empty() {
            return Ok(None);
        }
        let fixed = |id, name, base, range| New {
            fixed: true,
            ..relative(id, name, base, range)
        };
        let list = vec![
            self.curve(s, MODEL, &relative("soundLevel", "Volume", 0.0, [0.0, 1.0]))?,
            self.curve(s, MODEL, &fixed("lipSyncScale", "Scale", 2.0, [-4.0, 4.0]))?,
            self.curve(s, MODEL, &fixed("lipSyncBase", "Base", 0.0, [0.0, 1.0]))?,
            self.curve(
                s,
                MODEL,
                &relative("lipSyncLevel", "Effect", 100.0, [0.0, 100.0]),
            )?,
        ];
        let more = affected(ids)
            + r#"<null xs.n="syncTrackGuid" /><b xs.n="isInvert">false</b><b xs.n="isRelative">true</b>"#;
        self.effect(s, MODEL, MOUTH, true, list, &more, &[])
            .map(Some)
    }

    /// Bring the curves of a track to a model. Gives back ids and guids of all
    /// parameters and parts.
    pub(super) fn renew_model(
        &mut self,
        scene: Node,
        track: Node,
        m: &Model,
    ) -> Result<Vec<(String, String)>, Error> {
        let s = self.shared(track)?;
        let mut known = Vec::new();
        for class in [PARAMETERS.0, PARTS.0] {
            let effect = self.model_effect(track, class)?;
            let old = self.e.items(effect, "attrList");
            let mut new = match class == PARAMETERS.0 {
                true => {
                    let list = m.parameters.iter().map(|p| self.parameter_curve(s, p));
                    list.collect::<Result<Vec<_>, _>>()?
                }
                false => {
                    let list = m.parts.iter().map(|p| self.part_curve(s, p));
                    list.collect::<Result<Vec<_>, _>>()?
                }
            };
            for a in &mut new {
                let (id, guid) = (self.e.id(*a), self.e.guid(*a, "guid"));
                known.push((id.to_owned(), guid.to_owned()));
                let name = self.curve_name(*a);
                let same_id = old.iter().find(|o| self.curve_name(**o) == name);
                let same =
                    same_id.or_else(|| old.iter().find(|o| self.e.guid(**o, "guid") == guid));
                if let Some(o) = same.copied() {
                    self.take_over(o, *a)?;
                    *a = o;
                }
            }
            // The first attribute can be the one of the root part.
            let root = old
                .first()
                .filter(|o| self.curve_name(**o) == "__RootPart__");
            new.splice(0..0, root.copied());
            self.set_attributes(effect, new)?;
            if class == PARAMETERS.0 {
                let old = self.e.items(effect, "parameterGroupList");
                let text = parameter_groups(&m.groups);
                let list = self.e.build(&text, &[])?;
                self.e.o.set_field(effect, "parameterGroupList", list);
                for g in self.e.items(effect, "parameterGroupList") {
                    let guid = self.e.guid(g, "guid").to_owned();
                    let Some(o) = old.iter().find(|o| self.e.guid(**o, "guid") == guid) else {
                        continue;
                    };
                    for field in ["isShyMode", "isFreezeMode", "attrFrameStep"] {
                        if let Some(v) = self.e.o.field(*o, field) {
                            self.e.o.set_field(g, field, v);
                        }
                    }
                }
            }
        }
        for ((class, id), field, ids) in [
            (EYES, "eyeBlinkEffect", &m.eyes),
            (MOUTH, "lipSyncEffect", &m.mouth),
        ] {
            let manager = self.e.need(track, "effectManager")?;
            match (self.e.get(track, field), ids.is_empty()) {
                (Some(old), true) => {
                    self.e.retain(manager, "effectList", |_, x| x != old);
                    let none = self.e.o.null();
                    self.e.o.set_field(track, field, none);
                }
                (Some(old), false) => {
                    let list = self.e.build(&affected(ids), &[])?;
                    self.e.o.set_field(old, "effectParameterAttrIds", list);
                }
                (None, false) => {
                    let new = match class == EYES.0 {
                        true => self.eye_effect(s, ids)?,
                        false => self.mouth_effect(s, ids)?,
                    };
                    let new = new.ok_or_else(|| Error(format!("no effect {id}")))?;
                    let mut all = self.e.items(manager, "effectList");
                    let place = usize::from(
                        class == MOUTH.0 && self.e.get(track, "eyeBlinkEffect").is_some(),
                    );
                    all.insert(place.min(all.len()), new);
                    self.e.set_list(manager, "effectList", all)?;
                    self.e.o.set_field(track, field, new);
                }
                (None, true) => {}
            }
        }
        let bounds = self.e.build(&rectangle(m.size), &[])?;
        self.e.o.set_field(track, "bounds", bounds);
        self.update_scene(scene)?;
        Ok(known)
    }

    pub(super) fn model_effect(&self, track: Node, class: &str) -> Result<Node, Error> {
        let manager = self.e.need(track, "effectManager")?;
        let mut all = self.e.items(manager, "effectList").into_iter();
        all.find(|x| &*self.e.o[*x].tag == class)
            .ok_or_else(|| Error(format!("the track has no {class}")))
    }

    /// An attribute gets what another one knows about the model, but not its
    /// keys and marks.
    fn take_over(&mut self, a: Node, new: Node) -> Result<(), Error> {
        for field in [
            "id",
            "name",
            "guid",
            "rangeMin",
            "rangeMax",
            "isRepeat",
            "repeatMin",
            "repeatMax",
        ] {
            if let Some(v) = self.e.o.field(new, field) {
                self.e.o.set_field(a, field, v);
            }
        }
        let base: f64 = self.e.number(self.e.need(new, "valueData")?, "baseValue")?;
        let data = self.e.need(a, "valueData")?;
        self.set_f64(data, "baseValue", base);
        let options = [a, new].map(|n| self.e.get(n, "optionParam"));
        if let [Some(old), Some(new)] = options {
            for field in ["KEY_PARAM_ID", "KEY_PARTS_VISIBLE_ID"] {
                if let Some(v) = self.e.o.field(new, field) {
                    self.e.o.set_field(old, field, v);
                }
            }
        }
        Ok(())
    }

    /// The list of an effect and the table from ids to its attributes.
    pub(super) fn set_attributes(&mut self, effect: Node, list: Vec<Node>) -> Result<(), Error> {
        let (_, entries, names) = self.attribute_lists(&list);
        let names: Vec<(&str, Node)> = names.iter().map(|(k, n)| (k.as_str(), *n)).collect();
        let kind = if list.is_empty() {
            r#" keyType="string""#
        } else {
            ""
        };
        let text = format!(
            r#"<hash_map count="{}"{kind}>{entries}</hash_map>"#,
            list.len()
        );
        let map = self.e.build(&text, &names)?;
        self.e.o.set_field(effect, "attrMap", map);
        self.e.set_list(effect, "attrList", list)
    }

    /// Texts of the list and the table, and the names they use.
    fn attribute_lists(&self, list: &[Node]) -> (String, String, Vec<(String, Node)>) {
        let (mut items, mut entries, mut names) = (String::new(), String::new(), Vec::new());
        for (i, a) in list.iter().enumerate() {
            let (key, tag) = (format!("attribute {i}"), &self.e.o[*a].tag);
            items += &format!(r#"<{tag} xs.ref="{key}" />"#);
            entries += &format!(
                r#"<entry><CAttrId xs.n="key" idstr="{}" /><{tag} xs.n="value" xs.ref="{key}" /></entry>"#,
                self.e.id(*a)
            );
            names.push((key, *a));
        }
        (items, entries, names)
    }

    /// Put a picture into a scene.
    pub fn add_image(
        &mut self,
        scene: Node,
        file: &Path,
        name: Option<&str>,
    ) -> Result<Node, Error> {
        let data = std::fs::read(file).map_err(|e| Error(format!("{}: {e}", file.display())))?;
        let picture = l2d_project::texture::Picture::read_png(&data)
            .map_err(|e| Error(format!("{}: {e}", file.display())))?;
        let size = [picture.width as f32, picture.height as f32];
        let resource = self.resource(&absolute(file)?, "CResource_Linked_Image")?;
        let class = "CMvTrack_Image_Source";
        let track = self.e.o.add(Object::new(class));
        let s = self.shared(track)?;
        let effects = vec![self.placement(s, class, scene, size.map(|v| v / 2.0))?];
        let length = self.last_frame(scene)? + 1;
        let stem = file.file_stem().unwrap_or_default().to_string_lossy();
        let new = NewTrack {
            class,
            name,
            stem: &stem,
            length,
            resource: Some(resource),
            effects: &effects,
            more: "",
        };
        self.finish_track(scene, track, &new)?;
        Ok(track)
    }

    /// Put a sound into a scene, from a frame on.
    pub fn add_sound(
        &mut self,
        scene: Node,
        file: &Path,
        name: Option<&str>,
        start: i32,
    ) -> Result<Node, Error> {
        let sound = l2d_play::Sound::open(file)?;
        let resource = self.resource(&absolute(file)?, "CResource_Linked_Sound")?;
        let class = "CMvTrack_JavaSoundTrack_Source";
        let track = self.e.o.add(Object::new(class));
        let s = self.shared(track)?;
        let volume = New {
            absolute: true,
            fixed: true,
            ..relative("volume", "Volume (dB)", 0.0, [-48.0, 6.0])
        };
        let list = vec![self.curve(s, class, &volume)?];
        let attr = list[0];
        let text = r#"<CMvAttrF xs.n="attrVolume" xs.ref="volume" />"#;
        let kind = ("CMvEffect_SoundDefault", "SoundDefault");
        let effect = self.effect(s, class, kind, false, list, text, &[("volume", attr)])?;
        let length = (sound.seconds() * self.fps(scene)?) as i32;
        let more = format!(
            r#"<d xs.n="speed">100.0</d><i xs.n="startFrame">{start}</i><f xs.n="defaultVolume">0.0</f>"#
        );
        let stem = file.file_stem().unwrap_or_default().to_string_lossy();
        let new = NewTrack {
            class,
            name,
            stem: &stem,
            length: length.max(1),
            resource: Some(resource),
            effects: &[effect],
            more: &more,
        };
        self.finish_track(scene, track, &new)?;
        self.e.set_i32(track, "start", start);
        Ok(track)
    }

    /// An empty group of tracks.
    pub fn add_group(&mut self, scene: Node, name: &str) -> Result<Node, Error> {
        let class = "CMvTrack_Group_Source";
        let track = self.e.o.add(Object::new(class));
        let s = self.shared(track)?;
        let size = self.scene_size(scene)?;
        let effects = vec![self.placement(s, class, scene, size.map(|v| v / 2.0))?];
        let length = self.last_frame(scene)? + 1;
        let more =
            r#"<carray_list xs.n="_childTrackGuids" count="0" />"#.to_owned() + &rectangle(size);
        let new = NewTrack {
            class,
            name: Some(name),
            stem: name,
            length,
            resource: None,
            effects: &effects,
            more: &more,
        };
        self.finish_track(scene, track, &new)?;
        Ok(track)
    }

    pub(super) fn finish_track(
        &mut self,
        scene: Node,
        track: Node,
        new: &NewTrack,
    ) -> Result<(), Error> {
        let NewTrack {
            class,
            name,
            stem,
            length,
            resource,
            effects,
            more,
        } = *new;
        let names: Vec<&str> = self
            .tracks(scene)
            .iter()
            .map(|t| self.e.text(*t, "name").unwrap_or_default())
            .collect();
        let mut free = name.unwrap_or(stem).to_owned();
        if names.contains(&free.as_str()) {
            if name.is_some() {
                return fail(format!("there is a track {free} already"));
            }
            let mut n = 2;
            while names.contains(&format!("{stem} {n}").as_str()) {
                n += 1;
            }
            free = format!("{stem} {n}");
        }
        let guid = self.e.new_guid("CTrackGuid");
        self.e.o[guid].set_attr("note", format!("{free} {class}"));
        let placed = effects
            .iter()
            .find(|x| &*self.e.o[**x].tag == "CMvEffect_VisualDefault");
        let sound = effects
            .iter()
            .find(|x| &*self.e.o[**x].tag == "CMvEffect_SoundDefault");
        let mut base = track_base(class, &free, length, sound.is_some(), placed.is_some());
        let list: String = effects
            .iter()
            .map(|x| format!(r#"<{0} xs.ref="{0}" />"#, self.e.o[*x].tag))
            .collect();
        base = base.replacen(
            r#"<array xs.n="effectList" count="0" type="ICMvEffect" />"#,
            &format!(
                r#"<array xs.n="effectList" count="{}" type="ICMvEffect">{list}</array>"#,
                effects.len()
            ),
            1,
        );
        let base = match resource {
            Some(_) => format!(
                r#"<ICMvTrack_Linked xs.n="super">{base}<CResourceGuid xs.n="_resourceGuid" xs.ref="resource" /></ICMvTrack_Linked>"#
            ),
            None => base,
        };
        let renamed = name.is_some_and(|n| n != stem);
        let text = format!("<{class}>{base}{more}</{class}>");
        let tags: Vec<String> = effects
            .iter()
            .map(|x| self.e.o[*x].tag.to_string())
            .collect();
        let mut refs = vec![("guid", guid), ("self", track), ("scene", scene)];
        refs.extend(resource.map(|r| ("resource", r)));
        refs.extend(tags.iter().map(String::as_str).zip(effects.iter().copied()));
        self.e.fill(track, &text, &refs)?;
        self.e.set_flag(track, "isUserRenamed", renamed);

        let set = self.e.need(scene, "trackSourceSet")?;
        self.e.append(set, "_sources", track)?;
        let root = self.e.need(scene, "rootTrack")?;
        self.put_into(track, root, 0)
    }

    /// Put a track into a group.
    pub(super) fn put_into(&mut self, track: Node, group: Node, index: usize) -> Result<(), Error> {
        let parent = self.e.need(group, "guid")?;
        let guid = self.e.need(track, "guid")?;
        let mut children = self.e.items(group, "_childTrackGuids");
        children.insert(index.min(children.len()), guid);
        self.e.set_list(group, "_childTrackGuids", children)?;
        self.e.o.set_field(track, "parentGuid", parent);
        Ok(())
    }

    // --- Effects and attributes ----------------------------------------------------

    pub(super) fn shared(&mut self, track: Node) -> Result<Shared, Error> {
        let kind = |e: &mut Editor, name: &str| {
            e.build(
                &format!(r#"<AdaptType><s xs.n="text">{name}</s></AdaptType>"#),
                &[],
            )
        };
        Ok(Shared {
            track,
            absolute: kind(&mut self.e, "Absolute")?,
            relative: kind(&mut self.e, "Relative")?,
        })
    }

    pub(super) fn curve(&mut self, s: Shared, class: &str, new: &New) -> Result<Node, Error> {
        let n = self.e.o.add(Object::new("CMvAttrF"));
        let start = attribute(&new.id, new.name, new.guid.is_some(), &new.options, class);
        let base = java_f64(new.base);
        let data = match new.fixed {
            true => format!(
                r#"<CFixedSequence xs.n="valueData"><d xs.n="baseValue">{base}</d><d xs.n="curMax">{base}</d><d xs.n="curMin">{base}</d><CMvAttrF xs.n="attr" xs.ref="self" /></CFixedSequence>"#
            ),
            false => format!(
                r#"<CMutableSequence xs.n="valueData">{}<array xs.n="points" count="0" type="CBezierPt" /><carray_list xs.n="curveTypes" count="0" /></CMutableSequence>"#,
                sequence("CMvAttrF", new.base)
            ),
        };
        let repeat = new.repeat.unwrap_or([-FREE, FREE]).map(java_f64);
        let range = new.range.map(java_f64);
        let text = format!(
            r#"<CMvAttrF>{start}{data}<d xs.n="rangeMin">{}</d><d xs.n="rangeMax">{}</d><b xs.n="isRepeat">{}</b>
<d xs.n="repeatMin">{}</d><d xs.n="repeatMax">{}</d><null xs.n="linked_keyFormsForObject" /></CMvAttrF>"#,
            range[0],
            range[1],
            new.repeat.is_some(),
            repeat[0],
            repeat[1]
        );
        let kind = if new.absolute { s.absolute } else { s.relative };
        let mut names = vec![("self", n), ("track", s.track), ("type", kind)];
        names.extend(new.guid.map(|g| ("guid", g)));
        self.e.fill(n, &text, &names)?;
        Ok(n)
    }

    fn point_curve(
        &mut self,
        s: Shared,
        class: &str,
        id: &str,
        name: &str,
        at: [f32; 2],
    ) -> Result<Node, Error> {
        let n = self.e.o.add(Object::new("CMvAttrPt"));
        let none = r#"<hash_map xs.n="optionParam" count="0" keyType="string" />"#;
        let text = format!(
            r#"<CMvAttrPt>{}<CXY_TNSSequence xs.n="valueDataXY"><array xs.n="points" count="0" type="CPtTNS" />
<GVector2 xs.n="basePt"><f xs.n="x">{}</f><f xs.n="y">{}</f></GVector2><CMvAttrPt xs.n="attr" xs.ref="self" /></CXY_TNSSequence></CMvAttrPt>"#,
            attribute(id, name, false, none, class),
            java_f32(at[0]),
            java_f32(at[1])
        );
        self.e.fill(
            n,
            &text,
            &[("self", n), ("track", s.track), ("type", s.relative)],
        )?;
        Ok(n)
    }

    /// Where a track is drawn: in the middle of the scene.
    pub(super) fn placement(
        &mut self,
        s: Shared,
        class: &str,
        scene: Node,
        anchor: [f32; 2],
    ) -> Result<Node, Error> {
        let middle = self.scene_size(scene)?.map(|v| v / 2.0);
        let percent = |id, name| relative(id, name, 100.0, [-FREE, FREE]);
        let xy = self.point_curve(s, class, "xy", "Position", middle)?;
        let scale_x = self.curve(s, class, &percent("scalex", "Scale X"))?;
        let scale_y = self.curve(s, class, &percent("scaley", "Scale Y"))?;
        let free = |id, name| relative(id, name, 0.0, [-FREE, FREE]);
        let rotate = self.curve(s, class, &free("rotate", "Rotation"))?;
        let shear = self.curve(s, class, &free("shear", "Shear"))?;
        let anchor = self.point_curve(s, class, "anchor", "Anchor", anchor)?;
        let opacity = self.curve(s, class, &relative("opacity", "Opacity", 1.0, [0.0, 1.0]))?;
        let width = self.curve(s, class, &percent("artPathWidth", "Width of Art Paths"))?;
        let step = self.e.o.add(Object::new("CMvAttrI"));
        let none = r#"<hash_map xs.n="optionParam" count="0" keyType="string" />"#;
        let text = format!(
            r#"<CMvAttrI>{}<CIntSequence xs.n="valueData">{}<array xs.n="points" count="0" type="CSeqPt" /></CIntSequence>
<i xs.n="rangeMin">0</i><i xs.n="rangeMax">100</i></CMvAttrI>"#,
            attribute("frameStep", "Frame Step", false, none, class),
            sequence("CMvAttrI", 1.0)
        );
        self.e.fill(
            step,
            &text,
            &[("self", step), ("track", s.track), ("type", s.relative)],
        )?;
        let fields = r#"<CMvAttrPt xs.n="attrXY" xs.ref="xy" /><CMvAttrF xs.n="attrScaleX" xs.ref="scalex" />
<CMvAttrF xs.n="attrScaleY" xs.ref="scaley" /><CMvAttrF xs.n="attrRotate" xs.ref="rotate" />
<CMvAttrPt xs.n="attrAnchorXY" xs.ref="anchor" /><CMvAttrF xs.n="attrShear" xs.ref="shear" />
<CMvAttrF xs.n="attrOpacity" xs.ref="opacity" /><CMvAttrI xs.n="attrFrameStep" xs.ref="step" />
<CMvAttrF xs.n="attrArtPathWidth" xs.ref="width" />"#;
        let names = [
            ("xy", xy),
            ("scalex", scale_x),
            ("scaley", scale_y),
            ("rotate", rotate),
            ("anchor", anchor),
            ("shear", shear),
            ("opacity", opacity),
            ("step", step),
            ("width", width),
        ];
        let list = vec![
            xy, scale_x, scale_y, rotate, shear, anchor, opacity, width, step,
        ];
        let kind = ("CMvEffect_VisualDefault", "VisualDefault");
        self.effect(s, class, kind, false, list, fields, &names)
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn effect(
        &mut self,
        s: Shared,
        class: &str,
        (kind, id): (&str, &str),
        deletable: bool,
        list: Vec<Node>,
        more: &str,
        names: &[(&str, Node)],
    ) -> Result<Node, Error> {
        let (items, entries, own) = self.attribute_lists(&list);
        let n = list.len();
        let kind_of_key = if n == 0 { r#" keyType="string""# } else { "" };
        let text = format!(
            r#"<{kind}><ICMvEffect xs.n="super"><CEffectId xs.n="id" idstr="{id}" /><b xs.n="isActive">true</b>
<b xs.n="canDelete">{deletable}</b><array xs.n="attrList" count="{n}" type="ICMvAttr">{items}</array>
<hash_map xs.n="attrMap" count="{n}"{kind_of_key}>{entries}</hash_map><{class} xs.n="track" xs.ref="track" /></ICMvEffect>{more}</{kind}>"#
        );
        let mut all: Vec<(&str, Node)> = own.iter().map(|(k, n)| (k.as_str(), *n)).collect();
        all.push(("track", s.track));
        all.extend(names);
        self.e.build(&text, &all)
    }

    fn parameter_curve(&mut self, s: Shared, p: &Parameter) -> Result<Node, Error> {
        let guid = self.known_guid("CParameterGuid", &p.guid);
        let new = New {
            id: format!("live2dParam_{}", p.id),
            name: &p.name,
            guid: Some(guid),
            options: format!(
                r#"<hash_map xs.n="optionParam" count="3" keyType="string"><i xs.n="KEY_ATTR_FADE_OUT">-1</i>
<i xs.n="KEY_ATTR_FADE_IN">-1</i><CParameterId xs.n="KEY_PARAM_ID" idstr="{}" /></hash_map>"#,
                p.id
            ),
            absolute: true,
            base: f64::from(p.default),
            range: match p.repeat {
                true => [-FREE, FREE],
                false => p.range.map(f64::from),
            },
            repeat: p.repeat.then_some(p.range.map(f64::from)),
            fixed: false,
        };
        self.curve(s, MODEL, &new)
    }

    fn part_curve(&mut self, s: Shared, p: &Part) -> Result<Node, Error> {
        let guid = self.known_guid("CPartGuid", &p.guid);
        let new = New {
            id: format!("live2DPartsOpacity_{}", p.id),
            name: &p.name,
            guid: Some(guid),
            options: format!(
                r#"<hash_map xs.n="optionParam" count="1" keyType="string"><CPartId xs.n="KEY_PARTS_VISIBLE_ID" idstr="{}" /></hash_map>"#,
                p.id
            ),
            absolute: true,
            base: if p.visible { 1.0 } else { 0.0 },
            range: [0.0, 1.0],
            ..New::default()
        };
        self.curve(s, MODEL, &new)
    }

    pub(super) fn known_guid(&mut self, class: &str, uuid: &str) -> Node {
        let mut o = Object::new(class);
        o.set_attr("uuid", uuid);
        o.set_attr("note", "(no debug info)");
        self.e.o.add(o)
    }

    // --- Files -----------------------------------------------------------------------

    /// All entries for files.
    pub(super) fn files(&self) -> Vec<Node> {
        let e = &self.e;
        let manager = e.get(e.model, "resourceManager");
        let all = manager.map(|m| e.items(m, "_resourceRefList"));
        let all = all.unwrap_or_default().into_iter();
        all.filter_map(|d| e.get(d, "resourceRef")).collect()
    }

    /// The guid of a file, which gets an entry if it has none.
    pub(super) fn resource(&mut self, file: &Path, class: &str) -> Result<Node, Error> {
        let path = file.to_string_lossy().into_owned();
        for f in self.files() {
            if self.e.text(f, "srcFile") == Some(&path) && &*self.e.o[f].tag == class {
                return self.e.need(f, "guid");
            }
        }
        let e = &mut self.e;
        let manager = e.need(e.model, "resourceManager")?;
        let root = e.need(manager, "rootGroup")?;
        let group = e.need(root, "guid")?;
        let guid = e.new_guid("CResourceGuid");
        let text = format!(
            r#"<CResourceData><ACResourceEntry xs.n="super"><CResourceGroupGuid xs.n="parentGuid" xs.ref="group" />
<CResourceManager xs.n="_resourceManager" xs.ref="manager" /></ACResourceEntry><null xs.n="customName" />
<{class} xs.n="resourceRef"><ACResource_File xs.n="super"><file xs.n="srcFile">{}</file>
<CResourceGuid xs.n="guid" xs.ref="guid" /><s xs.n="name">{}</s></ACResource_File></{class}></CResourceData>"#,
            escape(&path),
            escape(file_name(&path))
        );
        let names = [("group", group), ("manager", manager), ("guid", guid)];
        let data = e.build(&text, &names)?;
        e.append(manager, "_resourceRefList", data)?;
        e.append(root, "_childGuids", guid)?;
        self.map_files()?;
        Ok(guid)
    }

    /// The table from guids to entries, made anew from the list.
    fn map_files(&mut self) -> Result<(), Error> {
        let e = &mut self.e;
        let manager = e.need(e.model, "resourceManager")?;
        let mut names = Vec::new();
        let mut text = String::new();
        let all = e.items(manager, "_resourceRefList");
        let keys: Vec<[String; 2]> = (0..all.len())
            .map(|i| [format!("k{i}"), format!("v{i}")])
            .collect();
        for (d, [k, v]) in all.iter().zip(&keys) {
            let guid = e.need(e.need(*d, "resourceRef")?, "guid")?;
            names.extend([(k.as_str(), guid), (v.as_str(), *d)]);
            text += &format!(
                r#"<entry><CResourceGuid xs.n="key" xs.ref="{k}" /><CResourceData xs.n="value" xs.ref="{v}" /></entry>"#
            );
        }
        let kind = if all.is_empty() {
            r#" keyType="string""#
        } else {
            ""
        };
        let text = format!(r#"<hash_map count="{}"{kind}>{text}</hash_map>"#, all.len());
        let map = e.build(&text, &names)?;
        e.o.set_field(manager, "resourceGuidMap", map);
        Ok(())
    }

    /// Take out files that no track uses any more.
    pub(super) fn drop_unused_files(&mut self) -> Result<(), Error> {
        let mut used = Vec::new();
        for s in self.scenes() {
            for t in self.tracks(s) {
                used.push(self.e.guid(t, "_resourceGuid").to_owned());
            }
        }
        let e = &mut self.e;
        let manager = e.need(e.model, "resourceManager")?;
        let of = |e: &Editor, d: Node| {
            let r = e.get(d, "resourceRef");
            r.map(|r| e.guid(r, "guid").to_owned()).unwrap_or_default()
        };
        let count = e.items(manager, "_resourceRefList").len();
        e.retain(manager, "_resourceRefList", |e, d| used.contains(&of(e, d)));
        if e.items(manager, "_resourceRefList").len() == count {
            return Ok(());
        }
        let mut groups = e.items(manager, "_resourceGroupList");
        groups.extend(e.get(manager, "rootGroup"));
        let kept: Vec<String> = e
            .items(manager, "_resourceGroupList")
            .into_iter()
            .map(|g| e.guid(g, "guid").to_owned())
            .collect();
        for g in groups {
            e.retain(g, "_childGuids", |e, c| {
                let uuid = e.uuid(c).to_owned();
                used.contains(&uuid) || kept.contains(&uuid)
            });
        }
        self.map_files()
    }
}

fn parameter_groups(groups: &[(String, String)]) -> String {
    let one = |(uuid, id): &(String, String)| {
        format!(
            r#"<CMvParameter_Group><CParameterGroupGuid xs.n="guid" uuid="{uuid}" note="(no debug info)" />
<b xs.n="isShyMode">false</b><b xs.n="isFreezeMode">false</b><CMvParameterGroupId xs.n="id" idstr="{id}" />
<null xs.n="attrFrameStep" /></CMvParameter_Group>"#
        )
    };
    let list: String = groups.iter().map(one).collect();
    let n = groups.len();
    format!(r#"<carray_list xs.n="parameterGroupList" count="{n}">{list}</carray_list>"#)
}

pub(super) fn relative<'a>(id: &str, name: &'a str, base: f64, range: [f64; 2]) -> New<'a> {
    New {
        id: id.to_owned(),
        name,
        base,
        range,
        ..New::default()
    }
}

/// The parameters that an effect moves.
fn affected(ids: &[String]) -> String {
    let list: String = ids
        .iter()
        .map(|id| format!(r#"<CAttrId idstr="live2dParam_{id}" />"#))
        .collect();
    format!(
        r#"<carray_list xs.n="effectParameterAttrIds" count="{}">{list}</carray_list>"#,
        ids.len()
    )
}

fn rectangle(size: [f32; 2]) -> String {
    format!(
        r#"<GRectF xs.n="bounds"><f xs.n="x">0.0</f><f xs.n="y">0.0</f><f xs.n="width">{}</f><f xs.n="height">{}</f></GRectF>"#,
        java_f32(size[0]),
        java_f32(size[1])
    )
}

/// Fields that all tracks start with.
fn track_base(class: &str, name: &str, length: i32, sound: bool, placed: bool) -> String {
    let effect = |there: bool, field: &str, class: &str| match there {
        true => format!(r#"<{class} xs.n="{field}" xs.ref="{class}" />"#),
        false => format!(r#"<null xs.n="{field}" />"#),
    };
    format!(
        r#"<ICMvTrack_Source xs.n="super"><s xs.n="name">{}</s><b xs.n="isUserRenamed">false</b>
<CTrackGuid xs.n="guid" xs.ref="guid" /><i xs.n="start">0</i><i xs.n="internalOffset">0</i><i xs.n="duration">{length}</i>
<b xs.n="editable">true</b><b xs.n="visible">true</b><b xs.n="mute">false</b><b xs.n="isGuide">false</b>
<b xs.n="isRepeat">false</b><b xs.n="soloSwitch">false</b>
<CVisualHandler xs.n="visualHandler"><{class} xs.n="track" xs.ref="self" /></CVisualHandler>
<CSoundHandler xs.n="soundHandler"><{class} xs.n="track" xs.ref="self" /></CSoundHandler>{}{}
<CMvEffectManager xs.n="effectManager"><array xs.n="effectList" count="0" type="ICMvEffect" /></CMvEffectManager>
<null xs.n="parentGuid" /><CSceneSource xs.n="_sceneSource" xs.ref="scene" />
<hash_map xs.n="userData" count="0" keyType="string" /><null xs.n="keys" /></ICMvTrack_Source>"#,
        escape(name),
        effect(sound, "soundEffect", "CMvEffect_SoundDefault"),
        effect(placed, "visualEffect", "CMvEffect_VisualDefault"),
    )
}

pub(super) fn milliseconds(s: f64) -> i32 {
    if s < 0.0 {
        -1
    } else {
        (s * 1000.0).round() as i32
    }
}

pub(super) fn absolute(file: &Path) -> Result<std::path::PathBuf, Error> {
    std::path::absolute(file).map_err(|e| Error(format!("{}: {e}", file.display())))
}

pub(super) struct Parameter {
    pub id: String,
    pub name: String,
    pub guid: String,
    pub range: [f32; 2],
    pub default: f32,
    pub repeat: bool,
}

pub(super) struct Part {
    pub id: String,
    pub name: String,
    pub guid: String,
    pub visible: bool,
}

/// What a track has to know about a model.
pub(super) struct Model {
    pub file: std::path::PathBuf,
    pub size: [f32; 2],
    /// In the order of the groups.
    pub parameters: Vec<Parameter>,
    /// Guids and ids.
    pub groups: Vec<(String, String)>,
    pub parts: Vec<Part>,
    pub eyes: Vec<String>,
    pub mouth: Vec<String>,
}

impl Model {
    pub fn open(file: &Path) -> Result<Self, Error> {
        let data = std::fs::read(file).map_err(|e| Error(format!("{}: {e}", file.display())))?;
        let e = Editor::open(&data)?;
        let mut m = Model {
            file: absolute(file)?,
            size: e.canvas()?.map(|v| v as f32),
            parameters: Vec::new(),
            groups: Vec::new(),
            parts: Vec::new(),
            eyes: e.effect_group("EYE_BLINK")?,
            mouth: e.effect_group("LIPSYNC")?,
        };
        let parameters = e.parameters();
        let groups = e.groups();
        let mut stack = vec![e.root_group()?];
        while let Some(n) = stack.pop() {
            if &*e.o[n].tag == "CParameterGroup" {
                m.groups
                    .push((e.guid(n, "guid").to_owned(), e.id(n).to_owned()));
                for c in e.items(n, "_childGuids").into_iter().rev() {
                    let uuid = e.uuid(c);
                    let mut all = parameters.iter().chain(&groups);
                    stack.extend(all.find(|x| e.guid(**x, "guid") == uuid));
                }
                continue;
            }
            m.parameters.push(Parameter {
                id: e.id(n).to_owned(),
                name: e.text(n, "name").unwrap_or_default().to_owned(),
                guid: e.guid(n, "guid").to_owned(),
                range: [e.number(n, "minValue")?, e.number(n, "maxValue")?],
                default: e.number(n, "defaultValue")?,
                repeat: e.flag(n, "isRepeat"),
            });
        }
        let parts = e.table("partSourceSet", "_sources");
        let root = e.root_part()?;
        let mut stack = vec![root];
        while let Some(n) = stack.pop() {
            if n != root {
                m.parts.push(Part {
                    id: e.id(n).to_owned(),
                    name: e.text(n, "localName").unwrap_or_default().to_owned(),
                    guid: e.guid(n, "guid").to_owned(),
                    visible: e.flag(n, "isVisible"),
                });
            }
            for c in e.items(n, "_childGuids").into_iter().rev() {
                let uuid = e.uuid(c);
                stack.extend(parts.iter().find(|x| e.guid(**x, "guid") == uuid));
            }
        }
        Ok(m)
    }
}

/// Default kinds of curves of a scene, for parameters and parts.
pub(super) fn set_default_curves(
    a: &mut Animator,
    scene: Node,
    kinds: [Option<l2d_project::animation::Curve>; 2],
) {
    for (field, kind) in ["defaultParameterCurveType", "defaultPartCurveType"]
        .iter()
        .zip(kinds)
    {
        if let Some(k) = kind {
            let node = a.e.o.constant("CCurveType", curve_name(k));
            a.e.o.set_field(scene, field, node);
        }
    }
}
