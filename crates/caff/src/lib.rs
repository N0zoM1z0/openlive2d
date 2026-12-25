//! CAFF archives, the container of `.cmo3`, `.can3` and `.cabr` files.
//!
//! Layout: `docs/reverse-engineering/02-caff-container.md`.

use std::fmt;
use std::io::{Read, Write};

use flate2::{Compression, bufread::DeflateDecoder, write::DeflateEncoder};

const MAGIC: &[u8; 4] = b"CAFF";
const GUARD: [u8; 2] = [98, 99];
const NO_PREVIEW: u8 = 127;
/// Tag of the entry that holds the root document.
pub const TAG_MAIN_XML: &str = "main_xml";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    NotCaff,
    Truncated,
    Method(u8),
    Compressed(String),
    Text,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::NotCaff => f.write_str("not a CAFF archive"),
            Error::Truncated => f.write_str("the archive is truncated"),
            Error::Method(m) => write!(f, "unknown storage method {m}"),
            Error::Compressed(e) => write!(f, "damaged compressed entry: {e}"),
            Error::Text => f.write_str("an entry name is not UTF-8"),
        }
    }
}

impl std::error::Error for Error {}

/// How an entry body is stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    Raw,
    Fast,
    Small,
}

impl Method {
    fn code(self) -> u8 {
        match self {
            Method::Raw => 16,
            Method::Fast => 33,
            Method::Small => 37,
        }
    }

    fn from_code(code: u8) -> Result<Self, Error> {
        match code {
            16 => Ok(Method::Raw),
            33 => Ok(Method::Fast),
            37 => Ok(Method::Small),
            other => Err(Error::Method(other)),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub tag: String,
    pub method: Method,
    /// Whether the body is combined with the archive key.
    pub keyed: bool,
    pub data: Vec<u8>,
}

/// The preview image record of the header; its bytes are an ordinary entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Preview {
    pub format: u8,
    pub color: u8,
    pub width: u16,
    pub height: u16,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Archive {
    pub version: [u8; 3],
    pub format_id: [u8; 4],
    pub format_version: [u8; 3],
    /// 0 means not obfuscated.
    pub key: i32,
    pub preview: Option<Preview>,
    pub entries: Vec<Entry>,
}

impl Default for Archive {
    fn default() -> Self {
        Archive {
            version: [0; 3],
            format_id: *b"----",
            format_version: [0; 3],
            key: 0,
            preview: None,
            entries: Vec::new(),
        }
    }
}

/// The key widened to 64 bits the way the format defines it: the low half is
/// sign-extended before it is merged.
fn wide(key: i32) -> u64 {
    ((i64::from(key) << 32) | i64::from(key)) as u64
}

fn mask(data: &mut [u8], key: i32) {
    let k = key as u8;
    if k != 0 {
        data.iter_mut().for_each(|b| *b ^= k);
    }
}

struct Input<'a> {
    data: &'a [u8],
    pos: usize,
    key: i32,
}

impl<'a> Input<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], Error> {
        let end = self.pos.checked_add(n).ok_or(Error::Truncated)?;
        let s = self.data.get(self.pos..end).ok_or(Error::Truncated)?;
        self.pos = end;
        Ok(s)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N], Error> {
        Ok(self.take(N)?.try_into().expect("length checked"))
    }

    fn u8(&mut self) -> Result<u8, Error> {
        Ok(self.array::<1>()?[0] ^ self.key as u8)
    }

    fn u16(&mut self) -> Result<u16, Error> {
        Ok(u16::from_be_bytes(self.array()?) ^ self.key as u16)
    }

    fn i32(&mut self) -> Result<i32, Error> {
        Ok(i32::from_be_bytes(self.array()?) ^ self.key)
    }

    fn u64(&mut self) -> Result<u64, Error> {
        Ok(u64::from_be_bytes(self.array()?) ^ wide(self.key))
    }

    fn string(&mut self) -> Result<String, Error> {
        let mut len = 0usize;
        loop {
            let c = self.u8()?;
            len = len.checked_mul(128).ok_or(Error::Truncated)? | usize::from(c & 0x7F);
            if c & 0x80 == 0 {
                break;
            }
        }
        let mut bytes = self.take(len)?.to_vec();
        mask(&mut bytes, self.key);
        String::from_utf8(bytes).map_err(|_| Error::Text)
    }
}

/// Begins the part behind the data: checksum, packed and unpacked size. The
/// reference refuses archives without it.
const DESCRIPTOR: &[u8; 4] = b"PK\x07\x08";

/// A single streamed zip member: local header without sizes, deflate data, then
/// the sizes.
fn inflate(data: &[u8]) -> Result<Vec<u8>, Error> {
    let bad = |m: &str| Error::Compressed(m.to_owned());
    if data.len() < 30 || &data[..4] != b"PK\x03\x04" {
        return Err(bad("no zip local header"));
    }
    let at = |i: usize| usize::from(u16::from_le_bytes([data[i], data[i + 1]]));
    let body = data.get(30 + at(26) + at(28)..).ok_or(Error::Truncated)?;
    let mut out = Vec::with_capacity(body.len().saturating_mul(4));
    let mut decoder = DeflateDecoder::new(body);
    decoder
        .read_to_end(&mut out)
        .map_err(|e| bad(&e.to_string()))?;
    let packed = decoder.total_in();
    let end = body.get(packed as usize..).unwrap_or_default();
    let words = end
        .strip_prefix(DESCRIPTOR)
        .and_then(|w| w.first_chunk::<12>());
    let Some(words) = words else {
        return Err(bad("the checksum behind the data is missing"));
    };
    let word = |i: usize| u32::from_le_bytes([words[i], words[i + 1], words[i + 2], words[i + 3]]);
    if word(0) != crc32fast::hash(&out) || word(4) != packed as u32 || word(8) != out.len() as u32 {
        return Err(bad("the checksum is wrong"));
    }
    Ok(out)
}

fn deflate(data: &[u8], level: u32) -> Vec<u8> {
    // Version 2.0, flags: UTF-8 name and sizes in the trailing descriptor,
    // method deflate; no time stamp, so equal input gives equal output.
    let mut out = b"PK\x03\x04\x14\x00\x08\x08\x08\x00".to_vec();
    out.extend_from_slice(&[0, 0, 0x21, 0]); // 1980-01-01 00:00
    out.extend_from_slice(&[0; 12]);
    out.extend_from_slice(&[8, 0, 0, 0]);
    out.extend_from_slice(b"contents");
    let header = out.len();
    let mut enc = DeflateEncoder::new(out, Compression::new(level));
    enc.write_all(data).expect("writing to memory");
    let mut out = enc.finish().expect("writing to memory");
    let packed = (out.len() - header) as u32;
    out.extend_from_slice(DESCRIPTOR);
    for v in [crc32fast::hash(data), packed, data.len() as u32] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out
}

impl Archive {
    pub fn read(data: &[u8]) -> Result<Self, Error> {
        let mut r = Input {
            data,
            pos: 0,
            key: 0,
        };
        if r.take(4).map_err(|_| Error::NotCaff)? != MAGIC {
            return Err(Error::NotCaff);
        }
        let version = r.array()?;
        let format_id = r.array()?;
        let format_version = r.array()?;
        let key = r.i32()?;
        r.take(8)?;
        let (format, color) = (r.u8()?, r.u8()?);
        r.take(2)?;
        let (width, height) = (r.u16()?, r.u16()?);
        r.take(8 + 4 + 8)?; // position and size repeat the preview entry's
        let preview = (format != NO_PREVIEW).then_some(Preview {
            format,
            color,
            width,
            height,
        });
        r.key = key;
        let count = r.i32()?;
        let mut entries = Vec::new();
        for _ in 0..count.max(0) {
            let (name, tag) = (r.string()?, r.string()?);
            let start = usize::try_from(r.u64()?).map_err(|_| Error::Truncated)?;
            let size = usize::try_from(r.i32()?).map_err(|_| Error::Truncated)?;
            let keyed = r.u8()? != 0;
            let method = Method::from_code(r.u8()?)?;
            r.take(8)?;
            let end = start.checked_add(size).ok_or(Error::Truncated)?;
            let mut body = data.get(start..end).ok_or(Error::Truncated)?.to_vec();
            if keyed {
                mask(&mut body, key);
            }
            let data = if method == Method::Raw {
                body
            } else {
                inflate(&body)?
            };
            entries.push(Entry {
                name,
                tag,
                method,
                keyed,
                data,
            });
        }
        Ok(Archive {
            version,
            format_id,
            format_version,
            key,
            preview,
            entries,
        })
    }

    pub fn write(&self) -> Vec<u8> {
        let bodies: Vec<Vec<u8>> = self
            .entries
            .iter()
            .map(|e| {
                let mut b = match e.method {
                    Method::Raw => e.data.clone(),
                    Method::Fast => deflate(&e.data, 1),
                    Method::Small => deflate(&e.data, 5),
                };
                if e.keyed {
                    mask(&mut b, self.key);
                }
                b
            })
            .collect();
        let table: usize = self
            .entries
            .iter()
            .map(|e| {
                [&e.name, &e.tag]
                    .iter()
                    .map(|s| len_bytes(s.len()).len() + s.len())
                    .sum::<usize>()
                    + 22
            })
            .sum();
        let mut start = 54 + 4 + table;
        let positions: Vec<usize> = bodies
            .iter()
            .map(|b| {
                let at = start;
                start += b.len();
                at
            })
            .collect();

        let mut out = Vec::with_capacity(start + 2);
        out.extend_from_slice(MAGIC);
        out.extend_from_slice(&self.version);
        out.extend_from_slice(&self.format_id);
        out.extend_from_slice(&self.format_version);
        out.extend_from_slice(&self.key.to_be_bytes());
        out.extend_from_slice(&[0; 8]);
        let shown = self.preview.and_then(|p| {
            let i = self.entries.iter().position(|e| e.tag == "preview")?;
            Some((p, positions[i] as u64, bodies[i].len() as u32))
        });
        let (p, at, size) = shown.unwrap_or((
            Preview {
                format: NO_PREVIEW,
                color: NO_PREVIEW,
                width: 0,
                height: 0,
            },
            0,
            0,
        ));
        out.extend_from_slice(&[p.format, p.color, 0, 0]);
        out.extend_from_slice(&p.width.to_be_bytes());
        out.extend_from_slice(&p.height.to_be_bytes());
        out.extend_from_slice(&at.to_be_bytes());
        out.extend_from_slice(&size.to_be_bytes());
        out.extend_from_slice(&[0; 8]);

        let key = self.key;
        out.extend_from_slice(&(self.entries.len() as i32 ^ key).to_be_bytes());
        for ((e, body), &at) in self.entries.iter().zip(&bodies).zip(&positions) {
            for s in [&e.name, &e.tag] {
                let from = out.len();
                out.extend(len_bytes(s.len()));
                out.extend_from_slice(s.as_bytes());
                mask(&mut out[from..], key);
            }
            out.extend_from_slice(&(at as u64 ^ wide(key)).to_be_bytes());
            out.extend_from_slice(&(body.len() as i32 ^ key).to_be_bytes());
            out.push(u8::from(e.keyed) ^ key as u8);
            out.push(e.method.code() ^ key as u8);
            out.extend_from_slice(&[0; 8]);
        }
        bodies.iter().for_each(|b| out.extend_from_slice(b));
        out.extend_from_slice(&GUARD);
        out
    }

    pub fn get(&self, name: &str) -> Option<&Entry> {
        self.entries.iter().find(|e| e.name == name)
    }

    /// The root document.
    pub fn main_xml(&self) -> Option<&Entry> {
        self.entries.iter().find(|e| e.tag == TAG_MAIN_XML)
    }
}

/// A length in base-128 groups, most significant first.
fn len_bytes(mut n: usize) -> Vec<u8> {
    let mut out = vec![(n & 0x7F) as u8];
    n >>= 7;
    while n > 0 {
        out.push((n & 0x7F) as u8 | 0x80);
        n >>= 7;
    }
    out.reverse();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(key: i32) -> Archive {
        let entry = |name: &str, tag: &str, method, n: usize| Entry {
            name: name.into(),
            tag: tag.into(),
            method,
            keyed: key != 0,
            data: format!("body of {name} ").repeat(n).into_bytes(),
        };
        Archive {
            key,
            entries: vec![
                entry("a.png", "", Method::Raw, 3),
                entry(&format!("日本{}", "x".repeat(150)), "", Method::Fast, 400),
                entry("main.xml", TAG_MAIN_XML, Method::Small, 400),
                entry("empty", "", Method::Raw, 0),
            ],
            ..Archive::default()
        }
    }

    #[test]
    fn archives_read_back_for_every_key_sign() {
        for key in [0, 0x0A21_6F15, 0xF8BF_5DA2u32 as i32, i32::MIN + 1] {
            let a = sample(key);
            let bytes = a.write();
            assert_eq!(Archive::read(&bytes).unwrap(), a, "key {key:#x}");
            assert_eq!(bytes[bytes.len() - 2..], GUARD);
        }
    }

    #[test]
    fn a_negative_key_fills_the_upper_half() {
        assert_eq!(wide(1), 0x0000_0001_0000_0001);
        assert_eq!(wide(-2), 0xFFFF_FFFF_FFFF_FFFE);
    }

    #[test]
    fn damaged_input_is_an_error() {
        let bytes = sample(77).write();
        assert_eq!(Archive::read(b"PK").unwrap_err(), Error::NotCaff);
        for cut in [5, 40, 60, bytes.len() / 2] {
            assert!(Archive::read(&bytes[..cut]).is_err(), "cut at {cut}");
        }
    }
}
