//! Models of Cubism 2: the `.moc` files of versions 7 to 11, and the projects
//! of its editor. Formats: `docs/reverse-engineering/22-cubism2-files.md`,
//! parts 1 and 5.

mod bytes;
mod project;

use std::fmt;

use bytes::{Bytes, Value};
pub use project::{Project, is_project};

/// The id that objects without a deformer name as their target.
pub const NO_PARENT: &str = "DST_BASE";

const END: i32 = -2_004_318_072;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error(pub String);

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

fn fail<T>(text: impl Into<String>) -> Result<T, Error> {
    Err(Error(text.into()))
}

#[derive(Debug, Clone, PartialEq)]
pub struct Model {
    pub version: u8,
    pub width: i32,
    pub height: i32,
    pub parameters: Vec<Parameter>,
    pub parts: Vec<Part>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Parameter {
    pub id: String,
    pub min: f32,
    pub max: f32,
    pub default: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Part {
    pub id: String,
    pub visible: bool,
    pub locked: bool,
    pub deformers: Vec<Deformer>,
    pub meshes: Vec<Mesh>,
}

/// The keys of one parameter on an object. The first one of an object runs
/// fastest through its forms.
#[derive(Debug, Clone, PartialEq)]
pub struct Keys {
    pub parameter: String,
    pub keys: Vec<f32>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Deformer {
    pub id: String,
    /// None on the canvas.
    pub parent: Option<String>,
    pub keys: Vec<Keys>,
    /// One for each form.
    pub opacities: Vec<f32>,
    pub kind: Kind,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    /// Points row by row, `(columns + 1) * (rows + 1)` pairs in each form.
    Warp {
        columns: usize,
        rows: usize,
        forms: Vec<Vec<f32>>,
    },
    Rotation(Vec<Joint>),
}

/// A form of a rotation deformer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Joint {
    pub origin: [f32; 2],
    pub scale: f32,
    /// In degrees.
    pub angle: f32,
    pub reflect: [bool; 2],
}

#[derive(Debug, Clone, PartialEq)]
pub struct Mesh {
    pub id: String,
    pub parent: Option<String>,
    pub keys: Vec<Keys>,
    /// One for each form, like the opacities and the points.
    pub orders: Vec<i32>,
    pub opacities: Vec<f32>,
    /// Pairs of x and y.
    pub forms: Vec<Vec<f32>>,
    /// Ids of the meshes that show where this one is seen.
    pub masks: Vec<String>,
    pub texture: usize,
    /// Pairs, 0 to 1, v downwards.
    pub uvs: Vec<f32>,
    /// Three for each triangle.
    pub indices: Vec<usize>,
    /// 0 normal, 1 add, 2 multiply; editors knew more.
    pub composition: u8,
    pub culling: bool,
}

impl Model {
    pub fn read(data: &[u8]) -> Result<Self, Error> {
        let (Some(b"moc"), Some(&version)) = (data.get(..3), data.get(3)) else {
            return fail("no .moc file");
        };
        if version > 11 {
            return fail(format!(
                "a .moc of version {version} is newer than Cubism 2"
            ));
        }
        let mut b = Bytes::new(&data[4..], version);
        let root = b.object()?;
        if version >= 8 && b.i32()? != END {
            return fail("the end mark of the .moc is missing");
        }
        let Value::Model {
            parameters,
            parts,
            size: [width, height],
        } = root
        else {
            return fail("the .moc holds no model");
        };
        let model = Model {
            version,
            width,
            height,
            parameters: list(parameters, |v| match v {
                Value::Parameter(p) => Some(p),
                _ => None,
            })?,
            parts: list(parts, |v| match v {
                Value::Part(p) => Some(*p),
                _ => None,
            })?,
        };
        model.check()?;
        Ok(model)
    }

    pub fn deformers(&self) -> impl Iterator<Item = &Deformer> {
        self.parts.iter().flat_map(|p| &p.deformers)
    }

    pub fn meshes(&self) -> impl Iterator<Item = &Mesh> {
        self.parts.iter().flat_map(|p| &p.meshes)
    }

    /// Everything has as many values as it says.
    fn check(&self) -> Result<(), Error> {
        let good = |v: &[f32]| v.iter().all(|v| v.is_finite());
        let count = |id: &str, keys: &[Keys]| -> Result<usize, Error> {
            let mut n = 1usize;
            for k in keys {
                let rising = k.keys.windows(2).all(|w| w[0] < w[1]);
                if k.keys.is_empty() || !rising || !good(&k.keys) {
                    return fail(format!("{id} has bad keys on {}", k.parameter));
                }
                n = n.saturating_mul(k.keys.len());
            }
            Ok(n)
        };
        if !(1..=100_000).contains(&self.width) || !(1..=100_000).contains(&self.height) {
            return fail(format!("a canvas of {} x {}", self.width, self.height));
        }
        for p in &self.parameters {
            if !good(&[p.min, p.max, p.default]) || p.min > p.max {
                return fail(format!("the parameter {} has a bad range", p.id));
            }
        }
        for d in self.deformers() {
            let n = count(&d.id, &d.keys)?;
            let fits = match &d.kind {
                Kind::Rotation(forms) => {
                    let all = |j: &Joint| good(&[j.origin[0], j.origin[1], j.scale, j.angle]);
                    forms.len() == n && forms.iter().all(all)
                }
                Kind::Warp {
                    columns,
                    rows,
                    forms,
                } => {
                    let points = 2 * (columns + 1) * (rows + 1);
                    forms.len() == n && forms.iter().all(|f| f.len() == points && good(f))
                }
            };
            if !fits || d.opacities.len() != n || !good(&d.opacities) {
                return fail(format!("the forms of {} do not fit its keys", d.id));
            }
        }
        for m in self.meshes() {
            let n = count(&m.id, &m.keys)?;
            let points = m.uvs.len();
            if m.forms.len() != n
                || m.orders.len() != n
                || m.opacities.len() != n
                || !good(&m.opacities)
                || !good(&m.uvs)
                || m.forms.iter().any(|f| f.len() != points || !good(f))
            {
                return fail(format!("the forms of {} do not fit its keys", m.id));
            }
            if m.indices.len() % 3 != 0 || m.indices.iter().any(|i| 2 * i >= points) {
                return fail(format!("the triangles of {} do not fit its points", m.id));
            }
        }
        Ok(())
    }
}

fn list<T>(all: Vec<Value>, one: impl Fn(Value) -> Option<T>) -> Result<Vec<T>, Error> {
    let all: Option<Vec<T>> = all.into_iter().map(one).collect();
    all.ok_or_else(|| Error("the .moc has something at the wrong place".into()))
}
