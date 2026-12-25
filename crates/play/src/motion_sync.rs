//! Motion sync: parameters that follow the vowels of a voice.
//!
//! Files, defaults and the way from vowels to values are those of the
//! reference, see `docs/reverse-engineering/23-motion-sync.md`; the vowels
//! come from [`hear`].

use serde_json::{Map, Value, json};

use crate::Error;
use crate::json::{list, need, need_text, number, parse, text};
use crate::sound::Sound;
use crate::speech::{self, Shares, hear};

/// The sounds that have a shape of the mouth, in the order of [`Shares`].
pub const SHAPES: [&str; 6] = ["Silence", "A", "I", "U", "E", "O"];

/// What the library of the reference needs to give all vowels a chance. The
/// scales of a setting mean these; ours needs none.
const USUAL_SCALES: [f32; 6] = [1.0, 0.3, 1.0, 1.5, 6.0, 8.0];

/// The mouth moves this many seconds before the sound, as mouths do. The
/// reference takes 0.14, but its library is late by about half of that.
const LEAD: f64 = 0.07;

/// A parameter and its value for every shape.
#[derive(Debug, Clone, PartialEq)]
pub struct Follower {
    pub id: String,
    pub name: String,
    pub min: f32,
    pub max: f32,
    /// Smaller changes are left out.
    pub damper: f32,
    /// How much of the last value stays in every frame, in percent.
    pub smooth: i32,
    pub targets: [f32; 6],
}

/// How much a sound counts.
#[derive(Debug, Clone, PartialEq)]
pub struct Weight {
    pub name: String,
    pub min: Option<f32>,
    pub max: Option<f32>,
    pub scale: f32,
    pub enabled: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MotionSync {
    pub id: String,
    pub name: String,
    pub followers: Vec<Follower>,
    pub weights: [Weight; 6],
    /// How much other vowels than the strongest one show, 0 to 1.
    pub blend: f32,
    /// 1 to 100.
    pub smoothing: i32,
    /// Results per second.
    pub rate: f32,
}

/// Parameter, minimum, maximum and its values.
type Preset = (&'static str, f32, f32, [f32; 6]);

pub const PRESETS: [(&str, &[Preset]); 2] = [
    (
        "basic",
        &[
            (
                "ParamMouthForm",
                -1.0,
                1.0,
                [0.0, 1.0, 1.0, -1.0, 1.0, -1.0],
            ),
            ("ParamMouthOpenY", 0.0, 1.0, [0.0, 1.0, 0.4, 0.4, 0.7, 1.0]),
        ],
    ),
    (
        "vowels",
        &[
            ("ParamMouthOpenY", 0.0, 1.0, [0.0, 1.0, 1.0, 1.0, 1.0, 1.0]),
            ("ParamA", 0.0, 1.0, [0.0, 1.0, 0.0, 0.0, 0.0, 0.0]),
            ("ParamI", 0.0, 1.0, [0.0, 0.0, 1.0, 0.0, 0.0, 0.0]),
            ("ParamU", 0.0, 1.0, [0.0, 0.0, 0.0, 1.0, 0.0, 0.0]),
            ("ParamE", 0.0, 1.0, [0.0, 0.0, 0.0, 0.0, 1.0, 0.0]),
            ("ParamO", 0.0, 1.0, [0.0, 0.0, 0.0, 0.0, 0.0, 1.0]),
        ],
    ),
];

impl Follower {
    pub fn new(id: &str, name: &str, [min, max]: [f32; 2], targets: [f32; 6]) -> Self {
        Follower {
            id: id.into(),
            name: name.into(),
            min,
            max,
            damper: 0.0,
            smooth: 25,
            targets,
        }
    }
}

impl MotionSync {
    /// A setting without parameters.
    pub fn new(id: &str, name: &str) -> Self {
        let weight = |i: usize| Weight {
            name: SHAPES[i].into(),
            min: Some(0.0),
            max: Some(1.0),
            scale: USUAL_SCALES[i],
            enabled: true,
        };
        MotionSync {
            id: id.into(),
            name: name.into(),
            followers: Vec::new(),
            weights: std::array::from_fn(weight),
            blend: 0.5,
            smoothing: 60,
            rate: 30.0,
        }
    }

    /// The parameters of a preset.
    pub fn preset(name: &str) -> Result<Vec<Follower>, Error> {
        let Some((_, all)) = PRESETS.iter().find(|(n, _)| *n == name) else {
            let names = PRESETS.map(|(n, _)| n).join(", ");
            return Err(Error(format!("no preset {name:?}; there are {names}")));
        };
        let all = all.iter();
        Ok(all
            .map(|(id, min, max, targets)| Follower::new(id, id, [*min, *max], *targets))
            .collect())
    }

    /// What keeps the reference from using the setting.
    pub fn check(&self) -> Result<(), Error> {
        let bad = |what: String| Err(Error(format!("motion sync {:?}: {what}", self.id)));
        if self.followers.is_empty() {
            return bad("no parameters".into());
        }
        for f in &self.followers {
            if let Some(t) = f.targets.iter().find(|t| !(f.min..=f.max).contains(t)) {
                return bad(format!("{t} is outside of the range of {}", f.id));
            }
        }
        if !(0.0..=1.0).contains(&self.blend) {
            return bad("blend has to be from 0 to 1".into());
        }
        if !(1..=100).contains(&self.smoothing) {
            return bad("smoothing has to be from 1 to 100".into());
        }
        if !(1.0..=120.0).contains(&self.rate) {
            return bad("the sample rate has to be from 1 to 120".into());
        }
        Ok(())
    }

    fn read(v: &Value, name: Option<String>) -> Result<Self, Error> {
        const WHAT: &str = "motion sync";
        let mut out = MotionSync::new(&need_text(v, "Id", WHAT)?, "");
        out.name = name.unwrap_or_else(|| out.id.clone());
        if v["AnalysisType"] != "CRI" {
            return Err(Error(format!("{WHAT}: unknown AnalysisType")));
        }
        for p in list(&v["CubismParameters"]) {
            let or = |key: &str, other| number(&p[key]).unwrap_or(other);
            out.followers.push(Follower {
                id: need_text(p, "Id", WHAT)?,
                name: text(&p["Name"]).unwrap_or_default(),
                min: or("Min", -30.0),
                max: or("Max", 30.0),
                damper: or("Damper", 0.0),
                smooth: or("Smooth", 25.0) as i32,
                targets: [f32::NAN; 6],
            });
        }
        let shape = |v: &Value| {
            let id = need_text(v, "Id", WHAT)?;
            let found = SHAPES.iter().position(|s| *s == id);
            found.ok_or_else(|| Error(format!("{WHAT}: unknown sound {id:?}")))
        };
        for a in list(&v["AudioParameters"]) {
            out.weights[shape(a)?] = Weight {
                name: text(&a["Name"]).unwrap_or_default(),
                min: number(&a["Min"]),
                max: number(&a["Max"]),
                scale: number(&a["Scale"]).unwrap_or(1.0),
                enabled: a["Enabled"].as_bool().unwrap_or(true),
            };
        }
        for m in list(&v["Mappings"]) {
            let at = shape(m)?;
            if text(&m["Type"]).is_some_and(|t| t != "Shape") {
                return Err(Error(format!("{WHAT}: only mappings of the type Shape")));
            }
            for t in list(&m["Targets"]) {
                let id = need_text(t, "Id", WHAT)?;
                let value = need(t, "Value", WHAT)?;
                if let Some(f) = out.followers.iter_mut().find(|f| f.id == id) {
                    f.targets[at] = value;
                }
            }
        }
        if let Some(f) = out
            .followers
            .iter()
            .find(|f| f.targets.iter().any(|t| t.is_nan()))
        {
            return Err(Error(format!("{WHAT}: {} lacks a target", f.id)));
        }
        let after = &v["PostProcessing"];
        out.blend = number(&after["BlendRatio"]).unwrap_or(out.blend);
        out.smoothing = number(&after["Smoothing"]).map_or(out.smoothing, |v| v as i32);
        out.rate = number(&after["SampleRate"]).unwrap_or(out.rate);
        Ok(out)
    }

    /// Read a `motionsync3.json`. Settings that cannot be used are an error.
    pub fn read_all(data: &[u8]) -> Result<Vec<MotionSync>, Error> {
        let v = parse(data, "motion sync")?;
        if v["Version"] != 1 {
            return Err(Error("motion sync: not of version 1".into()));
        }
        let names = list(&v["Meta"]["Dictionary"]);
        let name = |id: &Value| {
            let entry = names.iter().find(|n| n["Id"] == *id);
            entry.and_then(|n| text(&n["Name"]))
        };
        let settings = list(&v["Settings"]).iter();
        let all = settings.map(|s| {
            let s = MotionSync::read(s, name(&s["Id"]))?;
            s.check().map(|()| s)
        });
        all.collect()
    }

    fn write(&self) -> Value {
        let followers = self.followers.iter().map(|f| {
            json!({
                "Name": f.name,
                "Id": f.id,
                "Min": f.min,
                "Max": f.max,
                "Damper": f.damper,
                "Smooth": f.smooth,
            })
        });
        let weight = |(id, w): (&&str, &Weight)| {
            let mut out = Map::new();
            out.insert("Name".into(), w.name.clone().into());
            out.insert("Id".into(), (*id).into());
            for (key, v) in [("Min", w.min), ("Max", w.max)] {
                if let Some(v) = v {
                    out.insert(key.into(), v.into());
                }
            }
            out.insert("Scale".into(), w.scale.into());
            out.insert("Enabled".into(), w.enabled.into());
            Value::Object(out)
        };
        let mapping = |(i, id): (usize, &&str)| {
            let targets = self.followers.iter();
            let targets = targets.map(|f| json!({ "Id": f.id, "Value": f.targets[i] }));
            json!({ "Type": "Shape", "Id": id, "Targets": targets.collect::<Value>() })
        };
        json!({
            "Id": self.id,
            "AnalysisType": "CRI",
            "UseCase": "Mouth",
            "CubismParameters": followers.collect::<Value>(),
            "AudioParameters": SHAPES.iter().zip(&self.weights).map(weight).collect::<Value>(),
            "Mappings": SHAPES.iter().enumerate().map(mapping).collect::<Value>(),
            "PostProcessing": {
                "BlendRatio": self.blend,
                "Smoothing": self.smoothing,
                "SampleRate": self.rate,
            },
        })
    }

    /// The content of a `motionsync3.json`.
    pub fn write_all(all: &[MotionSync]) -> Value {
        let names = all.iter().map(|s| json!({ "Id": s.id, "Name": s.name }));
        json!({
            "Version": 1,
            "Meta": { "SettingCount": all.len(), "Dictionary": names.collect::<Value>() },
            "Settings": all.iter().map(MotionSync::write).collect::<Value>(),
        })
    }

    /// From shares of the vowels to values, both 100 times per second.
    fn values(&self, heard: impl Iterator<Item = Shares>) -> Vec<Vec<f32>> {
        let keep = self.smoothing as f32 / 200.0;
        let mut calm = [1.0, 0.0, 0.0, 0.0, 0.0, 0.0];
        let mut last = calm;
        heard
            .map(|h| {
                for i in 0..6 {
                    calm[i] = (1.0 - keep) * h[i] + keep * calm[i];
                }
                let shares = self.scaled(&calm).unwrap_or(last);
                last = shares;
                let shares = self.blended(shares);
                let value = |f: &Follower| shares.iter().zip(&f.targets).map(|(s, t)| s * t).sum();
                self.followers.iter().map(value).collect()
            })
            .collect()
    }

    fn scaled(&self, shares: &Shares) -> Option<Shares> {
        let scale = |i: usize| match self.weights[i].enabled {
            true => shares[i] * self.weights[i].scale / USUAL_SCALES[i],
            false => 0.0,
        };
        let out: Shares = std::array::from_fn(scale);
        let sum: f32 = out.iter().sum();
        (sum > 1e-6).then(|| out.map(|v| v / sum))
    }

    /// Weaken all vowels but the strongest one.
    fn blended(&self, shares: Shares) -> Shares {
        let mut top = 0;
        for i in 1..6 {
            if shares[i] > shares[top] {
                top = i;
            }
        }
        let mut out: Shares = std::array::from_fn(|i| match i {
            0 => shares[0],
            i if i == top => shares[i],
            i => shares[i] * self.blend,
        });
        let sum: f32 = out.iter().sum();
        match top {
            0 => out = out.map(|v| v / sum),
            _ => out[top] += 1.0 - sum,
        }
        out
    }

    /// The values of the parameters while somebody speaks, one list for every
    /// frame. The mouth is closed in the first one.
    pub fn follow(&self, sound: &Sound, fps: f64) -> Vec<Vec<f32>> {
        let heard = hear(sound);
        let rate = f64::from(self.rate);
        let values = self.values(heard.into_iter());
        let steps = resample(&values, speech::RATE, rate);
        let frames = (sound.seconds() * fps).ceil() as usize + 1;
        let silent: Vec<f32> = self.followers.iter().map(|f| f.targets[0]).collect();
        let mut calm = silent.clone();
        let mut shown = silent.clone();
        let frame = |n: usize| {
            if n == 0 {
                return silent.clone();
            }
            let raw = at(&steps, (n as f64 / fps + LEAD) * rate).unwrap_or(&silent);
            for (i, f) in self.followers.iter().enumerate() {
                let stays = f.smooth.clamp(0, 100) as f32 / 100.0;
                calm[i] = (1.0 - stays) * raw[i] + stays * calm[i];
                if (calm[i] - shown[i]).abs() >= f.damper {
                    shown[i] = calm[i];
                }
            }
            shown.clone()
        };
        (0..frames).map(frame).collect()
    }
}

/// The nearest entry; `None` after the end.
fn at(values: &[Vec<f32>], place: f64) -> Option<&Vec<f32>> {
    values.get(place.round() as usize)
}

/// Straight lines between the values.
fn resample(values: &[Vec<f32>], from: f64, to: f64) -> Vec<Vec<f32>> {
    let step = from / to;
    let count = (values.len() as f64 / step).floor() as usize;
    let value = |i: usize| {
        let x = i as f64 * step;
        let (k, share) = (x as usize, x.fract() as f32);
        let next = &values[(k + 1).min(values.len() - 1)];
        let pairs = values[k].iter().zip(next);
        pairs.map(|(a, b)| a * (1.0 - share) + b * share).collect()
    };
    (0..count).map(value).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn basic() -> MotionSync {
        let mut s = MotionSync::new("MotionSyncSetting", "Lip");
        s.followers = MotionSync::preset("basic").unwrap();
        s
    }

    #[test]
    fn files_are_read_as_written() {
        let s = basic();
        s.check().unwrap();
        let file = MotionSync::write_all(std::slice::from_ref(&s));
        assert_eq!(file["Settings"][0]["AudioParameters"][5]["Scale"], 8.0);
        assert_eq!(
            MotionSync::read_all(file.to_string().as_bytes()),
            Ok(vec![s.clone()])
        );
        let mut bad = file.clone();
        bad["Settings"][0]["Mappings"][1]["Targets"][0]["Value"] = json!(7);
        assert!(MotionSync::read_all(bad.to_string().as_bytes()).is_err());
        let mut short = file;
        short["Settings"][0]["PostProcessing"] = json!({});
        assert_eq!(
            MotionSync::read_all(short.to_string().as_bytes()),
            Ok(vec![s])
        );
    }

    #[test]
    fn the_strongest_vowel_shows() {
        let s = basic();
        let shares = s.blended([0.1, 0.5, 0.3, 0.1, 0.0, 0.0]);
        let want = [0.1, 0.7, 0.15, 0.05, 0.0, 0.0];
        assert!(shares.iter().zip(want).all(|(a, b)| (a - b).abs() < 1e-6));
        let quiet = s.blended([0.6, 0.4, 0.0, 0.0, 0.0, 0.0]);
        assert!((quiet[0] - 0.75).abs() < 1e-6 && (quiet[1] - 0.25).abs() < 1e-6);
        // A long A opens the mouth all the way.
        let a = [0.0, 1.0, 0.0, 0.0, 0.0, 0.0];
        let values = s.values(std::iter::repeat_n(a, 50));
        assert!(values[49].iter().all(|v| (v - 1.0).abs() < 1e-3));
    }

    #[test]
    fn a_disabled_sound_drops_out() {
        let mut s = basic();
        s.weights[0].enabled = false;
        let a = [0.0, 1.0, 0.0, 0.0, 0.0, 0.0];
        let silence = [1.0, 0.0, 0.0, 0.0, 0.0, 0.0];
        let heard = [silence, silence]
            .into_iter()
            .chain([a; 30])
            .chain([silence; 100]);
        let values = s.values(heard);
        assert_eq!(values[1], [0.0, 0.0]);
        assert_eq!(values[131], [1.0, 1.0], "the last vowel stays");
    }

    /// Compares with the library and the writer of the reference, if their
    /// results are at hand.
    #[test]
    fn values_equal_those_of_the_reference() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let dir = dir.join("../../re-cache/oracle/motionsync");
        for name in ["preset1", "two"] {
            let Ok(file) = std::fs::read(dir.join(format!("{name}.motionsync3.json"))) else {
                return;
            };
            let all = MotionSync::read_all(&file).unwrap();
            let theirs: Value = serde_json::from_slice(&file).unwrap();
            assert_eq!(MotionSync::write_all(&all), theirs, "{name}");
        }
        let read = |kind: &str, sound: &str| -> Vec<Vec<f32>> {
            let file = std::fs::read_to_string(dir.join(format!("{kind}__{sound}.csv")));
            let numbers = |l: &str| l.split(',').skip(3).map(|v| v.parse().unwrap()).collect();
            file.unwrap().lines().map(numbers).collect()
        };
        let mut same = basic();
        for (w, usual) in same.weights.iter_mut().zip(USUAL_SCALES) {
            // Raw weights of the library need its scales.
            w.scale *= usual;
        }
        let mut shares = same.clone();
        shares.followers = (0..6)
            .map(|k| {
                Follower::new(
                    "",
                    "",
                    [0.0, 1.0],
                    std::array::from_fn(|i| f32::from(u8::from(i == k))),
                )
            })
            .collect();
        let (mut all, mut off) = (0, 0);
        for sound in std::fs::read_dir(&dir).unwrap().flatten() {
            let sound = sound.file_name().into_string().unwrap();
            let Some(sound) = sound.strip_prefix("raw__") else {
                continue;
            };
            let sound = sound.strip_suffix(".csv").unwrap();
            let raw = read("raw", sound);
            for (kind, setting) in [("default", &shares), ("mouth", &same)] {
                let theirs = read(kind, sound);
                let heard = raw.iter().map(|r| Shares::try_from(&r[..]).unwrap());
                let ours = setting.values(heard);
                for (n, (a, b)) in ours.iter().zip(&theirs).enumerate() {
                    all += 1;
                    let same = a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.045);
                    if !same {
                        println!("{kind} {sound} {n}: {a:?} {b:?}");
                        off += 1;
                    }
                }
            }
        }
        assert!(all > 1000 && off * 100 < all, "{off} of {all}");
    }
}
