//! Numbers the way the Java of the reference (version 17) prints them. Compared
//! with 700,000 numbers it printed: only 31 beyond 1e24 end in another digit.

/// `Float.toString`.
pub fn java_f32(v: f32) -> String {
    if !v.is_finite() {
        return special(f64::from(v));
    }
    if let Some(digits) = whole(f64::from(v), 24) {
        return layout(&digits);
    }
    let exact = |places: usize| format!("{v:.places$e}");
    layout(&shortest(&format!("{v:e}"), exact, |s| s.parse() == Ok(v)))
}

/// `Double.toString`.
pub fn java_f64(v: f64) -> String {
    if !v.is_finite() {
        return special(v);
    }
    if let Some(digits) = whole(v, 53) {
        return layout(&digits);
    }
    let exact = |places: usize| format!("{v:.places$e}");
    layout(&shortest(&format!("{v:e}"), exact, |s| s.parse() == Ok(v)))
}

/// Whole numbers beyond the precision of the type show more digits than
/// needed: all but those that say nothing.
fn whole(v: f64, bits: i32) -> Option<String> {
    let size = v.abs();
    if size.fract() != 0.0 || !(1e7..9.2e18).contains(&size) {
        return None;
    }
    let mut n = size as u64;
    let spare = 63 - n.leading_zeros() as i32 - bits - 1;
    let mut exponent = 0;
    if spare > 1 {
        exponent = (f64::from(spare) * std::f64::consts::LOG10_2) as u32;
        let unit = 10u64.pow(exponent);
        n = n / unit + u64::from(exponent > 0 && n % unit >= unit / 2);
    }
    let digits = n.to_string();
    let exponent = exponent as usize + digits.len() - 1;
    let (first, rest) = digits.split_at(1);
    let rest = rest.trim_end_matches('0');
    let sign = if v < 0.0 { "-" } else { "" };
    let point = if rest.is_empty() { "" } else { "." };
    Some(format!("{sign}{first}{point}{rest}e{exponent}"))
}

/// Of two shortest texts that are equally near, Java takes the one with an even
/// digit at the end; Rust the larger one.
fn shortest(text: &str, exact: impl Fn(usize) -> String, same: impl Fn(&str) -> bool) -> String {
    let Some((digits, exponent)) = text.split_once('e') else {
        return text.to_owned();
    };
    let last = digits.as_bytes()[digits.len() - 1] - b'0';
    let Some((_, rest)) = digits.split_once('.').filter(|_| last % 2 == 1) else {
        return text.to_owned();
    };
    // One more digit that is a five, and nothing behind it.
    let one = exact(rest.len() + 1);
    let more = exact(rest.len() + 25);
    let head = |s: &str| {
        s.split_once('e')
            .map(|(d, _)| d.to_owned())
            .unwrap_or_default()
    };
    let (one, more) = (head(&one), head(&more));
    let tie = one.ends_with('5')
        && more
            .strip_prefix(&one)
            .is_some_and(|r| r.bytes().all(|b| b == b'0'));
    if !tie {
        return text.to_owned();
    }
    let below = &one[..one.len() - 1];
    let even = format!("{}{}e{exponent}", &digits[..digits.len() - 1], last - 1);
    // The digits were rounded up from an even one.
    if format!("{below}e{exponent}") == even && same(&even) {
        return even;
    }
    text.to_owned()
}

fn special(v: f64) -> String {
    let name = match v {
        v if v.is_nan() => "NaN",
        v if v > 0.0 => "Infinity",
        _ => "-Infinity",
    };
    name.to_owned()
}

/// From the shortest digits with an exponent, such as `1.25e-4`. Java uses an
/// exponent below 1e-3 and from 1e7, and always shows one decimal.
fn layout(short: &str) -> String {
    let (digits, exponent) = short.split_once('e').unwrap_or((short, "0"));
    let exponent: i32 = exponent.parse().unwrap_or(0);
    let (sign, digits) = match digits.strip_prefix('-') {
        Some(d) => ("-", d),
        None => ("", digits),
    };
    let (whole, rest) = digits.split_once('.').unwrap_or((digits, ""));
    if whole == "0" {
        return format!("{sign}0.0");
    }
    if !(-3..7).contains(&exponent) {
        let rest = if rest.is_empty() { "0" } else { rest };
        return format!("{sign}{whole}.{rest}E{exponent}");
    }
    let digits = format!("{whole}{rest}");
    if exponent < 0 {
        let zeros = "0".repeat(exponent.unsigned_abs() as usize - 1);
        return format!("{sign}0.{zeros}{digits}");
    }
    let point = exponent as usize + 1;
    if digits.len() <= point {
        let zeros = "0".repeat(point - digits.len());
        return format!("{sign}{digits}{zeros}.0");
    }
    format!("{sign}{}.{}", &digits[..point], &digits[point..])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_look_like_java() {
        for (v, s) in [
            (0.0, "0.0"),
            (-0.0, "-0.0"),
            (1.0, "1.0"),
            (0.75000006, "0.75000006"),
            (1e-4, "1.0E-4"),
            (0.001, "0.001"),
            (-0.012345, "-0.012345"),
            (1234567.0, "1234567.0"),
            (1.25e7, "1.25E7"),
            (100.5, "100.5"),
            // In the middle between ...12 and ...13.
            (749_273.0 / 16.0, "46829.562"),
            (-13_589.0 / 64.0, "-212.32812"),
            (51_909.0 / 32.0, "1622.1562"),
            (0.1875, "0.1875"),
            // Whole numbers with more digits than needed.
            (1.283_473_5e9, "1.28347354E9"),
            (-1.824_842e16, "-1.82484205E16"),
        ] {
            assert_eq!(java_f32(v), s);
        }
        assert_eq!(java_f64(9.799498746867165), "9.799498746867165");
        assert_eq!(java_f64(f64::MAX), "1.7976931348623157E308");
        let tie = "64.606842041015625".parse().unwrap();
        assert_eq!(java_f64(tie), "64.60684204101562");
        assert_eq!(java_f64(f64::NAN), "NaN");
    }
}
