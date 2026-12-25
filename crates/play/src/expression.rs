//! exp3.json: changes to parameters that lie over the motions.

use std::rc::Rc;

use crate::json::{list, need, need_text, number, parse};
use crate::math::mix;
use crate::motion::Span;
use crate::{Error, State};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Blend {
    Add,
    Multiply,
    Overwrite,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Expression {
    pub fade_in: f32,
    pub fade_out: f32,
    pub parameters: Vec<(String, Blend, f32)>,
}

impl Expression {
    pub fn read(data: &[u8]) -> Result<Expression, Error> {
        let v = parse(data, "expression")?;
        let parameter = |p: &serde_json::Value| {
            let blend = match p["Blend"].as_str() {
                Some("Multiply") => Blend::Multiply,
                Some("Overwrite") => Blend::Overwrite,
                _ => Blend::Add,
            };
            let id = need_text(p, "Id", "expression parameter")?;
            Ok((id, blend, need(p, "Value", "expression parameter")?))
        };
        Ok(Expression {
            fade_in: number(&v["FadeInTime"]).unwrap_or(1.0),
            fade_out: number(&v["FadeOutTime"]).unwrap_or(1.0),
            parameters: list(&v["Parameters"])
                .iter()
                .map(parameter)
                .collect::<Result<_, Error>>()?,
        })
    }
}

#[derive(Debug, Clone)]
struct Showing {
    expression: Rc<Expression>,
    span: Option<Span>,
    leaving: bool,
}

/// What the expressions together do to one parameter.
#[derive(Debug, Clone, Copy)]
struct Change {
    parameter: usize,
    add: f32,
    multiply: f32,
    overwrite: f32,
}

/// Shows expressions; a new one replaces the others with a fade.
#[derive(Debug, Clone, Default)]
pub struct Expressions {
    time: f32,
    showing: Vec<Showing>,
    /// Every parameter an expression has touched so far.
    changes: Vec<Change>,
}

impl Expressions {
    pub fn start(&mut self, expression: Rc<Expression>) {
        self.showing.iter_mut().for_each(|s| s.leaving = true);
        self.showing.push(Showing {
            expression,
            span: None,
            leaving: false,
        });
    }

    pub fn advance(&mut self, state: &mut State, dt: f32) {
        self.time += dt;
        let now = self.time;
        let mut total = 0.0;
        let mut weight = 0.0;
        for (n, s) in self.showing.iter_mut().enumerate() {
            let e = &s.expression;
            let wanted: Vec<_> = e
                .parameters
                .iter()
                .map(|&(ref id, blend, v)| (state.parameter(id), blend, v))
                .collect();
            for &(i, ..) in &wanted {
                if !self.changes.iter().any(|c| c.parameter == i) {
                    self.changes.push(Change {
                        parameter: i,
                        add: 0.0,
                        multiply: 1.0,
                        overwrite: 0.0,
                    });
                }
            }
            let mut span = s.span.unwrap_or(Span {
                start: now,
                fade_in_start: now,
                end: None,
            });
            let fade_in = span.fading_in(now, e.fade_in);
            weight = fade_in * span.fading_out(now, e.fade_out);
            for c in &mut self.changes {
                let current = state.parameters[c.parameter];
                let (mut add, mut multiply, mut overwrite) = (0.0, 1.0, current);
                match wanted.iter().find(|w| w.0 == c.parameter) {
                    Some(&(_, Blend::Add, v)) => add = v,
                    Some(&(_, Blend::Multiply, v)) => multiply = v,
                    Some(&(_, Blend::Overwrite, v)) => overwrite = v,
                    None => {}
                }
                if n > 0 {
                    add = mix(c.add, add, weight);
                    multiply = mix(c.multiply, multiply, weight);
                    overwrite = mix(current, overwrite, weight);
                }
                (c.add, c.multiply, c.overwrite) = (add, multiply, overwrite);
            }
            total += fade_in;
            if s.leaving {
                span.stop(now, e.fade_out);
            }
            s.span = Some(span);
        }
        // The newest one is fully there: the others are over.
        if self.showing.len() > 1 && weight >= 1.0 {
            self.showing.drain(..self.showing.len() - 1);
        }
        for c in &mut self.changes {
            let v = (c.overwrite + c.add) * c.multiply;
            state.set(c.parameter, v, f32::min(total, 1.0));
            (c.add, c.multiply) = (0.0, 1.0);
        }
    }
}
