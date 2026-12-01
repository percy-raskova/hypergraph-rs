//! Tensor times same vector (TTSV) for the adjacency tensor of a nonuniform
//! hypergraph, computed edge by edge without forming the tensor.
//!
//! XGI parity: `xgi/utils/tensor.py` (`pairwise_incidence`, `banerjee_coeff`,
//! `ttsv1`, `ttsv2` and the two generating-function helpers). XGI's tensor
//! methods are under the Battelle Memorial Institute license reproduced in
//! `LICENSE-XGI.md`.
//!
//! # The tensor
//!
//! For a hypergraph whose largest edge has `r` nodes, the adjacency tensor `T`
//! of Banerjee, Char and Mondal is the symmetric order-`r` tensor over the
//! nodes with
//!
//! ```text
//! T[i₁, …, i_r] = l / α(l, r)   when {i₁, …, i_r} is an edge e of l nodes,
//! ```
//!
//! and 0 otherwise, where `α(l, r)` is the number of `r`-tuples whose entries
//! are exactly the `l` nodes of `e` (the surjections of `r` positions onto
//! `e`). An edge of `r` nodes contributes `1 / (r − 1)!` to each of its `r!`
//! orderings, so for a uniform hypergraph `T` is the usual adjacency tensor.
//!
//! [`ttsv1`] computes `T a^{r−1}`, the vector with entries
//! `Σ T[i, i₂, …, i_r] a_{i₂} ⋯ a_{i_r}`, and [`ttsv2`] computes `T a^{r−2}`,
//! the symmetric matrix with entries `Σ T[i, j, i₃, …, i_r] a_{i₃} ⋯ a_{i_r}`.
//! The sum over the tuples of an edge that start with fixed entries is a
//! coefficient of a product of exponential generating functions (Aksoy,
//! Amburg and Young, section 4), which is what both functions evaluate.
//!
//! Nodes are numbered `0..n` and edges `0..m`: `edges[e]` holds the node
//! numbers of edge `e` and `memberships[i]` the edge numbers of node `i`.
//!
//! # Divergences from XGI
//!
//! - XGI evaluates `α(l, r)` as the alternating sum
//!   `Σ (−1)ʲ C(l, j) (l − j)^r` in floating point, which cancels: it is off by
//!   about 1e-7 at `r = l = 20`, 5% at `r = l = 30` and has the wrong sign at
//!   `r = l = 40`. [`banerjee_coeff`] uses a recurrence of nonnegative terms,
//!   exact for every `r` up to 22 and within a few units in the last place
//!   beyond (register D72).
//! - On the diagonal of `ttsv2`, XGI's convolution branch builds the series of
//!   each other node `u` of the edge from `a[v]` instead of `a[u]`, so every
//!   diagonal entry contributed by an edge smaller than `r` is wrong (register
//!   D70). [`ttsv2`] uses `a[u]`; it agrees with a brute-force sum over the
//!   tensor to rounding.
//!
//! # Floating-point range
//!
//! The series are evaluated in `f64`, term by term as XGI evaluates them, so
//! the products are accurate while the terms `a_u^k / k!` stay in range.
//! Measured against exact rational arithmetic, for a hypergraph with one large
//! edge and `a` summing to 1 (as the centralities iterate it): a relative error
//! of at most 2e-14 for an edge of up to 80 nodes, 4e-5 at 100, and no correct
//! digit from about 110 nodes, where the terms underflow. From 171 nodes
//! `(r − 1)!` overflows and the products are NaN. XGI's are wrong much earlier,
//! through `α` (register D72), and it raises `OverflowError` from 171 nodes.
//!
//! # References
//!
//! - Sinan Aksoy, Ilya Amburg and Stephen Young, "Scalable tensor methods for
//!   nonuniform hypergraphs", SIAM Journal on Mathematics of Data Science 6
//!   (2024), <https://doi.org/10.1137/23M1584472>.
//! - Anirban Banerjee, Arnab Char and Bibhash Mondal, "Spectra of general
//!   hypergraphs", Linear Algebra and its Applications 518 (2017) 14–30,
//!   <https://doi.org/10.1016/j.laa.2016.12.022>.

use std::collections::BTreeMap;

/// `n!` as an `f64`: exact up to `22!`, correctly rounded up to `34!` (both
/// from integer arithmetic), and a running product beyond.
fn factorial(n: usize) -> f64 {
    let mut exact: u128 = 1;
    let mut k = 1usize;
    while k <= n && k <= 34 {
        exact *= k as u128;
        k += 1;
    }
    let mut out = exact as f64;
    while k <= n {
        out *= k as f64;
        k += 1;
    }
    out
}

/// `2^(l−1) < bound`, without overflow for large `l`.
fn two_pow_less_than(exponent: usize, bound: usize) -> bool {
    if exponent >= 64 {
        return false;
    }
    (1u128 << exponent) < bound as u128
}

/// The number of `max_size`-tuples whose entries are exactly a given set of
/// `size` elements (the surjections of `max_size` positions onto `size`
/// elements): `size! · S(max_size, size)`, with `S` a Stirling number of the
/// second kind. 0 when `size > max_size` or `size == 0 < max_size`.
///
/// XGI parity: `banerjee_coeff(size, max_size)` (`utils/tensor.py`), which
/// evaluates `Σ (−1)ʲ C(size, j) (size − j)^max_size` in floating point and
/// loses accuracy from `max_size ≈ 20` (register D72). This uses the
/// recurrence `Surj(r, l) = l · (Surj(r − 1, l) + Surj(r − 1, l − 1))`,
/// whose terms are nonnegative: exact while the values fit 53 bits, then
/// within about `max_size` units in the last place.
pub fn banerjee_coeff(size: usize, max_size: usize) -> f64 {
    if size > max_size {
        return 0.0;
    }
    surjection_counts(max_size)[size]
}

/// `Surj(r, l)` for `l = 0..=r`: the numbers [`banerjee_coeff`] returns, all
/// from one pass of the recurrence (`O(r²)`).
fn surjection_counts(r: usize) -> Vec<f64> {
    let mut surj = vec![0.0f64; r + 1];
    surj[0] = 1.0; // Surj(0, 0) = 1
    for _ in 0..r {
        for l in (1..=r).rev() {
            surj[l] = l as f64 * (surj[l] + surj[l - 1]);
        }
        surj[0] = 0.0;
    }
    surj
}

/// The pairs of nodes that share an edge, each with the edges they share:
/// `(i, j)` with `i < j` for two members of an edge, and `(i, i)` for every
/// member, keyed in ascending order.
///
/// XGI parity: `pairwise_incidence(edge_dict, max_size)`. XGI's `max_size`
/// only re-adds `(i, i)` pairs to a set that already holds them, so it has no
/// effect and is not taken here.
pub fn pairwise_incidence(edges: &[Vec<usize>]) -> BTreeMap<(usize, usize), Vec<usize>> {
    let mut pairs: BTreeMap<(usize, usize), Vec<usize>> = BTreeMap::new();
    for (e, members) in edges.iter().enumerate() {
        let mut sorted = members.clone();
        sorted.sort_unstable();
        sorted.dedup();
        for (p, &i) in sorted.iter().enumerate() {
            for &j in &sorted[p + 1..] {
                pairs.entry((i, j)).or_default().push(e);
            }
            pairs.entry((i, i)).or_default().push(e);
        }
    }
    pairs
}

/// `[t^order] e^{node_value·t} · Π_u (e^{v_u·t} − 1)` by subset expansion:
/// `Σ_{S ⊆ values} (−1)^{k−|S|} (node_value + Σ_S v)^order / order!`.
///
/// XGI parity: `_get_gen_coef_subset_expansion`, with its subset order and
/// left-to-right sum.
fn gen_coef_subset_expansion(edge_values: &[f64], node_value: f64, order: usize) -> f64 {
    let k = edge_values.len();
    let mut subset_sum: Vec<f64> = Vec::with_capacity(1 << k.min(24));
    let mut subset_len: Vec<usize> = Vec::with_capacity(1 << k.min(24));
    subset_sum.push(0.0);
    subset_len.push(0);
    for &v in edge_values {
        for t in 0..subset_sum.len() {
            subset_sum.push(subset_sum[t] + v);
            subset_len.push(subset_len[t] + 1);
        }
    }
    let exponent = order as f64;
    let mut total = 0.0f64;
    for (s, len) in subset_sum.iter().zip(&subset_len) {
        let sign = if (k - len).is_multiple_of(2) {
            1.0
        } else {
            -1.0
        };
        total += (node_value + s).powf(exponent) * sign;
    }
    total / factorial(order)
}

/// The truncated series `[1, x, x²/2!, …]` of `e^{x·t}` up to degree `top`,
/// built as XGI builds it (`previous * x / i`).
fn exp_series(x: f64, top: usize) -> Vec<f64> {
    let mut out = Vec::with_capacity(top + 1);
    out.push(1.0);
    for i in 1..=top {
        let prev = out[i - 1];
        out.push(prev * x / i as f64);
    }
    out
}

/// The product of two series, truncated to `keep` coefficients (direct
/// convolution; every term is nonnegative for nonnegative inputs, so it does
/// not cancel).
fn convolve_truncated(a: &[f64], b: &[f64], keep: usize) -> Vec<f64> {
    let len = (a.len() + b.len()).saturating_sub(1).min(keep);
    let mut out = vec![0.0f64; len];
    for (i, &ai) in a.iter().enumerate() {
        if i >= len {
            break;
        }
        for (j, &bj) in b.iter().enumerate() {
            if i + j >= len {
                break;
            }
            out[i + j] += ai * bj;
        }
    }
    out
}

/// `[t^top] e^{base·t} · Π_u (e^{a_u·t} − 1)` by convolving truncated series,
/// each factor `e^{a_u·t} − 1` kept to degree `per_factor_top`.
///
/// XGI parity: `_get_gen_coef_fft_fast_array` and the two inline convolution
/// branches of `ttsv2` (with `a[u]` on the diagonal, register D70).
fn gen_coef_convolution(base: f64, others: &[f64], top: usize, per_factor_top: usize) -> f64 {
    let mut coefs = exp_series(base, top);
    for &au in others {
        let mut factor = exp_series(au, per_factor_top);
        factor[0] = 0.0;
        coefs = convolve_truncated(&coefs, &factor, top + 1);
    }
    coefs.last().copied().unwrap_or(0.0)
}

/// Errors from the tensor kernels.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TensorError {
    /// `max_size` is too small for the product asked for: `ttsv1` needs
    /// `r ≥ 1` and `ttsv2` needs `r ≥ 2`. XGI raises
    /// `ValueError("factorial() not defined for negative values")`.
    #[error("factorial() not defined for negative values")]
    MaxSizeTooSmall,
    /// A node or edge number is out of range.
    #[error("index {index} is out of bounds for size {size}")]
    OutOfBounds {
        /// The offending number.
        index: usize,
        /// The length it indexes into.
        size: usize,
    },
}

fn check_edges(edges: &[Vec<usize>], n: usize) -> Result<(), TensorError> {
    for members in edges {
        for &i in members {
            if i >= n {
                return Err(TensorError::OutOfBounds { index: i, size: n });
            }
        }
    }
    Ok(())
}

/// `(r − offset)! · l / α(l, r)` for `l = 0..=r` (index `l`): the factor in
/// front of each edge's generating-function coefficient.
fn edge_weights(r: usize, offset: usize) -> Vec<f64> {
    let fact = factorial(r - offset);
    surjection_counts(r)
        .into_iter()
        .enumerate()
        .map(|(l, alpha)| fact * l as f64 / alpha)
        .collect()
}

/// `T a^{r−1}` (see the module documentation): one entry per node, `memberships.len()` of them.
///
/// `memberships[i]` lists the edges of node `i`, `edges[e]` the nodes of edge
/// `e`, `r` is the size of the largest edge and `a` has one entry per node
/// number used.
///
/// XGI parity: `ttsv1(node_dict, edge_dict, r, a)`, with the same choice
/// between the closed form (an edge of `r` nodes), subset expansion and
/// convolution per edge. Differs where `r ≳ 20` (register D72).
///
/// # Errors
///
/// [`TensorError::MaxSizeTooSmall`] when `r == 0`, and
/// [`TensorError::OutOfBounds`] when a number is out of range.
pub fn ttsv1(
    memberships: &[Vec<usize>],
    edges: &[Vec<usize>],
    r: usize,
    a: &[f64],
) -> Result<Vec<f64>, TensorError> {
    if r == 0 {
        return Err(TensorError::MaxSizeTooSmall);
    }
    check_edges(edges, a.len())?;
    check_edges(memberships, edges.len())?;
    if memberships.len() > a.len() {
        return Err(TensorError::OutOfBounds {
            index: memberships.len() - 1,
            size: a.len(),
        });
    }
    let weights = edge_weights(r, 1);
    let mut s = vec![0.0f64; memberships.len()];
    let mut others: Vec<f64> = Vec::new();
    for (node, node_edges) in memberships.iter().enumerate() {
        let mut c = 0.0f64;
        for &e in node_edges {
            let members = &edges[e];
            let l = members.len();
            others.clear();
            others.extend(members.iter().filter(|&&v| v != node).map(|&v| a[v]));
            let coef = if l == r {
                others.iter().product::<f64>()
            } else if two_pow_less_than(l - 1, r * (l - 1)) {
                gen_coef_subset_expansion(&others, a[node], r - 1)
            } else {
                gen_coef_convolution(a[node], &others, r - 1, (r + 1).saturating_sub(l))
            };
            c += weights.get(l).copied().unwrap_or(f64::INFINITY) * coef;
        }
        s[node] = c;
    }
    Ok(s)
}

/// `T a^{r−2}` (see the module documentation) at the given pairs: one value
/// per `((i, j), shared edges)` entry of `pairs`, in its order, the diagonal
/// `(i, i)` halved, so that adding the result to its transpose gives the
/// matrix (XGI returns `Y + Yᵀ` for a `Y` holding these values).
///
/// XGI parity: `ttsv2(pair_dict, edge_dict, r, a, n)` with the diagonal
/// corrected (register D70) and `α` from [`banerjee_coeff`] (register D72).
///
/// # Errors
///
/// [`TensorError::MaxSizeTooSmall`] when `r < 2`, and
/// [`TensorError::OutOfBounds`] when a number is out of range.
pub fn ttsv2(
    pairs: &[((usize, usize), Vec<usize>)],
    edges: &[Vec<usize>],
    r: usize,
    a: &[f64],
) -> Result<Vec<f64>, TensorError> {
    if r < 2 {
        return Err(TensorError::MaxSizeTooSmall);
    }
    check_edges(edges, a.len())?;
    for ((i, j), shared) in pairs {
        for v in [*i, *j] {
            if v >= a.len() {
                return Err(TensorError::OutOfBounds {
                    index: v,
                    size: a.len(),
                });
            }
        }
        check_edges(std::slice::from_ref(shared), edges.len())?;
    }
    let weights = edge_weights(r, 2);
    let mut out = Vec::with_capacity(pairs.len());
    let mut others: Vec<f64> = Vec::new();
    for &((v1, v2), ref shared) in pairs {
        let mut c = 0.0f64;
        for &e in shared {
            let members = &edges[e];
            let l = members.len();
            others.clear();
            others.extend(
                members
                    .iter()
                    .filter(|&&v| v != v1 && v != v2)
                    .map(|&v| a[v]),
            );
            let coef = if v1 != v2 {
                if two_pow_less_than(l.saturating_sub(2), (r - 2) * l.saturating_sub(2)) {
                    gen_coef_subset_expansion(&others, a[v1] + a[v2], r - 2)
                } else {
                    gen_coef_convolution(a[v1] + a[v2], &others, r - 2, (r + 1).saturating_sub(l))
                }
            } else if two_pow_less_than(l - 1, (r - 2) * (l - 1)) {
                gen_coef_subset_expansion(&others, a[v1], r - 2)
            } else {
                gen_coef_convolution(a[v1], &others, r - 2, r.saturating_sub(l))
            };
            c += weights.get(l).copied().unwrap_or(f64::INFINITY) * coef;
        }
        if v1 == v2 {
            c /= 2.0;
        }
        out.push(c);
    }
    Ok(out)
}

/// `T a^{r−2}` as a symmetric `n × n` matrix in CSR form: [`ttsv2`] at every
/// pair of [`pairwise_incidence`], added to its transpose.
///
/// # Errors
///
/// As [`ttsv2`].
pub fn ttsv2_matrix(
    edges: &[Vec<usize>],
    r: usize,
    a: &[f64],
) -> Result<sprs::CsMat<f64>, TensorError> {
    let pairs: Vec<((usize, usize), Vec<usize>)> = pairwise_incidence(edges).into_iter().collect();
    let values = ttsv2(&pairs, edges, r, a)?;
    let n = a.len();
    let mut tri = sprs::TriMat::<f64>::new((n, n));
    for (((i, j), _), v) in pairs.iter().zip(values) {
        if i == j {
            tri.add_triplet(*i, *j, 2.0 * v);
        } else {
            tri.add_triplet(*i, *j, v);
            tri.add_triplet(*j, *i, v);
        }
    }
    Ok(tri.to_csr())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    /// The explicit tensor of the module documentation, as {tuple: value}.
    fn brute_tensor(edges: &[Vec<usize>], r: usize) -> HashMap<Vec<usize>, f64> {
        let mut t: HashMap<Vec<usize>, f64> = HashMap::new();
        for e in edges {
            let mut set = e.clone();
            set.sort_unstable();
            let l = set.len();
            let alpha = banerjee_coeff(l, r);
            // every r-tuple over the members that uses each member at least once
            let mut idx = vec![0usize; r];
            loop {
                let tuple: Vec<usize> = idx.iter().map(|&k| set[k]).collect();
                let mut used = vec![false; l];
                for &k in &idx {
                    used[k] = true;
                }
                if used.iter().all(|&u| u) {
                    *t.entry(tuple).or_default() += l as f64 / alpha;
                }
                let mut p = 0;
                while p < r {
                    idx[p] += 1;
                    if idx[p] < l {
                        break;
                    }
                    idx[p] = 0;
                    p += 1;
                }
                if p == r {
                    break;
                }
            }
        }
        t
    }

    fn memberships(edges: &[Vec<usize>], n: usize) -> Vec<Vec<usize>> {
        let mut m = vec![Vec::new(); n];
        for (e, members) in edges.iter().enumerate() {
            for &v in members {
                m[v].push(e);
            }
        }
        m
    }

    const CASES: &[&[&[usize]]] = &[
        &[&[0, 1], &[1, 2, 3], &[0, 2]],
        &[&[0, 1], &[1, 2]],
        &[&[0, 1, 2], &[2, 3]],
        &[&[0, 1], &[1, 2, 3, 4], &[4, 5], &[2, 5, 6]],
        &[&[0], &[0, 1], &[1, 2, 3]],
        &[&[0, 1], &[1, 2, 3, 4, 5], &[0, 5]],
        &[&[0, 1], &[0, 1, 2, 3], &[3, 4, 5], &[5, 6]],
    ];

    #[test]
    fn banerjee_coeff_counts_surjections() {
        // l! S(r, l): S(4, 2) = 7, S(5, 3) = 25, S(3, 3) = 1.
        assert_eq!(banerjee_coeff(2, 4), 14.0);
        assert_eq!(banerjee_coeff(3, 5), 150.0);
        assert_eq!(banerjee_coeff(3, 3), 6.0);
        assert_eq!(banerjee_coeff(1, 7), 1.0);
        assert_eq!(banerjee_coeff(4, 3), 0.0);
        assert_eq!(banerjee_coeff(0, 0), 1.0);
        assert_eq!(banerjee_coeff(0, 3), 0.0);
        // r = l = 30 is 30!, which XGI's alternating sum misses by 5%.
        let rel = (banerjee_coeff(30, 30) - factorial(30)).abs() / factorial(30);
        assert!(rel < 1e-14, "{rel}");
    }

    #[test]
    fn ttsv_matches_the_explicit_tensor() {
        for (case, edges) in CASES.iter().enumerate() {
            let edges: Vec<Vec<usize>> = edges.iter().map(|e| e.to_vec()).collect();
            let n = 1 + edges.iter().flatten().max().unwrap();
            let r = edges.iter().map(Vec::len).max().unwrap();
            let a: Vec<f64> = (0..n)
                .map(|i| 0.1 + 0.37 * ((i * 7 + case) % 5) as f64)
                .collect();
            let t = brute_tensor(&edges, r);
            let mut want1 = vec![0.0; n];
            let mut want2 = vec![vec![0.0; n]; n];
            for (tuple, v) in &t {
                want1[tuple[0]] += v * tuple[1..].iter().map(|&i| a[i]).product::<f64>();
                if r >= 2 {
                    want2[tuple[0]][tuple[1]] +=
                        v * tuple[2..].iter().map(|&i| a[i]).product::<f64>();
                }
            }
            let got1 = ttsv1(&memberships(&edges, n), &edges, r, &a).unwrap();
            for i in 0..n {
                assert!((got1[i] - want1[i]).abs() < 1e-12, "case {case} ttsv1[{i}]");
            }
            let got2 = ttsv2_matrix(&edges, r, &a).unwrap().to_dense();
            for i in 0..n {
                for j in 0..n {
                    assert!(
                        (got2[[i, j]] - want2[i][j]).abs() < 1e-12,
                        "case {case} ttsv2[{i},{j}] = {} want {}",
                        got2[[i, j]],
                        want2[i][j]
                    );
                }
            }
        }
    }

    #[test]
    fn ttsv1_of_a_uniform_edge_is_the_product_of_the_others() {
        let edge: Vec<usize> = (0..30).collect();
        let edges = vec![edge, vec![29, 30]];
        let a: Vec<f64> = (0..31).map(|i| 0.5 + 0.01 * i as f64).collect();
        let s = ttsv1(&memberships(&edges, 31), &edges, 30, &a).unwrap();
        let want: f64 = (1..30).map(|i| a[i]).product();
        assert!((s[0] - want).abs() <= 1e-14 * want, "{} vs {want}", s[0]);
    }

    #[test]
    fn pairwise_incidence_lists_pairs_and_diagonal() {
        let edges = vec![vec![2, 0, 1], vec![1, 2]];
        let p = pairwise_incidence(&edges);
        let keys: Vec<(usize, usize)> = p.keys().copied().collect();
        assert_eq!(keys, vec![(0, 0), (0, 1), (0, 2), (1, 1), (1, 2), (2, 2)]);
        assert_eq!(p[&(1, 2)], vec![0, 1]);
        assert_eq!(p[&(0, 1)], vec![0]);
    }

    #[test]
    fn errors() {
        assert_eq!(ttsv1(&[], &[], 0, &[]), Err(TensorError::MaxSizeTooSmall));
        assert_eq!(ttsv2(&[], &[], 1, &[]), Err(TensorError::MaxSizeTooSmall));
        assert_eq!(
            ttsv1(&[vec![0]], &[vec![0, 3]], 2, &[1.0, 1.0]),
            Err(TensorError::OutOfBounds { index: 3, size: 2 })
        );
    }
}
