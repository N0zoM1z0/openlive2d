//! Reading ONNX files.

use std::collections::HashMap;

use crate::{Error, Network, Operator, Step, Tensor, fail};

enum Value<'a> {
    Number(u64),
    Bytes(&'a [u8]),
}

impl<'a> Value<'a> {
    fn bytes(&self) -> Result<&'a [u8], Error> {
        match self {
            Value::Bytes(b) => Ok(b),
            Value::Number(_) => fail("a number stands where a message should"),
        }
    }

    fn text(&self) -> Result<String, Error> {
        Ok(String::from_utf8_lossy(self.bytes()?).into_owned())
    }

    fn number(&self) -> Result<u64, Error> {
        match self {
            Value::Number(n) => Ok(*n),
            Value::Bytes(_) => fail("a message stands where a number should"),
        }
    }

    /// Lists of whole numbers are packed or single.
    fn numbers(&self, to: &mut Vec<u64>) -> Result<(), Error> {
        match self {
            Value::Number(n) => to.push(*n),
            Value::Bytes(b) => {
                let mut rest = *b;
                while !rest.is_empty() {
                    to.push(variable(&mut rest)?);
                }
            }
        }
        Ok(())
    }
}

fn variable(data: &mut &[u8]) -> Result<u64, Error> {
    let mut out = 0u64;
    for i in 0..10 {
        let Some((first, rest)) = data.split_first() else {
            break;
        };
        *data = rest;
        out |= u64::from(first & 0x7f) << (7 * i);
        if first & 0x80 == 0 {
            return Ok(out);
        }
    }
    fail("the file is cut off")
}

fn take<'a>(data: &mut &'a [u8], n: usize) -> Result<&'a [u8], Error> {
    let Some((first, rest)) = data.split_at_checked(n) else {
        return fail("the file is cut off");
    };
    *data = rest;
    Ok(first)
}

/// Go through the fields of a message.
fn fields<'a>(
    mut data: &'a [u8],
    mut each: impl FnMut(u64, Value<'a>) -> Result<(), Error>,
) -> Result<(), Error> {
    while !data.is_empty() {
        let tag = variable(&mut data)?;
        let value = match tag & 7 {
            0 => Value::Number(variable(&mut data)?),
            1 => Value::Bytes(take(&mut data, 8)?),
            2 => {
                let n = usize::try_from(variable(&mut data)?).unwrap_or(usize::MAX);
                Value::Bytes(take(&mut data, n)?)
            }
            5 => Value::Bytes(take(&mut data, 4)?),
            _ => return fail("this is not an ONNX file"),
        };
        each(tag >> 3, value)?;
    }
    Ok(())
}

fn floats(data: &[u8]) -> impl Iterator<Item = f32> {
    let four = data.chunks_exact(4);
    four.map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn size(v: u64) -> Result<usize, Error> {
    // Negative numbers become huge ones.
    let v = usize::try_from(v).ok().filter(|v| *v < 1 << 31);
    v.ok_or_else(|| Error("a size is out of range".to_owned()))
}

/// Constants whose numbers are not floats have no numbers here.
fn tensor(data: &[u8]) -> Result<(String, Option<Tensor>), Error> {
    let (mut name, mut kind, mut shape) = (String::new(), 0, Vec::new());
    let (mut raw, mut single) = (None, Vec::new());
    let mut elsewhere = false;
    fields(data, |field, v| {
        match field {
            1 => v.numbers(&mut shape)?,
            2 => kind = v.number()?,
            4 => single.extend(floats(v.bytes()?)),
            8 => name = v.text()?,
            9 => raw = Some(v.bytes()?),
            14 => elsewhere = v.number()? != 0,
            _ => {}
        }
        Ok(())
    })?;
    if kind != 1 {
        return Ok((name, None));
    }
    if elsewhere {
        return fail(format!("the numbers of {name} are in another file"));
    }
    let shape = shape.into_iter().map(size).collect::<Result<Vec<_>, _>>()?;
    let data = raw.map_or(single, |r| floats(r).collect());
    Ok((name, Some(Tensor::new(&shape, data)?)))
}

/// Name and dimensions of an input or output.
fn info(data: &[u8]) -> Result<(String, Vec<usize>), Error> {
    let (mut name, mut shape) = (String::new(), Vec::new());
    fields(data, |field, v| {
        match field {
            1 => name = v.text()?,
            2 => fields(v.bytes()?, |field, v| match field {
                1 => fields(v.bytes()?, |field, v| match field {
                    2 => fields(v.bytes()?, |field, v| {
                        if field == 1 {
                            let mut n = 0;
                            fields(v.bytes()?, |field, v| {
                                if field == 1 {
                                    n = size(v.number()?)?;
                                }
                                Ok(())
                            })?;
                            shape.push(n);
                        }
                        Ok(())
                    }),
                    _ => Ok(()),
                }),
                _ => Ok(()),
            })?,
            _ => {}
        }
        Ok(())
    })?;
    Ok((name, shape))
}

/// The settings of an operator.
#[derive(Default)]
struct Settings {
    whole: HashMap<String, Vec<u64>>,
    broken: HashMap<String, f32>,
    words: HashMap<String, String>,
}

impl Settings {
    fn read(&mut self, data: &[u8]) -> Result<(), Error> {
        let (mut name, mut whole) = (String::new(), Vec::new());
        let (mut broken, mut word) = (None, None);
        fields(data, |field, v| {
            match field {
                1 => name = v.text()?,
                2 => broken = floats(v.bytes()?).next(),
                3 | 8 => v.numbers(&mut whole)?,
                4 => word = Some(v.text()?),
                _ => {}
            }
            Ok(())
        })?;
        if let Some(b) = broken {
            self.broken.insert(name.clone(), b);
        }
        if let Some(w) = word {
            self.words.insert(name.clone(), w);
        }
        self.whole.insert(name, whole);
        Ok(())
    }

    fn list<const N: usize>(&self, name: &str, other: usize) -> Result<[usize; N], Error> {
        let Some(v) = self.whole.get(name) else {
            return Ok([other; N]);
        };
        let v = v.iter().map(|v| size(*v)).collect::<Result<Vec<_>, _>>()?;
        <[usize; N]>::try_from(v).map_err(|v| Error(format!("{name} has {} numbers", v.len())))
    }

    /// Whether a setting has a value that is worked with.
    fn only(&self, name: &str, usual: u64, want: u64) -> bool {
        match self.whole.get(name) {
            Some(v) => v.iter().all(|v| *v == want),
            None => usual == want,
        }
    }

    fn one(&self, name: &str) -> bool {
        self.broken.get(name).is_none_or(|v| *v == 1.0)
    }

    fn operator(&self, kind: &str) -> Result<Operator, Error> {
        let padded = self.words.get("auto_pad").is_none_or(|w| w == "NOTSET");
        let plain = padded && self.only("dilations", 1, 1) && self.only("ceil_mode", 0, 0);
        let known = match kind {
            "Conv" if plain && self.only("group", 1, 1) => Operator::Conv {
                strides: self.list("strides", 1)?,
                pads: self.list("pads", 0)?,
            },
            "MaxPool" if plain => Operator::MaxPool {
                kernel: self.list("kernel_shape", 0)?,
                strides: self.list("strides", 1)?,
                pads: self.list("pads", 0)?,
            },
            "Relu" => Operator::Relu,
            "Add" => Operator::Add,
            "GlobalAveragePool" => Operator::Average,
            "Flatten" if self.only("axis", 1, 1) => Operator::Flatten,
            "Gemm" if self.one("alpha") && self.one("beta") && self.only("transA", 0, 0) => {
                Operator::Layer {
                    transposed: self.only("transB", 0, 1),
                }
            }
            _ => return fail(format!("{kind} with these settings is not known")),
        };
        match &known {
            Operator::Conv { strides, .. } | Operator::MaxPool { strides, .. }
                if strides.contains(&0) =>
            {
                fail(format!("{kind} does not move"))
            }
            _ => Ok(known),
        }
    }
}

fn step(data: &[u8]) -> Result<Step, Error> {
    let (mut inputs, mut outputs) = (Vec::new(), Vec::new());
    let (mut kind, mut settings) = (String::new(), Settings::default());
    fields(data, |field, v| {
        match field {
            1 => inputs.push(v.text()?),
            2 => outputs.push(v.text()?),
            4 => kind = v.text()?,
            5 => settings.read(v.bytes()?)?,
            _ => {}
        }
        Ok(())
    })?;
    if outputs.len() != 1 {
        return fail(format!("{kind} has {} results", outputs.len()));
    }
    Ok(Step {
        operator: settings.operator(&kind)?,
        inputs,
        output: outputs.remove(0),
    })
}

pub fn read(data: &[u8]) -> Result<Network, Error> {
    let mut graph = None;
    fields(data, |field, v| {
        if field == 7 {
            graph = Some(v.bytes()?);
        }
        Ok(())
    })?;
    let graph = graph.ok_or_else(|| Error("this is not an ONNX file".to_owned()))?;
    let (mut steps, mut constants) = (Vec::new(), HashMap::new());
    let (mut inputs, mut outputs) = (Vec::new(), Vec::new());
    fields(graph, |field, v| {
        match field {
            1 => steps.push(step(v.bytes()?)?),
            5 => {
                if let (name, Some(t)) = tensor(v.bytes()?)? {
                    constants.insert(name, t);
                }
            }
            11 => inputs.push(info(v.bytes()?)?),
            12 => outputs.push(info(v.bytes()?)?),
            _ => {}
        }
        Ok(())
    })?;
    // Older files list their constants as inputs too.
    let input = inputs
        .into_iter()
        .find(|(name, _)| !constants.contains_key(name));
    let (Some((input, shape)), Some((output, _))) = (input, outputs.into_iter().next()) else {
        return fail("the network has no input or no output");
    };
    Ok(Network {
        steps,
        constants,
        input,
        shape,
        output,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field(n: u8, data: &[u8]) -> Vec<u8> {
        [&[n << 3 | 2, data.len() as u8], data].concat()
    }

    /// A network that adds a constant to its input.
    fn file(kind: &str) -> Vec<u8> {
        let numbers: Vec<u8> = [1.0f32, -2.0]
            .iter()
            .flat_map(|v| v.to_le_bytes())
            .collect();
        let constant = [
            vec![1 << 3, 2, 2 << 3, 1],
            field(8, b"c"),
            field(9, &numbers),
        ];
        let step = [
            field(1, b"x"),
            field(1, b"c"),
            field(2, b"y"),
            field(4, kind.as_bytes()),
        ];
        let shape = field(1, &[1 << 3, 2]);
        let kind = field(1, &[vec![1 << 3, 1], field(2, &shape)].concat());
        let x = [field(1, b"x"), field(2, &kind)].concat();
        let graph = [
            field(1, &step.concat()),
            field(5, &constant.concat()),
            field(11, &field(1, b"c")),
            field(11, &x),
            field(12, &field(1, b"y")),
        ];
        field(7, &graph.concat())
    }

    #[test]
    fn a_file_is_read_and_run() {
        let net = read(&file("Add")).unwrap();
        assert_eq!(net.shape(), [2]);
        let x = |v: &[f32]| Tensor::new(&[v.len()], v.to_vec()).unwrap();
        assert_eq!(net.run(x(&[10.0, 10.0])), Ok(x(&[11.0, 8.0])));
        assert!(net.run(x(&[1.0])).is_err());
    }

    #[test]
    fn broken_and_strange_files_are_refused() {
        let whole = file("Add");
        for n in 0..whole.len() {
            assert!(read(&whole[..n]).is_err(), "{n}");
        }
        assert!(read(&file("Loop")).is_err());
        assert!(read(b"PK\x03\x04 no network").is_err());
    }
}
