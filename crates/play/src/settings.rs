//! model3.json: the files that belong to a model.

use serde_json::Value;

use crate::Error;
use crate::json::{list, need_text, number, parse, text};

#[derive(Debug, Clone, PartialEq)]
pub struct MotionEntry {
    pub file: String,
    /// Replace the times in the motion's own file.
    pub fade_in: Option<f32>,
    pub fade_out: Option<f32>,
    pub sound: Option<String>,
    /// Name of the motion sync setting for the sound.
    pub motion_sync: Option<String>,
}

/// All paths are relative to the settings file.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Settings {
    pub moc: String,
    pub textures: Vec<String>,
    pub physics: Option<String>,
    pub pose: Option<String>,
    pub display_info: Option<String>,
    pub user_data: Option<String>,
    pub motion_sync: Option<String>,
    /// Name and file.
    pub expressions: Vec<(String, String)>,
    /// Motions by group.
    pub motions: Vec<(String, Vec<MotionEntry>)>,
    /// Parameter ids by group, such as `EyeBlink` and `LipSync`.
    pub groups: Vec<(String, Vec<String>)>,
    /// Drawable id and name.
    pub hit_areas: Vec<(String, String)>,
}

impl Settings {
    pub fn read(data: &[u8]) -> Result<Settings, Error> {
        let v = parse(data, "model settings")?;
        let files = &v["FileReferences"];
        let texts = |v: &Value| list(v).iter().filter_map(text).collect::<Vec<_>>();
        let motion = |m: &Value| {
            Ok(MotionEntry {
                file: need_text(m, "File", "motion")?,
                fade_in: number(&m["FadeInTime"]).filter(|&t| t >= 0.0),
                fade_out: number(&m["FadeOutTime"]).filter(|&t| t >= 0.0),
                sound: text(&m["Sound"]),
                motion_sync: text(&m["MotionSync"]),
            })
        };
        let motions = files["Motions"].as_object().into_iter().flatten();
        let expression = |e: &Value| {
            let file = need_text(e, "File", "expression")?;
            Ok((text(&e["Name"]).unwrap_or_else(|| file.clone()), file))
        };
        Ok(Settings {
            moc: need_text(files, "Moc", "model settings")?,
            textures: texts(&files["Textures"]),
            physics: text(&files["Physics"]),
            pose: text(&files["Pose"]),
            display_info: text(&files["DisplayInfo"]),
            user_data: text(&files["UserData"]),
            motion_sync: text(&files["MotionSync"]),
            expressions: list(&files["Expressions"])
                .iter()
                .map(expression)
                .collect::<Result<_, Error>>()?,
            motions: motions
                .map(|(group, list_)| {
                    let entries = list(list_).iter().map(motion);
                    Ok((group.clone(), entries.collect::<Result<_, Error>>()?))
                })
                .collect::<Result<_, Error>>()?,
            groups: list(&v["Groups"])
                .iter()
                .filter(|g| g["Target"] == "Parameter")
                .filter_map(|g| Some((text(&g["Name"])?, texts(&g["Ids"]))))
                .collect(),
            hit_areas: list(&v["HitAreas"])
                .iter()
                .filter_map(|h| Some((text(&h["Id"])?, text(&h["Name"]).unwrap_or_default())))
                .collect(),
        })
    }

    /// Ids of a parameter group; empty when there is none.
    pub fn group(&self, name: &str) -> &[String] {
        let found = self.groups.iter().find(|(n, _)| n == name);
        found.map_or(&[], |(_, ids)| ids)
    }
}
