//! The values that playback changes.

use std::collections::HashMap;

use l2d_eval::Pose;
use l2d_moc3::{Moc3, Sec};

/// Parameter values and part opacities, found by id.
///
/// Motions and pose groups also use ids the model does not have, above all
/// parameters named like parts. They get a place behind the real ones.
#[derive(Debug, Clone)]
pub struct State {
    pub parameters: Vec<f32>,
    pub parts: Vec<f32>,
    /// Opacity of the whole model.
    pub opacity: f32,
    minimum: Vec<f32>,
    maximum: Vec<f32>,
    default: Vec<f32>,
    repeats: Vec<bool>,
    part_count: usize,
    parameter_ids: HashMap<String, usize>,
    part_ids: HashMap<String, usize>,
    saved: Vec<f32>,
}

fn place(ids: &mut HashMap<String, usize>, values: &mut Vec<f32>, id: &str) -> usize {
    if let Some(&i) = ids.get(id) {
        return i;
    }
    ids.insert(id.to_owned(), values.len());
    values.push(0.0);
    values.len() - 1
}

fn numbered(ids: &[String]) -> HashMap<String, usize> {
    // The first of equal ids counts.
    let pairs = ids.iter().cloned().enumerate().rev();
    pairs.map(|(i, id)| (id, i)).collect()
}

impl State {
    /// Parameters without a model: ids, `[minimum, maximum, default]`, and
    /// whether they repeat.
    pub fn with_parameters(list: impl Iterator<Item = (String, [f32; 3], bool)>) -> Self {
        let list: Vec<_> = list.collect();
        let ids: Vec<String> = list.iter().map(|p| p.0.clone()).collect();
        let of = |k: usize| list.iter().map(|p| p.1[k]).collect::<Vec<f32>>();
        State {
            parameters: of(2),
            parts: Vec::new(),
            opacity: 1.0,
            minimum: of(0),
            maximum: of(1),
            default: of(2),
            repeats: list.iter().map(|p| p.2).collect(),
            part_count: 0,
            parameter_ids: numbered(&ids),
            part_ids: HashMap::new(),
            saved: of(2),
        }
    }

    pub fn new(moc: &Moc3) -> Self {
        let default = moc.f32(Sec::ParameterDefault).to_vec();
        let parts = moc.ids(Sec::PartId);
        State {
            parameters: default.clone(),
            parts: vec![1.0; parts.len()],
            opacity: 1.0,
            minimum: moc.f32(Sec::ParameterMin).to_vec(),
            maximum: moc.f32(Sec::ParameterMax).to_vec(),
            repeats: moc
                .i32(Sec::ParameterRepeat)
                .iter()
                .map(|&r| r != 0)
                .collect(),
            part_count: parts.len(),
            parameter_ids: numbered(moc.ids(Sec::ParameterId)),
            part_ids: numbered(parts),
            saved: default.clone(),
            default,
        }
    }

    /// Number of parameters the model has.
    pub fn parameter_count(&self) -> usize {
        self.default.len()
    }

    /// Place of a parameter; unknown ids get a new one.
    pub fn parameter(&mut self, id: &str) -> usize {
        place(&mut self.parameter_ids, &mut self.parameters, id)
    }

    /// Place of a parameter of the model.
    pub fn known_parameter(&self, id: &str) -> Option<usize> {
        let i = *self.parameter_ids.get(id)?;
        (i < self.parameter_count()).then_some(i)
    }

    pub fn part(&mut self, id: &str) -> usize {
        place(&mut self.part_ids, &mut self.parts, id)
    }

    /// Minimum, maximum and default of a parameter of the model.
    pub fn range(&self, i: usize) -> [f32; 3] {
        [self.minimum[i], self.maximum[i], self.default[i]]
    }

    /// Bring a value of a repeating parameter into its range by whole rounds.
    pub fn wrap(&self, i: usize, v: f32) -> f32 {
        if i >= self.parameter_count() || !self.repeats[i] || !v.is_finite() {
            return v;
        }
        let [lo, hi, _] = self.range(i);
        let size = hi - lo;
        if size <= 0.0 {
            v
        } else if v > hi {
            lo + (v - hi) % size
        } else if v < lo {
            hi - (lo - v) % size
        } else {
            v
        }
    }

    /// Bring a value into the range of its parameter.
    pub fn limit(&self, i: usize, v: f32) -> f32 {
        if i >= self.parameter_count() {
            return v;
        }
        let v = self.wrap(i, v);
        let [lo, hi, _] = self.range(i);
        // Not `clamp`: a file may have its limits the wrong way round.
        if v < lo { lo } else { hi.min(v) }
    }

    /// Move a parameter towards a value; weight 1 sets it.
    pub fn set(&mut self, i: usize, v: f32, weight: f32) {
        let v = self.limit(i, v);
        self.parameters[i] = if weight == 1.0 {
            v
        } else {
            self.parameters[i] * (1.0 - weight) + v * weight
        };
    }

    pub fn add(&mut self, i: usize, v: f32, weight: f32) {
        self.set(i, self.parameters[i] + v * weight, 1.0);
    }

    /// Keep the parameters of the model for [`State::load`].
    pub fn save(&mut self) {
        let n = self.parameter_count();
        self.saved.copy_from_slice(&self.parameters[..n]);
    }

    pub fn load(&mut self) {
        let n = self.parameter_count();
        self.parameters[..n].copy_from_slice(&self.saved);
    }

    /// Inputs for the evaluator.
    pub fn pose(&self) -> Pose {
        Pose {
            parameters: self.parameters[..self.parameter_count()].to_vec(),
            part_opacities: self.parts[..self.part_count].to_vec(),
            ..Pose::default()
        }
    }
}
