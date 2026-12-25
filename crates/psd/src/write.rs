use crate::{Content, Document, Layer, Picture};

struct Output(Vec<u8>);

impl Output {
    fn u16(&mut self, v: u16) {
        self.0.extend(v.to_be_bytes());
    }

    fn u32(&mut self, v: usize) {
        self.0.extend((v as u32).to_be_bytes());
    }

    /// Something with its length in front of it, filled up to a multiple.
    fn sized(&mut self, multiple: usize, body: impl FnOnce(&mut Output)) {
        let at = self.0.len();
        self.u32(0);
        body(self);
        while !(self.0.len() - at - 4).is_multiple_of(multiple) {
            self.0.push(0);
        }
        let n = (self.0.len() - at - 4) as u32;
        self.0[at..at + 4].copy_from_slice(&n.to_be_bytes());
    }

    fn block(&mut self, key: &[u8; 4], body: impl FnOnce(&mut Output)) {
        self.0.extend(b"8BIM");
        self.0.extend(key);
        self.sized(4, body);
    }
}

/// A layer as the file lists it.
struct Record<'a> {
    layer: Option<&'a Layer>,
    picture: Option<&'a Picture>,
    /// 1 for the head of a group, 3 for its end.
    section: u32,
}

/// Back to front, and the end of a group before its content.
fn flatten<'a>(layers: &'a [Layer], out: &mut Vec<Record<'a>>) {
    for layer in layers.iter().rev() {
        let (picture, section) = match &layer.content {
            Content::Picture(p) => (Some(p), 0),
            Content::Group(inside) => {
                out.push(Record {
                    layer: None,
                    picture: None,
                    section: 3,
                });
                flatten(inside, out);
                (None, 1)
            }
        };
        out.push(Record {
            layer: Some(layer),
            picture,
            section,
        });
    }
}

/// Rows of one channel as run lengths: the lengths of all rows, then the rows.
fn pack(rows: impl Iterator<Item = Vec<u8>>) -> (Vec<u16>, Vec<u8>) {
    let (mut lengths, mut data) = (Vec::new(), Vec::new());
    for row in rows {
        let start = data.len();
        let mut i = 0;
        while i < row.len() {
            let same = row[i..]
                .iter()
                .take(128)
                .take_while(|v| **v == row[i])
                .count();
            if same > 1 {
                data.extend([(1 - same as i32) as i8 as u8, row[i]]);
                i += same;
                continue;
            }
            // Until the next three equal bytes.
            let rest = &row[i..row.len().min(i + 128)];
            let runs = rest.windows(3).position(|w| w[0] == w[1] && w[1] == w[2]);
            let n = runs.unwrap_or(rest.len()).max(1);
            data.push(n as u8 - 1);
            data.extend(&rest[..n]);
            i += n;
        }
        lengths.push((data.len() - start) as u16);
    }
    (lengths, data)
}

fn plane(p: &Picture, c: usize) -> impl Iterator<Item = Vec<u8>> {
    let rows = p.pixels.chunks_exact(p.width.max(1));
    rows.map(move |r| r.iter().map(|p| p[c]).collect())
}

/// All layers on a white ground, for programs that cannot read layers. Blend
/// modes and clipping do not count here.
fn merged(doc: &Document) -> Picture {
    fn draw(layers: &[Layer], opacity: f32, out: &mut Picture) {
        for layer in layers.iter().rev().filter(|l| l.visible) {
            let opacity = opacity * f32::from(layer.opacity) / 255.0;
            let p = match &layer.content {
                Content::Group(inside) => {
                    draw(inside, opacity, out);
                    continue;
                }
                Content::Picture(p) => p,
            };
            for (i, [r, g, b, a]) in p.pixels.iter().enumerate() {
                let x = i64::from(p.x) + (i % p.width) as i64;
                let y = i64::from(p.y) + (i / p.width) as i64;
                let (Ok(x), Ok(y)) = (usize::try_from(x), usize::try_from(y)) else {
                    continue;
                };
                if *a == 0 || x >= out.width || y >= out.height {
                    continue;
                }
                let a = f32::from(*a) / 255.0 * opacity;
                let below = &mut out.pixels[y * out.width + x];
                for (o, c) in below.iter_mut().zip([r, g, b]) {
                    *o = (f32::from(*o) * (1.0 - a) + f32::from(*c) * a + 0.5) as u8;
                }
            }
        }
    }
    let mut out = Picture {
        width: doc.width,
        height: doc.height,
        pixels: vec![[255; 4]; doc.width * doc.height],
        ..Picture::default()
    };
    draw(&doc.layers, 1.0, &mut out);
    out
}

/// A file with 8 bits per channel. Sides are limited to 30 000 pixels by the
/// format.
pub fn write(doc: &Document) -> Vec<u8> {
    let mut out = Output(Vec::new());
    out.0.extend(b"8BPS");
    out.u16(1);
    out.0.extend([0; 6]);
    out.u16(3);
    out.u32(doc.height);
    out.u32(doc.width);
    out.u16(8);
    out.u16(3);
    out.u32(0);
    // Some readers want at least one resource: 72 pixels per inch.
    out.sized(1, |out| {
        out.0.extend(b"8BIM");
        out.u16(1005);
        out.u16(0);
        out.sized(2, |out| {
            for _ in 0..2 {
                out.u32(72 << 16);
                out.u16(1);
                out.u16(1);
            }
        });
    });

    let mut records = Vec::new();
    flatten(&doc.layers, &mut records);
    out.sized(1, |out| {
        out.sized(2, |out| {
            out.u16(records.len() as u16);
            let empty = Picture::default();
            // Transparency, then the colors.
            const CHANNELS: [(i16, usize); 4] = [(-1, 3), (0, 0), (1, 1), (2, 2)];
            let mut bodies = Vec::new();
            for r in &records {
                let p = r.picture.unwrap_or(&empty);
                let (w, h) = (p.width as i32, p.height as i32);
                for v in [p.y, p.x, p.y + h, p.x + w] {
                    out.0.extend(v.to_be_bytes());
                }
                out.u16(4);
                for (id, c) in CHANNELS {
                    let mut body = Output(Vec::new());
                    match p.pixels.is_empty() {
                        true => body.u16(0),
                        false => {
                            let (lengths, data) = pack(plane(p, c));
                            body.u16(1);
                            lengths.into_iter().for_each(|n| body.u16(n));
                            body.0.extend(data);
                        }
                    }
                    out.0.extend(id.to_be_bytes());
                    out.u32(body.0.len());
                    bodies.push(body.0);
                }
                let end = Layer::new("</Layer group>", Content::Group(Vec::new()));
                let layer = r.layer.unwrap_or(&end);
                // A group that lets its content through says so in its own block.
                let blend = match &layer.blend {
                    b"pass" => b"norm",
                    other => other,
                };
                out.0.extend(b"8BIM");
                out.0.extend(blend);
                let flags = if layer.visible { 0 } else { 2 };
                out.0
                    .extend([layer.opacity, u8::from(layer.clipping), flags, 0]);
                out.sized(1, |out| {
                    out.u32(0);
                    out.u32(0);
                    // The short name knows no other letters than these.
                    let short = layer
                        .name
                        .chars()
                        .map(|c| if c.is_ascii() { c as u8 } else { b'?' });
                    let short: Vec<u8> = short.take(31).collect();
                    out.0.push(short.len() as u8);
                    out.0.extend(&short);
                    let fill = (4 - (short.len() + 1) % 4) % 4;
                    out.0.extend(std::iter::repeat_n(0, fill));
                    out.block(b"luni", |out| {
                        let units: Vec<u16> = layer.name.encode_utf16().collect();
                        out.u32(units.len());
                        units.into_iter().for_each(|u| out.u16(u));
                    });
                    if let Some(id) = layer.id {
                        out.block(b"lyid", |out| out.u32(id as usize));
                    }
                    if r.section != 0 {
                        out.block(b"lsct", |out| {
                            out.u32(r.section as usize);
                            if r.section == 1 {
                                out.0.extend(b"8BIM");
                                out.0.extend(layer.blend);
                            }
                        });
                    }
                });
            }
            bodies.into_iter().for_each(|b| out.0.extend(b));
        });
        out.u32(0);
    });

    let merged = merged(doc);
    out.u16(1);
    let mut all = Vec::new();
    for c in 0..3 {
        let (lengths, data) = pack(plane(&merged, c));
        lengths.into_iter().for_each(|n| out.u16(n));
        all.extend(data);
    }
    out.0.extend(all);
    out.0
}
