//! Sounds, and how loud they are over time.

use std::f64::consts::TAU;
use std::path::Path;
use std::process::{Command, Stdio};

use crate::Error;

/// Samples from -1 to 1, all channels mixed.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Sound {
    pub rate: f64,
    pub samples: Vec<f32>,
}

/// Values in one step of the analysis.
const WINDOW: usize = 512;

impl Sound {
    /// Read a WAV file. Other files need `ffmpeg`.
    pub fn open(file: &Path) -> Result<Self, Error> {
        let bad = |what: &str| Error(format!("{}: {what}", file.display()));
        let data = std::fs::read(file).map_err(|e| bad(&e.to_string()))?;
        if data.starts_with(b"RIFF") {
            return wav(&data).ok_or_else(|| bad("a WAV file of a kind that is not known"));
        }
        let mut tool = Command::new("ffmpeg");
        tool.args(["-v", "error", "-nostdin", "-i"]).arg(file);
        tool.args(["-ac", "1", "-ar", "44100", "-f", "f32le", "-"]);
        let out = tool.stdin(Stdio::null()).output();
        let out = out.map_err(|_| bad("only WAV files can be read without ffmpeg"))?;
        if !out.status.success() || out.stdout.is_empty() {
            let text = String::from_utf8_lossy(&out.stderr);
            return Err(bad(text.lines().next().unwrap_or("no sound inside")));
        }
        let samples = out.stdout.as_chunks::<4>().0.iter();
        Ok(Sound {
            rate: 44_100.0,
            samples: samples.map(|b| f32::from_le_bytes(*b)).collect(),
        })
    }

    pub fn seconds(&self) -> f64 {
        self.samples.len() as f64 / self.rate
    }

    /// Loudness at a time, from 0 to 1. The formula is the one of the
    /// reference, without its overflow above 1.
    pub fn level(&self, time: f64) -> f64 {
        if time < 0.0 || time >= self.seconds() {
            return 0.0;
        }
        // The reference takes every second value of a sound with one channel,
        // and every value of the left one of a sound with two. This is the
        // latter; the window is centered on the time.
        let start = (time * self.rate) as isize - WINDOW as isize / 2;
        let x: Vec<f64> = (0..WINDOW as isize)
            .map(|i| usize::try_from(start + i).ok())
            .map(|i| i.and_then(|i| self.samples.get(i)))
            .map(|v| f64::from(v.copied().unwrap_or(0.0)))
            .collect();
        let mean = x.iter().map(|v| v.abs()).sum::<f64>() / WINDOW as f64;
        let parts = transform(&x);
        let half = WINDOW / 2;
        let inner = parts[1..half].iter().map(|(re, im)| re.abs() + im.abs());
        let sum = parts[0].0.abs() + parts[half].0.abs() + inner.sum::<f64>();
        let sum = sum / half as f64;
        (((0.75 * sum).clamp(0.0, 1.0) + 5.0 * mean) / 2.0).clamp(0.0, 1.0)
    }

    /// How much somebody speaks in each frame, 0 or 1 with short ways between
    /// them. Sound more than `quiet` decibels below the loudest frame is noise
    /// or breath, and so is what lasts less than a tenth of a second. Pauses
    /// up to a fifth of a second belong to the words around them. The limits
    /// are ours, not the reference's.
    pub fn spoken(&self, fps: f64, quiet: f64) -> Vec<f32> {
        let frames = (self.seconds() * fps).ceil() as usize + 1;
        let place = |n: f64| ((n * self.rate / fps).max(0.0) as usize).min(self.samples.len());
        let power = |n: usize| {
            let x = &self.samples[place(n as f64 - 0.5)..place(n as f64 + 0.5)];
            x.iter().map(|v| f64::from(v * v)).sum::<f64>() / x.len().max(1) as f64
        };
        let power: Vec<f64> = (0..frames).map(power).collect();
        let limit = power.iter().copied().fold(0.0, f64::max) * 10f64.powf(-quiet / 10.0);
        let mut loud: Vec<bool> = power.iter().map(|p| *p > 0.0 && *p >= limit).collect();
        for (value, seconds) in [(false, 0.2), (true, 0.1)] {
            let mut from = 0;
            for run in loud.clone().chunk_by(|a, b| a == b) {
                let to = from + run.len();
                let inside = value || (from > 0 && to < frames);
                if run[0] == value && inside && (run.len() as f64) < seconds * fps + 0.5 {
                    loud[from..to].fill(!value);
                }
                from = to;
            }
        }
        // The mouth opens a little before the sound and closes a little after it.
        let near = |n: usize, by: usize| n.saturating_sub(by)..(n + by + 1).min(frames);
        let wide: Vec<bool> = (0..frames)
            .map(|n| loud[near(n, 1)].contains(&true))
            .collect();
        let share = |n: usize| {
            let around = &wide[near(n, 1)];
            around.iter().filter(|v| **v).count() as f32 / around.len() as f32
        };
        (0..frames).map(share).collect()
    }
}

/// The plain Fourier transform of a power of two values.
pub(crate) fn transform(x: &[f64]) -> Vec<(f64, f64)> {
    let n = x.len();
    let bits = n.trailing_zeros();
    let mut out: Vec<(f64, f64)> = (0..n)
        .map(|i| (x[i.reverse_bits() >> (usize::BITS - bits)], 0.0))
        .collect();
    let mut size = 2;
    while size <= n {
        for start in (0..n).step_by(size) {
            for k in 0..size / 2 {
                let (sin, cos) = (-TAU * k as f64 / size as f64).sin_cos();
                let (a, b) = (out[start + k], out[start + k + size / 2]);
                let t = (b.0 * cos - b.1 * sin, b.0 * sin + b.1 * cos);
                out[start + k] = (a.0 + t.0, a.1 + t.1);
                out[start + k + size / 2] = (a.0 - t.0, a.1 - t.1);
            }
        }
        size *= 2;
    }
    out
}

fn wav(data: &[u8]) -> Option<Sound> {
    let u16_at = |b: &[u8], i: usize| Some(u16::from_le_bytes(b.get(i..i + 2)?.try_into().ok()?));
    let u32_at = |b: &[u8], i: usize| Some(u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?));
    let mut at = 12;
    let mut format = None;
    while at + 8 <= data.len() {
        let size = u32_at(data, at + 4)? as usize;
        let end = (at + 8).saturating_add(size).min(data.len());
        let part = &data[at + 8..end];
        match &data[at..at + 4] {
            b"fmt " => {
                let mut kind = u16_at(part, 0)?;
                if kind == 0xfffe {
                    // The real kind is at the start of a longer name.
                    kind = u16_at(part, 24)?;
                }
                let channels = usize::from(u16_at(part, 2)?);
                format = Some((kind, channels, u32_at(part, 4)?, u16_at(part, 14)?));
            }
            b"data" => {
                let (kind, channels, rate, bits) = format?;
                let bytes = usize::from(bits / 8);
                if channels == 0
                    || rate == 0
                    || !matches!((kind, bits), (1, 8 | 16 | 24 | 32) | (3, 32 | 64))
                {
                    return None;
                }
                let value = |b: &[u8]| -> f32 {
                    match (kind, bytes) {
                        (1, 1) => (f32::from(b[0]) - 128.0) / 128.0,
                        (1, 2) => f32::from(i16::from_le_bytes([b[0], b[1]])) / 32_768.0,
                        (1, 3) => {
                            i32::from_le_bytes([0, b[0], b[1], b[2]]) as f32 / 2_147_483_648.0
                        }
                        (1, _) => {
                            i32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f32 / 2_147_483_648.0
                        }
                        (_, 4) => f32::from_le_bytes([b[0], b[1], b[2], b[3]]),
                        _ => f64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]])
                            as f32,
                    }
                };
                let frames = part.chunks_exact(bytes * channels);
                let mix =
                    |f: &[u8]| f.chunks_exact(bytes).map(value).sum::<f32>() / channels as f32;
                return Some(Sound {
                    rate: f64::from(rate),
                    samples: frames.map(mix).collect(),
                });
            }
            _ => {}
        }
        at = end + size % 2;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transform_finds_a_wave() {
        let wave = |i: usize| (TAU * 5.0 * i as f64 / 64.0).cos();
        let x: Vec<f64> = (0..64).map(wave).collect();
        let parts = transform(&x);
        assert!((parts[5].0 - 32.0).abs() < 1e-9 && parts[5].1.abs() < 1e-9);
        assert!(parts[4].0.abs() < 1e-9 && parts[6].0.abs() < 1e-9);
    }

    #[test]
    fn breath_and_clicks_are_not_speech() {
        // Loud is a word, -20 dB is breath: word, short pause, word, breath, click, nothing.
        let parts = [(0.5, 1.0), (0.0, 0.1), (0.5, 0.4), (0.05, 1.0), (0.0, 0.5)];
        let parts = parts.into_iter().chain([(0.5, 0.06), (0.0, 0.94)]);
        let samples = parts.flat_map(|(loud, seconds)| {
            let wave = move |i: usize| (i as f32 * 0.4).sin() * loud;
            (0..(seconds * 8000.0) as usize).map(wave)
        });
        let sound = Sound {
            rate: 8000.0,
            samples: samples.collect(),
        };
        let spoken = sound.spoken(30.0, 16.0);
        assert_eq!(spoken.len(), 121);
        assert!(spoken[1..45].iter().all(|v| *v == 1.0), "{spoken:?}");
        assert!(spoken[48..].iter().all(|v| *v == 0.0), "{spoken:?}");
        // Breath counts if the limit is lower, and silence never does.
        assert_eq!(sound.spoken(30.0, 30.0)[60], 1.0);
        assert_eq!(sound.spoken(30.0, 90.0)[85], 0.0);
        let nothing = Sound {
            rate: 8000.0,
            samples: vec![0.0; 800],
        };
        assert!(nothing.spoken(30.0, 16.0).iter().all(|v| *v == 0.0));
    }

    #[test]
    fn a_wav_file_is_read_and_measured() {
        let rate = 8000u32;
        let mut body = Vec::new();
        for i in 0..rate {
            // Silence, then a tone, on two channels.
            let loud = if i < rate / 2 { 0.0 } else { 0.5 };
            let v = (TAU * 440.0 * f64::from(i) / f64::from(rate)).sin() * loud;
            let v = ((v * 32767.0) as i16).to_le_bytes();
            body.extend(v);
            body.extend(v);
        }
        let mut file = b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0\x01\0\x02\0".to_vec();
        file.extend(rate.to_le_bytes());
        file.extend((rate * 4).to_le_bytes());
        file.extend([4, 0, 16, 0]);
        file.extend(b"data");
        file.extend((body.len() as u32).to_le_bytes());
        file.extend(body);
        let s = wav(&file).unwrap();
        assert_eq!((s.rate, s.samples.len()), (8000.0, 8000));
        assert_eq!(s.level(0.2), 0.0);
        assert!(s.level(0.8) > 0.4, "{}", s.level(0.8));
        assert_eq!(s.level(2.0), 0.0);
    }
}
