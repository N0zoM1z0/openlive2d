//! Runs the small networks that guess what a layer shows and how a face turns.
//!
//! They come in ONNX files, which are protocol buffers. Only the operators of
//! plain layers and of convolutional classifiers are known; a file with
//! anything else is refused when it is read. Everything runs on one thread.

mod operators;
mod proto;

use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error(pub String);

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "network: {}", self.0)
    }
}

impl std::error::Error for Error {}

pub(crate) fn fail<T>(why: impl Into<String>) -> Result<T, Error> {
    Err(Error(why.into()))
}

/// Numbers in a box of any dimension, the last one running fastest.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Tensor {
    pub shape: Vec<usize>,
    pub data: Vec<f32>,
}

impl Tensor {
    pub fn new(shape: &[usize], data: Vec<f32>) -> Result<Self, Error> {
        let size = shape.iter().try_fold(1usize, |a, b| a.checked_mul(*b));
        if size != Some(data.len()) {
            return fail(format!("{} numbers do not fill {shape:?}", data.len()));
        }
        Ok(Tensor {
            shape: shape.to_vec(),
            data,
        })
    }
}

#[derive(Debug, Clone)]
pub(crate) enum Operator {
    Conv {
        strides: [usize; 2],
        /// Top, left, bottom, right.
        pads: [usize; 4],
    },
    MaxPool {
        kernel: [usize; 2],
        strides: [usize; 2],
        pads: [usize; 4],
    },
    Relu,
    Add,
    /// The mean of each channel.
    Average,
    /// All dimensions from the second one become one.
    Flatten,
    /// A plain layer. Is the matrix stored with a row for each output?
    Layer {
        transposed: bool,
    },
}

#[derive(Debug, Clone)]
pub(crate) struct Step {
    pub operator: Operator,
    pub inputs: Vec<String>,
    pub output: String,
}

pub struct Network {
    steps: Vec<Step>,
    constants: HashMap<String, Tensor>,
    input: String,
    /// Dimensions of the input; 0 stands for any size.
    shape: Vec<usize>,
    output: String,
}

impl Network {
    pub fn read(data: &[u8]) -> Result<Self, Error> {
        proto::read(data)
    }

    pub fn shape(&self) -> &[usize] {
        &self.shape
    }

    /// From the first input to the first output.
    pub fn run(&self, input: Tensor) -> Result<Tensor, Error> {
        let fits = self.shape.len() == input.shape.len()
            && self
                .shape
                .iter()
                .zip(&input.shape)
                .all(|(want, n)| *want == 0 || want == n);
        if !fits {
            return fail(format!("{:?} does not fit {:?}", input.shape, self.shape));
        }
        // Results are given up after the last step that needs them.
        let mut last = HashMap::new();
        for (i, s) in self.steps.iter().enumerate() {
            s.inputs.iter().for_each(|n| _ = last.insert(n.as_str(), i));
        }
        last.insert(&self.output, self.steps.len());
        let mut known = HashMap::from([(self.input.as_str(), input)]);
        for (i, step) in self.steps.iter().enumerate() {
            let result = {
                let mut inputs = Vec::new();
                for name in &step.inputs {
                    let found = known
                        .get(name.as_str())
                        .or_else(|| self.constants.get(name));
                    inputs.push(found.ok_or_else(|| Error(format!("{name} is missing")))?);
                }
                step.operator.run(&inputs)?
            };
            known.retain(|name, _| last.get(name).is_some_and(|l| *l > i));
            known.insert(&step.output, result);
        }
        known
            .remove(self.output.as_str())
            .ok_or_else(|| Error("there is no output".to_owned()))
    }
}
