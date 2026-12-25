//! Blend modes. Colors are straight (not multiplied by alpha), 0 to 1.

pub type Rgb = [f32; 3];

/// Color modes in the numbering of version 6 files.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Color {
    Normal,
    /// Additive and multiply of the versions before 6. They keep the alpha
    /// below them.
    OldAdd,
    OldMultiply,
    Add,
    AddGlow,
    Darken,
    Multiply,
    ColorBurn,
    LinearBurn,
    Lighten,
    Screen,
    ColorDodge,
    Overlay,
    SoftLight,
    HardLight,
    LinearLight,
    Hue,
    /// Hue and saturation of the source.
    Tint,
}

/// How the areas of the two pictures combine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Alpha {
    Over,
    Atop,
    Out,
    Conjoint,
    Disjoint,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mode {
    pub color: Color,
    pub alpha: Alpha,
}

impl Mode {
    pub const NORMAL: Mode = Mode {
        color: Color::Normal,
        alpha: Alpha::Over,
    };

    /// The value stored in version 6 files. Unknown numbers count as normal.
    pub fn from_stored(v: i32) -> Mode {
        use Color::*;
        const COLORS: [Color; 18] = [
            Normal,
            OldAdd,
            OldMultiply,
            Add,
            AddGlow,
            Darken,
            Multiply,
            ColorBurn,
            LinearBurn,
            Lighten,
            Screen,
            ColorDodge,
            Overlay,
            SoftLight,
            HardLight,
            LinearLight,
            Hue,
            Tint,
        ];
        const ALPHAS: [Alpha; 5] = [
            Alpha::Over,
            Alpha::Atop,
            Alpha::Out,
            Alpha::Conjoint,
            Alpha::Disjoint,
        ];
        Mode {
            color: COLORS.get(v as usize & 0xFF).copied().unwrap_or(Normal),
            alpha: ALPHAS
                .get(v as usize >> 8 & 0xFF)
                .copied()
                .unwrap_or(Alpha::Over),
        }
    }

    /// Whether this is one of the modes before version 6. Triangles of a mesh
    /// draw over each other in them; the newer ones read the picture as it was
    /// before the mesh and touch every pixel once.
    pub fn is_simple(self) -> bool {
        self == Mode::NORMAL || matches!(self.color, Color::OldAdd | Color::OldMultiply)
    }

    /// The two low bits of the mesh flags in older files.
    pub fn from_flags(flags: u8) -> Mode {
        let color = match flags & 3 {
            1 => Color::OldAdd,
            2 => Color::OldMultiply,
            _ => Color::Normal,
        };
        Mode {
            color,
            alpha: Alpha::Over,
        }
    }
}

fn luma(c: Rgb) -> f32 {
    0.30 * c[0] + 0.59 * c[1] + 0.11 * c[2]
}

fn max(c: Rgb) -> f32 {
    c[0].max(c[1]).max(c[2])
}

fn min(c: Rgb) -> f32 {
    c[0].min(c[1]).min(c[2])
}

/// Give a color another brightness and bring it back into range.
fn with_luma(c: Rgb, l: f32) -> Rgb {
    let d = l - luma(c);
    let c = c.map(|v| v + d);
    let (l, hi, lo) = (luma(c), max(c), min(c));
    let c = if lo < 0.0 {
        c.map(|v| l + (v - l) * l / (l - lo))
    } else {
        c
    };
    if hi > 1.0 {
        c.map(|v| l + (v - l) * (1.0 - l) / (hi - l))
    } else {
        c
    }
}

fn with_saturation(c: Rgb, s: f32) -> Rgb {
    let (hi, lo) = (max(c), min(c));
    if hi > lo {
        c.map(|v| (v - lo) * s / (hi - lo))
    } else {
        [0.0; 3]
    }
}

const TINY: f32 = 1e-6;

/// The mixed color where source `s` lies on `d`.
pub fn mix(mode: Color, s: Rgb, d: Rgb) -> Rgb {
    let each = |f: fn(f32, f32) -> f32| [f(s[0], d[0]), f(s[1], d[1]), f(s[2], d[2])];
    let hard = |s: f32, d: f32| {
        if s < 0.5 {
            2.0 * s * d
        } else {
            1.0 - 2.0 * (1.0 - s) * (1.0 - d)
        }
    };
    match mode {
        Color::Normal | Color::OldAdd | Color::OldMultiply => s,
        Color::Add => each(|s, d| (s + d).min(1.0)),
        Color::AddGlow => each(|s, d| s + d),
        Color::Darken => each(f32::min),
        Color::Multiply => each(|s, d| s * d),
        Color::ColorBurn => each(|s, d| {
            if (d - 1.0).abs() < TINY {
                1.0
            } else if s.abs() < TINY {
                0.0
            } else {
                1.0 - ((1.0 - d) / s).min(1.0)
            }
        }),
        Color::LinearBurn => each(|s, d| (s + d - 1.0).max(0.0)),
        Color::Lighten => each(f32::max),
        Color::Screen => each(|s, d| s + d - s * d),
        Color::ColorDodge => each(|s, d| {
            if d <= 0.0 {
                0.0
            } else if s >= 1.0 {
                1.0
            } else {
                (d / (1.0 - s)).min(1.0)
            }
        }),
        Color::Overlay => [hard(d[0], s[0]), hard(d[1], s[1]), hard(d[2], s[2])],
        Color::HardLight => [hard(s[0], d[0]), hard(s[1], d[1]), hard(s[2], d[2])],
        Color::SoftLight => each(|s, d| {
            if s <= 0.5 {
                d - (1.0 - 2.0 * s) * d * (1.0 - d)
            } else if d <= 0.25 {
                d + (2.0 * s - 1.0) * d * ((16.0 * d - 12.0) * d + 3.0)
            } else {
                d + (2.0 * s - 1.0) * (d.sqrt() - d)
            }
        }),
        Color::LinearLight => each(|s, d| {
            let v = 2.0 * s + d - 1.0;
            if s < 0.5 { v.max(0.0) } else { v.min(1.0) }
        }),
        Color::Hue => {
            let [s, d] = [s, d].map(|c| c.map(|v| v.clamp(0.0, 1.0)));
            with_luma(with_saturation(s, max(d) - min(d)), luma(d))
        }
        Color::Tint => with_luma(s, luma(d)),
    }
}

/// Put a source pixel with premultiplied color `light` and alpha `a` on the
/// premultiplied pixel `dst`. `share` is its opacity and what masks leave.
pub fn put(mode: Mode, light: Rgb, a: f32, share: f32, dst: [f32; 4]) -> [f32; 4] {
    let ad = dst[3];
    let rgb = |f: &dyn Fn(usize) -> f32, a: f32| [f(0), f(1), f(2), a].map(|v| v.clamp(0.0, 1.0));
    let s = light.map(|v| v * share);
    let rest = 1.0 - a * share;
    match (mode.color, mode.alpha) {
        (Color::Normal, Alpha::Over) => rgb(&|i| s[i] + dst[i] * rest, a * share + ad * rest),
        (Color::OldAdd, _) => rgb(&|i| s[i] + dst[i], ad),
        (Color::OldMultiply, _) => rgb(&|i| dst[i] * (s[i] + rest), ad),
        (color, alpha) => {
            // Colors lighter than their alpha stay beyond 1 here.
            let straight = |c: Rgb, a: f32| c.map(|v| if a < TINY { 0.0 } else { v / a });
            let (s, d) = (straight(light, a), straight([dst[0], dst[1], dst[2]], ad));
            let c = mix(color, s, d);
            let a = a * share;
            // Shares of the pixel: both, source only, destination only.
            let (both, src, below) = match alpha {
                Alpha::Over => (a * ad, a * (1.0 - ad), ad * (1.0 - a)),
                Alpha::Atop => (a * ad, 0.0, ad * (1.0 - a)),
                Alpha::Out => (0.0, 0.0, ad * (1.0 - a)),
                Alpha::Conjoint => (a.min(ad), (a - ad).max(0.0), (ad - a).max(0.0)),
                Alpha::Disjoint => ((a + ad - 1.0).max(0.0), a.min(1.0 - ad), ad.min(1.0 - a)),
            };
            rgb(
                &|i| c[i] * both + s[i] * src + d[i] * below,
                both + src + below,
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: &[f32], b: &[f32]) {
        assert!(
            a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-5),
            "{a:?} {b:?}"
        );
    }

    #[test]
    fn color_modes() {
        let (s, d) = ([0.2, 0.5, 0.9], [0.6, 0.1, 0.5]);
        close(&mix(Color::Add, s, d), &[0.8, 0.6, 1.0]);
        close(&mix(Color::Screen, s, d), &[0.68, 0.55, 0.95]);
        close(&mix(Color::ColorBurn, s, d), &[0.0, 0.0, 1.0 - 0.5 / 0.9]);
        close(&mix(Color::ColorDodge, s, d), &[0.75, 0.2, 1.0]);
        close(&mix(Color::Overlay, s, d), &[0.36, 0.1, 0.9]);
        close(&mix(Color::HardLight, s, d), &[0.24, 0.1, 0.9]);
        close(&mix(Color::LinearLight, s, d), &[0.0, 0.1, 1.0]);
        let c = mix(Color::Tint, s, d);
        assert!((luma(c) - luma(d)).abs() < 1e-5);
        let h = mix(Color::Hue, s, [0.5; 3]);
        close(&h, &[0.5; 3]);
    }

    #[test]
    fn alpha_modes_share_the_pixel() {
        // Half of a red pixel, multiplied with its alpha.
        let red = [0.5, 0.0, 0.0];
        let blue = [0.0, 0.0, 0.5, 0.5];
        let m = |alpha| Mode {
            color: Color::Normal,
            alpha,
        };
        close(
            &put(m(Alpha::Over), red, 0.5, 1.0, blue),
            &[0.5, 0.0, 0.25, 0.75],
        );
        close(
            &put(m(Alpha::Atop), red, 0.5, 1.0, blue),
            &[0.25, 0.0, 0.25, 0.5],
        );
        close(
            &put(m(Alpha::Out), red, 0.5, 1.0, blue),
            &[0.0, 0.0, 0.25, 0.25],
        );
        close(
            &put(m(Alpha::Conjoint), red, 0.5, 1.0, blue),
            &[0.5, 0.0, 0.0, 0.5],
        );
        close(
            &put(m(Alpha::Disjoint), red, 0.5, 1.0, blue),
            &[0.5, 0.0, 0.5, 1.0],
        );
        let add = Mode::from_flags(1);
        close(&put(add, red, 0.5, 1.0, blue), &[0.5, 0.0, 0.5, 0.5]);
        assert_eq!(
            Mode::from_stored(262),
            Mode {
                color: Color::Multiply,
                alpha: Alpha::Atop
            }
        );
    }
}
