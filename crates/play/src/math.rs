//! Number helpers. Trigonometry goes through `f64` as in the reference, so
//! results agree to the last bits.

pub type Vec2 = [f32; 2];

pub fn sin(x: f32) -> f32 {
    f64::from(x).sin() as f32
}

pub fn cos(x: f32) -> f32 {
    f64::from(x).cos() as f32
}

fn sqrt(x: f32) -> f32 {
    f64::from(x).sqrt() as f32
}

fn cbrt(x: f32) -> f32 {
    f64::from(x).cbrt() as f32
}

/// Smooth step from 0 at 0 to 1 at 1.
pub fn ease(x: f32) -> f32 {
    if x < 0.0 {
        0.0
    } else if x > 1.0 {
        1.0
    } else {
        (0.5 - 0.5 * f64::from(x * std::f32::consts::PI).cos()) as f32
    }
}

pub fn mix(a: f32, b: f32, t: f32) -> f32 {
    a * (1.0 - t) + b * t
}

/// Angle from one direction to another, within half a turn.
pub fn angle_between(from: Vec2, to: Vec2) -> f32 {
    use std::f32::consts::PI;
    let angle = |v: Vec2| f64::from(v[1]).atan2(f64::from(v[0])) as f32;
    let mut a = angle(to) - angle(from);
    while a < -PI {
        a += PI * 2.0;
    }
    while a > PI {
        a -= PI * 2.0;
    }
    a
}

/// Turn a vector the way the reference does: the new x already enters the
/// new y, so this is a rotation only for small angles.
pub fn turn(v: Vec2, angle: f32) -> Vec2 {
    let x = cos(angle) * v[0] - sin(angle) * v[1];
    [x, sin(angle) * x + v[1] * cos(angle)]
}

const TINY: f32 = 1e-5;

fn quadratic_root(a: f32, b: f32, c: f32) -> f32 {
    if a.abs() < TINY {
        if b.abs() < TINY { -c } else { -c / b }
    } else {
        -(b + sqrt(b * b - 4.0 * a * c)) / (2.0 * a)
    }
}

/// A root of ax³ + bx² + cx + d between 0 and 1.
pub fn cubic_root(a: f32, b: f32, c: f32, d: f32) -> f32 {
    use std::f32::consts::PI;
    if a.abs() < TINY {
        return quadratic_root(b, c, d).clamp(0.0, 1.0);
    }
    let (b, c, d) = (b / a, c / a, d / a);
    let p = (3.0 * c - b * b) / 3.0;
    let q = (2.0 * b * b * b - 9.0 * b * c + 27.0 * d) / 27.0;
    let (p3, q2) = (p / 3.0, q / 2.0);
    let discriminant = q2 * q2 + p3 * p3 * p3;
    let fits = |x: f32| (x - 0.5).abs() < 0.51;
    let root = if discriminant < 0.0 {
        let m = -p / 3.0;
        let r = sqrt(m * m * m);
        let angle = f64::from((-q / (2.0 * r)).clamp(-1.0, 1.0)).acos() as f32;
        let r = 2.0 * cbrt(r);
        let at = |turn: f32| r * cos((angle + turn) / 3.0) - b / 3.0;
        [at(0.0), at(PI * 2.0)]
            .into_iter()
            .find(|&x| fits(x))
            .unwrap_or_else(|| at(PI * 4.0))
    } else if discriminant == 0.0 {
        let u = -cbrt(q2);
        let first = 2.0 * u - b / 3.0;
        if fits(first) { first } else { -u - b / 3.0 }
    } else {
        let s = sqrt(discriminant);
        cbrt(s - q2) - cbrt(s + q2) - b / 3.0
    };
    root.clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cubic_roots_solve_the_equation() {
        // x³, a line, three roots of which one is in range, and a double root.
        for (k, want) in [
            ([1.0, 0.0, 0.0, -0.125], 0.5),
            ([0.0, 0.0, 2.0, -1.0], 0.5),
            ([1.0, -1.25, -1.75, 0.5], 0.25),
            ([-2.0, 3.0, 0.0, -0.5], 0.5),
        ] {
            let x = cubic_root(k[0], k[1], k[2], k[3]);
            assert!((x - want).abs() < 1e-5, "{k:?}: {x}");
        }
    }

    #[test]
    fn angles_take_the_short_way() {
        let a = angle_between([-1.0, 0.1], [-1.0, -0.1]);
        assert!((a - 0.199_337).abs() < 1e-5, "{a}");
        assert_eq!([ease(-1.0), ease(0.5), ease(2.0)], [0.0, 0.5, 1.0]);
    }
}
