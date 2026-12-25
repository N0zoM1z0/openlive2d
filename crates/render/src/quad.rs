//! Four numbers at once: the channels of a pixel. The results are the same to
//! the last bit with and without the instructions of the processor.

use std::ops::{Add, Mul, Sub};

#[cfg(target_arch = "x86_64")]
mod own {
    //! SAFETY: SSE2, which all of this needs, belongs to every processor of
    //! this kind, and nothing here goes through a pointer.

    use std::arch::x86_64::*;

    pub type Four = __m128;

    #[inline(always)]
    pub fn new([a, b, c, d]: [f32; 4]) -> Four {
        unsafe { _mm_setr_ps(a, b, c, d) }
    }

    #[inline(always)]
    pub fn array(v: Four) -> [f32; 4] {
        unsafe {
            let part = |v: Four| _mm_cvtss_f32(v);
            [
                part(v),
                part(_mm_shuffle_ps::<0b01>(v, v)),
                part(_mm_shuffle_ps::<0b10>(v, v)),
                part(_mm_shuffle_ps::<0b11>(v, v)),
            ]
        }
    }

    #[inline(always)]
    pub fn from_bytes(v: [u8; 4]) -> Four {
        unsafe {
            let (v, none) = (
                _mm_cvtsi32_si128(i32::from_le_bytes(v)),
                _mm_setzero_si128(),
            );
            _mm_cvtepi32_ps(_mm_unpacklo_epi16(_mm_unpacklo_epi8(v, none), none))
        }
    }

    /// Cut to 0 to 1, then rounded to 0 to 255.
    #[inline(always)]
    pub fn bytes(v: Four) -> [u8; 4] {
        unsafe {
            // The second operand comes out when one is not a number.
            let v = _mm_min_ps(_mm_max_ps(v, _mm_setzero_ps()), _mm_set1_ps(1.0));
            let v = _mm_add_ps(_mm_mul_ps(v, _mm_set1_ps(255.0)), _mm_set1_ps(0.5));
            let v = _mm_cvttps_epi32(v);
            let v = _mm_packs_epi32(v, v);
            _mm_cvtsi128_si32(_mm_packus_epi16(v, v)).to_le_bytes()
        }
    }

    #[inline(always)]
    pub fn is_zero(v: Four) -> bool {
        unsafe { _mm_movemask_ps(_mm_cmpeq_ps(v, _mm_setzero_ps())) == 0b1111 }
    }

    #[inline(always)]
    pub fn add(a: Four, b: Four) -> Four {
        unsafe { _mm_add_ps(a, b) }
    }

    #[inline(always)]
    pub fn sub(a: Four, b: Four) -> Four {
        unsafe { _mm_sub_ps(a, b) }
    }

    #[inline(always)]
    pub fn mul(a: Four, b: Four) -> Four {
        unsafe { _mm_mul_ps(a, b) }
    }

    #[inline(always)]
    pub fn min(a: Four, b: Four) -> Four {
        unsafe { _mm_min_ps(a, b) }
    }

    #[inline(always)]
    pub fn all(v: f32) -> Four {
        unsafe { _mm_set1_ps(v) }
    }
}

#[cfg_attr(target_arch = "x86_64", allow(dead_code))]
mod plain {
    pub type Four = [f32; 4];

    pub fn new(v: [f32; 4]) -> Four {
        v
    }

    pub fn array(v: Four) -> [f32; 4] {
        v
    }

    pub fn from_bytes(v: [u8; 4]) -> Four {
        v.map(f32::from)
    }

    pub fn bytes(v: Four) -> [u8; 4] {
        v.map(|v| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8)
    }

    pub fn is_zero(v: Four) -> bool {
        v == [0.0; 4]
    }

    fn both(a: Four, b: Four, f: impl Fn(f32, f32) -> f32) -> Four {
        [f(a[0], b[0]), f(a[1], b[1]), f(a[2], b[2]), f(a[3], b[3])]
    }

    pub fn add(a: Four, b: Four) -> Four {
        both(a, b, |a, b| a + b)
    }

    pub fn sub(a: Four, b: Four) -> Four {
        both(a, b, |a, b| a - b)
    }

    pub fn mul(a: Four, b: Four) -> Four {
        both(a, b, |a, b| a * b)
    }

    pub fn min(a: Four, b: Four) -> Four {
        both(a, b, f32::min)
    }

    pub fn all(v: f32) -> Four {
        [v; 4]
    }
}

#[cfg(not(target_arch = "x86_64"))]
use plain as own;

#[derive(Clone, Copy)]
pub struct Quad(own::Four);

impl Quad {
    #[inline(always)]
    pub fn new(v: [f32; 4]) -> Self {
        Quad(own::new(v))
    }

    #[inline(always)]
    pub fn all(v: f32) -> Self {
        Quad(own::all(v))
    }

    #[inline(always)]
    pub fn array(self) -> [f32; 4] {
        own::array(self.0)
    }

    /// 0 to 255.
    #[inline(always)]
    pub fn from_bytes(v: [u8; 4]) -> Self {
        Quad(own::from_bytes(v))
    }

    /// From 0 to 1; what lies outside is cut off.
    #[inline(always)]
    pub fn bytes(self) -> [u8; 4] {
        own::bytes(self.0)
    }

    #[inline(always)]
    pub fn is_zero(self) -> bool {
        own::is_zero(self.0)
    }

    #[inline(always)]
    pub fn min(self, o: Self) -> Self {
        Quad(own::min(self.0, o.0))
    }
}

impl Add for Quad {
    type Output = Quad;

    #[inline(always)]
    fn add(self, o: Self) -> Self {
        Quad(own::add(self.0, o.0))
    }
}

impl Sub for Quad {
    type Output = Quad;

    #[inline(always)]
    fn sub(self, o: Self) -> Self {
        Quad(own::sub(self.0, o.0))
    }
}

impl Mul for Quad {
    type Output = Quad;

    #[inline(always)]
    fn mul(self, o: Self) -> Self {
        Quad(own::mul(self.0, o.0))
    }
}

impl Mul<f32> for Quad {
    type Output = Quad;

    #[inline(always)]
    fn mul(self, o: f32) -> Self {
        self * Quad::all(o)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_processor_counts_like_plain_numbers() {
        let some = [
            [0.0, 0.25, 0.5, 1.0],
            [1.5, -0.5, f32::NAN, 0.001],
            [0.1, 0.2, 0.3, 0.999_99],
            [0.501_96, 0.7, 1.0 / 255.0, 1e-9],
        ];
        for a in some {
            assert_eq!(Quad::new(a).bytes(), plain::bytes(a), "{a:?}");
            assert_eq!(Quad::new(a).is_zero(), plain::is_zero(a));
            for b in some
                .into_iter()
                .filter(|b| !b[2].is_nan() && !a[2].is_nan())
            {
                let (x, y) = (Quad::new(a), Quad::new(b));
                assert_eq!((x + y).array(), plain::add(a, b));
                assert_eq!((x - y).array(), plain::sub(a, b));
                assert_eq!((x * y).array(), plain::mul(a, b));
                assert_eq!(x.min(y).array(), plain::min(a, b));
            }
        }
        assert!(Quad::all(0.0).is_zero());
        for v in 0..=255u8 {
            let p = [v, 255 - v, v / 2, 7];
            assert_eq!(Quad::from_bytes(p).array(), plain::from_bytes(p));
            assert_eq!((Quad::from_bytes(p) * (1.0 / 255.0)).bytes(), p);
        }
    }
}
