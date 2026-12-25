//! Moving pictures in several formats.

use std::collections::HashMap;
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

use l2d_render::Image;

use crate::Outcome;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Gif,
    /// Animated PNG.
    Apng,
    /// Through an installed ffmpeg.
    Video,
    /// One PNG with some frames side by side.
    Sheet,
    /// A folder with one PNG per frame.
    Folder,
    /// Parameter values instead of pictures.
    Json,
}

impl Format {
    pub fn of(path: &Path) -> Outcome<Format> {
        let end = path.extension().and_then(|e| e.to_str());
        Ok(match end.map(str::to_ascii_lowercase).as_deref() {
            Some("gif") => Format::Gif,
            Some("apng") => Format::Apng,
            Some("mp4" | "webm") => Format::Video,
            Some("png") => Format::Sheet,
            Some("json") => Format::Json,
            None => Format::Folder,
            Some(e) => {
                return Err(format!(
                    "unknown output .{e}: use .gif, .apng, .mp4, .webm, .png, .json or a folder"
                )
                .into());
            }
        })
    }
}

/// One set of colors for a whole GIF: no flicker, and quick.
struct Palette {
    colors: color_quant::NeuQuant,
    known: HashMap<[u8; 4], u8>,
}

/// The place after the 255 colors.
const TRANSPARENT: u8 = 255;

impl Palette {
    fn new(examples: &[Image]) -> Self {
        let pixels: Vec<u8> = examples.iter().flat_map(Image::straight).collect();
        // Small spots of color, such as a blush, need many pixels looked at.
        let skip = (pixels.len() / 1_500_000).clamp(1, 10) as i32;
        Palette {
            colors: color_quant::NeuQuant::new(skip, 255, &pixels),
            known: HashMap::new(),
        }
    }

    fn index(&mut self, [r, g, b, a]: [u8; 4]) -> u8 {
        if a < 128 {
            return TRANSPARENT;
        }
        let c = [r, g, b, 255];
        let known = self.known.entry(c);
        *known.or_insert_with(|| self.colors.index_of(&c) as u8)
    }
}

enum Sink {
    Gif(Box<gif::Encoder<BufWriter<File>>>, Box<Palette>),
    Apng(Box<png::Writer<BufWriter<File>>>),
    Video(Child),
    Sheet { image: Image, columns: usize },
    Folder,
}

/// Writes frames of equal size.
pub struct Movie {
    path: PathBuf,
    fps: f32,
    frames: usize,
    done: usize,
    sink: Sink,
}

/// A part of a sound file that is heard in a video, in seconds.
#[derive(Debug, Clone, PartialEq)]
pub struct Heard {
    pub file: PathBuf,
    /// Where it begins in the file, and how long it is.
    pub from: f64,
    pub length: f64,
    /// Where it begins in the video.
    pub at: f64,
    /// In decibels.
    pub volume: f64,
}

/// How colors become those of a video.
const COLORS: &str = "scale=out_color_matrix=bt709:out_range=tv";

fn ffmpeg(path: &Path, size: [usize; 2], fps: f32, sounds: &[Heard]) -> Outcome<Child> {
    let mut c = Command::new("ffmpeg");
    c.args(["-loglevel", "error", "-y", "-f", "rawvideo"])
        .args([
            "-pix_fmt",
            "rgba",
            "-s",
            &format!("{}x{}", size[0], size[1]),
        ])
        .args(["-r", &fps.to_string(), "-i", "-"]);
    let mut mix = String::new();
    for (i, s) in sounds.iter().enumerate() {
        c.args(["-ss", &s.from.to_string(), "-t", &s.length.to_string()]);
        c.arg("-i").arg(std::path::absolute(&s.file)?);
        let late = (s.at * 1000.0).round();
        let n = i + 1;
        mix += &format!(
            "[{n}:a]aformat=channel_layouts=stereo,volume={}dB,adelay={late}:all=1[s{n}];",
            s.volume
        );
    }
    if !sounds.is_empty() {
        (1..=sounds.len()).for_each(|n| mix += &format!("[s{n}]"));
        // Unlike the default, one sound is as loud alone as with others.
        mix += &format!("amix=inputs={}:normalize=0[a]", sounds.len());
        c.args(["-filter_complex", &mix, "-map", "0:v", "-map", "[a]"]);
    }
    if path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("webm"))
    {
        c.args(["-vf", COLORS])
            .args(["-c:v", "libvpx-vp9", "-pix_fmt", "yuva420p"]);
    } else {
        // The usual pixel format needs even sizes.
        let even = format!("pad=ceil(iw/2)*2:ceil(ih/2)*2:color=white,{COLORS}");
        c.args(["-vf", &even])
            .args(["-c:v", "libx264", "-pix_fmt", "yuv420p"]);
    }
    // Without these players guess, by the size of the picture.
    for what in ["-colorspace", "-color_primaries", "-color_trc"] {
        c.args([what, "bt709"]);
    }
    c.args(["-color_range", "tv"]);
    c.args(["-threads", &l2d_render::threads().to_string()]);
    c.arg(std::path::absolute(path)?);
    c.stdin(Stdio::piped()).stdout(Stdio::null());
    c.spawn()
        .map_err(|e| format!("cannot start ffmpeg, which writes videos: {e}").into())
}

/// Pictures of the same size side by side: about as wide as high, but at most
/// six in a row unless told otherwise.
fn columns(count: usize, [width, height]: [usize; 2]) -> usize {
    let ideal = (count as f32 * height as f32 / width as f32).sqrt();
    (ideal.ceil() as usize).clamp(1, 6).min(count)
}

fn empty_sheet(first: &Image, count: usize, columns: usize) -> Image {
    let rows = count.div_ceil(columns);
    let mut image = Image::new(first.width * columns, first.height * rows);
    // Places without a picture get the ground of the others.
    if let Some(ground) = first.data.first().filter(|p| p[3] == 255) {
        image.data.fill(*ground);
    }
    image
}

pub fn sheet(pictures: &[Image], wanted: Option<usize>) -> Image {
    let first = &pictures[0];
    let n = wanted.unwrap_or_else(|| columns(pictures.len(), [first.width, first.height]));
    let n = n.min(pictures.len());
    let mut image = empty_sheet(first, pictures.len(), n);
    for (i, p) in pictures.iter().enumerate() {
        image.paste(p, i % n * p.width, i / n * p.height);
    }
    image
}

impl Movie {
    pub fn create(
        path: &Path,
        format: Format,
        [width, height]: [usize; 2],
        frames: usize,
        fps: f32,
        examples: &[Image],
        sounds: &[Heard],
    ) -> Outcome<Movie> {
        let file = || Ok::<_, std::io::Error>(BufWriter::new(File::create(path)?));
        let sink = match format {
            Format::Gif => {
                let side = |v: usize| u16::try_from(v).map_err(|_| "too large for a GIF");
                let palette = Palette::new(examples);
                let mut colors = palette.colors.color_map_rgb();
                colors.resize(256 * 3, 0);
                let mut e = gif::Encoder::new(file()?, side(width)?, side(height)?, &colors)?;
                e.set_repeat(gif::Repeat::Infinite)?;
                Sink::Gif(Box::new(e), Box::new(palette))
            }
            Format::Apng => {
                let mut e = png::Encoder::new(file()?, width as u32, height as u32);
                e.set_color(png::ColorType::Rgba);
                e.set_depth(png::BitDepth::Eight);
                e.set_animated(frames as u32, 0)?;
                e.set_frame_delay(100, (fps * 100.0).round() as u16)?;
                Sink::Apng(Box::new(e.write_header()?))
            }
            Format::Video => Sink::Video(ffmpeg(path, [width, height], fps, sounds)?),
            Format::Sheet => {
                let columns = columns(frames, [width, height]);
                Sink::Sheet {
                    // The first picture decides about the ground.
                    image: Image::new(0, 0),
                    columns,
                }
            }
            Format::Folder => {
                std::fs::create_dir_all(path)?;
                Sink::Folder
            }
            Format::Json => return Err("a JSON file holds no pictures".into()),
        };
        Ok(Movie {
            path: path.to_owned(),
            fps,
            frames,
            done: 0,
            sink,
        })
    }

    pub fn add(&mut self, frame: &Image) -> Outcome<()> {
        let n = self.done;
        self.done += 1;
        match &mut self.sink {
            Sink::Gif(e, palette) => {
                let pixels = frame.straight();
                let pixels = pixels.chunks_exact(4);
                let mut f = gif::Frame {
                    width: frame.width as u16,
                    height: frame.height as u16,
                    transparent: Some(TRANSPARENT),
                    dispose: gif::DisposalMethod::Background,
                    buffer: pixels
                        .map(|p| palette.index([p[0], p[1], p[2], p[3]]))
                        .collect(),
                    ..gif::Frame::default()
                };
                // Hundredths of a second, rounded so that the sum stays right.
                let at = |n: usize| (n as f32 * 100.0 / self.fps).round() as u16;
                f.delay = at(n + 1) - at(n);
                e.write_frame(&f)?;
            }
            Sink::Apng(w) => w.write_image_data(&frame.straight())?,
            Sink::Video(c) => {
                let to = c.stdin.as_mut().expect("the pipe is open");
                to.write_all(&frame.straight())
                    .map_err(|e| format!("ffmpeg stopped: {e}"))?;
            }
            Sink::Sheet { image, columns } => {
                if n == 0 {
                    *image = empty_sheet(frame, self.frames, *columns);
                }
                let (x, y) = (n % *columns, n / *columns);
                image.paste(frame, x * frame.width, y * frame.height);
            }
            Sink::Folder => {
                let to = self.path.join(format!("{n:05}.png"));
                frame.write_png(BufWriter::new(File::create(to)?))?;
            }
        }
        Ok(())
    }

    /// Complete the file; returns the size of the picture and, for a sheet,
    /// its number of columns.
    pub fn finish(self, size: [usize; 2]) -> Outcome<([usize; 2], Option<usize>)> {
        assert_eq!(self.done, self.frames, "all frames were added");
        match self.sink {
            Sink::Apng(w) => w.finish()?,
            Sink::Video(mut c) => {
                drop(c.stdin.take());
                if !c.wait()?.success() {
                    return Err("ffmpeg failed".into());
                }
            }
            Sink::Sheet { image, columns } => {
                image.write_png(BufWriter::new(File::create(&self.path)?))?;
                return Ok(([image.width, image.height], Some(columns)));
            }
            Sink::Gif(..) | Sink::Folder => {}
        }
        Ok((size, None))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sheet_needs_no_examples() {
        let path = std::env::temp_dir().join(format!("l2d-sheet-{}.png", std::process::id()));
        let mut picture = Image::new(4, 6);
        picture.data.fill([10, 20, 30, 255]);
        let mut m = Movie::create(&path, Format::Sheet, [4, 6], 3, 30.0, &[], &[]).unwrap();
        (0..3).for_each(|_| m.add(&picture).unwrap());
        let (size, columns) = m.finish([4, 6]).unwrap();
        let columns = columns.unwrap();
        assert_eq!(size, [4 * columns, 6 * 3usize.div_ceil(columns)]);
        std::fs::remove_file(path).unwrap();
    }
}
