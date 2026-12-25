//! Other scenes, and pictures with numbers, as tracks.

use std::path::Path;

use l2d_project::animation::Curve;
use l2d_xml::{Node, Object};

use super::create::{New, NewTrack, absolute, relative};
use super::{Animator, KeyFrame};
use crate::{Error, fail};

/// How a scene is shown in another one.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Shown {
    pub name: Option<String>,
    /// The frame where it begins.
    pub start: i32,
    /// Only its work area.
    pub work_area: bool,
    /// Again and again until the end of the outer scene.
    pub repeat: bool,
    /// Frames of the inner scene at frames of the outer one, for other speeds,
    /// still pictures, or the way back.
    pub remap: Vec<KeyFrame>,
}

/// How pictures of a folder are shown.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Film {
    pub name: Option<String>,
    pub start: i32,
    /// Pictures per second; without it one for each frame.
    pub fps: Option<f64>,
    /// Again and again until the end of the scene.
    pub repeat: bool,
}

const SCENE_TRACK: &str = "CMvTrack_Scene_Source";

impl Animator {
    /// Scenes that are tracks of a scene.
    pub(super) fn shown_in(&self, scene: Node) -> Vec<Node> {
        let tracks = self.tracks(scene).into_iter();
        let tracks = tracks.filter(|t| &*self.e.o[*t].tag == SCENE_TRACK);
        let guids: Vec<&str> = tracks.map(|t| self.e.guid(t, "resourceGuid")).collect();
        let mut all = self.scenes();
        all.retain(|s| guids.contains(&self.e.guid(*s, "guid")));
        all
    }

    /// Scenes and what is shown in them, at any depth.
    pub(super) fn with_shown(&self, scenes: &[Node]) -> Vec<Node> {
        let mut found = scenes.to_vec();
        let mut at = 0;
        while at < found.len() {
            for s in self.shown_in(found[at]) {
                if !found.contains(&s) {
                    found.push(s);
                }
            }
            at += 1;
        }
        found
    }

    /// Show a scene in another one.
    pub fn add_scene(&mut self, scene: Node, inner: Node, how: &Shown) -> Result<Node, Error> {
        if self.with_shown(&[inner]).contains(&scene) {
            return fail(format!(
                "{} cannot be shown in {}: it would be inside of itself",
                self.scene_name(inner),
                self.scene_name(scene)
            ));
        }
        let stem = self.scene_name(inner).to_owned();
        let size = self.scene_size(inner)?;
        let info = self.e.need(inner, "movieInfo")?;
        let number = |name: &str| self.e.number::<i32>(info, name);
        let numbered = match self.e.has(info, "startFrame") {
            true => number("startFrame")?,
            false => 0,
        };
        let [first, last] = match how.work_area {
            true => [number("workspaceStart")?, number("workspaceEnd")?],
            false => [0, number("duration")?],
        };
        if last < first {
            return fail(format!("{stem} has no work area"));
        }
        let end = self.last_frame(scene)?;
        let length = match (how.remap.iter().map(|k| k.frame).max(), how.repeat) {
            (_, true) => end - how.start + 1,
            (Some(last), false) => last - how.start + 1,
            (None, false) => last - first + 1,
        };
        if length < 1 {
            return fail("the scene ends before the track begins");
        }

        let class = SCENE_TRACK;
        let track = self.e.o.add(Object::new(class));
        let s = self.shared(track)?;
        let mut effects = vec![self.placement(s, class, scene, size.map(|v| v / 2.0))?];
        let mut field = r#"<null xs.n="sceneTrackEffect" />"#;
        if !how.remap.is_empty() {
            let range = [first, last].map(|v| f64::from(v + numbered));
            let new = New {
                absolute: true,
                ..relative("sceneFrameNo", "Time Remapping", 0.0, range)
            };
            let curve = self.curve(s, class, &new)?;
            let text = r#"<CMvAttrF xs.n="attrFrameNo" xs.ref="number" />"#;
            let kind = ("CMvEffect_SceneTrackDefault", "SceneTrackDefault");
            let names = [("number", curve)];
            effects.insert(
                0,
                self.effect(s, class, kind, false, vec![curve], text, &names)?,
            );
            field = r#"<CMvEffect_SceneTrackDefault xs.n="sceneTrackEffect" xs.ref="CMvEffect_SceneTrackDefault" />"#;
        }
        let more = format!(
            r#"<null xs.n="resourceGuid" /><b xs.n="isWorkAreaReferenced">{}</b><i xs.n="startFrame">{}</i>{field}"#,
            how.work_area, how.start
        );
        let new = NewTrack {
            class,
            name: how.name.as_deref(),
            stem: &stem,
            length,
            resource: None,
            effects: &effects,
            more: &more,
        };
        self.finish_track(scene, track, &new)?;
        let guid = self.e.need(inner, "guid")?;
        self.e.o.set_field(track, "resourceGuid", guid);
        self.e.set_i32(track, "start", how.start);
        self.e.set_flag(track, "isRepeat", how.repeat);
        if !how.remap.is_empty() {
            // Sounds would not follow the picture; the reference does so, too.
            self.e.set_flag(track, "mute", true);
            let keys = how.remap.iter().cloned().map(|mut k| {
                k.value.iter_mut().for_each(|v| *v += f64::from(numbered));
                k.curve = k.curve.or(Some(Curve::Linear));
                k
            });
            let keys: Vec<KeyFrame> = keys.collect();
            self.set_keys(scene, track, "sceneFrameNo", &keys, true)?;
        }
        Ok(track)
    }

    /// Show the pictures of a folder one after the other. Gives back the track
    /// and the number of pictures, with the empty places of missing numbers.
    pub fn add_pictures(
        &mut self,
        scene: Node,
        folder: &Path,
        how: &Film,
    ) -> Result<(Node, usize), Error> {
        let wrong = |e: String| Error(format!("{}: {e}", folder.display()));
        let all =
            l2d_project::place::numbered(folder, &["png"]).map_err(|e| wrong(e.to_string()))?;
        let Some(first) = all.iter().flatten().next() else {
            return Err(wrong("no PNG files".into()));
        };
        let data = std::fs::read(first).map_err(|e| wrong(e.to_string()))?;
        let picture = l2d_project::texture::Picture::read_png(&data);
        let picture = picture.map_err(|e| Error(format!("{}: {e}", first.display())))?;
        let middle = [picture.width, picture.height].map(|v| v as f32 / 2.0);
        let rate = self.fps(scene)?;
        let each = rate / how.fps.unwrap_or(rate);
        if !(0.01..=1000.0).contains(&each) {
            return fail("fps has to be a number of pictures per second");
        }

        let folder = absolute(folder)?;
        let resource = self.resource(&folder, "CResource_Linked_GuideImages")?;
        let class = "CMvTrack_GuideImage_Source";
        let track = self.e.o.add(Object::new(class));
        let s = self.shared(track)?;
        let placed = self.placement(s, class, scene, middle)?;
        let last = (all.len() - 1) as f64;
        let new = New {
            absolute: true,
            ..relative("guideimageno", "Time Remapping", 0.0, [0.0, last])
        };
        let curve = self.curve(s, class, &new)?;
        let text = r#"<CMvAttrF xs.n="attrImageNo" xs.ref="number" />"#;
        let kind = ("CMvEffect_GuideImageDefault", "GuideImageDefault");
        let names = [("number", curve)];
        let film = self.effect(s, class, kind, false, vec![curve], text, &names)?;
        let once = ((all.len() as f64 * each).round() as i32).max(1);
        let end = self.last_frame(scene)?;
        let length = match how.repeat {
            true => end - how.start + 1,
            false => once,
        };
        if length < 1 {
            return fail("the scene ends before the track begins");
        }
        let stem = folder.file_stem().unwrap_or_default().to_string_lossy();
        let new = NewTrack {
            class,
            name: how.name.as_deref(),
            stem: &stem,
            length,
            resource: Some(resource),
            effects: &[placed, film],
            more: r#"<CMvEffect_GuideImageDefault xs.n="guideImageEffect" xs.ref="CMvEffect_GuideImageDefault" />"#,
        };
        self.finish_track(scene, track, &new)?;
        self.e.set_i32(track, "start", how.start);
        let key = |frame: i32, value: f64, curve: Curve| KeyFrame {
            frame,
            value: vec![value],
            curve: Some(curve),
            ..KeyFrame::default()
        };
        // From the first picture to the last one, which then stays for its time.
        let way = ((last * each).round() as i32).min(once - 1);
        let mut keys = Vec::new();
        for begin in (how.start..how.start + length).step_by(once as usize) {
            keys.push(key(begin, 0.0, Curve::Linear));
            if way > 0 {
                keys.push(key(begin + way, last, Curve::Step));
            }
        }
        self.set_keys(scene, track, "guideimageno", &keys, true)?;
        Ok((track, all.len()))
    }
}
