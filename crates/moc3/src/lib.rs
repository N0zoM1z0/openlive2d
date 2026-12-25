//! moc3 files: the compiled model format of Cubism runtimes, versions 1 to 6.
//!
//! [`Moc3`] is the file as typed arrays. The layout is described in
//! `docs/reverse-engineering/04-moc3.md`.

mod sections;

use std::fmt;

pub use sections::{Count, Kind, SECTIONS, Sec, section_count};

const MAGIC: &[u8; 4] = b"MOC3";
const HEADER: usize = 64;
const ALIGN: usize = 64;
const ID: usize = 64;
pub const LATEST_VERSION: u8 = 6;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    NotMoc3,
    Version(u8),
    Truncated {
        section: usize,
    },
    Count {
        index: usize,
        value: i32,
    },
    Id {
        section: usize,
    },
    Length {
        section: usize,
        expected: usize,
        found: usize,
    },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = |s: &usize| {
            SECTIONS
                .get(*s)
                .map_or("?".into(), |s| format!("{:?}", s.0))
        };
        match self {
            Error::NotMoc3 => f.write_str("not a moc3 file"),
            Error::Version(v) => write!(f, "moc3 version {v} is not supported"),
            Error::Truncated { section } => write!(f, "section {} is truncated", name(section)),
            Error::Count { index, value } => write!(f, "count {index} is {value}"),
            Error::Id { section } => write!(f, "section {} has a damaged id", name(section)),
            Error::Length {
                section,
                expected,
                found,
            } => {
                write!(
                    f,
                    "section {} has {found} values instead of {expected}",
                    name(section)
                )
            }
        }
    }
}

impl std::error::Error for Error {}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Canvas {
    pub pixels_per_unit: f32,
    pub origin_x: f32,
    pub origin_y: f32,
    pub width: f32,
    pub height: f32,
    pub flags: u8,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Array {
    /// Runtime room; only its length matters.
    Pointers(usize),
    Ids(Vec<String>),
    I32(Vec<i32>),
    F32(Vec<f32>),
    I16(Vec<i16>),
    U8(Vec<u8>),
}

impl Array {
    fn empty(kind: Kind) -> Self {
        match kind {
            Kind::Counts | Kind::Canvas | Kind::Pointers => Array::Pointers(0),
            Kind::Ids => Array::Ids(Vec::new()),
            Kind::I32 => Array::I32(Vec::new()),
            Kind::F32 => Array::F32(Vec::new()),
            Kind::I16 => Array::I16(Vec::new()),
            Kind::U8 => Array::U8(Vec::new()),
        }
    }

    pub fn len(&self) -> usize {
        match self {
            Array::Pointers(n) => *n,
            Array::Ids(v) => v.len(),
            Array::I32(v) => v.len(),
            Array::F32(v) => v.len(),
            Array::I16(v) => v.len(),
            Array::U8(v) => v.len(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Moc3 {
    pub version: u8,
    pub canvas: Canvas,
    counts: Vec<usize>,
    arrays: Vec<Array>,
}

/// Offset table entries, and the size of the zeroed runtime area behind them.
fn table(version: u8) -> (usize, usize) {
    if version >= 6 {
        (480, 3840)
    } else {
        (160, 1280)
    }
}

fn counts_size(version: u8) -> usize {
    if version >= 5 { 256 } else { 128 }
}

fn aligned(n: usize) -> usize {
    n.next_multiple_of(ALIGN)
}

impl Moc3 {
    pub fn new(version: u8, canvas: Canvas) -> Result<Self, Error> {
        if !(1..=LATEST_VERSION).contains(&version) {
            return Err(Error::Version(version));
        }
        let arrays = SECTIONS[..section_count(version)]
            .iter()
            .map(|s| Array::empty(s.2))
            .collect();
        Ok(Moc3 {
            version,
            canvas,
            counts: vec![0; Count::stored(version)],
            arrays,
        })
    }

    /// The version byte, if this is a moc3 file.
    pub fn version_of(data: &[u8]) -> Option<u8> {
        (data.len() >= HEADER && &data[..4] == MAGIC).then(|| data[4])
    }

    pub fn read(data: &[u8]) -> Result<Self, Error> {
        let version = Self::version_of(data).ok_or(Error::NotMoc3)?;
        let big = data[5] != 0;
        let mut moc = Self::new(version, Canvas::default())?;
        let bytes = |section: usize, at: usize, len: usize| {
            at.checked_add(len)
                .and_then(|end| data.get(at..end))
                .ok_or(Error::Truncated { section })
        };
        let word = |b: &[u8]| {
            let b: [u8; 4] = b.try_into().expect("four bytes");
            if big {
                u32::from_be_bytes(b)
            } else {
                u32::from_le_bytes(b)
            }
        };
        let words = |b: &[u8]| b.chunks_exact(4).map(word).collect::<Vec<u32>>();
        let offsets = words(bytes(0, HEADER, moc.arrays.len() * 4)?);

        for (index, v) in words(bytes(0, offsets[0] as usize, moc.counts.len() * 4)?)
            .into_iter()
            .enumerate()
        {
            // No array can have more elements than the file has bytes.
            if v as usize > data.len() {
                return Err(Error::Count {
                    index,
                    value: v as i32,
                });
            }
            moc.counts[index] = v as usize;
        }
        let c = bytes(1, offsets[1] as usize, 21)?;
        let f = |i: usize| f32::from_bits(word(&c[i * 4..i * 4 + 4]));
        moc.canvas = Canvas {
            pixels_per_unit: f(0),
            origin_x: f(1),
            origin_y: f(2),
            width: f(3),
            height: f(4),
            flags: c[20],
        };
        for (i, &(_, _, kind, count)) in SECTIONS[..moc.arrays.len()].iter().enumerate().skip(2) {
            let n = moc.counts[count as usize];
            let part = |size: usize| bytes(i, offsets[i] as usize, n * size);
            moc.arrays[i] = match kind {
                Kind::Counts | Kind::Canvas => continue,
                Kind::Pointers => Array::Pointers(n),
                Kind::Ids => Array::Ids(
                    part(ID)?
                        .chunks_exact(ID)
                        .map(|b| {
                            let end = b.iter().position(|&c| c == 0).unwrap_or(ID);
                            String::from_utf8(b[..end].to_vec())
                        })
                        .collect::<Result<_, _>>()
                        .map_err(|_| Error::Id { section: i })?,
                ),
                Kind::I32 => Array::I32(words(part(4)?).into_iter().map(|v| v as i32).collect()),
                Kind::F32 => Array::F32(words(part(4)?).into_iter().map(f32::from_bits).collect()),
                Kind::I16 => Array::I16(
                    part(2)?
                        .chunks_exact(2)
                        .map(|b| {
                            let b = [b[0], b[1]];
                            if big {
                                i16::from_be_bytes(b)
                            } else {
                                i16::from_le_bytes(b)
                            }
                        })
                        .collect(),
                ),
                Kind::U8 => Array::U8(part(1)?.to_vec()),
            };
        }
        Ok(moc)
    }

    /// The file, little-endian.
    pub fn write(&self) -> Result<Vec<u8>, Error> {
        let (slots, room) = table(self.version);
        let base = HEADER + slots * 4 + room;
        let mut out = vec![0; base];
        out[..4].copy_from_slice(MAGIC);
        out[4] = self.version;
        for (i, (&(_, _, kind, count), array)) in SECTIONS.iter().zip(&self.arrays).enumerate() {
            // Ids follow the section before them without a gap.
            if kind != Kind::Ids {
                out.resize(aligned(out.len()), 0);
            }
            let at = out.len();
            out[HEADER + i * 4..HEADER + i * 4 + 4].copy_from_slice(&(at as u32).to_le_bytes());
            let expected = self.counts[count as usize];
            if i > 1 && array.len() != expected {
                return Err(Error::Length {
                    section: i,
                    expected,
                    found: array.len(),
                });
            }
            match (kind, array) {
                (Kind::Counts, _) => {
                    self.counts
                        .iter()
                        .for_each(|&c| out.extend((c as u32).to_le_bytes()));
                    out.resize(at + counts_size(self.version), 0);
                }
                (Kind::Canvas, _) => {
                    let c = &self.canvas;
                    for v in [c.pixels_per_unit, c.origin_x, c.origin_y, c.width, c.height] {
                        out.extend(v.to_le_bytes());
                    }
                    out.push(c.flags);
                    out.resize(at + 64, 0);
                }
                (_, Array::Pointers(n)) => out.resize(at + n * 8, 0),
                (_, Array::Ids(v)) => {
                    for (n, id) in v.iter().enumerate() {
                        if id.len() >= ID {
                            return Err(Error::Id { section: i });
                        }
                        out.extend_from_slice(id.as_bytes());
                        out.resize(at + (n + 1) * ID, 0);
                    }
                }
                (_, Array::I32(v)) => v.iter().for_each(|x| out.extend(x.to_le_bytes())),
                (_, Array::F32(v)) => v.iter().for_each(|x| out.extend(x.to_le_bytes())),
                (_, Array::I16(v)) => v.iter().for_each(|x| out.extend(x.to_le_bytes())),
                (_, Array::U8(v)) => out.extend_from_slice(v),
            }
        }
        out.resize(aligned(out.len()), 0);
        Ok(out)
    }

    pub fn count(&self, count: Count) -> usize {
        self.counts.get(count as usize).copied().unwrap_or(0)
    }

    pub fn has(&self, sec: Sec) -> bool {
        (sec as usize) < self.arrays.len()
    }

    /// Replace a section. Sections that share a count must be set together;
    /// [`Moc3::write`] checks that their lengths agree.
    pub fn set(&mut self, sec: Sec, array: Array) {
        let count = SECTIONS[sec as usize].3;
        self.counts[count as usize] = array.len();
        self.arrays[sec as usize] = array;
    }

    /// Integers of a section; empty when this version does not have it.
    pub fn i32(&self, sec: Sec) -> &[i32] {
        match self.arrays.get(sec as usize) {
            Some(Array::I32(v)) => v,
            _ => &[],
        }
    }

    pub fn f32(&self, sec: Sec) -> &[f32] {
        match self.arrays.get(sec as usize) {
            Some(Array::F32(v)) => v,
            _ => &[],
        }
    }

    pub fn i16(&self, sec: Sec) -> &[i16] {
        match self.arrays.get(sec as usize) {
            Some(Array::I16(v)) => v,
            _ => &[],
        }
    }

    pub fn u8(&self, sec: Sec) -> &[u8] {
        match self.arrays.get(sec as usize) {
            Some(Array::U8(v)) => v,
            _ => &[],
        }
    }

    pub fn ids(&self, sec: Sec) -> &[String] {
        match self.arrays.get(sec as usize) {
            Some(Array::Ids(v)) => v,
            _ => &[],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_section_table_is_in_file_order() {
        for (i, s) in SECTIONS.iter().enumerate() {
            assert_eq!(s.0 as usize, i);
        }
        assert!(SECTIONS.windows(2).all(|w| w[0].1 <= w[1].1));
        // Numbers of sections per version, from the reference's exporter.
        assert_eq!(
            [1, 2, 3, 4, 5, 6].map(section_count),
            [101, 102, 102, 137, 152, 167]
        );
    }

    #[test]
    fn files_read_back_for_every_version() {
        for version in 1..=LATEST_VERSION {
            let canvas = Canvas {
                pixels_per_unit: 100.0,
                width: 20.0,
                height: 30.0,
                ..Canvas::default()
            };
            let mut m = Moc3::new(version, canvas).unwrap();
            for &(sec, since, kind, count) in &SECTIONS[2..] {
                if since > version {
                    break;
                }
                let n = count as usize % 4;
                m.set(
                    sec,
                    match kind {
                        Kind::Ids => Array::Ids((0..n).map(|i| format!("Id{i}")).collect()),
                        Kind::I32 => Array::I32((0..n as i32).collect()),
                        Kind::F32 => Array::F32((0..n).map(|i| i as f32 / 3.0).collect()),
                        Kind::I16 => Array::I16((0..n as i16).collect()),
                        Kind::U8 => Array::U8((0..n as u8).collect()),
                        _ => Array::Pointers(n),
                    },
                );
            }
            let bytes = m.write().unwrap();
            assert_eq!(bytes.len() % 64, 0);
            assert_eq!(Moc3::read(&bytes).unwrap(), m, "version {version}");
        }
    }

    #[test]
    fn damaged_files_are_errors() {
        let bytes = Moc3::new(3, Canvas::default()).unwrap().write().unwrap();
        assert_eq!(Moc3::read(&bytes[..40]), Err(Error::NotMoc3));
        assert!(Moc3::read(&bytes[..700]).is_err());
        let mut b = bytes.clone();
        b[4] = 9;
        assert_eq!(Moc3::read(&b), Err(Error::Version(9)));
        let mut b = bytes;
        b[1984..1988].copy_from_slice(&(-1i32).to_le_bytes());
        assert!(matches!(Moc3::read(&b), Err(Error::Count { index: 0, .. })));
    }

    #[test]
    fn arrays_of_different_length_are_refused() {
        let mut m = Moc3::new(1, Canvas::default()).unwrap();
        m.set(Sec::PartId, Array::Ids(vec!["A".into()]));
        assert!(matches!(m.write(), Err(Error::Length { .. })));
    }
}
