//! Binomial coefficients and counts that do not overflow.
//!
//! XGI counts possible edges with Python's integers, which have no limit. Here a count is exact in
//! `u128` while it fits ([`binomial_u128`]), and past that it is carried as a scaled `f64`
//! ([`Scaled`]), a mantissa times a power of two, so a ratio such as a density is computed from a
//! count of any size without overflow or wraparound.

/// Exact binomial coefficient `C(n, k)` in `u128`, or `None` when it does not fit (0 if `k > n`).
///
/// Each step is `C(n, s) = C(n, s - 1) * (n - s + 1) / s`. With `g = gcd(C(n, s - 1), s)`,
/// `s / g` divides `n - s + 1`, so no step forms a value above `C(n, s)`: `None` means
/// `C(n, k)` itself exceeds `u128::MAX`.
pub fn binomial_u128(n: u64, k: u64) -> Option<u128> {
    if k > n {
        return Some(0);
    }
    let k = k.min(n - k);
    let mut acc: u128 = 1;
    // Bounded loop: exactly k iterations.
    for size in 1..=k {
        acc = next_binomial(acc, n, size)?;
    }
    Some(acc)
}

/// `C(n, size)` from `c = C(n, size - 1)`, for `1 <= size <= n`, or `None` past `u128`.
pub(crate) fn next_binomial(c: u128, n: u64, size: u64) -> Option<u128> {
    let (top, bottom) = (u128::from(n + 1 - size), u128::from(size));
    let g = gcd(c, bottom);
    (c / g).checked_mul(top / (bottom / g))
}

fn gcd(mut a: u128, mut b: u128) -> u128 {
    // Bounded: Euclid's algorithm takes O(log b) steps.
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

/// A nonnegative count `mantissa * 2^exponent`, for counts past `u128` and past `f64`'s range.
///
/// The mantissa is kept within `[2^-512, 2^512]` (or 0), so products and sums of counts never
/// overflow; the relative error of a product of `k` factors is at most about `k` units of `2^-53`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Scaled {
    mantissa: f64,
    exponent: i64,
}

const SHIFT: i32 = 512;

impl Scaled {
    /// The count `x`, a finite nonnegative number.
    pub fn new(x: f64) -> Self {
        Self {
            mantissa: x,
            exponent: 0,
        }
        .normalized()
    }

    /// `2^e`.
    pub fn pow2(e: u64) -> Self {
        Self {
            mantissa: 1.0,
            exponent: e as i64,
        }
    }

    /// `C(n, k)`: exact while it fits `u128`, else a product of `min(k, n - k)` factors.
    pub fn binomial(n: u64, k: u64) -> Self {
        if let Some(c) = binomial_u128(n, k) {
            return Self::new(c as f64);
        }
        let k = k.min(n - k);
        let mut out = Self::new(1.0);
        // Bounded loop: exactly k iterations, each factor (n - k + i) / i at most n.
        for i in 1..=k {
            out = out.times((n - k + i) as f64 / i as f64);
        }
        out
    }

    /// `self * x` for a finite nonnegative `x`.
    pub fn times(self, x: f64) -> Self {
        Self {
            mantissa: self.mantissa * x,
            exponent: self.exponent,
        }
        .normalized()
    }

    /// `self + other`.
    pub fn plus(self, other: Self) -> Self {
        if other.mantissa == 0.0 {
            return self;
        }
        if self.mantissa == 0.0 {
            return other;
        }
        let (big, small) = if self.exponent >= other.exponent {
            (self, other)
        } else {
            (other, self)
        };
        Self {
            mantissa: big.mantissa + ldexp(small.mantissa, small.exponent - big.exponent),
            exponent: big.exponent,
        }
        .normalized()
    }

    /// `self - x` for `x` at most `self`.
    pub fn minus(self, x: f64) -> Self {
        Self {
            mantissa: self.mantissa - ldexp(x, -self.exponent),
            exponent: self.exponent,
        }
        .normalized()
    }

    /// `numer / self` as an `f64` (0 when the quotient is below the smallest subnormal).
    pub fn divide(numer: f64, denom: Self) -> f64 {
        ldexp(numer / denom.mantissa, -denom.exponent)
    }

    fn normalized(mut self) -> Self {
        let up = 2f64.powi(SHIFT);
        let down = 2f64.powi(-SHIFT);
        // Bounded: each step moves the mantissa 512 binades toward [2^-512, 2^512], and an f64
        // spans fewer than 2200.
        while self.mantissa > up {
            self.mantissa *= down;
            self.exponent += i64::from(SHIFT);
        }
        while self.mantissa != 0.0 && self.mantissa < down {
            self.mantissa *= up;
            self.exponent -= i64::from(SHIFT);
        }
        self
    }
}

/// `x * 2^e`, with the scaling done in steps so no intermediate overflows; rounding happens once
/// unless the result is subnormal.
fn ldexp(mut x: f64, mut e: i64) -> f64 {
    let step = i64::from(SHIFT);
    // Bounded: |e| falls by 512 each step; a nonzero x leaves f64's range after about 4 steps.
    while e > step && x.is_finite() && x != 0.0 {
        x *= 2f64.powi(SHIFT);
        e -= step;
    }
    while e < -step && x != 0.0 {
        x *= 2f64.powi(-SHIFT);
        e += step;
    }
    x * 2f64.powi(e as i32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn binomial_u128_matches_pascal_and_the_edge_of_u128() {
        let mut row = vec![1u128];
        for n in 1..=130u64 {
            let mut next = vec![1u128; n as usize + 1];
            for k in 1..n as usize {
                next[k] = row[k - 1].saturating_add(row[k]);
            }
            row = next;
            for k in 0..=n {
                let pascal = row[k as usize];
                if pascal < u128::MAX {
                    assert_eq!(binomial_u128(n, k), Some(pascal), "C({n}, {k})");
                }
            }
        }
        // C(128, 64) = 2.4e37 fits; C(128, 63) * 65, its last naive product, does not.
        assert_eq!(
            binomial_u128(128, 64),
            Some(23_951_146_041_928_082_866_135_587_776_380_551_750)
        );
        assert_eq!(binomial_u128(200, 100), None); // 9.05e58
        assert_eq!(binomial_u128(3, 5), Some(0));
    }

    #[test]
    fn scaled_counts_past_f64() {
        // C(2000, 1000) = 2.05e600: Python's math.log10(math.comb(2000, 1000)) = 600.3113621048074.
        let c = Scaled::binomial(2000, 1000);
        let log10 = (c.mantissa.log2() + c.exponent as f64) * std::f64::consts::LOG10_2;
        assert!((log10 - 600.311_362_104_807_4).abs() < 1e-11, "{log10}");
        // 1 / C(1030, 515) is subnormal: Python's 1 / math.comb(1030, 515) = 3.496941992245984e-309.
        let q = Scaled::divide(1.0, Scaled::binomial(1030, 515));
        assert!(
            (q / 3.496_941_992_245_984e-309 - 1.0).abs() < 1e-10,
            "{q:e}"
        );
        assert_eq!(Scaled::divide(1.0, Scaled::pow2(1100)), 0.0);
        assert_eq!(Scaled::divide(3.0, Scaled::pow2(2)), 0.75);
        // C(99, 21) = 1.6e21 exceeds u64 but fits u128: exact.
        let exact = binomial_u128(99, 21).unwrap();
        assert_eq!(Scaled::binomial(99, 21), Scaled::new(exact as f64));
        let sum = Scaled::pow2(700).plus(Scaled::pow2(699)).minus(0.0);
        assert_eq!(Scaled::divide(3.0, sum), 2f64.powi(-699));
    }
}
