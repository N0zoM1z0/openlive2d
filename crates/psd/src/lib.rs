//! Layered pictures in the format of Photoshop: `.psd` and the large `.psb`.
//!
//! Only what a drawing for a model needs is kept: the tree of groups and
//! layers with their pixels, names, opacity, blend modes, clipping and masks.
//! Texts, shapes and smart objects are the pixels they are stored with.

mod read;
mod write;

use std::fmt;

pub use read::read;
pub use write::write;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    NotPsd,
    Truncated,
    /// Something this library does not read, by its name.
    Unsupported(String),
    Damaged(&'static str),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::NotPsd => f.write_str("not a PSD file"),
            Error::Truncated => f.write_str("the PSD file is truncated"),
            Error::Unsupported(what) => write!(f, "PSD files with {what} cannot be read"),
            Error::Damaged(what) => write!(f, "the PSD file is damaged: {what}"),
        }
    }
}

impl std::error::Error for Error {}

/// A picture somewhere on the canvas; it can reach beyond its borders.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Picture {
    pub x: i32,
    pub y: i32,
    pub width: usize,
    pub height: usize,
    /// Straight RGBA, 8 bits.
    pub pixels: Vec<[u8; 4]>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Content {
    /// Layers and groups, the front one first.
    Group(Vec<Layer>),
    Picture(Picture),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layer {
    pub name: String,
    /// The number the program gave this layer; it stays when the layer is
    /// renamed or moved.
    pub id: Option<u32>,
    pub visible: bool,
    pub opacity: u8,
    /// Four letters, such as `norm` and `mul `. Groups can have `pass`.
    pub blend: [u8; 4],
    /// Only seen where the layer below it is.
    pub clipping: bool,
    pub content: Content,
}

impl Layer {
    pub fn new(name: &str, content: Content) -> Self {
        Layer {
            name: name.to_owned(),
            id: None,
            visible: true,
            opacity: 255,
            blend: match content {
                Content::Group(_) => *b"pass",
                Content::Picture(_) => *b"norm",
            },
            clipping: false,
            content,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Document {
    pub width: usize,
    pub height: usize,
    /// The front one first.
    pub layers: Vec<Layer>,
    /// What was not read, for people.
    pub notes: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(x: i32, y: i32, width: usize, height: usize) -> Content {
        let pixel = |i: usize| {
            [
                i as u8,
                (i * 7) as u8,
                200,
                if i.is_multiple_of(5) { 0 } else { 255 },
            ]
        };
        Content::Picture(Picture {
            x,
            y,
            width,
            height,
            pixels: (0..width * height).map(pixel).collect(),
        })
    }

    fn sample() -> Document {
        let eye = Layer {
            id: Some(164),
            opacity: 128,
            blend: *b"mul ",
            clipping: true,
            ..Layer::new("目 L", picture(-3, 4, 20, 9))
        };
        let face = Layer {
            visible: false,
            ..Layer::new(
                "Face",
                Content::Group(vec![eye, Layer::new("Skin", picture(0, 0, 200, 3))]),
            )
        };
        Document {
            width: 64,
            height: 48,
            layers: vec![
                Layer::new("Front", picture(60, 40, 10, 10)),
                face,
                Layer::new("Empty", Content::Group(Vec::new())),
            ],
            notes: Vec::new(),
        }
    }

    #[test]
    fn what_is_written_is_read_again() {
        let d = sample();
        let file = write(&d);
        if let Ok(path) = std::env::var("L2D_WRITE") {
            std::fs::write(path, &file).unwrap();
        }
        assert_eq!(read(&file).unwrap(), d);
    }

    #[test]
    fn damaged_files_are_errors() {
        let file = write(&sample());
        for n in (0..file.len()).step_by(37) {
            // The merged picture at the end is not needed.
            let _ = read(&file[..n]);
        }
        assert_eq!(read(b"PNG?"), Err(Error::NotPsd));
        assert_eq!(read(&file[..60]), Err(Error::Truncated));
        for i in 0..file.len().min(1500) {
            let mut broken = file.clone();
            broken[i] ^= 0xff;
            let _ = read(&broken);
        }
    }
}
