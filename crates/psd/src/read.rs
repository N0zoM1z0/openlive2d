use std::io::Read;

use flate2::read::ZlibDecoder;

use crate::{Content, Document, Error, Layer, Picture};

/// Larger pictures are damaged files.
const MOST_PIXELS: usize = 1 << 28;

#[derive(Clone, Copy)]
struct Input<'a> {
    data: &'a [u8],
}

impl<'a> Input<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], Error> {
        let (a, b) = self.data.split_at_checked(n).ok_or(Error::Truncated)?;
        self.data = b;
        Ok(a)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N], Error> {
        let (a, b) = self.data.split_first_chunk().ok_or(Error::Truncated)?;
        self.data = b;
        Ok(*a)
    }

    fn u8(&mut self) -> Result<u8, Error> {
        Ok(self.array::<1>()?[0])
    }

    fn u16(&mut self) -> Result<u16, Error> {
        Ok(u16::from_be_bytes(self.array()?))
    }

    fn i16(&mut self) -> Result<i16, Error> {
        Ok(i16::from_be_bytes(self.array()?))
    }

    fn u32(&mut self) -> Result<u32, Error> {
        Ok(u32::from_be_bytes(self.array()?))
    }

    fn i32(&mut self) -> Result<i32, Error> {
        Ok(i32::from_be_bytes(self.array()?))
    }

    /// Lengths are wider in large files.
    fn length(&mut self, large: bool) -> Result<usize, Error> {
        if large {
            let n = u64::from_be_bytes(self.array()?);
            return usize::try_from(n).map_err(|_| Error::Truncated);
        }
        Ok(self.u32()? as usize)
    }

    fn part(&mut self, n: usize) -> Result<Input<'a>, Error> {
        Ok(Input {
            data: self.take(n)?,
        })
    }
}

struct Format {
    /// `.psb`
    large: bool,
    /// Bytes per channel of a pixel.
    bytes: usize,
    gray: bool,
}

#[derive(Default)]
struct Mask {
    rect: [i32; 4],
    outside: u8,
    disabled: bool,
}

struct Record {
    /// Top, left, bottom, right.
    rect: [i32; 4],
    channels: Vec<(i16, usize)>,
    mask: Option<Mask>,
    layer: Layer,
    section: u32,
}

fn size([top, left, bottom, right]: [i32; 4]) -> Result<(usize, usize), Error> {
    let side = |a: i32, b: i32| usize::try_from(i64::from(b) - i64::from(a)).unwrap_or(0);
    let (w, h) = (side(left, right), side(top, bottom));
    match w.checked_mul(h) {
        Some(n) if n <= MOST_PIXELS => Ok((w, h)),
        _ => Err(Error::Damaged("a layer is too large")),
    }
}

pub fn read(data: &[u8]) -> Result<Document, Error> {
    let mut r = Input { data };
    if data.len() < 4 || r.take(4)? != b"8BPS" {
        return Err(Error::NotPsd);
    }
    let large = match r.u16()? {
        1 => false,
        2 => true,
        _ => return Err(Error::NotPsd),
    };
    r.take(6 + 2)?;
    let (height, width) = (r.u32()? as usize, r.u32()? as usize);
    let depth = r.u16()?;
    let mode = r.u16()?;
    let format = Format {
        large,
        bytes: match depth {
            8 => 1,
            16 => 2,
            n => return Err(Error::Unsupported(format!("{n} bits per channel"))),
        },
        gray: match mode {
            3 => false,
            1 => true,
            0 => return Err(Error::Unsupported("black and white pixels".into())),
            2 => return Err(Error::Unsupported("a color table".into())),
            4 => return Err(Error::Unsupported("CMYK colors; convert it to RGB".into())),
            _ => return Err(Error::Unsupported("other colors than RGB".into())),
        },
    };
    // The color table and the resources are of no use here.
    for _ in 0..2 {
        let n = r.u32()? as usize;
        r.take(n)?;
    }
    let mut doc = Document {
        width,
        height,
        ..Document::default()
    };
    let n = r.length(large)?;
    let mut section = r.part(n)?;
    if section.data.is_empty() {
        return Ok(doc);
    }
    let n = section.length(large)?;
    let mut info = section.part(n)?;
    if !info.data.is_empty() {
        doc.layers = layers(&mut info, &format, &mut doc.notes)?;
    }
    if doc.layers.is_empty() && section.data.len() >= 4 {
        // Files with 16 bits keep their layers in a block behind the rest.
        let n = section.u32()? as usize;
        section.take(n.min(section.data.len()))?;
        while let Some((key, body)) = block(&mut section, large)? {
            if matches!(&key, b"Lr16" | b"Layr") {
                let mut info = Input { data: body };
                doc.layers = layers(&mut info, &format, &mut doc.notes)?;
            }
        }
    }
    Ok(doc)
}

type Block<'a> = ([u8; 4], &'a [u8]);

/// The next block of extra data, or nothing at the end.
fn block<'a>(r: &mut Input<'a>, large: bool) -> Result<Option<Block<'a>>, Error> {
    // Some blocks are followed by up to three bytes that nobody counts.
    for _ in 0..4 {
        match r.data {
            [b'8', b'B', b'I', b'M', ..] | [b'8', b'B', b'6', b'4', ..] => break,
            [] => return Ok(None),
            _ => _ = r.take(1)?,
        }
    }
    if r.data.len() < 12 || !r.data.starts_with(b"8B") {
        return Ok(None);
    }
    r.take(4)?;
    let key: [u8; 4] = r.array()?;
    // These have wide lengths in large files.
    let wide = [
        b"LMsk", b"Lr16", b"Lr32", b"Layr", b"Mt16", b"Mt32", b"Mtrn", b"Alph", b"FMsk", b"lnk2",
        b"FEid", b"FXid", b"PxSD",
    ];
    let n = r.length(large && wide.contains(&&key))?;
    let body = r.take(n)?;
    r.take((n % 2).min(r.data.len()))?;
    Ok(Some((key, body)))
}

fn layers(r: &mut Input, format: &Format, notes: &mut Vec<String>) -> Result<Vec<Layer>, Error> {
    let count = r.i16()?.unsigned_abs();
    let mut records = Vec::new();
    for _ in 0..count {
        records.push(record(r, format)?);
    }
    // Groups end before they begin, because the file goes from back to front.
    let mut open: Vec<Vec<Layer>> = vec![Vec::new()];
    for mut rec in records {
        let picture = pixels(r, format, &rec, notes)?;
        match rec.section {
            3 => open.push(Vec::new()),
            1 | 2 => {
                let mut inside = open.pop().unwrap_or_default();
                if open.is_empty() {
                    open.push(Vec::new());
                }
                inside.reverse();
                rec.layer.content = Content::Group(inside);
                if rec.mask.is_some() {
                    notes.push(format!(
                        "the mask of the group {} is not used",
                        rec.layer.name
                    ));
                }
                open.last_mut().expect("not empty").push(rec.layer);
            }
            _ => {
                let Some(picture) = picture else { continue };
                rec.layer.content = Content::Picture(picture);
                open.last_mut().expect("not empty").push(rec.layer);
            }
        }
    }
    // Groups that were never closed: keep what is in them.
    let mut all: Vec<Layer> = open.into_iter().flatten().collect();
    all.reverse();
    Ok(all)
}

fn rect(r: &mut Input) -> Result<[i32; 4], Error> {
    Ok([r.i32()?, r.i32()?, r.i32()?, r.i32()?])
}

fn record(r: &mut Input, format: &Format) -> Result<Record, Error> {
    let rect_ = rect(r)?;
    let count = r.u16()?;
    if count > 56 {
        return Err(Error::Damaged("a layer has too many channels"));
    }
    let mut channels = Vec::new();
    for _ in 0..count {
        channels.push((r.i16()?, r.length(format.large)?));
    }
    if r.take(4)? != b"8BIM" {
        return Err(Error::Damaged("a layer has no blend mode"));
    }
    let blend = r.array()?;
    let opacity = r.u8()?;
    let clipping = r.u8()? != 0;
    let flags = r.u8()?;
    r.u8()?;
    let n = r.u32()? as usize;
    let mut extra = r.part(n)?;

    let n = extra.u32()? as usize;
    let mut m = extra.part(n)?;
    let mask = if m.data.len() >= 18 {
        let rect = rect(&mut m)?;
        Some(Mask {
            rect,
            outside: m.u8()?,
            disabled: m.u8()? & 2 != 0,
        })
    } else {
        None
    };
    let n = extra.u32()? as usize;
    extra.take(n)?;
    // The short name fills a multiple of four bytes with its length.
    let n = extra.u8()? as usize;
    let short = extra.take(n)?;
    extra.take(((4 - (n + 1) % 4) % 4).min(extra.data.len()))?;
    let mut layer = Layer {
        id: None,
        visible: flags & 2 == 0,
        opacity,
        blend,
        clipping,
        ..Layer::new(
            &String::from_utf8_lossy(short),
            Content::Picture(Picture::default()),
        )
    };
    let mut section = 0;
    while let Some((key, body)) = block(&mut extra, format.large)? {
        let mut b = Input { data: body };
        match &key {
            b"luni" => {
                let n = b.u32()? as usize;
                let text = b.take((2 * n).min(b.data.len()))?.chunks_exact(2);
                let units: Vec<u16> = text.map(|c| u16::from_be_bytes([c[0], c[1]])).collect();
                layer.name = String::from_utf16_lossy(&units);
            }
            b"lyid" => layer.id = Some(b.u32()?),
            b"lsct" | b"lsdk" => {
                section = b.u32()?;
                if b.data.len() >= 8 && b.take(4)? == b"8BIM" {
                    layer.blend = b.array()?;
                }
            }
            _ => {}
        }
    }
    layer.name.retain(|c| !c.is_control());
    Ok(Record {
        rect: rect_,
        channels,
        mask,
        layer,
        section,
    })
}

/// The picture of a layer; nothing for layers without pixels.
fn pixels(
    r: &mut Input,
    format: &Format,
    rec: &Record,
    notes: &mut Vec<String>,
) -> Result<Option<Picture>, Error> {
    let (width, height) = size(rec.rect)?;
    let name = &rec.layer.name;
    let mut out = Vec::new();
    let mut mask = None;
    let mut seen = [false; 3];
    for (id, n) in &rec.channels {
        let mut data = r.part(*n)?;
        let shown = rec.mask.as_ref().filter(|m| !m.disabled);
        let (w, h) = match (id, shown) {
            (-2, Some(m)) => size(m.rect)?,
            (-1..=2, _) => (width, height),
            _ => continue,
        };
        if w == 0 || h == 0 || data.data.len() < 2 {
            continue;
        }
        let plane = channel(&mut data, format, w, h)?;
        if *id == -2 {
            mask = Some(plane);
            continue;
        }
        if out.is_empty() {
            out = vec![[0, 0, 0, 255]; width * height];
        }
        let to: &[usize] = match (id, format.gray) {
            (-1, _) => &[3],
            (0, true) => &[0, 1, 2],
            (_, true) => continue,
            (0, _) => &[0],
            (1, _) => &[1],
            _ => &[2],
        };
        if let Ok(id) = usize::try_from(*id) {
            seen[id] = true;
        }
        for (p, v) in out.iter_mut().zip(plane) {
            to.iter().for_each(|c| p[*c] = v);
        }
    }
    if rec.section != 0 || width == 0 || height == 0 {
        return Ok(None);
    }
    if !(seen[0] && (format.gray || seen[1] && seen[2])) {
        notes.push(format!("the layer {name} has no colors and is left out"));
        return Ok(None);
    }
    if let Some(m) = rec.mask.as_ref().filter(|m| !m.disabled) {
        let [top, left, ..] = m.rect;
        let (w, h) = size(m.rect)?;
        let inside = |v: i64, n: usize| usize::try_from(v).ok().filter(|v| *v < n);
        for (i, p) in out.iter_mut().enumerate() {
            let x = i64::from(rec.rect[1]) + (i % width) as i64 - i64::from(left);
            let y = i64::from(rec.rect[0]) + (i / width) as i64 - i64::from(top);
            let at = inside(x, w).zip(inside(y, h));
            let v = match (at, &mask) {
                (Some((x, y)), Some(plane)) => plane[y * w + x],
                _ => m.outside,
            };
            p[3] = (u16::from(p[3]) * u16::from(v) / 255) as u8;
        }
    }
    Ok(Some(Picture {
        x: rec.rect[1],
        y: rec.rect[0],
        width,
        height,
        pixels: out,
    }))
}

/// One channel, reduced to 8 bits.
fn channel(r: &mut Input, format: &Format, width: usize, height: usize) -> Result<Vec<u8>, Error> {
    let row = width * format.bytes;
    let size = row * height;
    let method = r.u16()?;
    // No method packs more than this into a byte, so a wrong size is noticed
    // before memory is asked for.
    if size / 1100 > r.data.len() {
        return Err(Error::Damaged("a layer has too little data for its size"));
    }
    let mut data = match method {
        0 => r.take(size)?.to_vec(),
        1 => {
            let mut lengths = Vec::with_capacity(height);
            for _ in 0..height {
                lengths.push(match format.large {
                    true => r.u32()? as usize,
                    false => usize::from(r.u16()?),
                });
            }
            let mut out = Vec::with_capacity(size);
            for n in lengths {
                unpack(r.take(n)?, row, &mut out);
            }
            out
        }
        2 | 3 => {
            let mut out = Vec::new();
            let mut z = ZlibDecoder::new(r.data).take(size as u64);
            z.read_to_end(&mut out)
                .map_err(|_| Error::Damaged("compressed pixels"))?;
            out.resize(size, 0);
            out
        }
        n => return Err(Error::Unsupported(format!("the compression {n}"))),
    };
    if method == 3 {
        // Every value is the difference to the one before it in the row.
        for row in data.chunks_exact_mut(row) {
            if format.bytes == 1 {
                for i in 1..row.len() {
                    row[i] = row[i].wrapping_add(row[i - 1]);
                }
            } else {
                for i in (2..row.len()).step_by(2) {
                    let v = |i: usize| u16::from_be_bytes([row[i], row[i + 1]]);
                    let sum = v(i).wrapping_add(v(i - 2)).to_be_bytes();
                    row[i..i + 2].copy_from_slice(&sum);
                }
            }
        }
    }
    if format.bytes == 2 {
        let words = data.chunks_exact(2);
        data = words
            .map(|w| ((u32::from(u16::from_be_bytes([w[0], w[1]])) * 255 + 32767) / 65535) as u8)
            .collect();
    }
    Ok(data)
}

/// Run lengths: n + 1 bytes as they are, or one byte 1 - n times.
fn unpack(mut data: &[u8], row: usize, out: &mut Vec<u8>) {
    let end = out.len() + row;
    while let [n, rest @ ..] = data {
        data = rest;
        let n = *n as i8;
        if n >= 0 {
            let count = (n as usize + 1).min(data.len());
            out.extend(&data[..count]);
            data = &data[count..];
        } else if n != -128 {
            let [v, rest @ ..] = data else { break };
            data = rest;
            out.extend(std::iter::repeat_n(*v, 1 - n as isize as usize));
        }
    }
    out.resize(end, 0);
}
