//! Plays a model: motions, expressions, physics and pose groups over time.
//!
//! The rules were read from the reference and are checked against it frame by
//! frame, see `docs/reverse-engineering/07-playback.md`.

mod expression;
mod idle;
mod json;
mod math;
mod motion;
mod motion_sync;
pub mod old;
mod physics;
mod pose;
mod settings;
mod sound;
mod speech;
mod state;

use std::rc::Rc;

pub use expression::{Blend, Expression, Expressions};
pub use idle::{Blink, Breath, Swing, random_numbers};
pub use motion::{Curve, Effects, Motion, Motions, Segment, Target};
pub use motion_sync::{Follower, MotionSync, PRESETS as SYNC_PRESETS, SHAPES, Weight};
pub use physics::{Axis, Input, Output, Physics, PhysicsFile, Range, Setting, Vertex};
pub use pose::{PoseGroups, PosePart};
pub use settings::{MotionEntry, Settings};
pub use sound::Sound;
pub use speech::{Shares, hear};
pub use state::State;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error(pub String);

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

/// Everything that moves one model. Parts that are not set do nothing.
pub struct Player {
    pub state: State,
    pub effects: Effects,
    pub motions: Motions,
    pub expressions: Expressions,
    pub blink: Option<Blink>,
    pub breath: Option<Breath>,
    /// Added to what motions and expressions say, like a face that follows the
    /// pointer. Physics sees it.
    pub added: Vec<(usize, f32)>,
    /// Parameters held at a value. Physics sees them but cannot move them.
    pub held: Vec<(usize, f32)>,
    /// How loud somebody speaks, 0 to 1: opens the mouth further than motions
    /// do.
    pub voice: f32,
    /// Where the mouth is while motion sync moves it.
    pub mouth: Vec<(usize, f32)>,
    pub physics: Option<Physics>,
    pub pose: Option<PoseGroups>,
}

impl Player {
    pub fn new(state: State) -> Self {
        Player {
            state,
            effects: Effects::default(),
            motions: Motions::default(),
            expressions: Expressions::default(),
            blink: None,
            breath: None,
            added: Vec::new(),
            held: Vec::new(),
            voice: 0.0,
            mouth: Vec::new(),
            physics: None,
            pose: None,
        }
    }

    pub fn start_motion(&mut self, motion: Rc<Motion>, looped: bool) {
        self.motions.start(motion, looped);
    }

    pub fn start_expression(&mut self, expression: Rc<Expression>) {
        self.expressions.start(expression);
    }

    /// Go on by `dt` seconds; returns the texts of motion events on the way.
    pub fn advance(&mut self, dt: f32) -> Vec<String> {
        let mut events = Vec::new();
        let s = &mut self.state;
        // Only motions build on their own last values; the rest starts anew
        // from them in every frame.
        s.load();
        let moving = !self.motions.is_idle();
        if moving {
            self.motions.advance(s, &self.effects, dt, &mut events);
        }
        s.save();
        if let Some(b) = self.blink.as_mut().filter(|_| !moving) {
            b.advance(s, dt);
        }
        self.expressions.advance(s, dt);
        if let Some(b) = &mut self.breath {
            b.advance(s, dt);
        }
        self.added.iter().for_each(|&(i, v)| s.add(i, v, 1.0));
        self.held.iter().for_each(|&(i, v)| s.set(i, v, 1.0));
        if let Some(p) = &mut self.physics {
            p.advance(s, dt);
        }
        if self.voice > 0.0 {
            for &i in &self.effects.lip_sync {
                s.add(i, self.voice, 0.8);
            }
        }
        self.mouth.iter().for_each(|&(i, v)| s.set(i, v, 1.0));
        self.held.iter().for_each(|&(i, v)| s.set(i, v, 1.0));
        if let Some(p) = &mut self.pose {
            p.advance(s, dt);
        }
        events
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_voice_opens_the_mouth_unless_it_is_held() {
        let range = |id: &str| (id.to_owned(), [0.0, 1.0, 0.0], false);
        let state = State::with_parameters(["Mouth", "Other"].into_iter().map(range));
        let mut p = Player::new(state);
        p.effects.lip_sync = vec![0];
        p.voice = 0.5;
        for _ in 0..3 {
            p.advance(0.1);
            assert_eq!(p.state.pose().parameters, [0.4, 0.0]);
        }
        p.held = vec![(0, 0.1)];
        p.advance(0.1);
        assert_eq!(p.state.pose().parameters, [0.1, 0.0]);
    }

    #[test]
    fn what_is_added_does_not_pile_up() {
        let range = |id: &str| (id.to_owned(), [-1.0, 1.0, 0.0], false);
        let state = State::with_parameters(["Angle"].into_iter().map(range));
        let mut p = Player::new(state);
        p.added = vec![(0, 0.25)];
        for _ in 0..3 {
            p.advance(0.1);
            assert_eq!(p.state.pose().parameters, [0.25]);
        }
        p.added.clear();
        p.advance(0.1);
        assert_eq!(p.state.pose().parameters, [0.0]);
    }
}
