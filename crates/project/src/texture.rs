//! Texture atlases as pictures for players.

use std::io::Cursor;

use crate::model::Atlas;
use crate::{Error, Project};

/// Pixels with less alpha than this take the color of their surroundings.
const SOLID: u8 = 8;

/// Straight RGBA, 8 bits.
#[derive(Debug, Clone, PartialEq)]
pub struct Picture {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<[u8; 4]>,
}

impl Picture {
    pub fn read_png(data: &[u8]) -> Result<Self, Error> {
        let bad = |e: png::DecodingError| Error::Export(format!("texture: {e}"));
        let mut decoder = png::Decoder::new(Cursor::new(data));
        decoder.set_transformations(png::Transformations::normalize_to_color8());
        let mut reader = decoder.read_info().map_err(bad)?;
        let mut data = vec![0; reader.output_buffer_size()];
        let info = reader.next_frame(&mut data).map_err(bad)?;
        let data = &data[..info.buffer_size()];
        let pixels = match info.color_type {
            png::ColorType::Rgba => data.as_chunks::<4>().0.to_vec(),
            png::ColorType::Rgb => {
                let rgb = data.as_chunks::<3>().0;
                rgb.iter().map(|&[r, g, b]| [r, g, b, 255]).collect()
            }
            png::ColorType::GrayscaleAlpha => {
                let gray = data.as_chunks::<2>().0;
                gray.iter().map(|&[v, a]| [v, v, v, a]).collect()
            }
            _ => data.iter().map(|&v| [v, v, v, 255]).collect(),
        };
        Ok(Picture {
            width: info.width as usize,
            height: info.height as usize,
            pixels,
        })
    }

    pub fn write_png(&self) -> Result<Vec<u8>, Error> {
        let bad = |e: png::EncodingError| Error::Export(format!("texture: {e}"));
        let mut out = Vec::new();
        let mut encoder = png::Encoder::new(&mut out, self.width as u32, self.height as u32);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_compression(png::Compression::Fast);
        encoder.set_adaptive_filter(png::AdaptiveFilterType::Adaptive);
        let mut writer = encoder.write_header().map_err(bad)?;
        writer
            .write_image_data(self.pixels.as_flattened())
            .map_err(bad)?;
        writer.finish().map_err(bad)?;
        Ok(out)
    }

    /// Every pixel of the result is the mean of `by` times `by` pixels, colors
    /// weighted with alpha. Whole numbers all the way, like the reference.
    pub fn reduced(&self, by: usize) -> Picture {
        let by = by.max(1);
        let (width, height) = (self.width.div_ceil(by), self.height.div_ceil(by));
        let mut pixels = Vec::with_capacity(width * height);
        for y in 0..height {
            for x in 0..width {
                let mut sum = [0u32; 4];
                for row in y * by..((y + 1) * by).min(self.height) {
                    let row = &self.pixels[row * self.width..][..self.width];
                    for &[r, g, b, a] in &row[x * by..((x + 1) * by).min(self.width)] {
                        let a = u32::from(a);
                        for (s, c) in sum.iter_mut().zip([r, g, b]) {
                            *s += u32::from(c) * a / 255;
                        }
                        sum[3] += a;
                    }
                }
                let [r, g, b, a] = sum;
                pixels.push(match a {
                    0 => [0; 4],
                    // Pixels beyond the border count as transparent.
                    _ => [r * 255 / a, g * 255 / a, b * 255 / a, a / (by * by) as u32]
                        .map(|c| c as u8),
                });
            }
        }
        Picture {
            width,
            height,
            pixels,
        }
    }

    /// Give nearly transparent pixels the color of the nearest solid ones, so
    /// that filtering does not draw a border. Alpha stays as it is.
    ///
    /// Colors spread along rows, then along columns, over distances that grow
    /// by half each round.
    pub fn extend_edges(&mut self) {
        let (width, height) = (self.width, self.height);
        if width < 2 || height < 2 {
            return;
        }
        let alpha: Vec<u8> = self.pixels.iter().map(|p| p[3]).collect();
        // From here on the fourth byte says in which round a pixel got its
        // color: 0 never, 1 from the start.
        for p in &mut self.pixels {
            if p[3] == 0 {
                *p = [128, 128, 128, 0];
            }
            p[3] = u8::from(p[3] > SOLID);
        }
        let mut distance = vec![0u32; width * height];
        let rounds = ((width.max(height) as f64).ln() / 1.5f64.ln()) as u8;
        let mut reach = 1.0f64;
        for round in 0..rounds {
            distance.fill(u32::MAX);
            let mut spread = Spread {
                pixels: &mut self.pixels,
                distance: &mut distance,
                stamp: round + 2,
                reach: reach as u32,
                changed: false,
            };
            for y in 0..height {
                let row = y * width;
                spread.line(row..row + width);
                spread.line((row..row + width).rev());
            }
            spread.columns(width, 0..height);
            spread.columns(width, (0..height).rev());
            if !spread.changed {
                break;
            }
            reach *= 1.5;
        }
        for (p, a) in self.pixels.iter_mut().zip(alpha) {
            p[3] = a;
        }
    }
}

struct Spread<'a> {
    pixels: &'a mut [[u8; 4]],
    /// How far the color of a pixel came in this round.
    distance: &'a mut [u32],
    stamp: u8,
    reach: u32,
    changed: bool,
}

impl Spread<'_> {
    /// Whether a pixel had its color before this round.
    fn is_source(&self, at: usize) -> bool {
        (1..self.stamp).contains(&self.pixels[at][3])
    }

    fn take(&mut self, at: usize, from: usize, distance: u32) {
        if distance <= self.reach && distance < self.distance[at] {
            self.distance[at] = distance;
            let [r, g, b, _] = self.pixels[from];
            self.pixels[at] = [r, g, b, self.stamp];
            self.changed = true;
        }
    }

    fn line(&mut self, line: impl Iterator<Item = usize>) {
        let mut source = None;
        for at in line {
            if self.is_source(at) {
                source = Some(at);
            } else if let Some(from) = source {
                self.take(at, from, at.abs_diff(from) as u32);
            }
        }
    }

    /// All columns side by side, which reads the picture in memory order.
    fn columns(&mut self, width: usize, rows: impl Iterator<Item = usize>) {
        let mut sources = vec![None; width];
        for y in rows {
            for (x, source) in sources.iter_mut().enumerate() {
                let at = y * width + x;
                if self.is_source(at) {
                    *source = Some(y);
                } else if let Some(from) = *source {
                    self.take(at, from * width + x, y.abs_diff(from) as u32);
                }
            }
        }
    }
}

impl Project {
    /// The finished picture of an atlas as the project keeps it.
    pub fn atlas(&self, atlas: &Atlas) -> Result<Picture, Error> {
        let entry = atlas.picture.as_ref().and_then(|p| self.archive.get(p));
        let Some(entry) = entry else {
            return Err(Error::Export(format!(
                "the project has no picture of the texture atlas {}",
                atlas.name
            )));
        };
        Picture::read_png(&entry.data)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reducing_weighs_colors_with_alpha() {
        let p = Picture {
            width: 3,
            height: 2,
            pixels: vec![
                [200, 0, 0, 255],
                [0, 90, 0, 0],
                [10, 20, 30, 255],
                [100, 0, 0, 255],
                [0, 90, 0, 0],
                [10, 20, 30, 255],
            ],
        };
        let small = p.reduced(2);
        assert_eq!((small.width, small.height), (2, 1));
        assert_eq!(small.pixels, [[150, 0, 0, 127], [10, 20, 30, 127]]);
        assert_eq!(p.reduced(1), p.reduced(0));
    }

    #[test]
    fn colors_spread_into_transparent_pixels() {
        let (red, blue) = ([200, 0, 0, 255], [0, 0, 200, 255]);
        let clear = [9, 9, 9, 0];
        let mut p = Picture {
            width: 6,
            height: 2,
            pixels: vec![
                red,
                clear,
                clear,
                clear,
                clear,
                blue, //
                clear,
                clear,
                [1, 2, 3, 8],
                clear,
                clear,
                clear,
            ],
        };
        p.extend_edges();
        let show = |i: usize| p.pixels[i];
        assert_eq!(show(0), red);
        assert_eq!(show(1), [200, 0, 0, 0]);
        assert_eq!(show(4), [0, 0, 200, 0]);
        assert_eq!(show(6), [200, 0, 0, 0]);
        assert_eq!(show(8)[3], 8, "alpha stays");
        assert_eq!(show(8)[2], 0, "a faint pixel loses its color");
        let png = p.write_png().unwrap();
        assert_eq!(Picture::read_png(&png).unwrap(), p);
    }
}
