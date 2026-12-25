//! Parameter values to weights on key forms.

/// How close to a key a value counts as the key: 0.01 for a parameter with two
/// decimals.
pub fn snap(decimals: i32) -> f32 {
    0.1f64.powi(decimals) as f32
}

/// Where a value lies between keys.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Place {
    /// The key at or below the value.
    pub key: usize,
    /// Weight of the key after it; 0 exactly on a key.
    pub next: f32,
    /// The value is outside the keys: objects bound to it are not drawn.
    pub outside: bool,
}

pub fn place(keys: &[f32], value: f32, snap: f32) -> Place {
    let Some((&first, &last)) = keys.first().zip(keys.last()) else {
        return Place::default();
    };
    let outside = value < first - snap || value > last + snap;
    let after = keys.partition_point(|&k| k <= value + snap);
    if after == 0 {
        return Place {
            key: 0,
            next: 0.0,
            outside,
        };
    }
    let key = after - 1;
    let next = match keys.get(after) {
        Some(&k) if value > keys[key] + snap => (value - keys[key]) / (k - keys[key]),
        _ => 0.0,
    };
    Place { key, next, outside }
}

/// Piecewise linear function that is constant beyond its ends.
pub fn curve(keys: &[f32], values: &[f32], at: f32) -> f32 {
    let after = keys.partition_point(|&k| k <= at);
    match (after.checked_sub(1), keys.get(after)) {
        (Some(i), Some(&k)) => {
            let t = (at - keys[i]) / (k - keys[i]);
            t * values[after] + (1.0 - t) * values[i]
        }
        (Some(i), None) => values[i],
        (None, Some(_)) => values[0],
        (None, None) => 1.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_fall_between_keys() {
        let k = [-1.0, 0.0, 2.0];
        let p = |key, next, outside| Place { key, next, outside };
        let place = |k: &[f32], v| place(k, v, snap(3));
        assert_eq!(place(&k, -1.0), p(0, 0.0, false));
        assert_eq!(place(&k, -0.5), p(0, 0.5, false));
        assert_eq!(place(&k, 0.0005), p(1, 0.0, false));
        assert_eq!(place(&k, 1.5), p(1, 0.75, false));
        assert_eq!(place(&k, 2.0), p(2, 0.0, false));
        assert_eq!(place(&k, 3.0), p(2, 0.0, true));
        assert_eq!(place(&k, -3.0), p(0, 0.0, true));
        // Fewer decimals, more values that count as a key.
        assert_eq!(super::place(&k, 0.09, snap(1)), p(1, 0.0, false));
        assert_eq!(super::place(&k, 2.09, snap(1)), p(2, 0.0, false));
        assert_eq!(super::place(&k, -0.25, snap(2)), p(0, 0.75, false));
    }

    #[test]
    fn curves_are_flat_beyond_their_ends() {
        let f = |x| curve(&[0.0, 1.0, 3.0], &[1.0, 0.0, 0.5], x);
        assert_eq!(
            [-5.0, 0.0, 0.25, 1.0, 2.0, 9.0].map(f),
            [1.0, 1.0, 0.75, 0.0, 0.25, 0.5]
        );
    }
}
