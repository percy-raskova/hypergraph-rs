//! Uniform random hypergraph generators (XGI `generators/uniform.py`).
//!
//! XGI's `uniform_stochastic_block_model` and `uniform_planted_partition_model` take an m-dimensional
//! probability tensor and are ported in Python (`hypergraph_rs.generators.uniform`), drawing from numpy
//! as XGI does.

use std::collections::HashSet;

use indexmap::IndexMap;
use serde_json::Value;

use super::classic::{complete_hypergraph, GeneratorError};
use super::rng::{
    choice_without_replacement, comb_u128, geometric, index_to_edge_comb, index_to_edge_prod,
    seeded_rng,
};
use crate::Hypergraph;

/// How `p` is interpreted in `uniform_erdos_renyi_model`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PType {
    /// `p` is the per-edge probability.
    Prob,
    /// `p` is the target mean degree.
    Degree,
}

/// m-uniform Erdős–Rényi hypergraph. XGI `uniform_erdos_renyi_model`.
pub fn uniform_erdos_renyi_model(
    n: usize,
    m: usize,
    p: f64,
    p_type: PType,
    multiedges: bool,
    seed: Option<u64>,
) -> Result<Hypergraph, GeneratorError> {
    if m == 0 {
        return Err(GeneratorError::InvalidParameter(
            "the edge size m must be at least 1".into(),
        ));
    }
    // The candidate edges are indexed exactly (register D81): n^m tuples with multiedges, else
    // C(n, m) sets. A count above u128 is refused when it is needed, rather than cut short.
    let count = if multiedges {
        (n as u128).checked_pow(m as u32)
    } else {
        comb_u128(n as u64, m as u64)
    };
    let too_many = || {
        GeneratorError::InvalidParameter(format!(
            "the candidate edges of size {m} on {n} nodes number more than 2^128"
        ))
    };
    let q = match p_type {
        PType::Degree => {
            if multiedges {
                p / (m as f64 * (n as f64).powi((m - 1) as i32))
            } else {
                p * n as f64 / (m as f64 * count.ok_or_else(too_many)? as f64)
            }
        }
        PType::Prob => p,
    };
    if !(0.0..=1.0).contains(&q) {
        return Err(GeneratorError::InvalidParameter(
            "probability not in [0, 1]".into(),
        ));
    }
    if q == 1.0 && !multiedges {
        return complete_hypergraph(n, Some(m - 1), None, false);
    }

    let mut h = Hypergraph::new();
    h.add_nodes_from((0..n).map(|i| (i.to_string(), Value::Null)));
    if q == 0.0 {
        return Ok(h);
    }
    let count = count.ok_or_else(too_many)?;

    let mut rng = seeded_rng(seed);
    // FINDING 1: when m (the edge/tuple size) exceeds n, the combination count
    // is 0 and there is no valid index at all — XGI's
    // `comb(n, m, exact=True) - 1` is -1 (a signed bigint) so its
    // `while index <= max_index` loop never runs.
    if count > 0 {
        let max_index = count - 1;
        let mut index = geometric(q, &mut rng) - 1;
        // Bounded: index strictly increases by >= 1 each step, capped by max_index; the
        // "never" sentinel of geometric saturates past it.
        while index <= max_index {
            let tuple = if multiedges {
                index_to_edge_prod(index, n as u64, m as u64)
            } else {
                index_to_edge_comb(index, n as u64, m as u64)
            };
            // dedup to a set; keep only if still size m (discard self-loop artifacts)
            let set: HashSet<usize> = tuple.iter().copied().collect();
            if set.len() == m {
                let members: Vec<String> = tuple.iter().map(|i| i.to_string()).collect();
                let _ = h.add_edge(members, None, Value::Null);
            }
            index = index.saturating_add(geometric(q, &mut rng));
        }
    }
    Ok(h)
}

/// m-uniform configuration model from a node-degree sequence. XGI `uniform_configuration_model(k, m)`.
///
/// XGI's algorithm, drawing from the library's own random stream (register D43). When the degrees
/// do not sum to a multiple of `m`, the degrees of `m - remainder` distinct nodes, drawn at random,
/// each go up by one, so that they do (XGI warns; the Python binding does too); `k` itself is not
/// changed. Then, while stubs remain, `m` distinct stubs are drawn and removed: they make an edge
/// when they belong to `m` distinct nodes, and are dropped otherwise, so that every edge has `m`
/// nodes. A node keeps its degree exactly when none of its stubs is dropped.
///
/// # Errors
///
/// [`GeneratorError::InvalidParameter`] when `m` is 0, when raising the degrees needs more
/// distinct nodes than `k` has (`m - remainder > k.len()`; numpy's `choice` refuses that in XGI),
/// or when the degrees sum past `usize` or to more stubs than memory holds.
pub fn uniform_configuration_model(
    k: &IndexMap<String, usize>,
    m: usize,
    seed: Option<u64>,
) -> Result<Hypergraph, GeneratorError> {
    if m == 0 {
        return Err(GeneratorError::InvalidParameter(
            "the edge size m must be at least 1".into(),
        ));
    }
    let mut rng = seeded_rng(seed);
    let mut degrees: Vec<usize> = k.values().copied().collect();
    let total = degrees
        .iter()
        .try_fold(0usize, |acc, &d| acc.checked_add(d))
        .ok_or_else(|| GeneratorError::InvalidParameter("the degrees sum past usize".into()))?;
    let raise = match total % m {
        0 => 0,
        remainder => m - remainder,
    };
    if raise > degrees.len() {
        return Err(GeneratorError::InvalidParameter(
            "Cannot take a larger sample than population when replace is False".into(),
        ));
    }
    let total = total
        .checked_add(raise)
        .ok_or_else(|| GeneratorError::InvalidParameter("the degrees sum past usize".into()))?;
    if raise > 0 {
        for i in choice_without_replacement(&mut rng, degrees.len(), raise) {
            // No overflow: a degree is at most the old sum, and the old sum plus `raise` fits.
            degrees[i] += 1;
        }
    }

    // The stubs: each node once per unit of its degree, in the order of `k`. Reserved up front, so
    // degrees too large to hold their stubs are an error, not an abort.
    let mut stubs: Vec<&String> = Vec::new();
    stubs.try_reserve_exact(total).map_err(|_| {
        GeneratorError::InvalidParameter(format!(
            "the degrees sum to {total} stubs, more than memory holds"
        ))
    })?;
    for (idx, &deg) in k.keys().zip(&degrees) {
        stubs.extend(std::iter::repeat_n(idx, deg));
    }

    let mut h = Hypergraph::new();
    for key in k.keys() {
        h.add_node(key, Value::Null);
    }

    // Bounded: each iteration removes exactly m stubs, and their count is a multiple of m.
    while stubs.len() >= m {
        let picks = choice_without_replacement(&mut rng, stubs.len(), m);
        // In draw order (not a HashSet's, which changes from run to run), so the same seed gives
        // the same members.
        let mut seen: HashSet<&String> = HashSet::with_capacity(m);
        let mut members: Vec<String> = Vec::with_capacity(m);
        for &pi in &picks {
            if seen.insert(stubs[pi]) {
                members.push(stubs[pi].clone());
            }
        }
        if members.len() == m {
            let _ = h.add_edge(members, None, Value::Null);
        }
        let mut sorted = picks;
        sorted.sort_unstable_by(|a, b| b.cmp(a));
        for pi in sorted {
            stubs.swap_remove(pi);
        }
    }
    Ok(h)
}
