//! Seeded RNG + sampling + combinatorics helpers for the generators.
//!
//! We drive `rand_pcg::Pcg64Mcg` through the version-stable `rand_core` traits
//! (`SeedableRng::seed_from_u64` + `RngCore::next_u64`) and derive all sampling
//! primitives ourselves. This sidesteps rand 0.10's `Rng`/`RngExt` trait split
//! (the probe showed `random_range` moved to `RngExt`) and guarantees a fixed,
//! documented f64 construction for cross-build reproducibility.

use rand_core::{Rng, SeedableRng};
use rand_pcg::Pcg64Mcg;

/// Build a `Pcg64Mcg` from an optional seed. `None` uses a fixed default seed so
/// that "unseeded" callers are STILL deterministic within a process/build
/// (III.7: non-determinism is a bug — we never reach for entropy).
pub fn seeded_rng(seed: Option<u64>) -> Pcg64Mcg {
    Pcg64Mcg::seed_from_u64(seed.unwrap_or(0))
}

/// A uniform f64 in `[0, 1)` from 53 bits of the generator (IEEE-754 double
/// mantissa). Fixed construction: `(next_u64() >> 11) / 2^53`.
pub fn uniform_f64(rng: &mut Pcg64Mcg) -> f64 {
    let bits = rng.next_u64() >> 11;
    (bits as f64) * (1.0f64 / ((1u64 << 53) as f64))
}

/// A uniform integer in `[0, n)`. Panics via debug-assert if `n == 0`.
/// Uses modulo reduction (deterministic; slight low-bit bias is acceptable —
/// generator conformance is structural, not sequence-exact).
pub fn random_below(rng: &mut Pcg64Mcg, n: u64) -> u64 {
    debug_assert!(n > 0, "random_below requires n > 0");
    rng.next_u64() % n
}

/// Sample `k` distinct indices from `0..pool_len` (partial Fisher–Yates).
/// Returns them in draw order. Requires `k <= pool_len`.
pub fn choice_without_replacement(rng: &mut Pcg64Mcg, pool_len: usize, k: usize) -> Vec<usize> {
    debug_assert!(k <= pool_len, "cannot draw {k} distinct from {pool_len}");
    let mut idx: Vec<usize> = (0..pool_len).collect();
    let mut out = Vec::with_capacity(k);
    // Bounded loop: exactly k iterations.
    for i in 0..k {
        let remaining = pool_len - i;
        let j = i + (random_below(rng, remaining as u64) as usize);
        idx.swap(i, j);
        out.push(idx[i]);
    }
    out
}

/// The geometric sampler: the number of Bernoulli(`p`) trials up to and including the first
/// success, at least 1.
///
/// XGI: `ceil(log(r) / log(1 - p))`, `p == 1 -> 1`, `p == 0 -> inf`
/// (`xgi/utils/utilities.py`). The denominator here is `ln_1p(-p)`, which is `ln(1 - p)` without
/// the rounding of `1 - p`: below `p = 2^-53` that difference is `1.0`, XGI's `log(1 - p)` is 0
/// and it returns `inf`, so a skip-sampling generator adds no edge whatever the candidate count
/// (register D81). The count is a `u128`, as the candidate indices are: a skip over `n^m` tuples
/// can pass `2^64`. `p >= 1` gives 1; `p <= 0` and NaN give the `u128::MAX` "never" sentinel, and
/// so does a count too large for `u128`. Callers advance with `saturating_add`.
pub fn geometric(p: f64, rng: &mut Pcg64Mcg) -> u128 {
    if p >= 1.0 {
        return 1;
    }
    if p.is_nan() || p <= 0.0 {
        return u128::MAX; // "never": callers guard p > 0 or saturate
    }
    let mut r = uniform_f64(rng);
    if r <= 0.0 {
        r = f64::MIN_POSITIVE; // avoid log(0)
    }
    // Both logarithms are negative, so the quotient is positive (r < 1 strictly) or +inf.
    let g = (r.ln() / (-p).ln_1p()).ceil();
    if g >= u128::MAX as f64 {
        u128::MAX
    } else if g >= 1.0 {
        g as u128
    } else {
        1
    }
}

/// Exact binomial coefficient `C(n, k)` (0 if `k > n`). Multiplicative form,
/// integer-exact because the running product of `k` consecutive integers is
/// divisible by `k!` at each step.
///
/// FINDING 2: the running product `acc * (n - i)` (computed BEFORE dividing by
/// `(i + 1)`) can exceed `u64::MAX` even when the final `C(n, k)` itself fits
/// in a `u64` (e.g. `comb(100, 16)` — see `test_comb_large_but_legal_does_not_panic_and_matches_oracle`).
/// We accumulate in `u128` (headroom for any `n, k` we realistically see —
/// XGI itself uses `scipy.special.comb(..., exact=True)`, i.e. Python
/// bigints) and only narrow to `u64` once, at the end. If even the `u128`
/// product overflows (astronomically large `n`/`k`) or the final value
/// exceeds `u64::MAX`, we saturate to `u64::MAX` rather than panic/wrap. A
/// saturated count is not a candidate count: the skip-sampling generators use
/// [`comb_u128`], which is exact or `None`.
pub fn comb(n: u64, k: u64) -> u64 {
    if k > n {
        return 0;
    }
    let k = k.min(n - k);
    let mut acc: u128 = 1;
    // Bounded loop: exactly k iterations.
    for i in 0..k {
        let numerator = match acc.checked_mul((n - i) as u128) {
            Some(v) => v,
            None => return u64::MAX,
        };
        acc = numerator / ((i + 1) as u128);
    }
    acc.min(u64::MAX as u128) as u64
}

/// Exact binomial coefficient `C(n, k)` in `u128`, or `None` when it does not fit (0 if `k > n`).
///
/// The skip-sampling generators index every candidate edge, so their candidate count must be
/// exact: [`comb`] saturates at `u64::MAX`, which would cut the index space short and leave out
/// every combination past it (register D81). `C(n, k)` divides each running product exactly.
pub fn comb_u128(n: u64, k: u64) -> Option<u128> {
    if k > n {
        return Some(0);
    }
    let k = k.min(n - k);
    let mut acc: u128 = 1;
    // Bounded loop: exactly k iterations. After step i, acc = C(n, i + 1) = C(n, i) * (n - i) / (i + 1).
    // With g = gcd(C(n, i), i + 1), (i + 1) / g divides n - i, so the step never forms a value
    // above C(n, i + 1): None means C(n, k) itself exceeds u128.
    for i in 0..k {
        let (top, bottom) = ((n - i) as u128, (i + 1) as u128);
        let g = gcd(acc, bottom);
        acc = (acc / g).checked_mul(top / (bottom / g))?;
    }
    Some(acc)
}

fn gcd(mut a: u128, mut b: u128) -> u128 {
    // Bounded: Euclid's algorithm takes O(log b) steps.
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

/// Map a linear index to the `m`-combination of `0..n` at that index (sorted,
/// strictly increasing). Port of `_index_to_edge_comb` (`uniform.py:457`).
///
/// `index` must be below `C(n, m)`, and `C(n, m)` must fit in `u128` ([`comb_u128`]); every
/// partial count is then at most `C(n, m)`.
pub fn index_to_edge_comb(index: u128, n: u64, m: u64) -> Vec<usize> {
    let mut c: Vec<usize> = Vec::with_capacity(m as usize);
    let mut r = index + 1; // 1-indexed internally
    let mut cs: u64 = 0;
    // Bounded loop: exactly m iterations.
    for s in 1..=m {
        // Bounded: cs climbs within 0..n, at most n steps; an index past C(n, m) runs out of
        // members and stops.
        while let Some(rest) = n.checked_sub(1 + cs) {
            let take = comb_u128(rest, m - s).unwrap_or(u128::MAX);
            if r > take {
                r -= take;
                cs += 1;
            } else {
                break;
            }
        }
        c.push(cs as usize);
        cs += 1;
    }
    c
}

/// Map a linear index to an `m`-tuple over `0..n` with repetition (product order,
/// last coordinate fastest). Port of `_index_to_edge_prod` (`uniform.py:405`).
///
/// `index` must be below `n^m`, and `n^m` must fit in `u128`.
pub fn index_to_edge_prod(index: u128, n: u64, m: u64) -> Vec<usize> {
    let n = n as u128;
    let mut out = Vec::with_capacity(m as usize);
    // Bounded loop: exactly m iterations.
    for r in (0..m).rev() {
        let place = n.saturating_pow(r as u32);
        out.push(((index / place) % n) as usize);
    }
    out
}
