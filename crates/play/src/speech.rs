//! Hears which vowel somebody speaks.
//!
//! The reference leaves this to a library of another vendor. Ours is a small
//! network of our own on the spectrum of 30 ms of sound; how it was made and
//! how well it does is in `docs/reverse-engineering/23-motion-sync.md`.

use std::sync::OnceLock;

use crate::sound::{Sound, transform};

/// Shares of silence, a, i, u, e and o; together 1.
pub type Shares = [f32; 6];

/// Moments per second.
pub const RATE: f64 = 100.0;
/// Seconds of sound that count for a moment.
const WINDOW: f64 = 0.03;
/// Softer sounds are silence, in dB of the full scale. Measured on the
/// reference's library.
const GATE: f64 = -40.5;
const BANDS: usize = 20;
const UNITS: usize = 32;
/// Moments before and after the one that is heard, in which the network looks,
/// too.
const AROUND: isize = 4;

type Bands = [f64; BANDS];

struct Network {
    hidden: Vec<(f64, [f64; 4 * BANDS])>,
    output: Vec<(f64, [f64; UNITS])>,
}

fn network() -> &'static Network {
    static NETWORK: OnceLock<Network> = OnceLock::new();
    NETWORK.get_or_init(|| {
        let lines = include_str!("speech.txt").lines();
        let mut rows = lines.filter(|l| !l.starts_with('#')).map(|l| {
            let numbers = l.split(' ').map(|v| v.parse::<f64>().expect("a number"));
            numbers.map(|v| v / 1000.0).collect::<Vec<f64>>()
        });
        fn split<const N: usize>(row: Vec<f64>) -> (f64, [f64; N]) {
            (
                row[0],
                row[1..].try_into().expect("the size of the network"),
            )
        }
        Network {
            hidden: rows.by_ref().take(UNITS).map(split).collect(),
            output: rows.map(split).collect(),
        }
    })
}

impl Network {
    fn shares(&self, input: &[f64; 4 * BANDS]) -> Shares {
        let sum = |(bias, weights): &(f64, [f64; 4 * BANDS])| {
            let sum: f64 = weights.iter().zip(input).map(|(w, x)| w * x).sum();
            (bias + sum).tanh()
        };
        let units: Vec<f64> = self.hidden.iter().map(sum).collect();
        let mut out = [0.0; 6];
        for (o, (bias, weights)) in out.iter_mut().zip(&self.output) {
            let sum: f64 = weights.iter().zip(&units).map(|(w, x)| w * x).sum();
            *o = (bias + sum).exp();
        }
        let all: f64 = out.iter().sum();
        out.map(|v| (v / all) as f32)
    }
}

/// Triangles on the spectrum, evenly spaced for the ear.
struct Filters {
    size: usize,
    window: Vec<f64>,
    /// First bin and weights of each band.
    bands: Vec<(usize, Vec<f64>)>,
}

impl Filters {
    fn new(rate: f64) -> Self {
        let length = (WINDOW * rate).round() as usize;
        let size = length.next_power_of_two();
        let turn = std::f64::consts::TAU / (length + 1) as f64;
        let window = (1..=length).map(|i| 0.5 - 0.5 * (turn * i as f64).cos());
        let mel = |f: f64| 1127.0 * (1.0 + f / 700.0).ln();
        let (low, high) = (mel(100.0), mel(5500.0));
        let centre = |i: usize| {
            let m = low + (high - low) * i as f64 / (BANDS + 1) as f64;
            700.0 * ((m / 1127.0).exp() - 1.0)
        };
        let bands = (1..=BANDS).map(|i| {
            let c = centre(i);
            // Wide enough for the harmonics of high voices.
            let (from, to) = (centre(i - 1).min(c - 150.0), centre(i + 1).max(c + 150.0));
            let weight = |k: usize| {
                let f = k as f64 * rate / size as f64;
                ((f - from) / (c - from)).min((to - f) / (to - c)).max(0.0)
            };
            let first = (0..=size / 2).find(|k| weight(*k) > 0.0).unwrap_or(0);
            let weights: Vec<f64> = (first..=size / 2)
                .map(weight)
                .take_while(|w| *w > 0.0)
                .collect();
            let sum: f64 = weights.iter().sum::<f64>().max(1e-9);
            (first, weights.into_iter().map(|w| w / sum).collect())
        });
        Filters {
            size,
            window: window.collect(),
            bands: bands.collect(),
        }
    }

    /// Levels of the bands around their mean, and the loudness, all in dB.
    fn hear(&self, x: &[f64]) -> (Bands, f64) {
        let power = x.iter().map(|v| v * v).sum::<f64>() / x.len() as f64;
        let mut y: Vec<f64> = x.iter().zip(&self.window).map(|(v, w)| v * w).collect();
        y.resize(self.size, 0.0);
        let parts = transform(&y);
        let mut levels = [0.0; BANDS];
        for (level, (first, weights)) in levels.iter_mut().zip(&self.bands) {
            let parts = parts[*first..].iter().zip(weights);
            *level = parts.map(|((re, im), w)| (re * re + im * im) * w).sum();
        }
        let top = levels.iter().fold(0.0, |a: f64, b| a.max(*b));
        let levels = levels.map(|v| 10.0 * (v + 1e-5 * top + 1e-14).log10());
        let mean = levels.iter().sum::<f64>() / BANDS as f64;
        (levels.map(|v| v - mean), 10.0 * (power + 1e-12).log10())
    }
}

/// What is spoken, 100 times per second; the first moment lies 5 ms after the
/// beginning.
pub fn hear(sound: &Sound) -> Vec<Shares> {
    let step = sound.rate / RATE;
    let filters = Filters::new(sound.rate);
    let length = filters.window.len();
    let count = (sound.samples.len() as f64 / step - 1e-9).ceil().max(0.0) as usize;
    let moment = |i: usize| {
        let start = ((i as f64 + 0.5) * step - length as f64 / 2.0).floor() as isize;
        let sample = |k| usize::try_from(start + k).ok();
        let samples = (0..length as isize).map(|k| sample(k).and_then(|k| sound.samples.get(k)));
        let samples: Vec<f64> = samples.map(|v| f64::from(*v.unwrap_or(&0.0))).collect();
        filters.hear(&samples)
    };
    let heard: Vec<(Bands, f64)> = (0..count).map(moment).collect();
    // How this voice sounds on this microphone: loud moments that do not hiss.
    let loudest = heard.iter().fold(f64::NEG_INFINITY, |a, (_, l)| a.max(*l));
    let half = |b: &[f64]| b.iter().sum::<f64>();
    let voiced = heard.iter().filter(|(b, l)| {
        *l > GATE.max(loudest - 20.0) && half(&b[..BANDS / 2]) > half(&b[BANDS / 2..])
    });
    let (mut mean, mut voices) = ([0.0; BANDS], 0.0);
    for (b, _) in voiced {
        (0..BANDS).for_each(|i| mean[i] += b[i]);
        voices += 1.0;
    }
    let mean = mean.map(|v| if voices > 0.0 { v / voices } else { 0.0 });
    let network = network();
    let shares = |i: usize| {
        if heard[i].1 <= GATE {
            return [1.0, 0.0, 0.0, 0.0, 0.0, 0.0];
        }
        let near = |d: isize| &heard[(i as isize + d).clamp(0, count as isize - 1) as usize].0;
        let parts = [near(-AROUND), near(0), near(AROUND), &mean];
        network.shares(&std::array::from_fn(|k| parts[k / BANDS][k % BANDS] / 10.0))
    };
    let raw: Vec<Shares> = (0..count).map(shares).collect();
    // A mouth does not tremble.
    let weights = [1.0, 2.0, 3.0, 2.0, 1.0];
    let calm = |i: usize| {
        let mut sum = [0.0; 6];
        for (d, w) in (-2..).zip(weights) {
            let at = (i as isize + d).clamp(0, count as isize - 1) as usize;
            (0..6).for_each(|k| sum[k] += raw[at][k] * w / 9.0);
        }
        sum
    };
    (0..count).map(calm).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLES: f64 = 16_000.0;

    /// A pulse train through resonators.
    fn vowel(pitch: f64, formants: [f64; 4]) -> Vec<f64> {
        let mut x: Vec<f64> = (0..4800)
            .map(|i| {
                let turn = |i: i32| (f64::from(i) * pitch / SAMPLES).floor();
                turn(i) - turn(i - 1)
            })
            .collect();
        let filters = [(0.0, 150.0)].into_iter();
        let filters = filters.chain(formants.into_iter().zip([80.0, 100.0, 140.0, 220.0]));
        for (f, width) in filters {
            let r = (-std::f64::consts::PI * width / SAMPLES).exp();
            let a = 2.0 * r * (std::f64::consts::TAU * f / SAMPLES).cos();
            let (mut y1, mut y2) = (0.0, 0.0);
            for v in &mut x {
                let y = *v * (1.0 - a + r * r) + a * y1 - r * r * y2;
                (y2, y1) = (y1, y);
                *v = y;
            }
        }
        // What radiates from the lips, at a common loudness.
        let mut last = 0.0;
        for v in &mut x {
            (*v, last) = (*v - last, *v);
        }
        let power = (x.iter().map(|v| v * v).sum::<f64>() / x.len() as f64).sqrt();
        x.iter().map(|v| v * 0.1 / power).collect()
    }

    #[test]
    fn vowels_are_told_apart() {
        let formants = [
            [760.0, 1250.0, 2600.0, 3600.0],
            [290.0, 2250.0, 3000.0, 3700.0],
            [330.0, 1150.0, 2350.0, 3500.0],
            [480.0, 1900.0, 2550.0, 3600.0],
            [490.0, 850.0, 2500.0, 3500.0],
        ];
        for (pitch, scale) in [(110.0, 1.0), (150.0, 1.05), (220.0, 1.18), (260.0, 1.2)] {
            let mut samples = vec![0.0; 1600];
            for f in formants {
                samples.extend(vowel(pitch, f.map(|v| v * scale)));
            }
            samples.extend([0.0; 1600]);
            let sound = Sound {
                rate: SAMPLES,
                samples: samples.iter().map(|v| *v as f32).collect(),
            };
            let heard = hear(&sound);
            assert_eq!(heard.len(), 170);
            assert_eq!(heard[0][0], 1.0);
            assert_eq!(heard[169][0], 1.0);
            for (k, part) in heard[10..160].chunks(30).enumerate() {
                let right = part[5..25].iter().filter(|s| {
                    let best = (0..6).max_by(|a, b| s[*a].total_cmp(&s[*b]));
                    best == Some(k + 1)
                });
                let right = right.count();
                assert!(right >= 15, "pitch {pitch}, vowel {k}: {right} of 20");
            }
        }
    }

    #[test]
    fn silence_and_nothing_are_silent() {
        let sound = |samples| Sound {
            rate: 44_100.0,
            samples,
        };
        assert!(hear(&sound(Vec::new())).is_empty());
        let heard = hear(&sound(vec![0.001; 4410]));
        assert_eq!(heard.len(), 10);
        assert!(heard.iter().all(|s| s[0] == 1.0));
    }

    /// Compares with the program that trained the network, if its results are
    /// at hand.
    #[test]
    fn the_network_works_as_trained() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let Ok(files) = std::fs::read_dir(dir.join("../../re-cache/oracle/speech")) else {
            return;
        };
        for file in files.flatten().map(|f| f.path()) {
            if file.extension().is_none_or(|e| e != "wav") {
                continue;
            }
            let want = std::fs::read(file.with_extension("json")).unwrap();
            let want: Vec<Shares> = serde_json::from_slice(&want).unwrap();
            let heard = hear(&Sound::open(&file).unwrap());
            assert_eq!(heard.len(), want.len());
            // Ours are calmed down, so calm the others as well.
            let last = want.len() as isize - 1;
            for (i, h) in heard.iter().enumerate() {
                for (k, h) in h.iter().enumerate() {
                    let near = |d: isize| want[(i as isize + d).clamp(0, last) as usize][k];
                    let w = near(-2) + 2.0 * near(-1) + 3.0 * near(0) + 2.0 * near(1) + near(2);
                    assert!((w / 9.0 - h).abs() < 2e-3, "{} {i} {k}", file.display());
                }
            }
        }
    }
}
