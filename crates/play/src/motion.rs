//! motion3.json: curves over time, and playing them with fades.

use std::rc::Rc;

use crate::json::{list, need, need_text, number, parse, text};
use crate::math::{Vec2, cubic_root, ease};
use crate::{Error, State, old};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    /// Something of the whole model: `Opacity`, `EyeBlink` or `LipSync`.
    Model,
    Parameter,
    PartOpacity,
}

/// The way to the next point; points are time and value.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Segment {
    Linear(Vec2),
    Bezier([Vec2; 3]),
    /// Holds the value of the point before.
    Stepped(Vec2),
    /// Has the value of the next point at once.
    InverseStepped(Vec2),
}

impl Segment {
    pub fn end(&self) -> Vec2 {
        match *self {
            Segment::Linear(p) | Segment::Stepped(p) | Segment::InverseStepped(p) => p,
            Segment::Bezier([_, _, p]) => p,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Curve {
    pub target: Target,
    pub id: String,
    /// Own fade times; without them the times of the motion count.
    pub fade_in: Option<f32>,
    pub fade_out: Option<f32>,
    pub start: Vec2,
    pub segments: Vec<Segment>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Motion {
    pub duration: f32,
    pub fps: f32,
    /// What the file says; playing in a loop is the player's choice.
    pub looped: bool,
    pub fade_in: f32,
    pub fade_out: f32,
    /// Control points lie at thirds of the time, so time is the curve's
    /// parameter.
    pub restricted: bool,
    pub curves: Vec<Curve>,
    /// Time and text.
    pub events: Vec<(f32, String)>,
}

fn linear(a: Vec2, b: Vec2, time: f32) -> f32 {
    let t = ((time - a[0]) / (b[0] - a[0])).max(0.0);
    a[1] + (b[1] - a[1]) * t
}

fn bezier(p: [Vec2; 4], time: f32, restricted: bool) -> f32 {
    let t = if restricted {
        ((time - p[0][0]) / (p[3][0] - p[0][0])).max(0.0)
    } else {
        let [a, b, c, d] = p.map(|p| p[0]);
        cubic_root(
            d - 3.0 * c + 3.0 * b - a,
            3.0 * c - 6.0 * b + 3.0 * a,
            3.0 * b - 3.0 * a,
            a - time,
        )
    };
    let mix = |a: f32, b: f32| a + (b - a) * t;
    let [a, b, c, d] = p.map(|p| p[1]);
    let (ab, bc, cd) = (mix(a, b), mix(b, c), mix(c, d));
    mix(mix(ab, bc), mix(bc, cd))
}

impl Curve {
    /// Value at a time. With `closing`, the curve goes on from its last point
    /// to its first one, which it reaches at that time.
    pub fn value(&self, time: f32, restricted: bool, closing: Option<f32>) -> f32 {
        let mut from = self.start;
        for s in &self.segments {
            if s.end()[0] > time {
                return match *s {
                    Segment::Linear(to) => linear(from, to, time),
                    Segment::Bezier([a, b, c]) => bezier([from, a, b, c], time, restricted),
                    Segment::Stepped(_) => from[1],
                    Segment::InverseStepped(to) => to[1],
                };
            }
            from = s.end();
        }
        match (closing, self.segments.last()) {
            (Some(end), Some(last)) if time < end => match last {
                Segment::Stepped(_) => from[1],
                Segment::InverseStepped(_) => self.start[1],
                _ => linear(from, [end, self.start[1]], time),
            },
            _ => from[1],
        }
    }
}

fn read_curve(v: &serde_json::Value) -> Result<Curve, Error> {
    let id = need_text(v, "Id", "motion curve")?;
    let bad = |what: &str| Error(format!("motion curve {id}: {what}"));
    let target = match v["Target"].as_str() {
        Some("Model") => Target::Model,
        Some("Parameter") => Target::Parameter,
        Some("PartOpacity") => Target::PartOpacity,
        _ => return Err(bad("unknown target")),
    };
    let numbers = list(&v["Segments"]).iter().map(number);
    let numbers: Vec<f32> = numbers
        .collect::<Option<_>>()
        .ok_or_else(|| bad("a segment value is not a number"))?;
    let (&[t, y], mut rest) = numbers
        .split_first_chunk()
        .ok_or_else(|| bad("no points"))?;
    let mut segments = Vec::new();
    while let Some((&kind, tail)) = rest.split_first() {
        let points = if kind == 1.0 { 3 } else { 1 };
        if tail.len() < 2 * points {
            return Err(bad("the last segment is cut off"));
        }
        let (p, tail) = tail.split_at(2 * points);
        segments.push(match kind as i32 {
            0 => Segment::Linear([p[0], p[1]]),
            1 => Segment::Bezier([[p[0], p[1]], [p[2], p[3]], [p[4], p[5]]]),
            2 => Segment::Stepped([p[0], p[1]]),
            3 => Segment::InverseStepped([p[0], p[1]]),
            _ => return Err(bad("unknown kind of segment")),
        });
        rest = tail;
    }
    // A negative time means the same as none.
    let fade = |key: &str| number(&v[key]).filter(|&t| t >= 0.0);
    Ok(Curve {
        target,
        fade_in: fade("FadeInTime"),
        fade_out: fade("FadeOutTime"),
        start: [t, y],
        segments,
        id,
    })
}

impl Motion {
    /// Read a `motion3.json`, or a `.mtn` of Cubism 2.
    pub fn read(data: &[u8]) -> Result<Motion, Error> {
        let v = if old::is_old(data) {
            old::motion3(data, 0.0)?
        } else {
            parse(data, "motion")?
        };
        let meta = &v["Meta"];
        let fade = |key: &str| number(&meta[key]).filter(|&t| t >= 0.0).unwrap_or(1.0);
        let fps = need(meta, "Fps", "motion")?;
        if fps <= 0.0 {
            return Err(Error("motion: Fps is not positive".into()));
        }
        let curves = list(&v["Curves"]).iter().map(read_curve);
        let events = list(&v["UserData"]).iter();
        Ok(Motion {
            duration: need(meta, "Duration", "motion")?,
            fps,
            looped: meta["Loop"].as_bool().unwrap_or(false),
            fade_in: fade("FadeInTime"),
            fade_out: fade("FadeOutTime"),
            restricted: meta["AreBeziersRestricted"].as_bool().unwrap_or(false),
            curves: curves.collect::<Result<_, _>>()?,
            events: events
                .filter_map(|e| Some((number(&e["Time"])?, text(&e["Value"])?)))
                .collect(),
        })
    }
}

/// When something that fades in and out began and ends.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Span {
    pub start: f32,
    pub fade_in_start: f32,
    pub end: Option<f32>,
}

impl Span {
    /// End no later than `fade_out` seconds from now.
    pub fn stop(&mut self, now: f32, fade_out: f32) {
        let end = now + fade_out;
        if self.end.is_none_or(|e| end < e) {
            self.end = Some(end);
        }
    }

    pub fn fading_in(&self, now: f32, time: f32) -> f32 {
        if time <= 0.0 {
            1.0
        } else {
            ease((now - self.fade_in_start) / time)
        }
    }

    pub fn fading_out(&self, now: f32, time: f32) -> f32 {
        match self.end {
            Some(end) if time > 0.0 && end >= 0.0 => ease((end - now) / time),
            _ => 1.0,
        }
    }
}

#[derive(Debug, Clone)]
struct Playing {
    motion: Rc<Motion>,
    looped: bool,
    span: Option<Span>,
    /// Set when another motion takes over.
    leaving: bool,
    last_check: f32,
    done: bool,
}

/// Parameters driven by the `EyeBlink` and `LipSync` curves of motions.
#[derive(Debug, Clone, Default)]
pub struct Effects {
    pub eye_blink: Vec<usize>,
    pub lip_sync: Vec<usize>,
}

/// Plays motions; a new one takes over from the others with a fade.
#[derive(Debug, Clone, Default)]
pub struct Motions {
    time: f32,
    playing: Vec<Playing>,
}

impl Motions {
    pub fn start(&mut self, motion: Rc<Motion>, looped: bool) {
        self.playing.iter_mut().for_each(|p| p.leaving = true);
        self.playing.push(Playing {
            motion,
            looped,
            span: None,
            leaving: false,
            last_check: 0.0,
            done: false,
        });
    }

    pub fn is_idle(&self) -> bool {
        self.playing.is_empty()
    }

    /// Go on by `dt` seconds. Texts of passed events are added to `events`.
    pub fn advance(
        &mut self,
        state: &mut State,
        effects: &Effects,
        dt: f32,
        events: &mut Vec<String>,
    ) {
        self.time += dt;
        for p in &mut self.playing {
            p.advance(state, effects, self.time, events);
        }
        self.playing.retain(|p| !p.done);
    }
}

impl Playing {
    fn advance(
        &mut self,
        state: &mut State,
        effects: &Effects,
        now: f32,
        events: &mut Vec<String>,
    ) {
        let m = Rc::clone(&self.motion);
        let mut span = self.span.unwrap_or_else(|| Span {
            start: now,
            fade_in_start: now,
            end: (!self.looped && m.duration > 0.0).then_some(now + m.duration),
        });
        let elapsed = (now - span.start).max(0.0);
        let mut time = elapsed;
        let mut duration = m.duration;
        if self.looped {
            // One more frame leads back to the beginning.
            duration += 1.0 / m.fps;
            if duration > 0.0 && time > duration {
                // Steps as in the reference, for equal rounding; whole rounds
                // first so that a long pause does not take long.
                time -= ((time / duration).floor() - 8.0).max(0.0) * duration;
                while time > duration {
                    time -= duration;
                }
            }
        }
        apply(
            &m,
            self.looped.then_some(duration),
            state,
            effects,
            &span,
            now,
            time,
        );

        if elapsed >= duration {
            if self.looped {
                span.start = now - time;
                span.fade_in_start = now - time;
            } else {
                self.done = true;
            }
        }
        self.done |= span.end.is_some_and(|e| e > 0.0 && e < now);

        let (from, to) = (self.last_check - span.start, now - span.start);
        let passed = m.events.iter().filter(|(t, _)| *t > from && *t <= to);
        events.extend(passed.map(|(_, text)| text.clone()));
        self.last_check = now;
        if self.leaving {
            span.stop(now, m.fade_out);
        }
        self.span = Some(span);
    }
}

fn apply(
    m: &Motion,
    closing: Option<f32>,
    state: &mut State,
    effects: &Effects,
    span: &Span,
    now: f32,
    time: f32,
) {
    let value = |c: &Curve| c.value(time, m.restricted, closing);
    let of = |target| m.curves.iter().filter(move |c| c.target == target);
    let (mut blink, mut lips) = (None, None);
    for c in of(Target::Model) {
        match c.id.as_str() {
            "EyeBlink" => blink = Some(value(c)),
            "LipSync" => lips = Some(value(c)),
            "Opacity" => state.opacity = value(c),
            _ => {}
        }
    }
    let fade_in = span.fading_in(now, m.fade_in);
    let fade_out = span.fading_out(now, m.fade_out);
    let weight = fade_in * fade_out;

    let mut done = Vec::new();
    for c in of(Target::Parameter) {
        let i = state.parameter(&c.id);
        let mut v = value(c);
        if let Some(b) = blink.filter(|_| effects.eye_blink.contains(&i)) {
            v *= b;
            done.push(i);
        }
        if let Some(l) = lips.filter(|_| effects.lip_sync.contains(&i)) {
            v += l;
            done.push(i);
        }
        let weight = if c.fade_in.is_some() || c.fade_out.is_some() {
            c.fade_in.map_or(fade_in, |t| span.fading_in(now, t))
                * c.fade_out.map_or(fade_out, |t| span.fading_out(now, t))
        } else {
            weight
        };
        let old = state.parameters[i];
        let v = state.wrap(i, v);
        state.set(i, old + (v - old) * weight, 1.0);
    }
    // Parameters without a curve of their own follow the model's curve alone.
    for (v, targets) in [(blink, &effects.eye_blink), (lips, &effects.lip_sync)] {
        let Some(v) = v else { continue };
        for &i in targets.iter().filter(|i| !done.contains(i)) {
            let old = state.parameters[i];
            state.set(i, old + (v - old) * weight, 1.0);
        }
    }
    // Part curves set parameters named like the parts; pose groups read them.
    for c in of(Target::PartOpacity) {
        let i = state.parameter(&c.id);
        state.set(i, value(c), 1.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn segments_and_the_way_back() {
        let v = serde_json::json!({
            "Target": "Parameter", "Id": "P",
            "Segments": [0, 0, 0, 1, 10, 2, 2, 20, 3, 3, 30, 1, 3.3, 30, 3.6, 0, 4, 0],
        });
        let c = read_curve(&v).unwrap();
        assert_eq!(c.segments.len(), 4);
        let at = |t| c.value(t, true, Some(5.0));
        assert_eq!(at(0.5), 5.0);
        assert_eq!(at(1.5), 10.0);
        assert_eq!(at(2.5), 30.0);
        assert!((at(3.5) - 15.0).abs() < 1e-4);
        assert_eq!(at(4.5), 0.0);
        assert_eq!(c.value(9.0, true, None), 0.0);
    }

    #[test]
    fn broken_files_are_errors() {
        for data in ["", "{}", r#"{"Meta":{"Duration":1,"Fps":0}}"#] {
            assert!(Motion::read(data.as_bytes()).is_err());
        }
        let cut = serde_json::json!({
            "Target": "Parameter", "Id": "P", "Segments": [0, 0, 1, 1, 10],
        });
        assert!(read_curve(&cut).is_err());
    }
}
