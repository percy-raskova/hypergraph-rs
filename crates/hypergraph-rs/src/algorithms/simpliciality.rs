//! Simpliciality measures (`xgi/algorithms/simpliciality.py`), exact for edges of any size.
//!
//! XGI looks up every subface of a face in a trie: `2^n` lookups for a face of `n` nodes, which
//! does not finish past about 30 nodes. Here the subfaces are counted, not listed:
//!
//! - the subfaces of a face `F` that are edges of `H` are the distinct edges inside `F`, found
//!   from the faces at one node of each edge (`contained_counts`);
//! - the number of possible subfaces is a sum of binomial coefficients;
//! - a subface missing from several maximal faces is counted once, by counting the down-closure
//!   of the maximal faces (`count_down_closure`).
//!
//! Counts are exact integers of any size ([`BigUint`]). Where XGI divides two Python integers the
//! result here is the same correctly rounded `f64`, and where XGI multiplies by a reciprocal
//! (`mean_face_edit_distance`) the same floating-point steps are taken, so the results agree with
//! XGI's bit for bit wherever XGI finishes.
//!
//! One difference: with `min_size = 0` the empty set is a subface of every face, and
//! `simplicial_edit_distance` counts it missing once, as any other subface. XGI counts it once
//! for each maximal face that shares no node with an earlier one, which depends on the order of
//! the edges.

use std::collections::{HashMap, HashSet};

use num_bigint::BigInt;
/// The exact counts [`missing_subface_count`] returns.
pub use num_bigint::BigUint;

use crate::utils::combinatorics::ldexp;
use crate::Hypergraph;

/// The edges of a hypergraph as sorted node indices, in edge order.
struct Edges {
    sets: Vec<Vec<usize>>,
    nodes: usize,
}

impl Edges {
    fn of<N, E, M>(h: &Hypergraph<N, E, M>) -> Self {
        let mut index: HashMap<String, usize> = HashMap::new();
        let sets = h
            .edge_ids()
            .into_iter()
            .map(|e| {
                let mut set: Vec<usize> = h
                    .members(&e)
                    .unwrap_or_default()
                    .into_iter()
                    .map(|n| {
                        let next = index.len();
                        *index.entry(n).or_insert(next)
                    })
                    .collect();
                set.sort_unstable();
                set.dedup();
                set
            })
            .collect();
        Edges {
            sets,
            nodes: index.len(),
        }
    }

    /// Whether each edge is maximal: no other edge holds it and more (XGI's
    /// `H.edges.maximal()`, which keeps every copy of a maximal multiedge).
    fn maximal(&self) -> Vec<bool> {
        let at = incidence(&self.sets, self.nodes);
        let any_nonempty = self.sets.iter().any(|s| !s.is_empty());
        self.sets
            .iter()
            .map(|s| match pivot(s, &at) {
                // The empty edge is inside every other edge.
                None => !any_nonempty,
                Some(v) => !at[v]
                    .iter()
                    .any(|&j| self.sets[j].len() > s.len() && is_subset(s, &self.sets[j])),
            })
            .collect()
    }

    /// The positions of the maximal edges with at least `floor` members, in edge order.
    fn maximal_faces(&self, floor: usize) -> Vec<usize> {
        self.maximal()
            .into_iter()
            .enumerate()
            .filter(|&(i, max)| max && self.sets[i].len() >= floor)
            .map(|(i, _)| i)
            .collect()
    }

    /// The distinct edges with at least `min_size` members.
    fn distinct(&self, min_size: usize) -> Vec<&[usize]> {
        let mut seen = HashSet::new();
        self.sets
            .iter()
            .filter(|s| s.len() >= min_size && seen.insert(s.as_slice()))
            .map(Vec::as_slice)
            .collect()
    }
}

/// For each node, the positions of the sets that hold it.
fn incidence(sets: &[Vec<usize>], nodes: usize) -> Vec<Vec<usize>> {
    let mut at = vec![Vec::new(); nodes];
    for (i, s) in sets.iter().enumerate() {
        for &v in s {
            at[v].push(i);
        }
    }
    at
}

/// The member of `s` held by the fewest sets, `None` for the empty set.
fn pivot(s: &[usize], at: &[Vec<usize>]) -> Option<usize> {
    s.iter().copied().min_by_key(|&v| at[v].len())
}

/// `a ⊆ b` for sorted sets.
fn is_subset(a: &[usize], b: &[usize]) -> bool {
    if a.len() > b.len() {
        return false;
    }
    let mut rest = b.iter();
    // Bounded: each step consumes one element of `b`.
    a.iter().all(|x| rest.by_ref().any(|y| y == x))
}

/// `a ∩ b` for sorted sets, sorted.
fn intersection(a: &[usize], b: &[usize]) -> Vec<usize> {
    let (mut i, mut j, mut out) = (0, 0, Vec::new());
    // Bounded: each step advances `i` or `j`.
    while i < a.len() && j < b.len() {
        match a[i].cmp(&b[j]) {
            std::cmp::Ordering::Less => i += 1,
            std::cmp::Ordering::Greater => j += 1,
            std::cmp::Ordering::Equal => {
                out.push(a[i]);
                i += 1;
                j += 1;
            }
        }
    }
    out
}

/// For each of the distinct `targets`, the number of `sets` (distinct) it contains, itself
/// included when it is one of them.
fn contained_counts(sets: &[&[usize]], targets: &[Vec<usize>], nodes: usize) -> Vec<usize> {
    let at = incidence(targets, nodes);
    let mut counts = vec![0usize; targets.len()];
    for d in sets {
        match pivot(d, &at) {
            // The empty set is inside every target.
            None => counts.iter_mut().for_each(|c| *c += 1),
            Some(v) => {
                for &t in &at[v] {
                    if is_subset(d, &targets[t]) {
                        counts[t] += 1;
                    }
                }
            }
        }
    }
    counts
}

/// `Σ_{k < j} C(n, k)`, for `j <= n + 1`.
fn lower_sum(n: usize, j: usize) -> BigUint {
    let (mut c, mut sum) = (BigUint::from(1u32), BigUint::default());
    // Bounded: j terms; C(n, k + 1) = C(n, k) (n - k) / (k + 1) exactly.
    for k in 0..j {
        sum += &c;
        c = c * (n - k) / (k + 1);
    }
    sum
}

/// The number of subsets of an `n`-set with `lo` to `hi` members, exactly; 0 when `hi < lo`.
fn subsets_between(n: usize, lo: usize, hi: usize) -> BigUint {
    let hi = hi.min(n);
    if hi < lo {
        return BigUint::default();
    }
    // Σ_{k=lo}^{hi} C(n, k) = 2^n − Σ_{k<lo} C(n, k) − Σ_{k<n−hi} C(n, k), by symmetry: the
    // callers ask for lo small and hi near n, so both sums are short.
    (BigUint::from(1u32) << n) - lower_sum(n, lo) - lower_sum(n, n - hi)
}

/// XGI's `_max_number_of_subfaces(min_size, n)`: `2^n − 2 − Σ_{i=1}^{min_size−1} C(n, i)`. It is
/// −1 for the empty face with `min_size` 0 or 1.
fn max_number_of_subfaces(min_size: usize, n: usize) -> BigInt {
    let mut d = (BigInt::from(1) << n) - 2;
    if min_size >= 1 {
        d -= BigInt::from(lower_sum(n, min_size.min(n + 1))) - 1;
    }
    d
}

/// The `f64` closest to `x` (ties to even), infinite past `f64::MAX`: Python's `float(int)`
/// without its `OverflowError`.
fn to_f64(x: &BigUint) -> f64 {
    let bits = x.bits();
    if bits <= 64 {
        return digits_u128(x) as f64;
    }
    let shift = bits - 64;
    // A set bit below the 64 kept marks a value past the halfway point as such; the 11 bits
    // below f64's 53 hold it, so the conversion rounds once and correctly.
    let sticky = x.trailing_zeros().is_some_and(|z| z < shift);
    let top = digits_u128(&(x >> shift)) | u128::from(sticky);
    ldexp(top as f64, i64::try_from(shift).unwrap_or(i64::MAX))
}

fn signed_to_f64(x: &BigInt) -> f64 {
    let m = to_f64(x.magnitude());
    if x.sign() == num_bigint::Sign::Minus {
        -m
    } else {
        m
    }
}

/// `x`, which fits in 128 bits.
fn digits_u128(x: &BigUint) -> u128 {
    x.to_u64_digits()
        .iter()
        .rev()
        .fold(0u128, |acc, &d| (acc << 64) | u128::from(d))
}

/// `n / d` correctly rounded (Python's `int / int`), for `d > 0`; infinite past `f64::MAX`.
fn ratio(n: &BigUint, d: &BigUint) -> f64 {
    if n.bits() == 0 {
        return 0.0;
    }
    // Scale so the quotient has 65 or 66 bits, then round once with a sticky bit, as `to_f64`.
    let s = 65 + i64::try_from(d.bits()).unwrap_or(i64::MAX) - i64::try_from(n.bits()).unwrap_or(0);
    let (num, den) = if s >= 0 {
        (n << s.unsigned_abs(), d.clone())
    } else {
        (n.clone(), d << s.unsigned_abs())
    };
    let q = &num / &den;
    let exact = &q * &den == num;
    ldexp((digits_u128(&q) | u128::from(!exact)) as f64, -s)
}

/// The number of sets with at least `min_size` members inside some member of `family`: the
/// size of the down-closure of `family` from `min_size` up.
///
/// The down-closure of `A_1, …, A_k` is the disjoint union, over `j`, of the subsets of `A_j`
/// that are inside no earlier `A_i`, and those are inside some `A_j ∩ A_i`: so the count is
/// `Σ_j (subsets of A_j) − (down-closure of {A_j ∩ A_i : i < j})`. Each term is a count, so no
/// subtraction cancels, and the arithmetic is exact. A family over at most [`MASK_NODES`] nodes is
/// counted directly instead, over bit masks.
///
/// Bounded recursion: the sets one level down are proper subsets of a set at this level, so the
/// depth is at most the size of the largest member.
fn count_down_closure(family: Vec<Vec<usize>>, min_size: usize) -> BigUint {
    let family = antichain(family, min_size);
    let mut universe: Vec<usize> = family.iter().flatten().copied().collect();
    universe.sort_unstable();
    universe.dedup();
    if universe.len() <= MASK_NODES {
        return count_by_masks(&family, &universe, min_size);
    }
    let mut total = BigUint::default();
    for (j, a) in family.iter().enumerate() {
        let earlier = family[..j]
            .iter()
            .map(|b| intersection(a, b))
            .filter(|c| c.len() >= min_size)
            .collect();
        total +=
            subsets_between(a.len(), min_size, a.len()) - count_down_closure(earlier, min_size);
    }
    total
}

/// Families over at most this many nodes are counted over bit masks, `2^n · n` steps.
const MASK_NODES: usize = 12;

/// The members of `family` with at least `min_size` members that are inside no other member,
/// each once; they have the same down-closure.
fn antichain(mut family: Vec<Vec<usize>>, min_size: usize) -> Vec<Vec<usize>> {
    family.retain(|a| a.len() >= min_size);
    family.sort_unstable_by(|a, b| b.len().cmp(&a.len()).then_with(|| a.cmp(b)));
    family.dedup();
    let mut kept: Vec<Vec<usize>> = Vec::with_capacity(family.len());
    for a in family {
        // Larger sets come first, so a set that holds `a` is already kept.
        if !kept.iter().any(|b| b.len() > a.len() && is_subset(&a, b)) {
            kept.push(a);
        }
    }
    kept
}

/// [`count_down_closure`] over bit masks, for a family over `universe` of at most
/// [`MASK_NODES`] nodes.
fn count_by_masks(family: &[Vec<usize>], universe: &[usize], min_size: usize) -> BigUint {
    if family.is_empty() {
        return BigUint::default();
    }
    let bit = |v: &usize| 1usize << universe.binary_search(v).expect("in the universe");
    let mut inside = vec![false; 1 << universe.len()];
    for a in family {
        inside[a.iter().map(bit).fold(0, |m, b| m | b)] = true;
    }
    // A mask is inside a member when the mask with one more bit is.
    for b in 0..universe.len() {
        for mask in (0..inside.len()).rev() {
            if mask & (1 << b) == 0 && inside[mask | (1 << b)] {
                inside[mask] = true;
            }
        }
    }
    let count = (0..inside.len())
        .filter(|&mask| inside[mask] && mask.count_ones() as usize >= min_size)
        .count();
    BigUint::from(count)
}

/// The down-closure of the distinct maximal `faces` from `min_size` up, as
/// [`count_down_closure`], with each face meeting only the earlier faces it shares a node with
/// (and, for `min_size` 0, the empty set, which every face shares).
fn count_face_closure(faces: &[Vec<usize>], nodes: usize, min_size: usize) -> BigUint {
    let at = incidence(faces, nodes);
    let mut total = BigUint::default();
    for (j, a) in faces.iter().enumerate() {
        let mut earlier: Vec<usize> = a
            .iter()
            .flat_map(|&v| at[v].iter().copied().filter(|&i| i < j))
            .collect();
        earlier.sort_unstable();
        earlier.dedup();
        let mut family: Vec<Vec<usize>> = earlier
            .into_iter()
            .map(|i| intersection(a, &faces[i]))
            .filter(|c| c.len() >= min_size)
            .collect();
        if min_size == 0 && j > 0 {
            family.push(Vec::new());
        }
        total += subsets_between(a.len(), min_size, a.len()) - count_down_closure(family, min_size);
    }
    total
}

/// Edge IDs whose member sets are maximal (not a subset of another edge).
#[cfg(test)]
fn maximal_edges<N, E, M>(h: &Hypergraph<N, E, M>) -> Vec<String> {
    let ids = h.edge_ids();
    let max = Edges::of(h).maximal();
    ids.into_iter()
        .zip(max)
        .filter(|&(_, m)| m)
        .map(|(id, _)| id)
        .collect()
}

/// Simplicial fraction: the fraction of the edges with at least `min_size + exclude_min_size`
/// members that are simplices, every subset of `min_size` or more members being an edge. NaN
/// when there are none. XGI parity: `simplicial_fraction` (`simpliciality.py:325-383`).
pub fn simplicial_fraction<N, E, M>(
    h: &Hypergraph<N, E, M>,
    min_size: usize,
    exclude_min_size: bool,
) -> f64 {
    let edges = Edges::of(h);
    let floor = min_size + usize::from(exclude_min_size);
    let candidates: Vec<&Vec<usize>> = edges.sets.iter().filter(|s| s.len() >= floor).collect();
    if candidates.is_empty() {
        return f64::NAN;
    }
    let mut targets: Vec<Vec<usize>> = candidates.iter().map(|s| (*s).clone()).collect();
    targets.sort_unstable();
    targets.dedup();
    let counts = contained_counts(&edges.distinct(min_size), &targets, edges.nodes);
    let simplex: HashSet<&[usize]> = targets
        .iter()
        .zip(counts)
        .filter(|(t, c)| BigUint::from(*c) == subsets_between(t.len(), min_size, t.len()))
        .map(|(t, _)| t.as_slice())
        .collect();
    let ns = candidates
        .iter()
        .filter(|s| simplex.contains(s.as_slice()))
        .count();
    ratio(&BigUint::from(ns), &BigUint::from(candidates.len()))
}

/// The number of subfaces missing from `H`: the sets of `min_size` or more members inside a
/// maximal edge of at least `min_size + exclude_min_size` members that are not edges, each
/// counted once, exactly. `None` when there is no such maximal edge. XGI's
/// `simplicial_edit_distance(H, min_size, exclude_min_size, normalize=False)`, a Python `int`.
pub fn missing_subface_count<N, E, M>(
    h: &Hypergraph<N, E, M>,
    min_size: usize,
    exclude_min_size: bool,
) -> Option<BigUint> {
    let edges = Edges::of(h);
    let faces = edges.maximal_faces(min_size + usize::from(exclude_min_size));
    if faces.is_empty() {
        return None;
    }
    let mut distinct_faces: Vec<Vec<usize>> =
        faces.iter().map(|&i| edges.sets[i].clone()).collect();
    distinct_faces.sort_unstable();
    distinct_faces.dedup();
    let closure = count_face_closure(&distinct_faces, edges.nodes, min_size);
    // The edges inside some face, which the closure counts and which are not missing.
    let at = incidence(&distinct_faces, edges.nodes);
    let present = edges
        .distinct(min_size)
        .into_iter()
        .filter(|d| match pivot(d, &at) {
            None => true,
            Some(v) => at[v].iter().any(|&f| is_subset(d, &distinct_faces[f])),
        })
        .count();
    Some(closure - BigUint::from(present))
}

/// Simplicial edit distance: the number of subfaces missing from `H` ([`missing_subface_count`]),
/// over that number plus the edges of `min_size` or more members that are not maximal faces, when
/// `normalize`; otherwise the number itself, as the nearest `f64`. NaN when there is no maximal
/// edge of `min_size + exclude_min_size` members, or nothing to divide by. XGI parity:
/// `simplicial_edit_distance` (`simpliciality.py:79-182`).
pub fn simplicial_edit_distance<N, E, M>(
    h: &Hypergraph<N, E, M>,
    min_size: usize,
    exclude_min_size: bool,
    normalize: bool,
) -> f64 {
    let Some(ms) = missing_subface_count(h, min_size, exclude_min_size) else {
        return f64::NAN;
    };
    if !normalize {
        return to_f64(&ms);
    }
    let edges = Edges::of(h);
    let s = edges.sets.iter().filter(|e| e.len() >= min_size).count();
    let mf = edges
        .maximal_faces(min_size + usize::from(exclude_min_size))
        .len();
    // Every maximal face is an edge of `min_size` or more members, so `s >= mf`.
    let denom = BigUint::from(s - mf) + &ms;
    if denom.bits() == 0 {
        return f64::NAN;
    }
    ratio(&ms, &denom)
}

/// Edit simpliciality = 1 − simplicial_edit_distance.
/// XGI parity: `edit_simpliciality` (`simpliciality.py:17-76`).
pub fn edit_simpliciality<N, E, M>(
    h: &Hypergraph<N, E, M>,
    min_size: usize,
    exclude_min_size: bool,
) -> f64 {
    1.0 - simplicial_edit_distance(h, min_size, exclude_min_size, true)
}

/// Mean face edit distance: over the maximal edges of `min_size + exclude_min_size` or more
/// members, the mean number of their subfaces of `min_size` or more members missing from `H`,
/// each as a fraction of the possible ones when `normalize`. 0 when there are no such edges.
/// XGI parity: `mean_face_edit_distance` (`simpliciality.py:248-322`), step for step in floating
/// point: `d * (1.0 / m) / count` normalized, `d / count` (correctly rounded) otherwise. Where
/// XGI's `float(d)` overflows (faces of 1024 nodes or more) the fraction is computed exactly
/// instead.
pub fn mean_face_edit_distance<N, E, M>(
    h: &Hypergraph<N, E, M>,
    min_size: usize,
    exclude_min_size: bool,
    normalize: bool,
) -> f64 {
    let edges = Edges::of(h);
    let faces = edges.maximal_faces(min_size + usize::from(exclude_min_size));
    if faces.is_empty() {
        return 0.0;
    }
    let mut targets: Vec<Vec<usize>> = faces.iter().map(|&i| edges.sets[i].clone()).collect();
    targets.sort_unstable();
    targets.dedup();
    let counts = contained_counts(&edges.distinct(min_size), &targets, edges.nodes);
    let present: HashMap<&[usize], usize> = targets.iter().map(Vec::as_slice).zip(counts).collect();
    let count = BigUint::from(faces.len());
    let mut avg = 0.0;
    for &i in &faces {
        let face = edges.sets[i].as_slice();
        let n = face.len();
        if n < min_size {
            continue;
        }
        // The face is inside itself and is an edge of `min_size` or more members. The empty face
        // has no proper subface (XGI's `range(min_size, len(face))` is empty).
        let proper = match n {
            0 => BigUint::default(),
            _ => subsets_between(n, min_size, n - 1),
        };
        let missing = proper - BigUint::from(present[face] - 1);
        let m = max_number_of_subfaces(min_size, n);
        avg += if normalize && m.bits() != 0 {
            let (d, m_f) = (to_f64(&missing), signed_to_f64(&m));
            let d = if d.is_finite() && m_f.is_finite() {
                d * (1.0 / m_f)
            } else {
                // Past XGI's OverflowError: the exact fraction (m > 0 for faces this large).
                ratio(&missing, m.magnitude())
            };
            d / faces.len() as f64
        } else {
            ratio(&missing, &count)
        };
    }
    avg
}

/// Face edit simpliciality = 1 − mean_face_edit_distance.
/// XGI parity: `face_edit_simpliciality` (`simpliciality.py:185-245`).
pub fn face_edit_simpliciality<N, E, M>(
    h: &Hypergraph<N, E, M>,
    min_size: usize,
    exclude_min_size: bool,
) -> f64 {
    1.0 - mean_face_edit_distance(h, min_size, exclude_min_size, true)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every subset of `face` with `lo..=hi` members, by bit mask: the enumeration XGI does,
    /// for checking the counts on small faces.
    fn powerset(face: &[usize], lo: usize, hi: usize) -> Vec<Vec<usize>> {
        assert!(face.len() < 20);
        (0u32..(1 << face.len()))
            .filter(|m| (lo..=hi).contains(&(m.count_ones() as usize)))
            .map(|m| {
                (0..face.len())
                    .filter(|i| m & (1 << i) != 0)
                    .map(|i| face[i])
                    .collect()
            })
            .collect()
    }

    fn net(edges: &[&[u32]]) -> Hypergraph<(), (), ()> {
        let mut h = Hypergraph::new();
        for (i, e) in edges.iter().enumerate() {
            h.add_edge(
                e.iter().map(u32::to_string).collect(),
                Some(format!("e{i}")),
                (),
            )
            .unwrap();
        }
        h
    }

    /// The edit distance by enumeration, as XGI computes it: per maximal face, its missing
    /// subfaces less those of its intersections with earlier neighbouring faces.
    fn brute_missing(h: &Hypergraph<(), (), ()>, m: usize, exclude: bool) -> Option<u128> {
        let edges = Edges::of(h);
        let present: HashSet<Vec<usize>> = edges
            .sets
            .iter()
            .filter(|s| s.len() >= m)
            .cloned()
            .collect();
        // Maximal by the definition, pair by pair.
        let faces: Vec<Vec<usize>> = edges
            .sets
            .iter()
            .filter(|f| f.len() >= m + usize::from(exclude))
            .filter(|f| {
                !edges
                    .sets
                    .iter()
                    .any(|g| g.len() > f.len() && f.iter().all(|v| g.contains(v)))
            })
            .cloned()
            .collect();
        if faces.is_empty() {
            return None;
        }
        let mut seen: HashSet<Vec<usize>> = HashSet::new();
        for f in &faces {
            for s in powerset(f, m, f.len().saturating_sub(1)) {
                if !present.contains(&s) {
                    seen.insert(s);
                }
            }
        }
        Some(seen.len() as u128)
    }

    #[test]
    fn counts_match_enumeration_on_random_hypergraphs() {
        let mut state = 0x2545_f491_4f6c_dd1du64;
        let mut next = |k: u64| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state % k
        };
        for _ in 0..400 {
            let nodes = 2 + next(9) as u32;
            let n_edges = 1 + next(10) as usize;
            let edges: Vec<Vec<u32>> = (0..n_edges)
                .map(|_| (0..nodes).filter(|_| next(2) == 0).collect())
                .filter(|e: &Vec<u32>| !e.is_empty())
                .collect();
            if edges.is_empty() {
                continue;
            }
            let refs: Vec<&[u32]> = edges.iter().map(Vec::as_slice).collect();
            let h = net(&refs);
            for m in 0..=3 {
                for exclude in [false, true] {
                    let got = missing_subface_count(&h, m, exclude).map(|c| digits_u128(&c));
                    assert_eq!(
                        got,
                        brute_missing(&h, m, exclude),
                        "{edges:?} m={m} {exclude}"
                    );
                }
            }
        }
    }

    #[test]
    fn down_closure_matches_masks_past_the_mask_limit() {
        // Two faces of 14 nodes meeting in 9: counted by recursion, checked by inclusion–exclusion.
        let a: Vec<usize> = (0..14).collect();
        let b: Vec<usize> = (5..19).collect();
        let c = count_down_closure(vec![a, b], 2);
        let two = |n| subsets_between(n, 2, n);
        assert_eq!(c, two(14) + two(14) - two(9));
    }

    #[test]
    fn a_face_of_100_nodes_is_counted_exactly() {
        let face: Vec<u32> = (0..100).collect();
        let h = net(&[&face]);
        // 2^100 − 1 (the face) − 1 (empty) − 100 (singletons).
        let expect = (BigUint::from(1u32) << 100usize) - 102u32;
        assert_eq!(missing_subface_count(&h, 2, true), Some(expect));
        assert_eq!(simplicial_edit_distance(&h, 2, true, true), 1.0);
        assert_eq!(simplicial_fraction(&h, 2, true), 0.0);
        assert_eq!(mean_face_edit_distance(&h, 2, true, true), 1.0);
    }

    #[test]
    fn conversions_round_correctly() {
        // 2^64 + 1 rounds to 2^64; 2^53 + 1 to 2^53 (tie to even); 2^53 + 3 to 2^53 + 4.
        assert_eq!(
            to_f64(&((BigUint::from(1u32) << 64usize) + 1u32)),
            2f64.powi(64)
        );
        assert_eq!(to_f64(&BigUint::from((1u64 << 53) + 1)), 2f64.powi(53));
        assert_eq!(
            to_f64(&BigUint::from((1u64 << 53) + 3)),
            2f64.powi(53) + 4.0
        );
        // Halfway past 2^53 with a far sticky bit: rounds up.
        let x = (BigUint::from((1u64 << 53) + 1) << 70usize) + 1u32;
        assert_eq!(to_f64(&x), (2f64.powi(53) + 2.0) * 2f64.powi(70));
        assert_eq!(to_f64(&(BigUint::from(1u32) << 1024usize)), f64::INFINITY);
        assert_eq!(ratio(&BigUint::from(1u32), &BigUint::from(3u32)), 1.0 / 3.0);
        assert_eq!(ratio(&BigUint::from(10u32), &BigUint::from(4u32)), 2.5);
        let big = BigUint::from(1u32) << 2000usize;
        assert_eq!(ratio(&(&big - 1u32), &big), 1.0);
        assert_eq!(
            ratio(&BigUint::from(7u32), &(BigUint::from(7u32) << 1000usize)),
            2f64.powi(-1000)
        );
    }

    #[test]
    fn maximal_edges_keep_copies_and_drop_contained_edges() {
        let h = net(&[&[1, 2], &[1, 2, 3], &[1, 2, 3], &[3, 4]]);
        assert_eq!(maximal_edges(&h), ["e1", "e2", "e3"]);
    }

    #[test]
    fn subface_counts_are_binomial_sums() {
        assert_eq!(subsets_between(5, 2, 4), BigUint::from(10u32 + 10 + 5));
        assert_eq!(subsets_between(5, 3, 2), BigUint::default());
        assert_eq!(max_number_of_subfaces(1, 3), BigInt::from(6));
        assert_eq!(max_number_of_subfaces(2, 4), BigInt::from(10));
        assert_eq!(max_number_of_subfaces(0, 0), BigInt::from(-1));
        assert_eq!(max_number_of_subfaces(3, 3), BigInt::from(0));
    }
}
