//! Eyes that close and mouths that speak, from drawings that show both open.
//!
//! Everything is measured on what can be seen of the layers, and done with the
//! operations anybody can use; these are scripts with good numbers in them.
//! The reference has nothing like it.

use std::f32::consts::PI;

use serde_json::{Value, json};

use crate::{Editor, Error, fail, ops};

type Point = [f32; 2];

#[derive(Debug, Clone, Default)]
pub struct Eye {
    /// The white, which clips the rest.
    pub white: String,
    /// Upper lashes, which become the line of the closed eye.
    pub upper: Vec<String>,
    pub lower: Vec<String>,
    /// Folds of the lid.
    pub crease: Vec<String>,
    /// What only shows on the white: iris, pupil, lights.
    pub inside: Vec<String>,
    pub open: String,
    /// Without one the eye only closes downwards.
    pub smile: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct Mouth {
    pub inside: String,
    pub upper: Vec<String>,
    pub lower: Vec<String>,
    pub teeth: Vec<String>,
    pub tongue: Vec<String>,
    pub open: String,
    pub form: String,
}

/// Highest and lowest row that is seen in each column of a layer.
struct Columns {
    left: f32,
    rows: Vec<[f32; 2]>,
}

impl Columns {
    fn width(&self) -> f32 {
        self.rows.len() as f32
    }

    fn right(&self) -> f32 {
        self.left + self.width()
    }

    fn top(&self) -> f32 {
        self.rows.iter().fold(f32::MAX, |m, r| m.min(r[0]))
    }

    fn bottom(&self) -> f32 {
        self.rows.iter().fold(f32::MIN, |m, r| m.max(r[1]))
    }

    /// Highest and lowest row near a place.
    fn at(&self, x: f32) -> [f32; 2] {
        let i = (x - self.left).clamp(0.0, self.width() - 1.0) as usize;
        // A few columns together, against ragged edges.
        let some = &self.rows[i.saturating_sub(2)..(i + 3).min(self.rows.len())];
        [0, 1].map(|k| some.iter().map(|r| r[k]).sum::<f32>() / some.len() as f32)
    }

    fn middle(&self, x: f32) -> f32 {
        let [a, b] = self.at(x);
        (a + b) / 2.0
    }
}

/// Places from 0 to 1, `n` pieces.
fn steps(n: usize) -> impl Iterator<Item = f32> {
    (0..=n).map(move |i| i as f32 / n as f32)
}

/// Pieces of the line of a closed eye.
const PIECES: usize = 8;

/// Take the unrest out of the heights of a measured line. Its ends stay, and so
/// does its bow: the second step undoes what the first one flattens.
fn smooth(line: &mut [Point]) {
    for share in [0.5, -0.5] {
        let old: Vec<f32> = line.iter().map(|p| p[1]).collect();
        for (p, y) in line.iter_mut().skip(1).zip(old.windows(3)) {
            p[1] += share * ((y[0] + y[2]) / 2.0 - y[1]);
        }
    }
}

/// 0 at both ends, 1 in the middle.
fn arch(t: f32) -> f32 {
    (PI * t.clamp(0.0, 1.0)).sin().max(0.0)
}

impl Editor {
    fn columns(&self, id: &str) -> Result<Columns, Error> {
        let seen = self.seen_pixels(self.thing(id)?)?;
        let ends = |k: usize| {
            let all = seen.iter().map(|p| p[k]);
            Some((all.clone().min()?, all.max()?))
        };
        let Some((left, right)) = ends(0).filter(|(a, b)| b - a >= 8) else {
            return fail(format!("{id} shows too little to measure it"));
        };
        let mut rows = vec![[f32::MAX, f32::MIN]; (right - left + 1) as usize];
        for [x, y] in seen {
            let r = &mut rows[(x - left) as usize];
            *r = [r[0].min(y as f32), r[1].max(y as f32 + 1.0)];
        }
        // Gaps take what lies beside them.
        for i in 1..rows.len() {
            if rows[i][0] > rows[i][1] {
                rows[i] = rows[i - 1];
            }
        }
        Ok(Columns {
            left: left as f32,
            rows,
        })
    }

    /// Whether something lies on the left side of the character.
    pub fn is_left(&self, id: &str) -> Result<bool, Error> {
        let c = self.columns(id)?;
        Ok(c.left + c.right() > self.canvas()?[0] as f32)
    }

    /// The value at which a parameter shows the drawing, and its ends.
    fn range_of(&self, parameter: &str) -> Result<[f32; 3], Error> {
        let n = self.parameter(parameter)?;
        let read = |k: &str| self.number(n, k);
        Ok([read("minValue")?, read("defaultValue")?, read("maxValue")?])
    }

    fn all(&mut self, script: Vec<Value>) -> Result<usize, Error> {
        let count = script.len();
        ops::run_all(self, ops::OPERATIONS, &script.into())?;
        Ok(count)
    }

    /// Let an eye close, and close with a smile. Answers how many operations
    /// that took.
    pub fn close_eye(&mut self, eye: &Eye) -> Result<usize, Error> {
        let (name, open) = (eye.white.as_str(), eye.open.as_str());
        let left = self.is_left(name)?;
        let white = self.columns(name)?;
        let (x0, x1) = (white.left, white.right());
        let (top, bottom) = (white.top(), white.bottom());
        let (width, height) = (x1 - x0, bottom - top);
        let corner = (white.middle(x0 + 1.0) + white.middle(x1 - 1.0)) / 2.0;
        let share = |x: f32| ((x - x0) / width).clamp(0.0, 1.0);
        // The lids meet near the lower one, in a flat bow. It does not follow the
        // border of the white, which is steep near the corners.
        let rise = (0.64 * (bottom - corner)).clamp(0.0, 0.15 * width);
        let shut = |x: f32| {
            let u = 2.0 * (x - x0) / width - 1.0;
            bottom - rise * u * u
        };
        let glad = |x: f32| {
            let ends = corner + 0.33 * height;
            ends - (ends - top - 0.58 * height) * arch(share(x)).powf(0.9)
        };

        let [shut_at, open_at, _] = self.range_of(open)?;
        if shut_at == open_at {
            return fail(format!("{open} has no way from its default down"));
        }
        let smiles = eye.smile.as_deref();
        let smiles = smiles.map(|p| self.range_of(p).map(|v| (p, v)));
        let smiles = smiles
            .transpose()?
            .map(|(p, [_, rest, most])| (p, rest, most));
        let mut script = Vec::new();
        let whites = std::slice::from_ref(&eye.white);
        let moving = [&eye.upper, whites, &eye.lower, &eye.crease].concat();
        for id in &moving {
            script.push(
                json!({"do": "add_keys", "object": id, "parameter": open, "at": [shut_at, open_at]}),
            );
            if let Some((p, rest, most)) = smiles {
                script.push(
                    json!({"do": "add_keys", "object": id, "parameter": p, "at": [rest, most]}),
                );
            }
        }
        // The key of the open and the smiling value, or only of the first.
        let key = |value: f32, smiling: bool| {
            let mut at = json!({ open: value });
            if let Some((p, rest, most)) = smiles {
                at[p] = json!(if smiling { most } else { rest });
            }
            at
        };
        let lids: [(bool, &dyn Fn(f32) -> f32); 2] = [(false, &shut), (true, &glad)];
        for (smiling, lid) in lids {
            if smiling && smiles.is_none() {
                continue;
            }
            let at = key(shut_at, smiling);
            for id in &eye.upper {
                let lash = self.columns(id)?;
                // The line covers the white and a little more. The inner end
                // counts with its tip; at the outer one there can be a wing,
                // which just goes along.
                let (inner, more) = if left {
                    (0.0, [0.06, 0.14])
                } else {
                    (1.0, [0.14, 0.06])
                };
                let from = (x0 - more[0] * width).max(lash.left + 3.0);
                let to = (x1 + more[1] * width).min(lash.right() - 3.0);
                let mut line: Vec<Point> = steps(PIECES)
                    .map(|t| (t, from + (to - from) * t))
                    .map(|(t, x)| {
                        [
                            x,
                            if t == inner {
                                lash.at(x)[1]
                            } else {
                                lash.middle(x)
                            },
                        ]
                    })
                    .collect();
                smooth(&mut line);
                let to: Vec<Point> = line.iter().map(|p| [p[0], lid(p[0])]).collect();
                script.push(json!({"do": "bend", "object": id, "at": at, "line": line, "to": to, "width": 0.37 * height}));
            }
            let row = |by: f32| {
                // Narrower than the lashes, so that nothing white looks out.
                let places = steps(PIECES).map(move |t| x0 + width * (0.05 + 0.9 * t));
                places.map(move |x| [x, lid(x) + by])
            };
            let to: Vec<Point> = row(-1.0).chain(row(2.0)).collect();
            let frame = [x0, top, width, height];
            script.push(json!({"do": "distort", "object": name, "at": at, "grid": [PIECES, 1], "frame": frame, "to": to}));
        }
        if smiles.is_some() {
            // An open eye that smiles: the lower lid comes up.
            let at = key(open_at, true);
            let row = |y: f32, up: [f32; 2]| {
                steps(4).map(move |t| [x0 + width * t, y - height * (up[0] + up[1] * arch(t))])
            };
            let to: Vec<Point> = row(top, [0.0; 2])
                .chain(row(bottom, [0.075, 0.045]))
                .collect();
            let frame = [x0, top, width, height];
            script.push(json!({"do": "distort", "object": name, "at": at, "grid": [4, 1], "frame": frame, "to": to}));
            for id in &eye.lower {
                script.push(json!({"do": "change_forms", "object": id, "at": at, "move": [0.0, -0.11 * height]}));
            }
        }
        let closed = json!({ open: shut_at });
        for id in &eye.lower {
            script.push(json!({"do": "change_forms", "object": id, "at": closed, "opacity": 0}));
        }
        for id in &eye.crease {
            script.push(json!({"do": "change_forms", "object": id, "at": closed, "move": [0.0, 0.25 * height]}));
        }
        for id in &eye.inside {
            script.push(json!({"do": "change_object", "object": id, "masks": [name]}));
        }
        self.all(script)
    }

    /// Give a mouth that is drawn open and smiling six forms: open and closed,
    /// each sad, plain and smiling. Answers how many operations that took.
    pub fn shape_mouth(&mut self, mouth: &Mouth) -> Result<usize, Error> {
        let (open_id, form_id) = (mouth.open.as_str(), mouth.form.as_str());
        let inside = self.columns(&mouth.inside)?;
        let (x0, y0) = (inside.left, inside.top());
        let (width, height) = (inside.width(), inside.bottom() - y0);
        let low = inside.bottom();
        let middle = x0 + width / 2.0;

        // Five points on the upper lip; how much it hangs.
        let lip = match mouth.upper.first() {
            Some(id) => self.columns(id)?,
            None => self.columns(&mouth.inside)?,
        };
        let y_of = |x: f32| match mouth.upper.is_empty() {
            true => lip.at(x)[0],
            false => lip.middle(x),
        };
        let line: Vec<Point> = steps(4)
            .map(|t| lip.left + lip.width() * (0.03 + 0.94 * t))
            .map(|x| [x, y_of(x)])
            .collect();
        let hang = line[2][1] - (line[0][1] + line[4][1]) / 2.0;
        let hang = hang.max(0.05 * width);
        let centre = line[2][1];
        // A lip: its width, how high its middle is, how much the ends go down.
        let curve = |wide: f32, up: f32, ends: f32| -> Vec<Point> {
            let x = |p: &Point| middle + (p[0] - (line[0][0] + line[4][0]) / 2.0) * wide;
            let out = steps(4).map(|t| (2.0 * t - 1.0f32).powi(2));
            line.iter()
                .zip(out)
                .map(|(p, out)| [x(p), centre - up * height + ends * out])
                .collect()
        };
        let under = |wide: f32, rows: [f32; 3]| -> Vec<Point> {
            let up = [rows[0], rows[1], rows[2], rows[1], rows[0]];
            steps(4)
                .zip(up)
                .map(|(t, up)| [middle + (t - 0.5) * width * wide, low - up * height])
                .collect()
        };

        let [sad, plain, glad] = self.range_of(form_id)?;
        let [_, closed, open] = self.range_of(open_id)?;
        if !(sad < plain && plain < glad && closed < open) {
            return fail(format!(
                "{form_id} needs values on both sides of its default, and {open_id} above it"
            ));
        }
        let mut script = Vec::new();
        let first = std::slice::from_ref(&mouth.inside);
        let all = [
            first,
            &mouth.upper,
            &mouth.lower,
            &mouth.teeth,
            &mouth.tongue,
        ];
        for id in all.concat() {
            for (p, at) in [
                (open_id, vec![closed, open]),
                (form_id, vec![sad, plain, glad]),
            ] {
                script.push(json!({"do": "add_keys", "object": id, "parameter": p, "at": at}));
            }
        }
        let frame = [x0, y0, width, height];
        // The lower lip hangs on the upper one, a little inwards.
        let hung = |upper: &[Point]| -> Vec<Point> {
            let mut out = upper.to_vec();
            out[0] = [out[0][0] + 0.04 * width, out[0][1] + 2.0];
            out[4] = [out[4][0] - 0.04 * width, out[4][1] + 2.0];
            out
        };
        let shapes = [
            (closed, glad, line.clone(), None),
            (closed, plain, curve(0.76, 0.015, -0.42 * hang), None),
            (closed, sad, curve(0.72, 0.09, 0.92 * hang), None),
            (
                open,
                plain,
                curve(0.66, 0.18, 0.25 * hang),
                Some(under(0.68, [0.36, 0.12, 0.045])),
            ),
            (
                open,
                sad,
                curve(0.72, 0.19, 0.39 * height),
                Some(under(0.76, [0.33, 0.36, 0.37])),
            ),
        ];
        for (o, f, upper, lower) in shapes {
            let at = json!({ open_id: o, form_id: f });
            let above = hung(&upper);
            let below = lower.unwrap_or_else(|| above.iter().map(|p| [p[0], p[1] + 3.0]).collect());
            for id in &mouth.upper {
                script.push(json!({"do": "bend", "object": id, "at": at, "line": line, "to": upper, "width": 0.6 * height}));
            }
            for id in [first, &mouth.lower].concat() {
                let to = [above.clone(), below.clone()].concat();
                script.push(json!({"do": "distort", "object": id, "at": at, "grid": [4, 1], "frame": frame, "to": to}));
            }
        }
        for (f, wide, teeth, tongue) in [(plain, 0.72, -0.06, -0.09), (sad, 0.7, -0.03, -0.21)] {
            let at = json!({ open_id: open, form_id: f });
            for (ids, scale, about, up) in [
                (&mouth.teeth, [wide, 0.7], y0, teeth),
                (&mouth.tongue, [0.8, 0.8], low, tongue),
            ] {
                for id in ids {
                    script.push(
                        json!({"do": "change_forms", "object": id, "at": at, "scale_by": scale,
                        "about": [middle, about], "move": [0.0, up * height]}),
                    );
                }
            }
        }
        for id in &mouth.tongue {
            let at = json!({ open_id: closed });
            script.push(
                json!({"do": "change_forms", "object": id, "at": at, "move": [0.0, -0.3 * height]}),
            );
        }
        for id in mouth.teeth.iter().chain(&mouth.tongue) {
            script.push(json!({"do": "change_object", "object": id, "masks": [mouth.inside]}));
        }
        self.all(script)
    }
}
