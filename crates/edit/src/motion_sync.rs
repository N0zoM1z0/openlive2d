//! Motion sync settings: which shape of the mouth goes with which vowel.
//! Rules: `docs/reverse-engineering/23-motion-sync.md`, part 1.

use l2d_play::{Follower, MotionSync, SHAPES, Weight};
use l2d_xml::{Node, java_f32};

use crate::templates::escape;
use crate::{Editor, Error, fail, next_free};

const LIST: &str = "_settingSourceSetMotionSync";

impl Editor {
    fn sync_set(&self) -> Result<Node, Error> {
        let set = self.get(self.model, "motionSyncSettingsSet");
        set.ok_or_else(|| {
            Error(
                "the project is older than motion sync; open and save it with 5.0 or later".into(),
            )
        })
    }

    fn sync_setting(&self, name: &str) -> Option<Node> {
        let mut all = self.table("motionSyncSettingsSet", LIST).into_iter();
        all.find(|n| self.text(*n, "name") == Some(name))
    }

    /// Followers with the ranges and names of the project, and the ids that it
    /// lacks. Both styles of ids are found.
    pub fn known_followers(&self, wanted: Vec<Follower>) -> (Vec<Follower>, Vec<String>) {
        let (mut known, mut missing) = (Vec::new(), Vec::new());
        for f in wanted {
            let old = crate::canvas::in_capitals(&f.id, false);
            let found = [&f.id, &old]
                .into_iter()
                .find_map(|i| self.parameter(i).ok());
            let Some(n) = found else {
                missing.push(f.id);
                continue;
            };
            let limit = |name, other| self.number(n, name).unwrap_or(other);
            let (min, max) = (limit("minValue", f.min), limit("maxValue", f.max));
            known.push(Follower {
                id: self.id(n).to_owned(),
                name: self.text(n, "name").unwrap_or_default().to_owned(),
                min,
                max,
                targets: f.targets.map(|t| t.clamp(min, max)),
                ..f
            });
        }
        (known, missing)
    }

    fn sync_parts(&mut self, s: &MotionSync) -> Result<[Node; 2], Error> {
        let after = format!(
            r#"<MotionSyncPostProcSetting><f xs.n="blendPercentage">{}</f><i xs.n="smoothAmount">{}</i><f xs.n="sampleRate">{}</f></MotionSyncPostProcSetting>"#,
            java_f32(s.blend),
            s.smoothing,
            java_f32(s.rate)
        );
        let after = self.build(&after, &[])?;
        let mut guids: Vec<(String, Node)> = Vec::new();
        for i in 0..s.followers.len() {
            guids.push((format!("p{i}"), self.new_guid("SyncCubismParamGuid")));
        }
        for i in 0..SHAPES.len() {
            guids.push((format!("a{i}"), self.new_guid("SyncAudioParamGuid")));
        }
        let follower = |(i, f): (usize, &Follower)| {
            let [min, max, damper] = [f.min, f.max, f.damper].map(java_f32);
            format!(
                r#"<SyncCubismParam><SyncCubismParamGuid xs.n="guid" xs.ref="p{i}" /><s xs.n="parameterId">{}</s><s xs.n="name">{}</s>
<f xs.n="min">{min}</f><f xs.n="max">{max}</f><f xs.n="damper">{damper}</f><i xs.n="smooth">{}</i></SyncCubismParam>"#,
                escape(&f.id),
                escape(&f.name),
                f.smooth
            )
        };
        let weight = |(i, w): (usize, &Weight)| {
            let limit = |name: &str, v: Option<f32>| match v {
                Some(v) => format!(r#"<f xs.n="{name}">{}</f>"#, java_f32(v)),
                None => format!(r#"<null xs.n="{name}" />"#),
            };
            format!(
                r#"<SyncAudioParam><SyncAudioParamGuid xs.n="guid" xs.ref="a{i}" /><s xs.n="audioId">{}</s><s xs.n="name">{}</s>
{}{}<f xs.n="scale">{}</f><b xs.n="enabled">{}</b></SyncAudioParam>"#,
                SHAPES[i],
                escape(&w.name),
                limit("min", w.min),
                limit("max", w.max),
                java_f32(w.scale),
                w.enabled
            )
        };
        let count = s.followers.len();
        let mapping = |(i, shape): (usize, &&str)| {
            let detail = |f: &Follower| {
                format!(
                    r#"<ShapeMappingDetail xs.n="{}"><AMappingDetail xs.n="super"><s xs.n="_audioId">{shape}</s></AMappingDetail><f xs.n="target">{}</f></ShapeMappingDetail>"#,
                    escape(&f.id),
                    java_f32(f.targets[i])
                )
            };
            format!(
                r#"<MappingItem xs.n="{shape}"><s xs.n="audioId">{shape}</s><SettingType xs.n="type" v="Shape" />
<linked_map xs.n="details" count="{count}" keyType="string">{}</linked_map></MappingItem>"#,
                s.followers.iter().map(detail).collect::<String>()
            )
        };
        let text = format!(
            r#"<MotionSyncMappingSetting><SyncType xs.n="syncType" v="CRI" />
<array_list xs.n="cubismParameters" count="{count}">{}</array_list>
<array_list xs.n="audioParameters" count="6">{}</array_list>
<linked_map xs.n="mappingMap" count="6" keyType="string">{}</linked_map></MotionSyncMappingSetting>"#,
            s.followers
                .iter()
                .enumerate()
                .map(follower)
                .collect::<String>(),
            s.weights.iter().enumerate().map(weight).collect::<String>(),
            SHAPES.iter().enumerate().map(mapping).collect::<String>(),
        );
        let guids: Vec<(&str, Node)> = guids.iter().map(|(n, g)| (n.as_str(), *g)).collect();
        Ok([after, self.build(&text, &guids)?])
    }

    /// Store a setting: in place of the one with the name `old`, else as a new
    /// one. Returns its id.
    pub fn put_motion_sync(&mut self, old: &str, s: &MotionSync) -> Result<String, Error> {
        s.check()?;
        if s.name.trim().is_empty() {
            return fail("a motion sync setting needs a name");
        }
        let place = self.sync_setting(old);
        if self.sync_setting(&s.name).is_some_and(|n| Some(n) != place) {
            return fail(format!(
                "there is a motion sync setting {:?} already",
                s.name
            ));
        }
        let [after, mapping] = self.sync_parts(s)?;
        if let Some(n) = place {
            self.set_text(n, "name", "s", &s.name);
            self.set_constant(
                n,
                "motionSyncVersion",
                "CEMotionSyncVersion",
                "MOTION_SYNC_1",
            );
            self.o.set_field(n, "postProcessingSetting", after);
            self.o.set_field(n, "mapping", mapping);
            return Ok(self.id(n).to_owned());
        }
        let all = self.table("motionSyncSettingsSet", LIST);
        let used = all.iter().map(|n| self.id(*n).to_owned()).collect();
        let wanted = Some(s.id.as_str()).filter(|i| !i.is_empty());
        let id = next_free(wanted.unwrap_or("MotionSyncSetting"), &used);
        let guid = self.new_guid("CMotionSyncSettingGuid");
        let text = format!(
            r#"<CMotionSyncSettingSource><CMotionSyncSettingId xs.n="id" idstr="{id}" /><s xs.n="name">{}</s>
<CEMotionSyncVersion xs.n="motionSyncVersion" v="MOTION_SYNC_1" /><CMotionSyncSettingGuid xs.n="guid" xs.ref="guid" />
<MotionSyncPostProcSetting xs.n="postProcessingSetting" xs.ref="after" /><MotionSyncMappingSetting xs.n="mapping" xs.ref="mapping" />
</CMotionSyncSettingSource>"#,
            escape(&s.name)
        );
        let names = [("guid", guid), ("after", after), ("mapping", mapping)];
        let n = self.build(&text, &names)?;
        let set = self.sync_set()?;
        self.append(set, LIST, n)?;
        Ok(id)
    }

    pub fn delete_motion_sync(&mut self, names: &[String]) -> Result<(), Error> {
        for name in names {
            let Some(gone) = self.sync_setting(name) else {
                return fail(format!("there is no motion sync setting {name:?}"));
            };
            let set = self.sync_set()?;
            self.retain(set, LIST, |_, n| n != gone);
        }
        Ok(())
    }

    /// Replace all settings by those of a file. Returns their names.
    pub fn import_motion_sync(&mut self, all: &[MotionSync]) -> Result<Vec<String>, Error> {
        let set = self.sync_set()?;
        self.set_list(set, LIST, Vec::new())?;
        for s in all {
            self.put_motion_sync("", s)?;
        }
        Ok(all.iter().map(|s| s.name.clone()).collect())
    }
}
