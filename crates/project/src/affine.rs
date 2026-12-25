//! Double precision transforms, as the texture placement stores them.

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Affine {
    pub m00: f64,
    pub m01: f64,
    pub m02: f64,
    pub m10: f64,
    pub m11: f64,
    pub m12: f64,
}

impl Affine {
    pub const IDENTITY: Affine = Affine::scale(1.0, 1.0);

    pub const fn translate(x: f64, y: f64) -> Self {
        Affine {
            m02: x,
            m12: y,
            ..Affine::scale(1.0, 1.0)
        }
    }

    pub const fn scale(x: f64, y: f64) -> Self {
        Affine {
            m00: x,
            m01: 0.0,
            m02: 0.0,
            m10: 0.0,
            m11: y,
            m12: 0.0,
        }
    }

    /// First `other`, then `self`.
    pub fn after(&self, o: &Affine) -> Affine {
        Affine {
            m00: self.m00 * o.m00 + self.m01 * o.m10,
            m01: self.m00 * o.m01 + self.m01 * o.m11,
            m02: self.m00 * o.m02 + self.m01 * o.m12 + self.m02,
            m10: self.m10 * o.m00 + self.m11 * o.m10,
            m11: self.m10 * o.m01 + self.m11 * o.m11,
            m12: self.m10 * o.m02 + self.m11 * o.m12 + self.m12,
        }
    }

    /// `None` for a transform that flattens the plane.
    pub fn inverse(&self) -> Option<Affine> {
        // Transforms without rotation have a more exact way.
        if self.m01 == 0.0 && self.m10 == 0.0 {
            if self.m00 == 0.0 || self.m11 == 0.0 {
                return None;
            }
            return Some(Affine {
                m02: -self.m02 / self.m00,
                m12: -self.m12 / self.m11,
                ..Affine::scale(1.0 / self.m00, 1.0 / self.m11)
            });
        }
        let det = self.m00 * self.m11 - self.m01 * self.m10;
        (det.abs() > f64::MIN_POSITIVE).then(|| Affine {
            m00: self.m11 / det,
            m10: -self.m10 / det,
            m01: -self.m01 / det,
            m11: self.m00 / det,
            m02: (self.m01 * self.m12 - self.m11 * self.m02) / det,
            m12: (self.m10 * self.m02 - self.m00 * self.m12) / det,
        })
    }

    pub fn apply(&self, x: f32, y: f32) -> [f32; 2] {
        let p = self.apply_f64([f64::from(x), f64::from(y)]);
        p.map(|v| v as f32)
    }

    pub fn apply_f64(&self, [x, y]: [f64; 2]) -> [f64; 2] {
        [
            self.m00 * x + self.m01 * y + self.m02,
            self.m10 * x + self.m11 * y + self.m12,
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_inverse_undoes_the_transform() {
        let t = Affine {
            m00: 0.5,
            m01: -2.0,
            m02: 7.0,
            m10: 1.5,
            m11: 0.25,
            m12: -3.0,
        };
        for t in [
            t,
            Affine {
                m01: 0.0,
                m10: 0.0,
                ..t
            },
        ] {
            let [x, y] = t.apply(12.0, -5.0);
            assert_eq!(t.inverse().unwrap().apply(x, y), [12.0, -5.0]);
        }
        assert_eq!(Affine::scale(0.0, 1.0).inverse(), None);
    }
}
