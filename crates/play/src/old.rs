//! Motions of Cubism 2 (`.mtn`): a text file with a value for each frame.

use std::collections::BTreeMap;

use serde_json::{Map, Value, json};

use crate::Error;
use crate::json::{list, need_text, parse, text};

/// An old id the way Cubism 3 and later write it: `PARAM_ANGLE_X` becomes
/// `ParamAngleX`, and the part `PARTS_01_ARM_R` becomes `Part01ArmR`.
pub fn in_words(id: &str, part: bool) -> String {
    let stem = id.trim_start_matches('@');
    let mut out = id[..id.len() - stem.len()].to_owned();
    for word in stem.split('_') {
        let mut letters = word.chars();
        out.extend(letters.next().map(|c| c.to_ascii_uppercase()));
        out.push_str(&letters.as_str().to_ascii_lowercase());
    }
    match out.strip_prefix("Parts") {
        Some(rest) if part => format!("Part{rest}"),
        _ => out,
    }
}

/// An old id with letters, digits and `_` only, and no digit at the start.
pub fn clean(id: &str) -> String {
    let good = |c: char| match c {
        c if c.is_ascii_alphanumeric() => c,
        _ => '_',
    };
    let first = id.starts_with(|c: char| c.is_ascii_digit()) || id.is_empty();
    let start = if first { "_" } else { "" };
    start.chars().chain(id.chars().map(good)).collect()
}

/// The id that an old parameter or part has after a conversion. Ids with small
/// letters have the new style already.
pub fn new_id(id: &str, part: bool) -> String {
    match id.contains(|c: char| c.is_ascii_lowercase()) {
        true => clean(id),
        false => clean(&in_words(id, part)),
    }
}

/// Whether this can be a `.mtn` file and not JSON.
pub fn is_old(data: &[u8]) -> bool {
    let start = data.strip_prefix(b"\xef\xbb\xbf").unwrap_or(data);
    let first = start.iter().find(|b| !b.is_ascii_whitespace());
    first.is_some_and(|b| !b"{[".contains(b)) && data.contains(&b'=')
}

/// Parts that a `.mtn` file shows at some time, by their old ids.
pub fn shown_parts(data: &[u8]) -> Vec<String> {
    let text = String::from_utf8_lossy(data);
    let lines = text.split(['\r', '\n']).filter_map(|l| {
        let (id, values) = l.trim().strip_prefix("VISIBLE:")?.split_once('=')?;
        let mut values = values.split([',', ' ', '\t']);
        let shown = values.any(|v| v.parse().is_ok_and(|v: f64| v > 0.0));
        shown.then(|| id.trim().to_owned())
    });
    lines.collect()
}

/// A time in milliseconds of an old file, in seconds.
fn seconds(v: &Value, default: f64) -> f64 {
    let v = v.as_f64().filter(|v| *v >= 0.0);
    v.map_or(default, |v| v / 1000.0)
}

/// An expression of Cubism 2 (`.exp.json`) as an `exp3.json`. Old values lie on
/// a scale that begins at `def`.
pub fn expression3(data: &[u8], ids: &dyn Fn(&str, bool) -> String) -> Result<Value, Error> {
    let old = parse(data, "old expression")?;
    let mut parameters = Vec::new();
    for p in list(&old["params"]) {
        let id = need_text(p, "id", "old expression")?;
        let value = p["val"].as_f64().unwrap_or(0.0);
        let from = p["def"].as_f64();
        let (blend, value) = match p["calc"].as_str() {
            Some("mult") => {
                let from = from.filter(|v| *v != 0.0).unwrap_or(1.0);
                ("Multiply", value / from)
            }
            Some("set") => ("Overwrite", value),
            _ => ("Add", value - from.unwrap_or(0.0)),
        };
        let value = (value * 1e6).round() / 1e6;
        parameters.push(json!({ "Id": ids(&id, false), "Value": value, "Blend": blend }));
    }
    Ok(json!({
        "Type": "Live2D Expression",
        "FadeInTime": seconds(&old["fade_in"], 1.0),
        "FadeOutTime": seconds(&old["fade_out"], 1.0),
        "Parameters": parameters,
    }))
}

/// The parts of an old pose file, by their old ids.
pub fn pose_parts(data: &[u8]) -> Result<Vec<String>, Error> {
    let old = parse(data, "old pose")?;
    let mut out = Vec::new();
    for entry in list(&old["parts_visible"]) {
        for p in list(&entry["group"]) {
            out.extend(text(&p["id"]));
            out.extend(list(&p["link"]).iter().filter_map(text));
        }
    }
    Ok(out)
}

/// Groups of parts of which one is seen at a time (`.pose.json`), as a
/// `pose3.json`.
pub fn pose3(data: &[u8], ids: &dyn Fn(&str, bool) -> String) -> Result<Value, Error> {
    let old = parse(data, "old pose")?;
    let mut groups = Vec::new();
    for entry in list(&old["parts_visible"]) {
        let mut group = Vec::new();
        for p in list(&entry["group"]) {
            let id = need_text(p, "id", "old pose")?;
            let links = list(&p["link"]).iter().filter_map(text);
            let links: Vec<String> = links.map(|l| ids(&l, true)).collect();
            group.push(json!({ "Id": ids(&id, true), "Link": links }));
        }
        groups.push(group);
    }
    Ok(json!({
        "Type": "Live2D Pose",
        "FadeInTime": seconds(&old["fade_in"], 0.5),
        "Groups": groups,
    }))
}

/// Keep the points that a line through the others misses by more than
/// `allowed`.
fn thin(values: &[f64], allowed: f64) -> Vec<usize> {
    let mut keep = vec![0, values.len() - 1];
    let mut open = vec![(0, values.len() - 1)];
    while let Some((a, b)) = open.pop() {
        let slope = (values[b] - values[a]) / (b - a).max(1) as f64;
        let miss = |i: usize| (values[i] - values[a] - slope * (i - a) as f64).abs();
        let worst = (a + 1..b).max_by(|&i, &k| miss(i).total_cmp(&miss(k)));
        if let Some(i) = worst.filter(|&i| miss(i) > allowed) {
            keep.push(i);
            open.extend([(a, i), (i, b)]);
        }
    }
    keep.sort_unstable();
    keep.dedup();
    keep
}

/// The same motion as a `motion3.json`. Between frames values move in lines;
/// frames that lie on a line within `allowed` parts of the range of their
/// curve are left out.
pub fn motion3(data: &[u8], allowed: f64) -> Result<Value, Error> {
    motion3_with(data, allowed, &new_id)
}

/// The same with new ids of your own: `ids` gets the old one, and whether it
/// belongs to a part.
pub fn motion3_with(
    data: &[u8],
    allowed: f64,
    ids: &dyn Fn(&str, bool) -> String,
) -> Result<Value, Error> {
    let bad = |what: String| Error(format!("old motion: {what}"));
    let text = String::from_utf8_lossy(data);
    let mut fps = 30.0;
    let mut fades = BTreeMap::new();
    let mut found: Vec<(&str, String, Vec<f64>)> = Vec::new();
    // Some files end their lines with a return only.
    for line in text.trim_start_matches('\u{feff}').split(['\r', '\n']) {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((name, values)) = line.split_once('=') else {
            return Err(bad(format!("no `=` in the line {line:.40}")));
        };
        let name = name.trim();
        let numbers = values.split([',', ' ', '\t']).filter(|v| !v.is_empty());
        let numbers = numbers.map(|v| v.parse().ok().filter(|v: &f64| v.is_finite()));
        let numbers: Option<Vec<f64>> = numbers.collect();
        let numbers = numbers.ok_or_else(|| bad(format!("{name}: not a number")))?;
        let Some(&first) = numbers.first() else {
            continue;
        };
        if let Some(setting) = name.strip_prefix('$') {
            match setting.split_once(':').unwrap_or((setting, "")) {
                ("fps", _) if first > 0.0 => fps = first,
                // Negative times mean that there is none.
                (key @ ("fadein" | "fadeout"), id) if first >= 0.0 => {
                    fades.insert((id.to_owned(), key == "fadein"), first / 1000.0);
                }
                _ => {}
            }
        } else if let Some(id) = name.strip_prefix("VISIBLE:") {
            found.push(("PartOpacity", id.to_owned(), numbers));
        } else if !name.contains(':') {
            // Others, like LAYOUT:, place the whole model; nothing plays them
            // any more.
            found.push(("Parameter", name.to_owned(), numbers));
        }
    }
    let frames = found.iter().map(|(.., v)| v.len()).max().unwrap_or(0);
    if frames == 0 {
        return Err(bad("nothing moves".into()));
    }
    let short = |v: f64| (v * 1e4).round() / 1e4;
    let duration = short((frames - 1).max(1) as f64 / fps);
    let (mut segments, mut points) = (0, 0);
    let mut curves = Vec::new();
    for (target, id, values) in &found {
        let new = ids(id, *target == "PartOpacity");
        let mut curve = Map::from_iter([
            ("Target".to_owned(), json!(target)),
            ("Id".to_owned(), json!(new)),
        ]);
        for (key, is_in) in [("FadeInTime", true), ("FadeOutTime", false)] {
            if let Some(t) = fades.get(&(id.clone(), is_in)) {
                curve.insert(key.into(), json!(t));
            }
        }
        let time = |i: usize| short(i as f64 / fps);
        let mut out = vec![0.0, values[0]];
        if values.iter().all(|v| v == &values[0]) {
            out.extend([0.0, duration, values[0]]);
        } else {
            let (low, high) = values
                .iter()
                .fold((f64::MAX, f64::MIN), |(l, h), v| (l.min(*v), h.max(*v)));
            for i in thin(values, allowed * (high - low)).into_iter().skip(1) {
                out.extend([0.0, time(i), values[i]]);
            }
        }
        segments += (out.len() - 2) / 3;
        points += (out.len() - 2) / 3 + 1;
        curve.insert("Segments".into(), json!(out));
        curves.push(Value::Object(curve));
    }
    let mut meta = json!({
        "Duration": duration,
        "Fps": fps,
        "Loop": false,
        "AreBeziersRestricted": true,
        "CurveCount": curves.len(),
        "TotalSegmentCount": segments,
        "TotalPointCount": points,
        "UserDataCount": 0,
        "TotalUserDataSize": 0,
    });
    for (key, is_in) in [("FadeInTime", true), ("FadeOutTime", false)] {
        if let Some(t) = fades.get(&(String::new(), is_in)) {
            meta[key] = json!(t);
        }
    }
    Ok(json!({ "Version": 3, "Meta": meta, "Curves": curves }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Motion;

    #[test]
    fn values_per_frame_become_curves() {
        let text = "# Live2D Animator Motion Data\r\n$fps=10\r\n$fadein=500\r\n\
                    $fadeout:PARAM_ANGLE_X=200\r\n\r\nPARAM_ANGLE_X=0,1,2,3,0,0\r\n\
                    mine_x=0.5\r\nVISIBLE:PARTS_01_CORE=1\r\n";
        assert!(is_old(text.as_bytes()) && !is_old(b" {\"a\": \"=\"}"));
        let m = Motion::read(text.as_bytes()).unwrap();
        assert_eq!(
            (m.duration, m.fps, m.fade_in, m.fade_out),
            (0.5, 10.0, 0.5, 1.0)
        );
        let ids: Vec<&str> = m.curves.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids, ["ParamAngleX", "mine_x", "Part01Core"]);
        let x = &m.curves[0];
        assert_eq!((x.fade_out, x.segments.len()), (Some(0.2), 3));
        for (i, v) in [0.0, 1.0, 2.0, 3.0, 0.0, 0.0].into_iter().enumerate() {
            let got = x.value(i as f32 / 10.0, true, None);
            assert!((got - v).abs() < 1e-4, "frame {i}: {got}");
        }
        assert_eq!(m.curves[1].value(0.3, true, None), 0.5);
        // Lines can end like on very old computers.
        let returns = text.replace("\r\n", "\r");
        assert_eq!(Motion::read(returns.as_bytes()).unwrap().curves.len(), 3);
        assert_eq!(shown_parts(returns.as_bytes()), ["PARTS_01_CORE"]);
        assert!(Motion::read(b"PARAM_A=1,x").is_err());
    }

    #[test]
    fn expressions_and_poses() {
        let text = br#"{"type":"Live2D Expression","fade_in":500,"params":[
            {"id":"PARAM_MOUTH_FORM","val":-1,"def":1},{"id":"PARAM_TERE","val":0.5},
            {"id":"PARAM_EYE_L_OPEN","val":1.5,"def":2,"calc":"mult"}]}"#;
        let e = expression3(text, &new_id).unwrap();
        let e = crate::Expression::read(e.to_string().as_bytes()).unwrap();
        assert_eq!((e.fade_in, e.fade_out), (0.5, 1.0));
        use crate::expression::Blend::{Add, Multiply};
        let want = [
            ("ParamMouthForm", Add, -2.0),
            ("ParamTere", Add, 0.5),
            ("ParamEyeLOpen", Multiply, 0.75),
        ];
        assert_eq!(e.parameters, want.map(|(i, b, v)| (i.to_owned(), b, v)));

        let text = br#"{"parts_visible":[{"group":[
            {"id":"PARTS_01_ARM_L_A","link":["PARTS_01_HAND"]},{"id":"PARTS_01_ARM_L_B"}]}]}"#;
        assert_eq!(pose_parts(text).unwrap().len(), 3);
        let p = pose3(text, &new_id).unwrap();
        assert_eq!(p["FadeInTime"], 0.5);
        assert_eq!(p["Groups"][0][0]["Link"], json!(["Part01Hand"]));
        assert_eq!(p["Groups"][0][1]["Id"], "Part01ArmLB");
        assert_eq!(clean("1 PARTS.02"), "_1_PARTS_02");
    }
}
