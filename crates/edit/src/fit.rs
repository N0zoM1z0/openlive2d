//! Scales of physics outputs from what the pendulums do while a model moves.
//! Rule: `docs/reverse-engineering/17-glue-paths-physics.md`, 4.3.

use std::collections::HashSet;
use std::f32::consts::TAU;
use std::rc::Rc;

use l2d_play::{Axis, Motion, Physics, PhysicsFile, Player, State};
use l2d_project::model::Motion as Kind;
use l2d_project::{Project, settings};

use crate::physics::Pendulum;
use crate::{Editor, Error, fail};

const STEP: f32 = 1.0 / 60.0;
/// Seconds of each part of the test movement.
const PART: f32 = 6.0;
const PARTS: usize = 4;

/// Which outputs get another scale.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Fit {
    #[default]
    Both,
    /// Only those that do not reach the end of their parameter.
    Increase,
    /// Only those that go beyond it.
    Decrease,
}

/// What became of one output.
#[derive(Debug, Clone, PartialEq)]
pub struct Fitted {
    pub pendulum: String,
    pub parameter: String,
    pub vertex: i32,
    /// How far it went with the old scale, in shares of the way to the end
    /// of the parameter.
    pub reached: f32,
    pub old: f32,
    pub new: f32,
}

/// How much of the way to its ends an input goes in the test movement. Like
/// this, the scales that somebody set by hand in a sample model let their
/// parameters go 0.5 to 1.6 of the way, those of another one up to 0.8.
const LIVELY: f32 = 0.4;

/// A movement for models without motions: every input swings around its middle,
/// in waves of several speeds, then in sudden turns.
fn wave(t: f32, [min, max]: [f32; 2]) -> f32 {
    let (part, t) = ((t / PART) as usize, t % PART);
    let k = match part {
        0..3 => {
            // They begin and end softly.
            let size = t.min(PART - t).min(1.0);
            size * (t * TAU * [0.35, 0.7, 1.4][part]).sin()
        }
        _ => {
            // From one end to the other in 0.3 seconds, every 1.5 seconds.
            const STOPS: [f32; 5] = [0.0, 1.0, -1.0, 1.0, 0.0];
            let n = ((t / 1.5) as usize).min(3);
            let way = (t % 1.5 / 0.3).min(1.0);
            let way = way * way * (3.0 - 2.0 * way);
            STOPS[n] + (STOPS[n + 1] - STOPS[n]) * way
        }
    };
    min + (max - min) * (k * LIVELY + 1.0) / 2.0
}

impl Editor {
    /// Set the scales of outputs so that they just reach the end of their
    /// parameters while motions play, or in a test movement of all inputs.
    pub fn fit_physics(
        &mut self,
        pendulums: Option<&[String]>,
        motions: &[Motion],
        which: Fit,
    ) -> Result<Vec<Fitted>, Error> {
        let names = match pendulums {
            Some(names) => names.to_vec(),
            None => self.pendulum_names(),
        };
        for n in &names {
            self.read_pendulum(n)?;
        }
        let bad = |e: &dyn std::fmt::Display| Error(e.to_string());
        let mut out: Vec<Fitted> = Vec::new();
        // A pendulum can swing another one, which then has to be fitted anew.
        for round in 0..3 {
            let project = Project::read(&self.write()).map_err(|e| bad(&e))?;
            let model = project.model().map_err(|e| bad(&e))?;
            let Some(file) = settings::physics(&model) else {
                return fail("the model has no physics that moves anything");
            };
            let titles = &file["Meta"]["PhysicsDictionary"];
            let titles = titles.as_array().cloned().unwrap_or_default();
            let file = PhysicsFile::read(file.to_string().as_bytes()).map_err(|e| bad(&e))?;
            let ranges = model.parameters.iter();
            let ranges = ranges.map(|p| (p.id.clone(), [p.min, p.max, p.default], p.repeat));
            let state = State::with_parameters(ranges);
            let reach = swing(&file, state, motions);

            let mut changed = false;
            for ((setting, title), reach) in file.settings.iter().zip(&titles).zip(&reach) {
                let name = title["Name"].as_str().unwrap_or_default();
                if !names.iter().any(|n| n == name) {
                    continue;
                }
                let mut p = self.read_pendulum(name)?;
                let mut changes = false;
                for (o, reach) in setting.outputs.iter().zip(reach) {
                    let own = model.parameters.iter().find(|p| p.id == o.parameter);
                    let Some(own) = own.filter(|_| o.axis == Axis::Angle) else {
                        continue;
                    };
                    let end = own.min.abs().max(own.max.abs());
                    let most = reach.abs();
                    if most < 1e-6 || end == 0.0 {
                        continue;
                    }
                    let share = most * o.scale / end;
                    let new = ((f64::from(end / most) * 1e3).ceil() / 1e3).min(999.999) as f32;
                    let take = match which {
                        Fit::Both => true,
                        Fit::Increase => share < 1.0,
                        Fit::Decrease => share >= 1.0,
                    };
                    let outputs = p.outputs.iter_mut().flatten();
                    let mut same = outputs.filter(|x| {
                        x.parameter == o.parameter
                            && x.vertex == Some(o.vertex as i32)
                            && x.kind == Kind::Angle
                    });
                    let Some(x) = same.next().filter(|x| take && x.scale != new) else {
                        continue;
                    };
                    x.scale = new;
                    changes = true;
                    let known = out.iter_mut().find(|f| {
                        f.pendulum == name
                            && f.parameter == o.parameter
                            && f.vertex == o.vertex as i32
                    });
                    match known {
                        Some(f) => f.new = new,
                        None => out.push(Fitted {
                            pendulum: name.to_owned(),
                            parameter: o.parameter.clone(),
                            vertex: o.vertex as i32,
                            reached: share,
                            old: o.scale,
                            new,
                        }),
                    }
                }
                if changes {
                    changed = true;
                    let outputs = Pendulum {
                        outputs: p.outputs,
                        ..Pendulum::default()
                    };
                    self.change_pendulum(name, &outputs)?;
                }
            }
            if !changed || round == 2 {
                break;
            }
        }
        Ok(out)
    }
}

/// Largest results of all outputs, without their scales.
fn swing(file: &PhysicsFile, state: State, motions: &[Motion]) -> Vec<Vec<f32>> {
    let mut player = Player::new(state);
    let moved: HashSet<String> = file.outputs().into_iter().collect();
    let mut inputs = Vec::new();
    for i in file.settings.iter().flat_map(|s| &s.inputs) {
        if let Some(place) = player.state.known_parameter(&i.parameter)
            && !moved.contains(&i.parameter)
            && !inputs.contains(&place)
        {
            inputs.push(place);
        }
    }
    player.physics = Some(Physics::new(file, &player.state));
    // Wherever a movement begins, the pendulums hang still first.
    for _ in 0..120 {
        player.advance(STEP);
    }
    player.physics.as_mut().map(Physics::take_reach);
    if motions.is_empty() {
        for n in 0..(PART * PARTS as f32 / STEP) as usize {
            let t = n as f32 * STEP;
            player.held = inputs
                .iter()
                .map(|&i| {
                    let [min, max, _] = player.state.range(i);
                    (i, wave(t, [min, max]))
                })
                .collect();
            player.advance(STEP);
        }
    }
    for m in motions {
        let seconds = m.duration;
        player.start_motion(Rc::new(m.clone()), false);
        // And until everything rests again.
        for _ in 0..((seconds + 1.0) / STEP) as usize {
            player.advance(STEP);
        }
    }
    player.physics.map_or_else(Vec::new, |mut p| p.take_reach())
}
