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
/// The mantissa is 0 or in `[1, 2)`, so a product of two mantissas is below 4 and a sum below 4:
/// no operation overflows, and none loops. Each operation rounds once, so the relative error of a
/// product of `k` factors is at most about `k` units of `2^-53`. Exponents saturate at the ends
/// of `i64`, far past any count whose ratio to another an `f64` can hold.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Scaled {
    mantissa: f64,
    exponent: i64,
}

impl Scaled {
    /// The count `x`.
    ///
    /// # Panics
    ///
    /// If `x` is negative, NaN or infinite: a count is a finite nonnegative number.
    pub fn new(x: f64) -> Self {
        assert!(
            x.is_finite() && x >= 0.0,
            "a count is finite and nonnegative, not {x}"
        );
        Self {
            mantissa: x,
            exponent: 0,
        }
        .normalized()
    }

    /// `2^e`. An `e` past `i64::MAX` is taken as `i64::MAX`.
    pub fn pow2(e: u64) -> Self {
        Self {
            mantissa: 1.0,
            exponent: i64::try_from(e).unwrap_or(i64::MAX),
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

    /// `self * x`.
    ///
    /// # Panics
    ///
    /// If `x` is negative, NaN or infinite, as [`Scaled::new`].
    pub fn times(self, x: f64) -> Self {
        let x = Self::new(x);
        Self {
            mantissa: self.mantissa * x.mantissa,
            exponent: self.exponent.saturating_add(x.exponent),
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
            mantissa: big.mantissa
                + ldexp(small.mantissa, small.exponent.saturating_sub(big.exponent)),
            exponent: big.exponent,
        }
        .normalized()
    }

    /// `self - x` for `x` at most `self`; 0 if `x` is above it.
    pub fn minus(self, x: f64) -> Self {
        let x = Self::new(x);
        if x.mantissa == 0.0 {
            return self;
        }
        if self.mantissa == 0.0 || x.exponent > self.exponent {
            return Self::new(0.0);
        }
        let rest = self.mantissa - ldexp(x.mantissa, x.exponent.saturating_sub(self.exponent));
        Self {
            mantissa: rest.max(0.0),
            exponent: self.exponent,
        }
        .normalized()
    }

    /// `numer / self` as an `f64` (0 when the quotient is below the smallest subnormal).
    pub fn divide(numer: f64, denom: Self) -> f64 {
        ldexp(numer / denom.mantissa, denom.exponent.saturating_neg())
    }

    /// The same count with its mantissa in `[1, 2)`, or 0 with exponent 0. Without a loop: the
    /// mantissa and the binary exponent are read from the bits.
    fn normalized(self) -> Self {
        if self.mantissa == 0.0 {
            return Self {
                mantissa: 0.0,
                exponent: 0,
            };
        }
        let (mantissa, e) = frexp(self.mantissa);
        Self {
            mantissa,
            exponent: self.exponent.saturating_add(e),
        }
    }
}

/// `(m, e)` with `x = m * 2^e` and `m` in `[1, 2)`, for a finite `x > 0`; exact.
fn frexp(x: f64) -> (f64, i64) {
    const FRACTION: u64 = (1 << 52) - 1;
    let bits = x.to_bits();
    let biased = ((bits >> 52) & 0x7ff) as i64;
    if biased == 0 {
        // Subnormal: scale into the normal range first (exact, a power of two).
        let (m, e) = frexp(x * 2f64.powi(64));
        return (m, e - 64);
    }
    (
        f64::from_bits((bits & FRACTION) | (1023 << 52)),
        biased - 1023,
    )
}

/// `x * 2^e`, with the scaling done in steps so no intermediate overflows; rounding happens once
/// unless the result is subnormal.
pub(crate) fn ldexp(mut x: f64, mut e: i64) -> f64 {
    let step = i64::from(SHIFT);
    // Bounded: |e| falls by 512 each step, and a finite nonzero x leaves f64's range (becoming
    // 0 or infinite) within 5 steps, which ends the loop.
    while e > step && x.is_finite() && x != 0.0 {
        x *= 2f64.powi(SHIFT);
        e -= step;
    }
    while e < -step && x.is_finite() && x != 0.0 {
        x *= 2f64.powi(-SHIFT);
        e += step;
    }
    if x == 0.0 || !x.is_finite() {
        return x;
    }
    // Here |e| <= 512.
    x * 2f64.powi(e as i32)
}

const SHIFT: i32 = 512;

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

    #[test]
    fn scaled_never_overflows_or_loops() {
        // A product past f64's range: (2^1023)^2 = 2^2046, with an exact mantissa.
        let big = Scaled::new(2f64.powi(1023)).times(2f64.powi(1023));
        assert_eq!(big, Scaled::pow2(2046));
        // 2^-1046 is subnormal: 2^28 units of the smallest subnormal, 2^-1074.
        assert_eq!(
            Scaled::divide(2f64.powi(1000), big),
            f64::from_bits(1 << 28)
        );
        // f64::MAX squared, a thousand times over, stays finite and is never 0.
        let mut huge = Scaled::new(f64::MAX);
        for _ in 0..1000 {
            huge = huge.times(f64::MAX);
        }
        assert_eq!(Scaled::divide(1.0, huge), 0.0);
        // Exponents past i64: saturated, not wrapped to a negative exponent.
        let top = Scaled::pow2(u64::MAX);
        assert_eq!(top, Scaled::pow2(i64::MAX as u64));
        assert_eq!(Scaled::divide(1.0, top), 0.0);
        assert_eq!(Scaled::divide(1.0, top.times(4.0).plus(top)), 0.0);
        // An exponent whose low 32 bits are large: no NaN from 0 times an infinite power.
        assert_eq!(
            Scaled::divide(1.0, Scaled::pow2((1 << 40) + (1 << 30))),
            0.0
        );
        // Subnormal counts keep their exact value.
        let tiny = Scaled::new(f64::from_bits(1));
        assert_eq!(
            Scaled::divide(1.0, tiny.times(2f64.powi(1000)).times(2f64.powi(74))),
            1.0
        );
        // Taking 0 away from a count below 1 leaves it.
        assert_eq!(Scaled::new(0.5).minus(0.0), Scaled::new(0.5));
        // minus with x above self, or at self, gives 0.
        assert_eq!(Scaled::new(3.0).minus(5.0), Scaled::new(0.0));
        assert_eq!(Scaled::pow2(80).minus(2f64.powi(80)), Scaled::new(0.0));
        assert_eq!(Scaled::new(0.0).minus(0.0), Scaled::new(0.0));
    }

    #[test]
    #[should_panic(expected = "a count is finite and nonnegative")]
    fn scaled_refuses_nan() {
        let _ = Scaled::new(f64::NAN);
    }

    #[test]
    #[should_panic(expected = "a count is finite and nonnegative")]
    fn scaled_refuses_a_negative_factor() {
        let _ = Scaled::new(2.0).times(-1.0);
    }

    #[test]
    #[should_panic(expected = "a count is finite and nonnegative")]
    fn scaled_refuses_infinity() {
        let _ = Scaled::new(f64::INFINITY);
    }
}
