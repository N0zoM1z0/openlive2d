//! The project as a whole: the size of the canvas and of the model on it, and
//! the style of identifiers. Rules: `docs/reverse-engineering/16-modeling-tools.md`.

use l2d_play::old::in_words;
use l2d_xml::Node;

use crate::{Editor, Error, fail, next_free};

/// A new size for the canvas or the model.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Resize {
    /// Width and height in pixels; without it the canvas stays.
    pub size: Option<[u32; 2]>,
    /// Factor for the model.
    pub scale: f32,
    /// The place that stays the same place of the canvas: 0 for left and top,
    /// 1 for right and bottom.
    pub anchor: [f32; 2],
}

/// How identifiers of parameters and parts are written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Style {
    /// `ParamAngleX`, since version 3.0.
    Words,
    /// `PARAM_ANGLE_X`, up to version 2.1.
    Capitals,
}

impl Editor {
    /// Width and height of the canvas in pixels.
    pub fn canvas(&self) -> Result<[u32; 2], Error> {
        let canvas = self.need(self.model, "canvas")?;
        Ok([
            self.number(canvas, "pixelWidth")?,
            self.number(canvas, "pixelHeight")?,
        ])
    }

    pub fn resize(&mut self, how: &Resize) -> Result<(), Error> {
        let old = self.canvas()?;
        let new = how.size.unwrap_or(old);
        if new.iter().any(|v| !(16..=30000).contains(v)) {
            return fail("a canvas has 16 to 30000 pixels on each side");
        }
        let s = how.scale;
        if !(1e-4..=1e4).contains(&s) {
            return fail("the scale has to be a positive number");
        }
        let shift = [0, 1].map(|i| how.anchor[i] * (new[i] as f32 - s * old[i] as f32));
        self.place_model(new, s, shift)
    }

    /// Another canvas, and the model on it at another place and size.
    pub(crate) fn place_model(
        &mut self,
        new: [u32; 2],
        s: f32,
        shift: [f32; 2],
    ) -> Result<(), Error> {
        let canvas = self.need(self.model, "canvas")?;
        self.set_i32(canvas, "pixelWidth", new[0] as i32);
        self.set_i32(canvas, "pixelHeight", new[1] as i32);

        for n in self.things() {
            let joint = self.tag(n) == "CRotationDeformerSource";
            if joint && s != 1.0 {
                for name in ["handleLengthOnCanvas", "circleRadiusOnCanvas"] {
                    if self.has(n, name) {
                        let v: f32 = self.number(n, name)?;
                        self.set_f32(n, name, v * s);
                    }
                }
            }
            if !self.has_place(n) {
                continue;
            }
            let above = self.deformers_above(n);
            let on_canvas = above.is_empty();
            // Joints below lattices have pixels of their own.
            let first = above.iter().all(|d| self.tag(*d) == "CWarpDeformerSource");
            if joint && first && s != 1.0 {
                for f in self.items(n, "keyforms") {
                    let v: f32 = self.number(f, "scale")?;
                    self.set_f32(f, "scale", v * s);
                }
            }
            if !on_canvas {
                continue;
            }
            for f in self.items(n, "keyforms") {
                if joint {
                    for (i, name) in ["originX", "originY"].into_iter().enumerate() {
                        let v: f32 = self.number(f, name)?;
                        self.set_f32(f, name, s * v + shift[i]);
                    }
                } else if self.get(f, "positions").is_some() {
                    self.move_points(f, s, shift)?;
                } else {
                    return fail(format!("{} cannot be moved yet", self.id(n)));
                }
            }
            for x in self.items(n, "_extensions") {
                if let Some(shape) = self.get(x, "originalShape")
                    && self.get(shape, "positions").is_some()
                {
                    self.move_points(shape, s, shift)?;
                }
            }
        }

        if let Some(guides) = self.get(self.model, "guides") {
            for g in self.items(guides, "guidesModeling") {
                // A vertical line has a place from left to right.
                let axis = usize::from(self.constant(g, "type") == "HORIZONTAL");
                let v: f32 = self.number(g, "position")?;
                self.set_f32(g, "position", s * v + shift[axis]);
            }
        }
        Ok(())
    }

    fn move_points(&mut self, holder: Node, s: f32, shift: [f32; 2]) -> Result<(), Error> {
        let mut points = self.floats(self.need(holder, "positions")?);
        for p in points.as_chunks_mut::<2>().0 {
            *p = [s * p[0] + shift[0], s * p[1] + shift[1]];
        }
        let points = self.new_floats(&points);
        // Classes that hide the field of the class below have it twice.
        let mut at = Some(holder);
        while let Some(o) = at {
            let mut parent = None;
            for (k, c) in &mut self.o[o].children {
                match k.as_deref() {
                    Some("positions") => *c = points,
                    Some("super") => parent = Some(*c),
                    _ => {}
                }
            }
            at = parent;
        }
        Ok(())
    }

    /// The name that files made from the project get.
    pub fn set_name(&mut self, name: &str) {
        self.set_text(self.model, "name", "s", name);
    }

    /// Write the ids of parameters and parts in another style. Returns old and
    /// new ones.
    pub fn convert_ids(
        &mut self,
        style: Style,
        parameters: bool,
        parts: bool,
    ) -> Result<Vec<(String, String)>, Error> {
        let mut out = Vec::new();
        let root = self.root_part()?;
        for (wanted, table) in [(parts, "partSourceSet"), (parameters, "parameterSourceSet")] {
            if !wanted {
                continue;
            }
            for n in self.table(table, "_sources") {
                let old = self.id(n).to_owned();
                let words = old.contains(|c: char| c.is_ascii_lowercase());
                if n == root || words == (style == Style::Words) {
                    continue;
                }
                let new = match style {
                    Style::Words => in_words(&old, table == "partSourceSet"),
                    Style::Capitals => in_capitals(&old, table == "partSourceSet"),
                };
                let new = next_free(&new, &self.used_ids());
                if table == "parameterSourceSet" {
                    self.rename_id(n, "CParameterId", &new)?;
                } else {
                    let id = self.need(n, "id")?;
                    self.o[id].set_attr("idstr", new.clone());
                }
                out.push((old, new));
            }
        }
        Ok(out)
    }
}

pub(crate) fn in_capitals(id: &str, part: bool) -> String {
    let mut out = String::new();
    let mut before = None;
    for c in id.chars() {
        let digits = c.is_ascii_digit() && !before.is_some_and(|b: char| b.is_ascii_digit());
        let border = before.is_some_and(|b| b != '_' && b != '@');
        if border && (c.is_ascii_uppercase() || digits) {
            out.push('_');
        }
        out.push(c.to_ascii_uppercase());
        before = Some(c);
    }
    match out.strip_prefix("PART_") {
        Some(rest) if part => format!("PARTS_{rest}"),
        _ => out,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_change_their_style_and_back() {
        for (words, capitals, part) in [
            ("ParamEyeLOpen", "PARAM_EYE_L_OPEN", false),
            ("ParamHairFront", "PARAM_HAIR_FRONT", false),
            ("Part01ArmL", "PARTS_01_ARM_L", true),
            ("PartHair01", "PARTS_HAIR_01", true),
        ] {
            assert_eq!(in_words(capitals, part), words);
            assert_eq!(in_capitals(words, part), capitals);
        }
        // Existing separators get no company.
        assert_eq!(in_capitals("Part_01", true), "PARTS_01");
        assert_eq!(in_words("@PARAM_X", false), "@ParamX");
    }
}
