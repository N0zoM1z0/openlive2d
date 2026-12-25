//! Turning a face left, right, up and down: the networks of the reference know
//! how the parts of drawn faces move. They get the places and sizes of the
//! parts and answer with movements for the warp deformers around them.

use l2d_net::{Network, Tensor};
use l2d_xml::Node;

use crate::keys::Keys;
use crate::pose::Values;
use crate::{CORNERS, Editor, Error, fail};

type P = [f32; 2];
/// Movements or places of 6 x 6 points, row by row from the top left.
type Block = [P; 36];

/// The parts of a face; sides are those of the character.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FacePart {
    Face,
    EyeL,
    EyeR,
    BrowL,
    BrowR,
    Mouth,
    EarL,
    EarR,
    Nose,
}

use FacePart::{BrowL, BrowR, EarL, EarR, EyeL, EyeR, Face, Mouth, Nose};

impl FacePart {
    /// With the names that [`Editor::build_deformers`] gives.
    pub const ALL: [(&str, FacePart, &str); 9] = [
        ("face", Face, "Face Warp"),
        ("eye L", EyeL, "Eye L Warp"),
        ("eye R", EyeR, "Eye R Warp"),
        ("brow L", BrowL, "Eyebrow L Warp"),
        ("brow R", BrowR, "Eyebrow R Warp"),
        ("mouth", Mouth, "Mouth Warp"),
        ("ear L", EarL, "Ear L Warp"),
        ("ear R", EarR, "Ear R Warp"),
        ("nose", Nose, "Nose Warp"),
    ];

    fn needed(self) -> bool {
        !matches!(self, EarL | EarR | Nose)
    }

    fn right(self) -> bool {
        matches!(self, EyeR | BrowR | EarR)
    }

    fn middle(self) -> bool {
        matches!(self, Face | Mouth | Nose)
    }
}

/// How strongly a part takes part, in the units of the reference: whole
/// numbers from 0 to 25, 10 is what the network says.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Strength {
    pub movement: f32,
    pub deformation: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FaceMotion {
    /// The warp deformer of each part.
    pub parts: Vec<(FacePart, String)>,
    /// Those that turn the face sideways, and up and down.
    pub parameters: [String; 2],
    pub strengths: Vec<(FacePart, Strength)>,
    /// Replace other keys that the deformers have on the two parameters.
    pub replace: bool,
}

/// A deformer with its lattice at rest.
struct Part {
    kind: FacePart,
    node: Node,
    id: String,
    cols: usize,
    rows: usize,
    /// On the canvas, columns from left to right.
    rest: Vec<P>,
    /// Its columns really run from right to left.
    backwards: bool,
    size: P,
    center: P,
}

/// Values between evenly spread points, for another number of them.
fn resample(from: &[P], [cols, rows]: [usize; 2], [c, r]: [usize; 2]) -> Vec<P> {
    let along = |i: usize, n: usize, all: usize| {
        let at = i as f32 * (all - 1) as f32 / (n - 1) as f32;
        let low = (at as usize).min(all - 2);
        (low, at - low as f32)
    };
    let mut out = Vec::with_capacity(c * r);
    for y in 0..r {
        let (y0, fy) = along(y, r, rows);
        for x in 0..c {
            let (x0, fx) = along(x, c, cols);
            out.push([0, 1].map(|a| {
                let at = |x: usize, y: usize| from[y * cols + x][a];
                let top = at(x0, y0) * (1.0 - fx) + at(x0 + 1, y0) * fx;
                let low = at(x0, y0 + 1) * (1.0 - fx) + at(x0 + 1, y0 + 1) * fx;
                top * (1.0 - fy) + low * fy
            }));
        }
    }
    out
}

fn reversed(points: &mut [P], cols: usize) {
    points.chunks_exact_mut(cols).for_each(<[P]>::reverse);
}

/// Where two neighbours lie on different sides of the line between the points
/// around them, both are put on the line.
fn straighten(points: &mut [P], line: impl Fn(usize) -> usize, count: usize, along: usize) {
    let across = 1 - along;
    for i in 0..count.saturating_sub(3) {
        let [a, b, c, d] = [0, 1, 2, 3].map(|k| line(i + k));
        let run = points[d][along] - points[a][along];
        if run.abs() < 1e-6 {
            continue;
        }
        let slope = (points[d][across] - points[a][across]) / run;
        let on = |p: P| points[a][across] + slope * (p[along] - points[a][along]);
        let (y1, y2) = (on(points[b]), on(points[c]));
        if (points[b][across] - y1) * (points[c][across] - y2) < 0.0 {
            points[b][across] = y1;
            points[c][across] = y2;
        }
    }
}

fn no_zigzags(points: &mut [P], cols: usize, rows: usize) {
    for r in 0..rows {
        straighten(points, |i| r * cols + i, cols, 0);
    }
    for c in 0..cols {
        straighten(points, |i| i * cols + c, rows, 1);
    }
}

fn factor(strength: f32) -> f32 {
    (strength / 10.0 + 3.0) / 4.0
}

/// 72 numbers of a network.
fn block(numbers: &[f32]) -> Block {
    std::array::from_fn(|i| [numbers[2 * i], numbers[2 * i + 1]])
}

fn general(b: &Block, s: Strength) -> Block {
    let mut mean = [0.0; 2];
    for i in [14, 15, 20, 21] {
        (0..2).for_each(|a| mean[a] += b[i][a] / 4.0);
    }
    let (d, v) = (factor(s.deformation), factor(s.movement));
    b.map(|p| [0, 1].map(|a| (p[a] - mean[a]) * d + mean[a] * v))
}

/// Up and down, the network says less about the face.
fn nodding_face(q: &[f32], s: Strength) -> Block {
    let mut out = [[0.0; 2]; 36];
    let (d, v) = (factor(s.deformation), factor(s.movement));
    let bend = q[0] * 0.04;
    for row in 0..6 {
        for col in 0..3 {
            let x = bend * (2.5 - row as f32) * (2.5 - col as f32);
            let y = q[1 + 3 * row + col] * d + q[0] * v;
            out[row * 6 + col] = [-x, y];
            out[row * 6 + 5 - col] = [x, y];
        }
    }
    out
}

/// The networks know nothing about noses. `sign` is that of the key.
fn turned_nose(rest: &[P], width: f32, unit: f32, s: Strength, sign: f32) -> Block {
    const RIDGE: [f32; 6] = [0.0, 0.07, 0.36, 1.0, 0.3, -0.5];
    let d = s.deformation;
    let shift = sign * 0.0075 * d * unit;
    let middle =
        (rest[20][0] + rest[21][0]) / 2.0 + sign * 0.35 * factor(s.movement) * unit - shift;
    let mut across = [0.0f32; 6];
    for i in 1..5 {
        across[i] = across[i - 1] + 0.2 - 0.000875 * d * (i as f32 - 3.0);
    }
    across[5] = 1.0;
    if sign < 0.0 {
        across.reverse();
    }
    let start = middle - sign * width * (across[2] + across[3]) / 2.0;
    std::array::from_fn(|i| {
        let x = start + shift * RIDGE[i / 6] + sign * width * across[i % 6];
        [(x - rest[i][0]) / unit, 0.0]
    })
}

fn nodding_nose(height: f32, unit: f32, s: Strength, sign: f32) -> Block {
    let t = -sign * height * s.deformation;
    std::array::from_fn(|i| {
        let (row, col) = ((i / 6) as f32, (i % 6) as f32);
        let w = (col - 2.5) / 2.5;
        let y = -sign * 0.2 * factor(s.movement) * unit - 0.01 * t * w.abs();
        [0.0016 * t * w * (2.5 - row) / unit, y / unit]
    })
}

fn symmetric(b: &mut Block) {
    for row in b.chunks_exact_mut(6) {
        for c in 0..3 {
            let (l, r) = (row[c], row[5 - c]);
            let (x, y) = ((l[0] - r[0]) / 2.0, (l[1] + r[1]) / 2.0);
            row[c] = [x, y];
            row[5 - c] = [-x, y];
        }
    }
}

/// The movement of one part at one key. `axis` is 0 for turning, 1 for
/// nodding; `upper` tells the two keys apart.
fn movement(
    numbers: &[f32],
    part: &Part,
    unit: f32,
    s: Strength,
    axis: usize,
    upper: bool,
) -> Block {
    let sign = if upper { 1.0 } else { -1.0 };
    // The numbers are for the left side. When the head turns the other way,
    // the right side does the same mirrored.
    let from = upper ^ (axis == 0 && part.kind.right());
    let place = match part.kind {
        Face => 0,
        EyeL | EyeR => 1,
        BrowL | BrowR => 2,
        EarL | EarR => 3,
        Mouth => 4,
        Nose => 5,
    };
    let mut out = match (part.kind, axis) {
        (Nose, 0) => {
            let rest = resample(&part.rest, [part.cols, part.rows], [6, 6]);
            turned_nose(&rest, part.size[0], unit, s, sign)
        }
        (Nose, _) => nodding_nose(part.size[1], unit, s, sign),
        (_, 0) => general(&block(&numbers[usize::from(from) * 360 + place * 72..]), s),
        (Face, _) => nodding_face(&numbers[720 + usize::from(from) * 307..], s),
        _ => {
            let start = 720 + usize::from(from) * 307 + 19 + (place - 1) * 72;
            general(&block(&numbers[start..]), s)
        }
    };
    if axis == 1 && part.kind.middle() {
        symmetric(&mut out);
    }
    if part.kind.right() {
        reversed(&mut out, 6);
        out.iter_mut().for_each(|p| p[0] = -p[0]);
    }
    out
}

fn minus(a: P, b: P) -> P {
    [a[0] - b[0], a[1] - b[1]]
}

/// What the network wants to know: sizes and places in units of the distance
/// of the eyes.
fn measures(parts: &[Part], unit: f32) -> [f32; 17] {
    let get = |kind: FacePart| parts.iter().find(|p| p.kind == kind);
    let need = |kind: FacePart| get(kind).map_or(([0.0; 2], [0.0; 2]), |p| (p.size, p.center));
    let (face, eye, brow, mouth) = (need(Face), need(EyeL), need(BrowL), need(Mouth));
    let ear = match (get(EarL), get(EarR)) {
        (Some(l), Some(_)) => (l.size, l.center),
        _ => {
            let x = 2.0 * eye.1[0] - face.1[0];
            let y = (eye.1[1] + mouth.1[1]) / 2.0;
            (face.0.map(|v| v * 0.3), [x, y])
        }
    };
    let nose = match get(Nose) {
        Some(n) => n.center,
        None => [0.0, (eye.1[1] + mouth.1[1]) / 2.0],
    };
    let from_face = |c: P| minus(c, face.1);
    [
        face.0[0],
        face.0[1],
        eye.0[0],
        eye.0[1],
        brow.0[0],
        brow.0[1],
        ear.0[0],
        ear.0[1],
        from_face(eye.1)[0],
        from_face(eye.1)[1],
        from_face(ear.1)[0],
        from_face(ear.1)[1],
        from_face(brow.1)[1],
        from_face(mouth.1)[1],
        from_face(nose)[1],
        minus(eye.1, brow.1)[1],
        minus(mouth.1, eye.1)[1],
    ]
    .map(|v| v / unit)
}

fn told(e: l2d_net::Error) -> Error {
    Error(e.to_string())
}

/// The parts that the network for corners knows, in its order.
const CORNER_PARTS: [FacePart; 6] = [Face, EyeL, EyeR, BrowL, BrowR, Mouth];

impl Editor {
    /// Make a face turn: with `turn` the forms at the ends of both parameters,
    /// with `corners` those where both are at an end, from the forms at the
    /// ends. Returns the deformers that were changed.
    pub fn move_face(
        &mut self,
        how: &FaceMotion,
        turn: Option<&Network>,
        corners: Option<&Network>,
    ) -> Result<Vec<String>, Error> {
        let mut ends = Vec::new();
        for id in &how.parameters {
            let p = self.parameter(id)?;
            if self.is_blend(p) {
                return fail(format!("{id} drives blend shapes"));
            }
            let v = ["minValue", "defaultValue", "maxValue"].map(|n| self.number::<f32>(p, n));
            let [min, rest, max] = v;
            let (min, rest, max) = (min?, rest?, max?);
            if !(min < rest && rest < max) {
                return fail(format!("{id} has its resting value at an end"));
            }
            ends.push((self.guid(p, "guid").to_owned(), [min, rest, max]));
        }
        if ends[0].0 == ends[1].0 {
            return fail("a face needs two different parameters");
        }
        let parts = self.face_parts(how)?;
        for p in &parts {
            self.ready_for_turning(p, how, &ends, turn.is_some())?;
        }
        let center = |kind: FacePart| {
            let p = parts.iter().find(|p| p.kind == kind);
            p.map_or([0.0; 2], |p| p.center)
        };
        let apart = minus(center(EyeL), center(EyeR));
        let unit = apart[0].hypot(apart[1]);
        if unit < 1e-3 {
            return fail("the eyes are at the same place");
        }

        let at = |x: usize, y: usize| -> Values {
            [
                (ends[0].0.clone(), ends[0].1[x]),
                (ends[1].0.clone(), ends[1].1[y]),
            ]
            .into()
        };
        if let Some(net) = turn {
            let input = Tensor::new(&[1, 17], measures(&parts, unit).to_vec());
            let numbers = input.and_then(|i| net.run(i)).map_err(told)?.data;
            if numbers.len() != 1334 {
                return fail("this network answers other questions");
            }
            for p in &parts {
                let known = how.strengths.iter().find(|(k, _)| *k == p.kind);
                let s = known.map_or(
                    Strength {
                        movement: 10.0,
                        deformation: if p.kind == Nose { 0.0 } else { 10.0 },
                    },
                    |(_, s)| *s,
                );
                for (axis, upper) in [(0, false), (0, true), (1, false), (1, true)] {
                    let d = movement(&numbers, p, unit, s, axis, upper);
                    let d = resample(&d, [6, 6], [p.cols, p.rows]);
                    let key = if upper { 2 } else { 0 };
                    let pose = if axis == 0 { at(key, 1) } else { at(1, key) };
                    self.place_part(p, &parts, &pose, &d, unit)?;
                }
            }
        }

        // What each end does alone, then both together.
        if let Some(net) = corners {
            let single = [at(0, 1), at(2, 1), at(1, 0), at(1, 2)];
            let mut moved = Vec::new();
            let mut input = Vec::with_capacity(4 * 6 * 72);
            for pose in &single {
                let mut all = Vec::new();
                for p in &parts {
                    let there = self.part_at(p, &parts, pose)?;
                    let d = there.iter().zip(&p.rest).map(|(a, b)| minus(*a, *b));
                    all.push(d.collect::<Vec<P>>());
                }
                for kind in CORNER_PARTS {
                    let i = parts.iter().position(|p| p.kind == kind);
                    let i = i.ok_or_else(|| Error("a part of the face is missing".to_owned()))?;
                    let d = resample(&all[i], [parts[i].cols, parts[i].rows], [6, 6]);
                    input.extend(d.iter().flatten().map(|v| v / unit));
                }
                moved.push(all);
            }
            let input = Tensor::new(&[1, input.len()], input);
            let numbers = input.and_then(|i| net.run(i)).map_err(told)?.data;
            if numbers.len() != 4 * 6 * 72 {
                return fail("this network answers other questions");
            }
            for (c, [right, up]) in CORNERS.iter().map(|c| c.map(usize::from)).enumerate() {
                let pose = at(2 * right, 2 * up);
                for (i, p) in parts.iter().enumerate() {
                    let Some(k) = CORNER_PARTS.iter().position(|k| *k == p.kind) else {
                        continue;
                    };
                    let more = block(&numbers[(c * 6 + k) * 72..]);
                    let more = resample(&more, [6, 6], [p.cols, p.rows]);
                    let both = moved[right][i].iter().zip(&moved[2 + up][i]).zip(&more);
                    let d: Vec<P> = both
                        .map(|((x, y), m)| [0, 1].map(|a| (x[a] + y[a]) / unit + m[a]))
                        .collect();
                    self.place_part(p, &parts, &pose, &d, unit)?;
                }
            }
            let rest = parts.iter().filter(|p| !p.kind.needed());
            let rest: Vec<String> = rest.map(|p| p.id.clone()).collect();
            if !rest.is_empty() {
                let [x, y] = [0, 1].map(|i| how.parameters[i].as_str());
                self.synthesize_corners([x, y], Some(&rest), &CORNERS, false, &[])?;
            }
        }
        Ok(parts.into_iter().map(|p| p.id).collect())
    }

    /// Find the deformers and measure them. Those above come first.
    fn face_parts(&self, how: &FaceMotion) -> Result<Vec<Part>, Error> {
        let values = self.defaults()?;
        let mut out: Vec<Part> = Vec::new();
        for (name, kind, usual) in FacePart::ALL {
            let mut named = how.parts.iter().filter(|(k, _)| *k == kind);
            let node = match named.next() {
                Some((_, id)) => self.deformer(id)?,
                None => {
                    let all = self.table("deformerSourceSet", "_sources").into_iter();
                    let mut same = all.filter(|d| self.text(*d, "localName") == Some(usual));
                    match same.next() {
                        Some(d) => d,
                        None if !kind.needed() => continue,
                        None => {
                            return fail(format!("name the warp deformer of this part: {name}"));
                        }
                    }
                }
            };
            let id = self.id(node).to_owned();
            if self.tag(node) != "CWarpDeformerSource" {
                return fail(format!("{id} is no warp deformer"));
            }
            if out.iter().any(|p| p.node == node) {
                return fail(format!("{id} stands for two parts"));
            }
            let [cols, rows] = [
                self.number::<usize>(node, "col")?,
                self.number(node, "row")?,
            ];
            let [cols, rows] = [cols + 1, rows + 1];
            let mut rest = self.outline(node, &values)?.as_chunks::<2>().0.to_vec();
            if rest.len() != cols * rows {
                return fail(format!("{id} has a broken lattice"));
            }
            let backwards = rest[0][0] > rest[1][0];
            if backwards {
                reversed(&mut rest, cols);
            }
            let size = [
                (rest[cols - 1][0] - rest[0][0]).abs(),
                (rest[(rows - 1) * cols][1] - rest[0][1]).abs(),
            ];
            // One, two or four points are in the middle.
            let mut center = [0.0; 2];
            for r in [(rows - 1) / 2, rows / 2] {
                for c in [(cols - 1) / 2, cols / 2] {
                    (0..2).for_each(|a| center[a] += rest[r * cols + c][a] / 4.0);
                }
            }
            out.push(Part {
                kind,
                node,
                id,
                cols,
                rows,
                rest,
                backwards,
                size,
                center,
            });
        }
        out.sort_by_key(|p| self.deformers_above(p.node).len());
        Ok(out)
    }

    /// Give a deformer the nine forms, if it has others.
    fn ready_for_turning(
        &mut self,
        part: &Part,
        how: &FaceMotion,
        ends: &[(String, [f32; 3])],
        anew: bool,
    ) -> Result<(), Error> {
        let id = &part.id;
        for (parameter, _) in self.keys_by_parameter(part.node) {
            if !how.parameters.contains(&parameter) {
                return fail(format!(
                    "{id} also has keys on {parameter}; a face turns with deformers that have \
                     none but on {} and {}",
                    how.parameters[0], how.parameters[1]
                ));
            }
        }
        for (parameter, (guid, wanted)) in how.parameters.iter().zip(ends) {
            let binding = self.binding(part.node, guid);
            let keys = binding.map(|b| self.keys_of(b)).unwrap_or_default();
            if keys == wanted {
                continue;
            }
            if !anew {
                return fail(format!("{id} needs the keys {wanted:?} on {parameter}"));
            }
            if !keys.is_empty() {
                if !how.replace {
                    return fail(format!(
                        "{id} has the keys {keys:?} on {parameter}; `replace` gives it others"
                    ));
                }
                self.remove_all_keys(id, parameter, None)?;
            }
            self.add_keys(id, parameter, &Keys::At(wanted.to_vec()))?;
        }
        Ok(())
    }

    /// The pose in which the space of a part counts: at rest, so that it goes
    /// along with what is above it, unless that is a part of the face too. Its
    /// movement is in the numbers already.
    fn pose_above(&self, part: &Part, all: &[Part], pose: &Values) -> Result<Values, Error> {
        let mut values = self.defaults()?;
        let above = self.deformers_above(part.node);
        if all.iter().any(|p| above.contains(&p.node)) {
            values.extend(pose.clone());
        }
        Ok(values)
    }

    fn form_of(&self, part: &Part, pose: &Values) -> Result<Node, Error> {
        let mut forms = self.cell_keys(part.node)?.into_iter();
        let found = forms.find(|(at, _)| at == pose);
        found
            .map(|(_, f)| f)
            .ok_or_else(|| Error(format!("{} lacks a form", part.id)))
    }

    /// Where the points of a part are, columns from left to right.
    fn part_at(&self, part: &Part, all: &[Part], pose: &Values) -> Result<Vec<P>, Error> {
        let form = self.form_of(part, pose)?;
        let mut points = self.floats(self.need(form, "positions")?);
        if let Some(d) = self.parent_deformer(part.node) {
            let values = self.pose_above(part, all, pose)?;
            self.space(d, &values)?.to_canvas(&mut points);
        }
        let mut points = points.as_chunks::<2>().0.to_vec();
        if part.backwards {
            reversed(&mut points, part.cols);
        }
        Ok(points)
    }

    /// Move the points of a part away from rest, by units.
    fn place_part(
        &mut self,
        part: &Part,
        all: &[Part],
        pose: &Values,
        by: &[P],
        unit: f32,
    ) -> Result<(), Error> {
        let moved = part.rest.iter().zip(by);
        let mut points: Vec<P> = moved
            .map(|(p, d)| [0, 1].map(|a| p[a] + d[a] * unit))
            .collect();
        no_zigzags(&mut points, part.cols, part.rows);
        if part.backwards {
            reversed(&mut points, part.cols);
        }
        let mut points: Vec<f32> = points.into_iter().flatten().collect();
        if let Some(d) = self.parent_deformer(part.node) {
            let values = self.pose_above(part, all, pose)?;
            self.space(d, &values)?.from_canvas(&mut points);
        }
        let form = self.form_of(part, pose)?;
        self.put_points(form, &points);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lattices_get_other_numbers_of_points() {
        let from: Vec<P> = (0..36).map(|i| [(i % 6) as f32, (i / 6) as f32]).collect();
        assert_eq!(resample(&from, [6, 6], [6, 6]), from);
        let few = resample(&from, [6, 6], [2, 3]);
        assert_eq!(
            few,
            [
                [0.0, 0.0],
                [5.0, 0.0],
                [0.0, 2.5],
                [5.0, 2.5],
                [0.0, 5.0],
                [5.0, 5.0]
            ]
        );
    }

    #[test]
    fn zigzags_go_and_bends_stay() {
        let mut bent = vec![[0.0, 0.0], [1.0, 1.0], [2.0, 1.0], [3.0, 0.0]];
        let same = bent.clone();
        no_zigzags(&mut bent, 4, 1);
        assert_eq!(bent, same);
        let mut zigzag = vec![[0.0, 0.0], [1.0, 1.0], [2.0, -1.0], [3.0, 0.0]];
        no_zigzags(&mut zigzag, 4, 1);
        assert_eq!(zigzag, [[0.0, 0.0], [1.0, 0.0], [2.0, 0.0], [3.0, 0.0]]);
    }

    #[test]
    fn a_nose_without_deformation_only_moves() {
        let rest: Vec<P> = (0..36)
            .map(|i| [(i % 6) as f32 * 2.0, (i / 6) as f32])
            .collect();
        let s = Strength {
            movement: 10.0,
            deformation: 0.0,
        };
        for sign in [-1.0, 1.0] {
            for d in turned_nose(&rest, 10.0, 20.0, s, sign) {
                assert!((d[0] - sign * 0.35).abs() < 1e-6 && d[1] == 0.0, "{d:?}");
            }
            assert!(
                nodding_nose(5.0, 20.0, s, sign)
                    .iter()
                    .all(|d| d[1] == -sign * 0.2)
            );
        }
    }
}
