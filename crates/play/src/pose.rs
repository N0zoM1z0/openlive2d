//! pose3.json: groups of parts of which one shows at a time.

use crate::json::{list, need_text, number, parse};
use crate::{Error, State};

#[derive(Debug, Clone, PartialEq)]
pub struct PosePart {
    pub id: String,
    /// Parts that get the same opacity.
    pub links: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PoseGroups {
    pub fade_in: f32,
    pub groups: Vec<Vec<PosePart>>,
    started: bool,
}

/// Below this the background would shine through two half visible parts.
const BACKGROUND: f32 = 0.15;

impl PoseGroups {
    pub fn read(data: &[u8]) -> Result<PoseGroups, Error> {
        let v = parse(data, "pose")?;
        let part = |p: &serde_json::Value| {
            let links = list(&p["Link"]).iter();
            Ok(PosePart {
                id: need_text(p, "Id", "pose part")?,
                links: links
                    .filter_map(|l| l.as_str().map(str::to_owned))
                    .collect(),
            })
        };
        let groups = list(&v["Groups"]).iter();
        Ok(PoseGroups {
            fade_in: number(&v["FadeInTime"])
                .filter(|&t| t >= 0.0)
                .unwrap_or(0.5),
            groups: groups
                .map(|g| list(g).iter().map(part).collect())
                .collect::<Result<_, Error>>()?,
            started: false,
        })
    }

    /// Show the first part of every group.
    pub fn reset(&mut self, state: &mut State) {
        self.started = true;
        for (n, p) in self.groups.iter().flat_map(|g| g.iter().enumerate()) {
            let shown = if n == 0 { 1.0 } else { 0.0 };
            let (i, part) = (state.parameter(&p.id), state.part(&p.id));
            state.set(i, shown, 1.0);
            state.parts[part] = shown;
            for l in &p.links {
                let i = state.parameter(l);
                state.set(i, 1.0, 1.0);
            }
        }
        self.link(state);
    }

    /// Fade to the parts whose parameter of the same name is on.
    pub fn advance(&mut self, state: &mut State, dt: f32) {
        if !self.started {
            self.reset(state);
        }
        let mut begin = 0;
        for group in &self.groups {
            let places: Vec<_> = group
                .iter()
                .map(|p| (state.parameter(&p.id), state.part(&p.id)))
                .collect();
            let on = places
                .iter()
                .position(|&(i, _)| state.parameters[i] > 0.001);
            // With all of them off the reference turns on part 0 of the whole
            // file, so only the first group keeps showing something.
            let shown = on.or((begin == 0).then_some(0));
            begin += group.len();
            let opacity = match on {
                Some(n) if self.fade_in > 0.0 => {
                    (state.parts[places[n].1] + dt.max(0.0) / self.fade_in).min(1.0)
                }
                _ => 1.0,
            };
            for (n, &(_, part)) in places.iter().enumerate() {
                state.parts[part] = if shown == Some(n) {
                    opacity
                } else {
                    state.parts[part].min(others(opacity))
                };
            }
        }
        self.link(state);
    }

    fn link(&self, state: &mut State) {
        for p in self.groups.iter().flatten() {
            let opacity = {
                let part = state.part(&p.id);
                state.parts[part]
            };
            for l in &p.links {
                let part = state.part(l);
                state.parts[part] = opacity;
            }
        }
    }
}

/// Opacity of the leaving parts while the new one has opacity `new`.
fn others(new: f32) -> f32 {
    let old = if new < 0.5 {
        new * -0.5 / 0.5 + 1.0
    } else {
        (1.0 - new) * 0.5 / 0.5
    };
    if (1.0 - old) * (1.0 - new) > BACKGROUND {
        1.0 - BACKGROUND / (1.0 - new)
    } else {
        old
    }
}
