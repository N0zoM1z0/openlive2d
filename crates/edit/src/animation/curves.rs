//! Keys of the curves in a scene.

use l2d_project::animation::{Curve, Handle, Key};
use l2d_xml::{Node, java_f32, java_f64};

use super::sequence::{Rules, Sequence, rounded};
use super::{Animator, curve_name, curve_of};
use crate::{Error, fail};

/// A key to set.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct KeyFrame {
    pub frame: i32,
    /// One number, or two for places.
    pub value: Vec<f64>,
    pub curve: Option<Curve>,
    /// Handles of the ways before and after, `[frame, value]`.
    pub before: Option<[f64; 2]>,
    pub after: Option<[f64; 2]>,
}

/// What to do with some keys.
#[derive(Debug, Clone, PartialEq)]
pub enum Change {
    Delete,
    /// Frames later, and higher values.
    Move {
        by: i32,
        raise: f64,
    },
    /// The range goes to another one; values become `v * scale + shift`.
    Stretch {
        to: [i32; 2],
        reverse: bool,
        scale: f64,
        shift: f64,
    },
    Curve(Curve),
    /// A key on every frame.
    Bake(Curve),
    /// Fewer keys, with a deviation in shares of the range of the values.
    Simplify(f64),
}

/// Copying of keys to another place.
#[derive(Debug, Clone, Default)]
pub struct Paste {
    pub curves: Option<Vec<String>>,
    pub frames: Option<[i32; 2]>,
    /// The frame where the first one of the range goes.
    pub at: i32,
    /// Pairs of curves with different names.
    pub rename: Vec<(String, String)>,
    /// Bring values from the range of one parameter to that of the other.
    pub fit: bool,
}

/// The keys of an attribute.
pub(super) enum Data {
    Curve(Sequence),
    /// Whole numbers that stay until the next one, or points.
    Plain(Vec<(i32, [f64; 2])>),
    /// Only a value.
    Fixed,
}

const EVERYTHING: [i32; 2] = [i32::MIN, i32::MAX];

/// Points have no kind of curve, they always glide. A step is made with a second key: the
/// old place one frame before the next key, or the next place one frame after this one.
fn jumps(points: &mut Vec<(i32, [f64; 2])>, keys: &[KeyFrame]) {
    for k in keys {
        let Some(i) = points.iter().position(|(f, _)| *f == k.frame) else {
            continue;
        };
        let Some(&(next, there)) = points.get(i + 1) else {
            continue;
        };
        let more = match k.curve {
            Some(Curve::Step) => (next - 1, points[i].1),
            Some(Curve::InverseStep) => (k.frame + 1, there),
            _ => continue,
        };
        if next - k.frame > 1 {
            points.insert(i + 1, more);
        }
    }
}

impl Animator {
    pub(super) fn rules(&self, scene: Node, attribute: Node) -> Result<Rules, Error> {
        let e = &self.e;
        let info = e.need(scene, "movieInfo")?;
        let id = e.id(attribute);
        let part = id.starts_with("live2DParts");
        let kind = |field: &str| curve_of(e.constant(scene, field)).unwrap_or(Curve::Smooth);
        let own = [
            "xy", "scalex", "scaley", "rotate", "shear", "opacity", "eyeOpen",
        ];
        Ok(Rules {
            range: match e.has(attribute, "rangeMin") {
                true => [
                    e.number(attribute, "rangeMin")?,
                    e.number(attribute, "rangeMax")?,
                ],
                false => [f64::MIN, f64::MAX],
            },
            thirds: e.flag(info, "isBezierRestricted"),
            legacy: e.text(e.model, "isSmoothCurveLegacyMode") != Some("false"),
            digits: if part || id == "opacity" || id == "artPathWidth" {
                2
            } else {
                3
            },
            curve: match () {
                () if e.flag(attribute, "isRepeat") => Curve::Linear,
                () if id.starts_with("live2DFormEdit") => Curve::Linear,
                () if part => kind("defaultPartCurveType"),
                () if own.contains(&id) => Curve::Smooth,
                () => kind("defaultParameterCurveType"),
            },
        })
    }

    pub(super) fn data(&self, attribute: Node) -> Result<Data, Error> {
        let e = &self.e;
        let handle = |p: Node, name: &str| -> Result<Handle, Error> {
            let h = e.need(p, name)?;
            Ok(Handle {
                frame: e.number(h, "posF")?,
                value: e.number(h, "doubleValue")?,
            })
        };
        if let Some(data) = e.get(attribute, "valueDataXY") {
            let point = |p| Ok((e.number(p, "pos")?, [e.number(p, "x")?, e.number(p, "y")?]));
            let points = e.items(data, "points").into_iter().map(point);
            return Ok(Data::Plain(points.collect::<Result<_, Error>>()?));
        }
        let data = e.need(attribute, "valueData")?;
        match &*e.o[data].tag {
            "CMutableSequence" => {
                let kinds = e.items(data, "curveTypes");
                let key = |(i, p): (usize, Node)| {
                    let anchor = e.need(p, "anchor")?;
                    let kind = kinds.get(i).and_then(|k| e.o[*k].attr("v"));
                    Ok(Key {
                        frame: e.number(anchor, "pos")?,
                        value: e.number(anchor, "doubleValue")?,
                        before: handle(p, "prev")?,
                        after: handle(p, "next")?,
                        curve: kind.and_then(curve_of).unwrap_or(Curve::Smooth),
                    })
                };
                let points = e.items(data, "points").into_iter().enumerate();
                let keys = points.map(key).collect::<Result<_, Error>>()?;
                Ok(Data::Curve(Sequence { keys }))
            }
            "CIntSequence" => {
                let point = |p| Ok((e.number(p, "pos")?, [e.number(p, "doubleValue")?, 0.0]));
                let points = e.items(data, "points").into_iter().map(point);
                Ok(Data::Plain(points.collect::<Result<_, Error>>()?))
            }
            "CFixedSequence" => Ok(Data::Fixed),
            other => fail(format!("curves of the kind {other} cannot be changed")),
        }
    }

    pub(super) fn put_data(&mut self, attribute: Node, data: &Data) -> Result<(), Error> {
        match data {
            Data::Fixed => Ok(()),
            Data::Curve(s) => self.put_curve(attribute, s),
            Data::Plain(points) => {
                let pair = self.e.get(attribute, "valueDataXY");
                let kind = if pair.is_some() { "CPtTNS" } else { "CSeqPt" };
                let one = |(frame, v): &(i32, [f64; 2])| match pair.is_some() {
                    true => {
                        let [x, y] = v.map(|v| java_f32(v as f32));
                        let xy = format!(r#"<f xs.n="x">{x}</f><f xs.n="y">{y}</f>"#);
                        format!(
                            r#"<CPtTNS><GVector2 xs.n="super">{xy}</GVector2><b xs.n="isCorner">false</b><GVector2 xs.n="value">{xy}</GVector2><i xs.n="pos">{frame}</i></CPtTNS>"#
                        )
                    }
                    false => format!(
                        r#"<CSeqPt><b xs.n="isCorner">false</b><i xs.n="pos">{frame}</i><d xs.n="doubleValue">{}</d></CSeqPt>"#,
                        java_f64(v[0])
                    ),
                };
                let list: String = points.iter().map(one).collect();
                let text = format!(
                    r#"<array count="{}" type="{kind}">{list}</array>"#,
                    points.len()
                );
                let list = self.e.build(&text, &[])?;
                match pair {
                    Some(data) => self.e.o.set_field(data, "points", list),
                    None => {
                        let data = self.e.need(attribute, "valueData")?;
                        self.e.o.set_field(data, "points", list);
                        let values = points.iter().map(|(_, v)| v[0]);
                        let extent =
                            values.fold([f64::MAX, f64::MIN], |[a, b], v| [a.min(v), b.max(v)]);
                        let extent = if points.is_empty() {
                            [0.0, 0.0]
                        } else {
                            extent
                        };
                        let frames = [points.first(), points.last()].map(|p| p.map_or(0, |p| p.0));
                        self.put_summary(data, extent, frames)?;
                    }
                }
                Ok(())
            }
        }
    }

    /// Fields that follow from the keys. Caches are left empty.
    fn put_summary(&mut self, data: Node, extent: [f64; 2], frames: [i32; 2]) -> Result<(), Error> {
        self.set_f64(data, "curMin", extent[0]);
        self.set_f64(data, "curMax", extent[1]);
        self.e.set_i32(data, "keyMin", frames[0]);
        self.e.set_i32(data, "keyMax", frames[1]);
        let none = self.e.o.null();
        self.e.o.set_field(data, "keyPts2", none);
        self.set_f64(data, "lastValue", f64::NAN);
        self.e.set_i32(data, "lastPos", -1);
        Ok(())
    }

    fn put_curve(&mut self, attribute: Node, s: &Sequence) -> Result<(), Error> {
        let data = self.e.need(attribute, "valueData")?;
        let handle = |name: &str, h: Handle| {
            format!(
                r#"<CBezierCtrlPt xs.n="{name}"><f xs.n="posF">{}</f><i xs.n="pos">0</i><d xs.n="doubleValue">{}</d><b xs.n="isPosOptimized">false</b></CBezierCtrlPt>"#,
                java_f32(h.frame),
                java_f64(h.value)
            )
        };
        let one = |k: &Key| {
            format!(
                r#"<CBezierPt><CSeqPt xs.n="anchor"><b xs.n="isCorner">false</b><i xs.n="pos">{}</i><d xs.n="doubleValue">{}</d></CSeqPt>{}{}</CBezierPt>"#,
                k.frame,
                java_f64(k.value),
                handle("next", k.after),
                handle("prev", k.before)
            )
        };
        let n = s.keys.len();
        let list: String = s.keys.iter().map(one).collect();
        let points = self.e.build(
            &format!(r#"<array count="{n}" type="CBezierPt">{list}</array>"#),
            &[],
        )?;
        self.e.o.set_field(data, "points", points);
        let kinds = s
            .keys
            .iter()
            .map(|k| format!(r#"<CCurveType v="{}" />"#, curve_name(k.curve)));
        let kinds: String = kinds.collect();
        let kinds = self.e.build(
            &format!(r#"<carray_list count="{n}">{kinds}</carray_list>"#),
            &[],
        )?;
        self.e.o.set_field(data, "curveTypes", kinds);

        let values = s.keys.iter().map(|k| k.value);
        let mut extent = values.fold([f64::MAX, f64::MIN], |[a, b], v| [a.min(v), b.max(v)]);
        if n == 0 {
            let names = match self.e.flag(attribute, "isRepeat") {
                true => ["repeatMin", "repeatMax"],
                false => ["rangeMin", "rangeMax"],
            };
            for (i, name) in names.into_iter().enumerate() {
                let v: f64 = self.e.number(attribute, name)?;
                let none = [-100.0, 100.0][i];
                extent[i] = if v.abs() > 1e300 { none } else { v };
            }
        }
        let frames = [s.keys.first(), s.keys.last()].map(|k| k.map_or(0, |k| k.frame));
        self.put_summary(data, extent, frames)
    }

    // --- Looping scenes --------------------------------------------------------

    pub(super) fn loop_keys(&self, scene: Node) -> bool {
        self.e.o[scene].attr("loopMotionEditAssist") == Some("true")
    }

    /// Put copies of the keys before and behind the scene.
    fn repeated(&self, scene: Node, attribute: Node, data: Data, last: i32) -> Result<Data, Error> {
        let whole = self.last_frame(scene)? + 1;
        Ok(match data {
            Data::Curve(mut s) => {
                s.keys.retain(|k| (0..=last).contains(&k.frame));
                let shifted = |by: i32| {
                    let shift = move |k: &Key| {
                        let mut k = *k;
                        k.frame += by;
                        k.before.frame += by as f32;
                        k.after.frame += by as f32;
                        k
                    };
                    s.keys.iter().map(shift).collect::<Vec<_>>()
                };
                let keys = [-whole, 0, whole].map(shifted).concat();
                let mut s = Sequence { keys };
                s.update(&self.rules(scene, attribute)?, &[]);
                Data::Curve(s)
            }
            Data::Plain(mut p) => {
                p.retain(|(f, _)| (0..=last).contains(f));
                let shifted = |by| p.iter().map(move |(f, v)| (f + by, *v)).collect::<Vec<_>>();
                Data::Plain([-whole, 0, whole].map(shifted).concat())
            }
            Data::Fixed => Data::Fixed,
        })
    }

    /// Make the copies of all curves of a scene anew.
    pub(super) fn repeat_keys(&mut self, scene: Node, last: i32) -> Result<(), Error> {
        for t in self.tracks(scene) {
            if self.is_sound(t) {
                continue;
            }
            for a in self.attributes(t) {
                let data = self.repeated(scene, a, self.data(a)?, last)?;
                self.put_data(a, &data)?;
            }
        }
        Ok(())
    }

    /// Handles of all curves of a scene, after a setting has changed.
    pub(super) fn update_scene(&mut self, scene: Node) -> Result<(), Error> {
        for t in self.tracks(scene) {
            for a in self.attributes(t) {
                if let Data::Curve(mut s) = self.data(a)?
                    && !s.keys.is_empty()
                {
                    s.update(&self.rules(scene, a)?, &[]);
                    self.put_curve(a, &s)?;
                }
            }
        }
        if self.loop_keys(scene) {
            self.repeat_keys(scene, self.last_frame(scene)?)?;
        }
        Ok(())
    }

    /// Write changed keys. In a looping scene the copies follow.
    pub(super) fn finish(&mut self, scene: Node, attribute: Node, data: Data) -> Result<(), Error> {
        let data = match self.loop_keys(scene) {
            true => self.repeated(scene, attribute, data, self.last_frame(scene)?)?,
            false => data,
        };
        self.put_data(attribute, &data)
    }

    // --- Commands ----------------------------------------------------------------

    /// Set keys of a curve; with `replace` they are its only ones.
    pub fn set_keys(
        &mut self,
        scene: Node,
        track: Node,
        name: &str,
        keys: &[KeyFrame],
        replace: bool,
    ) -> Result<usize, Error> {
        let a = self.attribute(track, name)?;
        let rules = self.rules(scene, a)?;
        let pair = self.e.get(a, "valueDataXY").is_some();
        let last = self.last_frame(scene)?;
        for k in keys {
            if k.value.len() != if pair { 2 } else { 1 } {
                let want = if pair { "two numbers" } else { "one number" };
                return fail(format!("keys of {name} have {want}"));
            }
            if self.loop_keys(scene) && !(0..=last).contains(&k.frame) {
                return fail(format!(
                    "the keys of a looping scene lie between 0 and {last}"
                ));
            }
            let bent = k.before.is_some() || k.after.is_some();
            if pair && (bent || matches!(k.curve, Some(Curve::Linear | Curve::Bezier))) {
                return fail(format!(
                    "{name} has no kinds of curves in the file: it runs smoothly through its keys. \
                     Only step and inverse_step can be made, with one more key"
                ));
            }
            let [low, high] = rules.range;
            let v = k.value[0];
            if !pair && !(low..=high).contains(&v) {
                return fail(format!(
                    "{v} is outside of the range of {name}, {low} to {high}"
                ));
            }
        }
        let mut data = self.data(a)?;
        let count = match &mut data {
            Data::Curve(s) => {
                if replace {
                    s.keys.clear();
                }
                for k in keys {
                    s.set(k.frame, k.value[0], k.curve, &rules);
                }
                let handle = |h: Option<[f64; 2]>| {
                    h.map(|[frame, value]| Handle {
                        frame: frame as f32,
                        value,
                    })
                };
                let mut bent = Vec::new();
                for k in keys {
                    if k.before.is_some() || k.after.is_some() {
                        bent.push(k.frame);
                        s.bend(k.frame, handle(k.before), handle(k.after));
                    }
                }
                if !bent.is_empty() {
                    s.update(&rules, &bent);
                }
                s.keys.len()
            }
            Data::Plain(p) => {
                if replace {
                    p.clear();
                }
                for k in keys {
                    let v = [k.value[0], k.value.get(1).copied().unwrap_or(0.0)];
                    let v = if pair { v } else { v.map(f64::round) };
                    p.retain(|(f, _)| *f != k.frame);
                    p.push((k.frame, v));
                }
                p.sort_by_key(|(f, _)| *f);
                if pair {
                    jumps(p, keys);
                }
                p.len()
            }
            Data::Fixed => {
                let [one] = keys else {
                    return fail(format!("{name} has one value and no keys"));
                };
                let data = self.e.need(a, "valueData")?;
                for field in ["baseValue", "curMin", "curMax"] {
                    self.set_f64(data, field, rounded(one.value[0], 3));
                }
                return Ok(0);
            }
        };
        self.finish(scene, a, data)?;
        Ok(count)
    }

    /// Set the value of a curve without keys.
    pub fn set_base(
        &mut self,
        scene: Node,
        track: Node,
        name: &str,
        value: &[f64],
    ) -> Result<(), Error> {
        let a = self.attribute(track, name)?;
        let keyed = match self.data(a)? {
            Data::Curve(s) => !s.keys.is_empty(),
            Data::Plain(p) => !p.is_empty(),
            Data::Fixed => false,
        };
        if keyed {
            return fail(format!(
                "{name} has keys, which count more; change or delete them"
            ));
        }
        if let Some(data) = self.e.get(a, "valueDataXY") {
            let [x, y] = value else {
                return fail(format!("{name} needs two numbers"));
            };
            let (x, y) = (java_f32(*x as f32), java_f32(*y as f32));
            let text = format!(r#"<GVector2><f xs.n="x">{x}</f><f xs.n="y">{y}</f></GVector2>"#);
            let point = self.e.build(&text, &[])?;
            self.e.o.set_field(data, "basePt", point);
            return Ok(());
        }
        let [v] = value else {
            return fail(format!("{name} needs one number"));
        };
        let [low, high] = self.rules(scene, a)?.range;
        if !(low..=high).contains(v) {
            return fail(format!(
                "{v} is outside of the range of {name}, {low} to {high}"
            ));
        }
        let data = self.e.need(a, "valueData")?;
        self.set_f64(data, "baseValue", *v);
        if &*self.e.o[data].tag == "CFixedSequence" {
            self.set_f64(data, "curMin", *v);
            self.set_f64(data, "curMax", *v);
        }
        Ok(())
    }

    /// Change the keys of some curves in a range of frames.
    pub fn change_keys(
        &mut self,
        scene: Node,
        track: Node,
        names: Option<&[String]>,
        frames: Option<[i32; 2]>,
        change: &Change,
    ) -> Result<usize, Error> {
        let [from, to] = frames.unwrap_or(EVERYTHING);
        if from > to {
            return fail("the range of frames ends before it begins");
        }
        let looped = self.loop_keys(scene);
        let last = self.last_frame(scene)?;
        let mut count = 0;
        for a in self.chosen(track, names)? {
            let rules = self.rules(scene, a)?;
            let mut data = self.data(a)?;
            let frames = match (frames, looped) {
                (Some(f), _) => f,
                (None, true) => [0, last],
                (None, false) => EVERYTHING,
            };
            let inside = |f: i32| (frames[0]..=frames[1]).contains(&f);
            let changed = match &mut data {
                Data::Fixed => continue,
                Data::Curve(s) => {
                    let old = s.keys.iter().filter(|k| inside(k.frame)).count();
                    if old == 0 && !matches!(change, Change::Bake(_)) || s.keys.is_empty() {
                        continue;
                    }
                    change_curve(s, frames, change, &rules, last)?;
                    old
                }
                Data::Plain(p) => {
                    let old = p.iter().filter(|(f, _)| inside(*f)).count();
                    if old == 0 {
                        continue;
                    }
                    change_plain(p, frames, change)?;
                    old
                }
            };
            count += changed;
            self.finish(scene, a, data)?;
        }
        Ok(count)
    }

    /// Copy keys to another track, scene or curve. Gives back the number of
    /// curves and the names of those that the other track does not have.
    pub fn copy_keys(
        &mut self,
        from: [Node; 2],
        to: [Node; 2],
        p: &Paste,
    ) -> Result<(usize, Vec<String>), Error> {
        let last = self.last_frame(from[0])?;
        let range = p.frames.unwrap_or([0, last]);
        let mut copied = Vec::new();
        let mut missing = Vec::new();
        for a in self.chosen(from[1], p.curves.as_deref())? {
            let name = self.curve_name(a).to_owned();
            let data = self.data(a)?;
            let inside = |f: i32| (range[0]..=range[1]).contains(&f);
            let empty = match &data {
                Data::Curve(s) => !s.keys.iter().any(|k| inside(k.frame)),
                Data::Plain(p) => !p.iter().any(|(f, _)| inside(*f)),
                Data::Fixed => true,
            };
            if empty {
                continue;
            }
            let renamed = p.rename.iter().find(|(old, _)| *old == name);
            let target = renamed.map_or(&name, |(_, new)| new);
            match self.attribute(to[1], target) {
                Ok(t) => copied.push((a, t, data)),
                Err(_) => missing.push(name),
            }
        }
        // Read everything first: both places can be the same.
        let by = p.at - range[0];
        let end = range[1] + by;
        let count = copied.len();
        for (a, target, data) in copied {
            let rules = self.rules(to[0], target)?;
            let new = match (data, self.data(target)?) {
                (Data::Curve(old), Data::Curve(mut s)) => {
                    let (mut scale, mut shift) = (1.0, 0.0);
                    let own = self.rules(from[0], a)?.range;
                    let wide = |r: [f64; 2]| r[1] - r[0];
                    let limited = |r: [f64; 2]| r.iter().all(|v| v.abs() < 1e300);
                    if p.fit && limited(own) && limited(rules.range) && wide(own) > 0.0 {
                        scale = wide(rules.range) / wide(own);
                        shift = rules.range[0] - own[0] * scale;
                    }
                    let mut keys = old.taken(|k| (range[0]..=range[1]).contains(&k.frame));
                    for k in &mut keys {
                        k.move_by(f64::from(by), scale, shift);
                    }
                    s.exchange(|k| (p.at..=end).contains(&k.frame), &keys, &rules);
                    Data::Curve(s)
                }
                (Data::Plain(old), Data::Plain(mut s)) => {
                    s.retain(|(f, _)| !(p.at..=end).contains(f));
                    let old = old
                        .into_iter()
                        .filter(|(f, _)| (range[0]..=range[1]).contains(f));
                    s.extend(old.map(|(f, v)| (f + by, v)));
                    s.sort_by_key(|(f, _)| *f);
                    Data::Plain(s)
                }
                _ => {
                    return fail(format!(
                        "{} has another kind of keys",
                        self.curve_name(target)
                    ));
                }
            };
            self.finish(to[0], target, new)?;
        }
        Ok((count, missing))
    }

    /// Hide or freeze curves in the editor, and give them own fades.
    pub fn mark_curves(
        &mut self,
        track: Node,
        names: Option<&[String]>,
        hidden: Option<bool>,
        frozen: Option<bool>,
        fades: [Option<f64>; 2],
    ) -> Result<usize, Error> {
        let all = self.chosen(track, names)?;
        for a in &all {
            if let Some(v) = hidden {
                self.e.set_flag(*a, "isShyMode", v);
            }
            if let Some(v) = frozen {
                self.e.set_flag(*a, "isFreezeMode", v);
            }
            for (field, fade) in ["KEY_ATTR_FADE_IN", "KEY_ATTR_FADE_OUT"].iter().zip(fades) {
                let Some(s) = fade else { continue };
                if &*self.e.o[*a].tag != "CMvAttrF" {
                    continue;
                }
                let options = self.e.need(*a, "optionParam")?;
                let v = self
                    .e
                    .o
                    .value("i", super::create::milliseconds(s).to_string());
                self.e.o.set_field(options, field, v);
                self.e.o[options].set_attr("keyType", "string");
            }
        }
        Ok(all.len())
    }
}

fn change_curve(
    s: &mut Sequence,
    frames: [i32; 2],
    change: &Change,
    r: &Rules,
    last: i32,
) -> Result<(), Error> {
    let inside = |k: &Key| (frames[0]..=frames[1]).contains(&k.frame);
    // Everything means from the first to the last key.
    let ends = [s.keys.first(), s.keys.last()].map(|k| k.map_or(0, |k| k.frame));
    let real = [
        if frames[0] == i32::MIN {
            ends[0]
        } else {
            frames[0]
        },
        if frames[1] == i32::MAX {
            ends[1]
        } else {
            frames[1]
        },
    ];
    match change {
        Change::Delete => s.remove(inside, r),
        Change::Move { by, raise } => {
            let mut keys = s.taken(inside);
            for k in &mut keys {
                k.move_by(f64::from(*by), 1.0, *raise);
            }
            s.exchange(inside, &keys, r);
        }
        Change::Stretch {
            to,
            reverse,
            scale,
            shift,
        } => {
            if to[0] > to[1] {
                return fail("the new range ends before it begins");
            }
            let from = [[f64::from(real[0]), 0.0], [f64::from(real[1]), 1.0]];
            let mut target = to.map(f64::from);
            if *reverse {
                target.reverse();
            }
            let to = [[target[0], *shift], [target[1], *shift + *scale]];
            s.stretch(real, from, to, r);
        }
        Change::Curve(c) => s.change_curve(inside, *c, r),
        Change::Bake(c) => {
            let real = match frames == EVERYTHING {
                true => [0, last],
                false => real,
            };
            s.bake(real, *c, r);
        }
        Change::Simplify(share) => {
            let wide = r.range[1] - r.range[0];
            let wide = if wide.is_finite() && wide < 1e300 {
                wide
            } else {
                100.0
            };
            s.simplify(real, wide * share, r);
        }
    }
    Ok(())
}

fn change_plain(
    p: &mut Vec<(i32, [f64; 2])>,
    frames: [i32; 2],
    change: &Change,
) -> Result<(), Error> {
    let inside = |f: i32| (frames[0]..=frames[1]).contains(&f);
    let mut keys: Vec<_> = p.iter().filter(|(f, _)| inside(*f)).copied().collect();
    match change {
        Change::Delete => keys.clear(),
        Change::Move { by, .. } => keys.iter_mut().for_each(|(f, _)| *f += by),
        Change::Stretch { to, reverse, .. } => {
            let ends = [keys.first(), keys.last()].map(|k| k.map_or(0, |k| k.0));
            let from = [frames[0].max(ends[0]), frames[1].min(ends[1])];
            let from = if frames == EVERYTHING {
                ends
            } else {
                [from[0].min(frames[0].max(ends[0])), from[1]]
            };
            let way = f64::from((from[1] - from[0]).max(1));
            for (f, _) in &mut keys {
                let mut share = f64::from(*f - from[0]) / way;
                if *reverse {
                    share = 1.0 - share;
                }
                *f = (f64::from(to[0]) + share * f64::from(to[1] - to[0])).round() as i32;
            }
        }
        // These have no other kinds of ways between keys.
        Change::Curve(_) | Change::Bake(_) | Change::Simplify(_) => return Ok(()),
    }
    p.retain(|(f, _)| !inside(*f) && !keys.iter().any(|(k, _)| k == f));
    p.extend(keys);
    p.sort_by_key(|(f, _)| *f);
    p.dedup_by_key(|(f, _)| *f);
    Ok(())
}
