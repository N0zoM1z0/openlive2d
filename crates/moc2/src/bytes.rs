//! Objects one by one. They have no length, so everything has to be known.

use crate::{Deformer, Error, Joint, Keys, Kind, Mesh, NO_PARENT, Parameter, Part, fail, list};

/// What an object can be. Later uses of the same one are copies.
#[derive(Debug, Clone)]
pub(crate) enum Value {
    Nothing,
    /// Texts and ids of all kinds.
    Text(String),
    List(Vec<Value>),
    Ints(Vec<i32>),
    Floats(Vec<f32>),
    /// Things of the old editor that no model needs.
    Other,
    Keys(Keys),
    Pivots(Vec<Keys>),
    Joint(Joint),
    Deformer(Deformer),
    Mesh(Box<Mesh>),
    Parameter(Parameter),
    Parameters(Vec<Value>),
    Part(Box<Part>),
    Model {
        parameters: Vec<Value>,
        parts: Vec<Value>,
        size: [i32; 2],
    },
}

pub(crate) struct Bytes<'a> {
    data: &'a [u8],
    at: usize,
    version: u8,
    /// Finished objects; children come before their parents.
    known: Vec<Value>,
    depth: usize,
}

impl<'a> Bytes<'a> {
    pub fn new(data: &'a [u8], version: u8) -> Self {
        Bytes {
            data,
            at: 0,
            version,
            known: Vec::new(),
            depth: 0,
        }
    }

    fn take<const N: usize>(&mut self) -> Result<[u8; N], Error> {
        let v = self.data[self.at..].first_chunk::<N>();
        let v = v.ok_or_else(|| Error("the .moc ends too early".into()))?;
        self.at += N;
        Ok(*v)
    }

    pub fn i32(&mut self) -> Result<i32, Error> {
        Ok(i32::from_be_bytes(self.take()?))
    }

    fn f32(&mut self) -> Result<f32, Error> {
        Ok(f32::from_be_bytes(self.take()?))
    }

    fn flag(&mut self) -> Result<bool, Error> {
        Ok(self.take::<1>()?[0] != 0)
    }

    /// 7 bits in each byte, at most four of them.
    fn number(&mut self) -> Result<usize, Error> {
        let mut v = 0;
        for _ in 0..4 {
            let [b] = self.take()?;
            v = v << 7 | usize::from(b & 0x7f);
            if b & 0x80 == 0 {
                return Ok(v);
            }
        }
        fail("the .moc has a number that is too long")
    }

    /// How many things follow, each of at least `size` bytes.
    fn count(&mut self, size: usize) -> Result<usize, Error> {
        let n = self.number()?;
        match n.saturating_mul(size) <= self.data.len() - self.at {
            true => Ok(n),
            false => fail("the .moc ends too early"),
        }
    }

    fn text(&mut self) -> Result<String, Error> {
        let n = self.count(1)?;
        let bytes = &self.data[self.at..self.at + n];
        self.at += n;
        Ok(String::from_utf8_lossy(bytes).into_owned())
    }

    fn floats(&mut self) -> Result<Vec<f32>, Error> {
        (0..self.count(4)?).map(|_| self.f32()).collect()
    }

    fn ints(&mut self) -> Result<Vec<i32>, Error> {
        (0..self.count(4)?).map(|_| self.i32()).collect()
    }

    pub fn object(&mut self) -> Result<Value, Error> {
        let class = self.number()?;
        if class == 33 {
            let i = self.i32()?;
            let known = usize::try_from(i).ok().and_then(|i| self.known.get(i));
            let known = known.cloned();
            return known.ok_or_else(|| Error("the .moc refers to an unknown object".into()));
        }
        if self.depth > 40 {
            return fail("the .moc is nested too deeply");
        }
        self.depth += 1;
        let v = self.content(class)?;
        self.depth -= 1;
        self.known.push(match &v {
            // Nothing refers to these, and copies would take much room.
            Value::Model { .. } | Value::Part(_) | Value::Parameters(_) => Value::Other,
            v => v.clone(),
        });
        Ok(v)
    }

    fn list(&mut self) -> Result<Vec<Value>, Error> {
        match self.object()? {
            Value::List(v) => Ok(v),
            Value::Nothing => Ok(Vec::new()),
            _ => fail("the .moc has something else where a list should be"),
        }
    }

    fn id(&mut self) -> Result<String, Error> {
        match self.object()? {
            Value::Text(v) => Ok(v),
            _ => fail("the .moc has something else where an id should be"),
        }
    }

    fn parent(&mut self) -> Result<Option<String>, Error> {
        Ok(match self.object()? {
            Value::Text(v) if v != NO_PARENT => Some(v),
            _ => None,
        })
    }

    fn pivots(&mut self) -> Result<Vec<Keys>, Error> {
        match self.object()? {
            Value::Pivots(v) => Ok(v),
            _ => fail("the .moc has something else where keys should be"),
        }
    }

    fn float_object(&mut self) -> Result<Vec<f32>, Error> {
        match self.object()? {
            Value::Floats(v) => Ok(v),
            _ => fail("the .moc has something else where numbers should be"),
        }
    }

    /// Points of every form.
    fn forms(&mut self) -> Result<Vec<Vec<f32>>, Error> {
        list(self.list()?, |v| match v {
            Value::Floats(v) => Some(v),
            _ => None,
        })
    }

    fn opacities(&mut self, forms: usize) -> Result<Vec<f32>, Error> {
        match self.version {
            10.. => self.floats(),
            _ => Ok(vec![1.0; forms]),
        }
    }

    fn skip(&mut self, bytes: usize) -> Result<Value, Error> {
        if self.data.len() - self.at < bytes {
            return fail("the .moc ends too early");
        }
        self.at += bytes;
        Ok(Value::Other)
    }

    fn content(&mut self, class: usize) -> Result<Value, Error> {
        Ok(match class {
            0 => Value::Nothing,
            1 | 50 | 51 | 60 | 134 => Value::Text(self.text()?),
            10 => self.skip(4)?,
            12 | 13 | 21 => self.skip(16)?,
            11 => self.skip(32)?,
            14 | 22 => self.skip(8)?,
            17 => self.skip(48)?,
            15 => {
                let n = self.count(1)?;
                Value::List((0..n).map(|_| self.object()).collect::<Result<_, _>>()?)
            }
            16 | 25 => Value::Ints(self.ints()?),
            26 => {
                let n = self.count(8)?;
                let all = (0..n).map(|_| Ok(f64::from_be_bytes(self.take()?) as f32));
                Value::Floats(all.collect::<Result<_, Error>>()?)
            }
            27 => Value::Floats(self.floats()?),
            65 => self.warp()?,
            66 => Value::Pivots(list(self.list()?, |v| match v {
                Value::Keys(k) => Some(k),
                _ => None,
            })?),
            67 => {
                let parameter = self.id()?;
                self.i32()?;
                let keys = self.float_object()?;
                Value::Keys(Keys { parameter, keys })
            }
            68 => self.rotation()?,
            69 => {
                let origin = [self.f32()?, self.f32()?];
                let scale = self.f32()?;
                // The second scale was never used.
                self.f32()?;
                let angle = self.f32()?;
                let reflect = match self.version {
                    10.. => [self.flag()?, self.flag()?],
                    _ => [false; 2],
                };
                Value::Joint(Joint {
                    origin,
                    scale,
                    angle,
                    reflect,
                })
            }
            70 => Value::Mesh(Box::new(self.mesh()?)),
            131 => {
                let [min, max, default] = [self.f32()?, self.f32()?, self.f32()?];
                let id = self.id()?;
                Value::Parameter(Parameter {
                    id,
                    min,
                    max,
                    default,
                })
            }
            133 => {
                let [bits] = self.take()?;
                let id = self.id()?;
                let deformers = list(self.list()?, |v| match v {
                    Value::Deformer(d) => Some(d),
                    _ => None,
                })?;
                let meshes = list(self.list()?, |v| match v {
                    Value::Mesh(m) => Some(*m),
                    _ => None,
                })?;
                Value::Part(Box::new(Part {
                    id,
                    locked: bits & 0x80 != 0,
                    visible: bits & 0x40 != 0,
                    deformers,
                    meshes,
                }))
            }
            136 => {
                let parameters = match self.object()? {
                    Value::Parameters(p) => p,
                    _ => return fail("the .moc has no parameters"),
                };
                let parts = self.list()?;
                let size = [self.i32()?, self.i32()?];
                Value::Model {
                    parameters,
                    parts,
                    size,
                }
            }
            137 => Value::Parameters(self.list()?),
            _ => {
                return fail(format!(
                    "the .moc has an object of the unknown class {class}"
                ));
            }
        })
    }

    fn warp(&mut self) -> Result<Value, Error> {
        let (id, parent) = (self.id()?, self.parent()?);
        let (rows, columns) = (self.i32()?, self.i32()?);
        if !(1..=1000).contains(&rows) || !(1..=1000).contains(&columns) {
            return fail(format!("{id} is a lattice of {columns} x {rows}"));
        }
        let keys = self.pivots()?;
        let forms = self.forms()?;
        let opacities = self.opacities(forms.len())?;
        let kind = Kind::Warp {
            columns: columns as usize,
            rows: rows as usize,
            forms,
        };
        Ok(Value::Deformer(Deformer {
            id,
            parent,
            keys,
            opacities,
            kind,
        }))
    }

    fn rotation(&mut self) -> Result<Value, Error> {
        let (id, parent, keys) = (self.id()?, self.parent()?, self.pivots()?);
        let forms = list(self.list()?, |v| match v {
            Value::Joint(j) => Some(j),
            _ => None,
        })?;
        let opacities = self.opacities(forms.len())?;
        Ok(Value::Deformer(Deformer {
            id,
            parent,
            keys,
            opacities,
            kind: Kind::Rotation(forms),
        }))
    }

    fn mesh(&mut self) -> Result<Mesh, Error> {
        let (id, parent, keys) = (self.id()?, self.parent()?, self.pivots()?);
        // An average that nobody needs.
        self.i32()?;
        let (orders, opacities) = (self.ints()?, self.floats()?);
        let masks = match self.version {
            11.. => match self.object()? {
                Value::Text(t) => {
                    let ids = t.split(',').map(str::trim).filter(|t| !t.is_empty());
                    ids.map(str::to_owned).collect()
                }
                _ => Vec::new(),
            },
            _ => Vec::new(),
        };
        let texture = self.i32()?;
        let (points, triangles) = (self.i32()?, self.i32()?);
        let Value::Ints(indices) = self.object()? else {
            return fail(format!("{id} has no triangles"));
        };
        let forms = self.forms()?;
        let uvs = self.float_object()?;
        let flags = match self.version {
            8.. => self.i32()?,
            _ => 0,
        };
        if flags & 1 != 0 {
            self.i32()?;
        }
        let indices: Option<Vec<usize>> = indices.iter().map(|i| (*i).try_into().ok()).collect();
        let indices = indices.unwrap_or_default();
        let same = |n: i32, k: usize, len: usize| usize::try_from(n).is_ok_and(|n| n * k == len);
        if !same(points, 2, uvs.len()) || !same(triangles, 3, indices.len()) {
            return fail(format!("{id} has another number of points than it says"));
        }
        Ok(Mesh {
            id,
            parent,
            keys,
            orders,
            opacities,
            forms,
            masks,
            // The old runtime does the same with numbers below zero.
            texture: usize::try_from(texture).unwrap_or(1),
            uvs,
            indices,
            composition: ((flags & 30) >> 1) as u8,
            culling: flags & 32 == 0,
        })
    }
}
