//! Models that look at something in the scene. Not in the reference, where
//! people set these keys by hand.

use std::collections::BTreeMap;

use l2d_moc3::Sec;
use l2d_project::animation::{Curve, Key};
use l2d_project::controllers::{go, on_canvas, to_scene};
use l2d_xml::Node;

use super::Animator;
use crate::{Error, fail};

/// What a model looks at, and how.
#[derive(Debug, Clone, PartialEq)]
pub struct Look {
    /// A track, seen where its anchor is.
    pub follows: Option<Node>,
    /// Or pixels of the scene by frame, each until the next one.
    pub goals: BTreeMap<i32, [f64; 2]>,
    /// First and last; without them as long as there is something to see.
    pub frames: Option<[i32; 2]>,
    /// Pixels of the scene at which the look comes near its limits.
    pub reach: Option<f64>,
    /// Share of the range of the parameters.
    pub strength: f64,
    /// Seconds until the head has come after.
    pub calm: f64,
}

/// Something that comes after a value softly.
struct Follower {
    share: f64,
    states: Option<[[f64; 2]; 2]>,
}

impl Follower {
    fn new(seconds: f64, fps: f64) -> Self {
        // Two steps in a row, each with half of the time.
        let share = match seconds > 0.0 {
            true => 1.0 - (-2.0 / (fps * seconds)).exp(),
            false => 1.0,
        };
        Follower {
            share,
            states: None,
        }
    }

    fn next(&mut self, to: [f64; 2]) -> [f64; 2] {
        let [first, second] = self.states.get_or_insert([to, to]);
        for k in 0..2 {
            first[k] += (to[k] - first[k]) * self.share;
            second[k] += (first[k] - second[k]) * self.share;
        }
        *second
    }
}

impl Animator {
    /// Keys for eyes, head and body, so that a model looks at something. Gives
    /// back the parameters.
    pub fn look_at(&mut self, scene: Node, track: Node, l: &Look) -> Result<Vec<String>, Error> {
        if l.follows.is_some() != l.goals.is_empty() {
            return fail("say what to look at: either follows_track or goals");
        }
        if !(0.0..=1.0).contains(&l.strength) || !(0.0..=10.0).contains(&l.calm) {
            return fail("strength lies between 0 and 1, calm between 0 and 10");
        }
        let last = self.last_frame(scene)?;
        let start = l.goals.keys().next().copied().unwrap_or(0);
        let [first, end] = l.frames.unwrap_or([start, last]);
        if first < start || end > last || first > end {
            return fail(format!("the frames have to lie between {start} and {last}"));
        }
        let view = self.whole(scene)?;
        let typed = self.whole_track(&view, track)?;
        let seen = l
            .follows
            .map(|t| self.whole_track(&view, t))
            .transpose()?
            .map(|t| match (&t.placement, t.guid == typed.guid) {
                (_, true) => fail("a model cannot look at itself"),
                (None, _) => fail(format!("{} has no place in the scene", t.name)),
                (Some(p), _) => Ok((t, p)),
            })
            .transpose()?;
        let opened = self.open_model(track)?;
        let model = &opened.model;
        let ids = model.moc().ids(Sec::ParameterId);
        let place = |id: &str| ids.iter().position(|i| i == id);

        // The eyes are what the parameters of the eyes move.
        let moving = ["ParamEyeBallX", "ParamAngleX"];
        let Some(moves) = moving.iter().find_map(|id| place(id)) else {
            return fail("the model has neither ParamEyeBallX nor ParamAngleX");
        };
        let meshes = 0..model.moc().ids(Sec::MeshId).len();
        let eyes: Vec<usize> = meshes
            .filter(|m| model.few(&[*m]).parameters.contains(&moves))
            .collect();
        if eyes.is_empty() {
            return fail(format!("{} moves nothing", ids[moves]));
        }
        let few = model.few(&eyes);
        let reach = l.reach.unwrap_or(f64::from(view.height) / 2.0);
        if reach.is_nan() || reach <= 0.0 {
            return fail("reach has to be a number of pixels");
        }

        let fps = self.fps(scene)?;
        let mut glance = Follower::new(0.1, fps);
        let mut head = Follower::new(l.calm, fps);
        let mut body = Follower::new(l.calm * 2.5, fps);
        let mut lists: BTreeMap<&str, Vec<Key>> = BTreeMap::new();
        for f in first..=end {
            let at = f64::from(f);
            let shape = model.positions(&opened.pose(typed, at), &few);
            let (mut low, mut high) = ([f32::MAX; 2], [f32::MIN; 2]);
            for mesh in &eyes {
                for p in on_canvas(model, &shape[*mesh]) {
                    for k in 0..2 {
                        low[k] = low[k].min(p[k]);
                        high[k] = high[k].max(p[k]);
                    }
                }
            }
            let middle = [0, 1].map(|k| f32::midpoint(low[k], high[k]));
            let from = go(&to_scene(&view, typed, at), middle).map(f64::from);
            let to = match &seen {
                Some((t, p)) => {
                    let anchor = p.anchor.value(p.frame(at)).map(|v| v as f32);
                    go(&to_scene(&view, t, at), anchor).map(f64::from)
                }
                None => match l.goals.range(..=f).next_back() {
                    Some((_, p)) => *p,
                    None => from,
                },
            };
            // Heads turn less far up and down than to the sides.
            let far = [(to[0] - from[0]) / reach, (to[1] - from[1]) / reach / 0.75];
            let long = far[0].hypot(far[1]);
            let soft = if long > 0.0 { long.tanh() / long } else { 1.0 };
            let way = far.map(|v| v * soft);
            let glance = glance.next(way);
            let head = head.next(way);
            let body = body.next(way);
            // While the head comes after, the eyes go back towards the middle.
            let eye = [0, 1].map(|k| (glance[k] * 1.1 - head[k] * 0.3).clamp(-1.0, 1.0));
            for (id, share) in [
                ("ParamEyeBallX", eye[0]),
                ("ParamEyeBallY", -eye[1]),
                ("ParamAngleX", head[0]),
                ("ParamAngleY", -head[1]),
                ("ParamAngleZ", head[0] * 0.3),
                ("ParamBodyAngleX", body[0] * 0.5),
            ] {
                lists
                    .entry(id)
                    .or_default()
                    .push(Key::flat(f, share * l.strength, Curve::Smooth));
            }
        }
        let mut done = Vec::new();
        for (id, mut keys) in lists {
            if place(id).is_none() {
                continue;
            }
            let node = self.attribute(track, id)?;
            let [low, high] = self.rules(scene, node)?.range;
            for k in &mut keys {
                // Ranges that lie on one side of zero are not for looking.
                k.value *= if k.value < 0.0 {
                    -low.min(0.0)
                } else {
                    high.max(0.0)
                };
            }
            self.put_values(scene, track, id, keys, false)?;
            done.push(id.to_owned());
        }
        Ok(done)
    }
}
