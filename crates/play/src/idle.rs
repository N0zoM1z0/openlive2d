//! Movement without a motion: blinking and breathing.

use std::f32::consts::PI;

use crate::State;
use crate::math::sin;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Eyes {
    New,
    Open,
    Closing,
    Closed,
    Opening,
}

/// Closes the eyes now and then.
pub struct Blink {
    pub parameters: Vec<usize>,
    /// Mean time between two blinks, and how long each part of one takes.
    pub interval: f32,
    pub closing: f32,
    pub closed: f32,
    pub opening: f32,
    /// Gives numbers from 0 to 1 that decide how long to wait.
    random: Box<dyn FnMut() -> f32>,
    eyes: Eyes,
    time: f32,
    since: f32,
    next: f32,
}

/// The same numbers for the same seed, so that pictures can be repeated.
pub fn random_numbers(seed: u64) -> impl FnMut() -> f32 {
    let mut x = seed;
    move || {
        // splitmix64
        x = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = x;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) >> 40) as f32 / (1u64 << 24) as f32
    }
}

impl Blink {
    pub fn new(parameters: Vec<usize>, random: impl FnMut() -> f32 + 'static) -> Self {
        Blink {
            parameters,
            interval: 4.0,
            closing: 0.1,
            closed: 0.05,
            opening: 0.15,
            random: Box::new(random),
            eyes: Eyes::New,
            time: 0.0,
            since: 0.0,
            next: 0.0,
        }
    }

    pub fn advance(&mut self, state: &mut State, dt: f32) {
        self.time += dt;
        let done = |length: f32| (self.time - self.since) / length;
        let mut next = self.eyes;
        let open = match self.eyes {
            Eyes::New => {
                next = Eyes::Open;
                1.0
            }
            Eyes::Open => {
                if self.next < self.time {
                    next = Eyes::Closing;
                }
                1.0
            }
            Eyes::Closing => {
                let t = done(self.closing);
                if t >= 1.0 {
                    next = Eyes::Closed;
                }
                1.0 - t.min(1.0)
            }
            Eyes::Closed => {
                if done(self.closed) >= 1.0 {
                    next = Eyes::Opening;
                }
                0.0
            }
            Eyes::Opening => {
                let t = done(self.opening);
                if t >= 1.0 {
                    next = Eyes::Open;
                }
                t.min(1.0)
            }
        };
        if next != self.eyes {
            self.eyes = next;
            if next == Eyes::Open {
                self.next = self.time + (self.random)() * (2.0 * self.interval - 1.0);
            } else {
                self.since = self.time;
            }
        }
        for &i in &self.parameters {
            state.set(i, open, 1.0);
        }
    }
}

/// Swings parameters like breathing does.
#[derive(Debug, Clone, Default)]
pub struct Breath {
    pub swings: Vec<Swing>,
    time: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Swing {
    pub parameter: usize,
    pub middle: f32,
    pub height: f32,
    pub seconds: f32,
    pub weight: f32,
}

impl Breath {
    /// The one swing the reference's viewer uses.
    pub fn new(state: &mut State) -> Self {
        Breath {
            swings: vec![Swing {
                parameter: state.parameter("ParamBreath"),
                middle: 0.5,
                height: 0.5,
                seconds: 3.2345,
                weight: 1.0,
            }],
            time: 0.0,
        }
    }

    pub fn advance(&mut self, state: &mut State, dt: f32) {
        self.time += dt;
        let t = self.time * 2.0 * PI;
        for s in &self.swings {
            let v = s.middle + s.height * sin(t / s.seconds);
            state.add(s.parameter, v, s.weight);
        }
    }
}
