//! The settings files next to a moc3 file.
//!
//! The text is what the reference writes: tabs, and numbers with at most three
//! decimals.

use l2d_play::MotionSync;
use serde::Serialize;
use serde_json::{Map, Value, json};

use crate::Guid;
use crate::model::{Model, Motion, Pendulum};

/// JSON the way the editor lays it out.
pub fn text(value: &Value) -> String {
    let mut out = Vec::new();
    let tabs = serde_json::ser::PrettyFormatter::with_indent(b"\t");
    let mut writer = serde_json::Serializer::with_formatter(&mut out, tabs);
    value.serialize(&mut writer).expect("writing to memory");
    String::from_utf8(out).expect("JSON is UTF-8")
}

fn number(v: f32) -> Value {
    crate::motion::number(f64::from(v), 3)
}

fn parameter_id<'a>(model: &'a Model, guid: &Option<Guid>) -> Option<&'a str> {
    let guid = guid.as_ref()?;
    let p = model.parameters.iter().find(|p| p.guid == *guid)?;
    Some(&p.id)
}

/// `cdi3.json`: names for people. Covers the whole project, also parts that
/// are not exported.
pub fn display_info(model: &Model) -> Value {
    let group_id = |guid: &Option<Guid>| {
        let group = model
            .groups
            .iter()
            .find(|g| Some(&g.guid) == guid.as_ref() && g.guid != model.root_group);
        group.map_or("", |g| g.id.as_str())
    };
    let ordered: Vec<_> = model
        .parameter_order()
        .into_iter()
        .map(|i| &model.parameters[i])
        .collect();
    let parameters: Vec<Value> = ordered
        .iter()
        .map(|p| json!({ "Id": p.id, "GroupId": group_id(&p.group), "Name": p.name }))
        .collect();
    let groups: Vec<Value> = model
        .group_order()
        .into_iter()
        .map(|i| &model.groups[i])
        .map(|g| json!({ "Id": g.id, "GroupId": group_id(&g.parent), "Name": g.name }))
        .collect();
    let parts: Vec<Value> = model
        .part_order()
        .into_iter()
        .map(|i| &model.parts[i])
        .filter(|p| p.guid != model.root_part)
        .map(|p| {
            let name = if p.name.is_empty() { &p.id } else { &p.name };
            json!({ "Id": p.id, "Name": name })
        })
        .collect();
    let mut out = json!({
        "Version": 3,
        "Parameters": parameters,
        "ParameterGroups": groups,
        "Parts": parts,
    });
    let mut pairs = Vec::new();
    let mut rest = ordered.iter();
    while let Some(p) = rest.next() {
        if p.combined
            && let Some(other) = rest.next()
        {
            pairs.push(json!([p.id, other.id]));
        }
    }
    if !pairs.is_empty() {
        out["CombinedParameters"] = pairs.into();
    }
    out
}

/// `physics3.json`, or `None` without a working pendulum.
pub fn physics(model: &Model) -> Option<Value> {
    let known = |guid: &Option<Guid>| parameter_id(model, guid).is_some();
    let pendulums: Vec<Pendulum> = model
        .physics
        .pendulums
        .iter()
        .cloned()
        .map(|mut p| {
            let vertices = p.vertices.len() as i32;
            p.outputs
                .retain(|o| (1..vertices).contains(&o.vertex) && known(&o.parameter));
            p.inputs.retain(|i| known(&i.parameter));
            p
        })
        .filter(|p| p.vertices.len() > 1 && !p.inputs.is_empty() && !p.outputs.is_empty())
        .collect();
    if pendulums.is_empty() {
        return None;
    }
    let point = |[x, y]: [f32; 2]| json!({ "X": number(x), "Y": number(y) });
    let target =
        |guid: &Option<Guid>| json!({ "Target": "Parameter", "Id": parameter_id(model, guid) });
    let kind = |m: Motion| match m {
        Motion::X => "X",
        Motion::Y => "Y",
        Motion::Angle => "Angle",
    };
    let id = |i: usize| format!("PhysicsSetting{}", i + 1);
    let count = |n: fn(&Pendulum) -> usize| pendulums.iter().map(n).sum::<usize>();

    let mut meta = Map::new();
    meta.insert("PhysicsSettingCount".into(), pendulums.len().into());
    meta.insert("TotalInputCount".into(), count(|p| p.inputs.len()).into());
    meta.insert("TotalOutputCount".into(), count(|p| p.outputs.len()).into());
    meta.insert("VertexCount".into(), count(|p| p.vertices.len()).into());
    if let Some(fps) = model.physics.fps {
        meta.insert("Fps".into(), fps.into());
    }
    // The editor has no other forces.
    meta.insert(
        "EffectiveForces".into(),
        json!({ "Gravity": point([0.0, -1.0]), "Wind": point([0.0, 0.0]) }),
    );
    let names: Vec<Value> = pendulums
        .iter()
        .enumerate()
        .map(|(i, p)| json!({ "Id": id(i), "Name": p.name }))
        .collect();
    meta.insert("PhysicsDictionary".into(), names.into());

    let range = |[min, default, max]: [f32; 3]| json!({ "Minimum": number(min), "Default": number(default), "Maximum": number(max) });
    let settings: Vec<Value> = pendulums
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let inputs: Vec<Value> = p
                .inputs
                .iter()
                .map(|i| {
                    json!({
                        "Source": target(&i.parameter),
                        "Weight": number(i.weight),
                        "Type": kind(i.kind),
                        "Reflect": i.reflect,
                    })
                })
                .collect();
            let outputs: Vec<Value> = p
                .outputs
                .iter()
                .map(|o| {
                    json!({
                        "Destination": target(&o.parameter),
                        "VertexIndex": o.vertex,
                        "Scale": number(o.scale),
                        "Weight": number(o.weight),
                        "Type": kind(o.kind),
                        "Reflect": o.reflect,
                    })
                })
                .collect();
            let vertices: Vec<Value> = p
                .vertices
                .iter()
                .map(|v| {
                    json!({
                        "Position": point(v.position),
                        "Mobility": number(v.mobility),
                        "Delay": number(v.delay),
                        "Acceleration": number(v.acceleration),
                        "Radius": number(v.radius),
                    })
                })
                .collect();
            json!({
                "Id": id(i),
                "Input": inputs,
                "Output": outputs,
                "Vertices": vertices,
                "Normalization": {
                    "Position": range(p.position_range),
                    "Angle": range(p.angle_range),
                },
            })
        })
        .collect();
    Some(json!({ "Version": 3, "Meta": meta, "PhysicsSettings": settings }))
}

/// `userdata3.json`: the notes on art meshes, or `None` without any.
pub fn user_data(model: &Model) -> Option<Value> {
    let notes: Vec<_> = model
        .meshes
        .iter()
        .filter(|m| !m.own.user_data.is_empty())
        .collect();
    let size: usize = notes.iter().map(|m| m.own.user_data.len()).sum();
    let list: Vec<Value> = notes
        .iter()
        .map(|m| json!({ "Target": "ArtMesh", "Id": m.id, "Value": m.own.user_data }))
        .collect();
    (!list.is_empty()).then(|| {
        json!({
            "Version": 3,
            "Meta": { "UserDataCount": list.len(), "TotalUserDataSize": size },
            "UserData": list,
        })
    })
}

/// Names of the files a `model3.json` points to.
#[derive(Debug, Clone, Default)]
pub struct Files {
    pub moc: String,
    pub textures: Vec<String>,
    pub physics: Option<String>,
    pub user_data: Option<String>,
    pub display_info: Option<String>,
    pub motion_sync: Option<String>,
}

/// `motionsync3.json`: which vowels make which shape of the mouth. Settings
/// that no player would take are left out.
pub fn motion_sync(model: &Model) -> Option<Value> {
    let good = model.motion_sync.iter().filter(|s| s.check().is_ok());
    let good: Vec<_> = good.cloned().collect();
    (!good.is_empty()).then(|| MotionSync::write_all(&good))
}

/// `model3.json`, the file that players open.
pub fn model3(model: &Model, files: &Files) -> Value {
    let mut references = Map::new();
    references.insert("Moc".into(), files.moc.clone().into());
    references.insert("Textures".into(), files.textures.clone().into());
    for (name, file) in [
        ("Physics", &files.physics),
        ("UserData", &files.user_data),
        ("DisplayInfo", &files.display_info),
        ("MotionSync", &files.motion_sync),
    ] {
        if let Some(file) = file {
            references.insert(name.into(), file.clone().into());
        }
    }
    let mut out = json!({ "Version": 3, "FileReferences": references });
    let mut groups = Vec::new();
    for (name, list) in [("EyeBlink", &model.eye_blink), ("LipSync", &model.lip_sync)] {
        let ids: Vec<&str> = list
            .iter()
            .filter_map(|g| parameter_id(model, &Some(g.clone())))
            .collect();
        if !ids.is_empty() {
            groups.push(json!({ "Target": "Parameter", "Name": name, "Ids": ids }));
        }
    }
    if !groups.is_empty() {
        out["Groups"] = groups.into();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_have_three_decimals() {
        let show = |v| number(v).to_string();
        assert_eq!(show(1.521_999_7), "1.522");
        assert_eq!(show(-0.0), "0");
        assert_eq!(show(100.0), "100");
        assert_eq!(show(-0.95), "-0.95");
        assert_eq!(show(0.0004), "0");
    }
}
