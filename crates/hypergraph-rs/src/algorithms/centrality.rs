//! Hypergraph centralities (`xgi/algorithms/centrality.py`).
//!
//! - [`katz_centrality`]: power series on the clique-motif matrix.
//! - [`clique_eigenvector_centrality`]: the Perron vector of the clique-motif
//!   matrix.
//! - [`h_eigenvector_centrality`] and [`z_eigenvector_centrality`]: the H- and
//!   Z-eigenvectors of the adjacency tensor of a nonuniform hypergraph
//!   (Aksoy, Amburg and Young), through the kernels of
//!   [`crate::utils::tensor`].
//! - [`uniform_h_eigenvector_centrality`]: the H-eigenvector of a uniform
//!   hypergraph (Benson).
//! - [`node_edge_centrality`]: the nonlinear node and edge centralities of
//!   Tudisco and Higham.
//! - [`line_vector_centrality`]: the vector centrality of Kovalenko et al.,
//!   from the eigenvector centrality of the line graph.
//!
//! Every eigenvector of a matrix here is the eigenvector of its largest
//! *algebraic* eigenvalue, found by Lanczos iteration
//! (`crate::linalg::eigen`). XGI asks ARPACK for the largest magnitude, which
//! a bipartite clique graph has at both `ρ` and `−ρ`; ARPACK's random start
//! picks one, and on `−ρ` XGI returns negative centralities (81 of 200 random
//! trees, register D71).
//!
//! The H- and Z-eigenvector centralities port XGI's tensor methods, under the
//! Battelle Memorial Institute license reproduced in `LICENSE-XGI.md`.
//!
//! The iterative centralities return whether they converged; XGI warns
//! `"Iteration did not converge!"` where they report `false`. Where XGI draws
//! a random start (`seed`), the start vector is an argument.

use std::collections::BTreeSet;
use std::convert::Infallible;

use indexmap::IndexMap;
use thiserror::Error;

use super::connected::is_connected;
use super::properties::is_uniform;
use crate::linalg::clique_motif_matrix;
use crate::linalg::eigen::{csr_matvec, largest_eigenpair};
use crate::utils::tensor;
use crate::Hypergraph;

/// Relative residual the inner eigenvector solves of
/// [`z_eigenvector_centrality`] and [`line_vector_centrality`] stop at.
const INNER_TOL: f64 = 1e-12;

/// Products an inner eigenvector solve may use on `n` unknowns.
fn inner_budget(n: usize) -> usize {
    10 * n + 1000
}

/// Errors from the centralities that have preconditions.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum CentralityError {
    /// The hypergraph is not uniform (singleton edges aside, as
    /// [`is_uniform`] counts them).
    #[error("This method is not defined for non-uniform hypergraphs.")]
    NotUniform,
    /// The hypergraph is not connected.
    #[error("This method is not defined for disconnected hypergraphs.")]
    Disconnected,
    /// The eigenvector of the line graph was not found within the product
    /// budget. XGI raises networkx's `PowerIterationFailedConvergence`.
    #[error("the eigenvector centrality of the line graph did not converge")]
    NoConvergence,
    /// A start vector does not have one entry per node.
    #[error("the start vector has {got} entries for {expected} nodes")]
    StartLength {
        /// The number of nodes.
        expected: usize,
        /// The length given.
        got: usize,
    },
}

/// Scores from an iterative centrality, and whether the iteration met its
/// tolerance within its iteration limit.
#[derive(Debug, Clone, PartialEq)]
pub struct IterativeCentrality {
    /// Node id to score, in node order.
    pub scores: IndexMap<String, f64>,
    /// `false` where XGI warns `"Iteration did not converge!"`.
    pub converged: bool,
}

/// The node and edge scores of [`node_edge_centrality`].
#[derive(Debug, Clone, PartialEq)]
pub struct NodeEdgeCentrality {
    /// Node id to score, in node order.
    pub nodes: IndexMap<String, f64>,
    /// Edge id to score, in edge order.
    pub edges: IndexMap<String, f64>,
    /// `false` where XGI warns `"Iteration did not converge!"`.
    pub converged: bool,
}

/// Node and edge ids with each edge's members and each node's edges as
/// positions.
struct Indexed {
    nodes: Vec<String>,
    edges: Vec<String>,
    members: Vec<Vec<usize>>,
    memberships: Vec<Vec<usize>>,
}

fn indexed<N, E, M>(h: &Hypergraph<N, E, M>) -> Indexed {
    let nodes = h.node_ids();
    let edges = h.edge_ids();
    let position: IndexMap<&str, usize> = nodes
        .iter()
        .enumerate()
        .map(|(i, n)| (n.as_str(), i))
        .collect();
    let mut memberships = vec![Vec::new(); nodes.len()];
    let mut members = Vec::with_capacity(edges.len());
    for (e, id) in edges.iter().enumerate() {
        let m: Vec<usize> = h
            .members(id)
            .unwrap_or_default()
            .iter()
            .filter_map(|v| position.get(v.as_str()).copied())
            .collect();
        for &v in &m {
            memberships[v].push(e);
        }
        members.push(m);
    }
    Indexed {
        nodes,
        edges,
        members,
        memberships,
    }
}

fn scores(ids: &[String], values: &[f64]) -> IndexMap<String, f64> {
    ids.iter().cloned().zip(values.iter().copied()).collect()
}

fn all_nan(ids: &[String]) -> IndexMap<String, f64> {
    ids.iter().map(|i| (i.clone(), f64::NAN)).collect()
}

/// `numpy.sign`: −1, 0 or 1, NaN for NaN.
fn np_sign(x: f64) -> f64 {
    if x > 0.0 {
        1.0
    } else if x < 0.0 {
        -1.0
    } else {
        x // ±0 or NaN
    }
}

/// 2-norm of a slice.
fn l2(v: &[f64]) -> f64 {
    v.iter().map(|x| x * x).sum::<f64>().sqrt()
}

/// `(max(s) − min(s)) / min(s)`, NaN when any entry is NaN (as numpy's
/// `max` and `min` propagate it).
fn relative_spread(s: &[f64]) -> f64 {
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    for &v in s {
        if v.is_nan() {
            return f64::NAN;
        }
        lo = lo.min(v);
        hi = hi.max(v);
    }
    (hi - lo) / lo
}

/// `v / ‖v‖₁`.
fn l1_normalized(v: &[f64]) -> Vec<f64> {
    let norm = l1(v);
    v.iter().map(|x| x / norm).collect()
}

/// The Perron vector of a symmetric nonnegative matrix given by its product:
/// the eigenvector of the largest algebraic eigenvalue, signed so that it sums
/// to a nonnegative number, and whether the solve converged.
fn perron_vector(
    n: usize,
    matvec: impl FnMut(&[f64], &mut [f64]),
    start: &[f64],
    tol: f64,
    budget: usize,
) -> (Vec<f64>, bool) {
    let pair = largest_eigenpair(n, matvec, start, tol, budget);
    let sign = if pair.vector.iter().sum::<f64>() < 0.0 {
        -1.0
    } else {
        1.0
    };
    (
        pair.vector.iter().map(|x| sign * x).collect(),
        pair.converged,
    )
}

fn check_start(start: Option<&[f64]>, n: usize) -> Result<(), CentralityError> {
    match start {
        Some(s) if s.len() != n => Err(CentralityError::StartLength {
            expected: n,
            got: s.len(),
        }),
        _ => Ok(()),
    }
}

/// L1 norm of a slice.
fn l1(v: &[f64]) -> f64 {
    v.iter().map(|x| x.abs()).sum()
}

/// XGI's attenuation `1 / 2**n`, a Python integer division: correctly rounded, subnormal from
/// n = 1023 and 0 from n = 1075. `1.0 / 2f64.powi(n)` is 0 from n = 1024, as `2^1024` overflows.
fn katz_alpha(n: usize) -> f64 {
    0.5f64.powi(i32::try_from(n).unwrap_or(i32::MAX))
}

/// Katz centrality via the truncated power series
/// `mat = Σ αⁱ Aⁱ⁺¹`, then `c = mat · (1/n · 1)`, L1-normalized.
/// XGI parity: `katz_centrality(H, cutoff)` (`centrality.py:218-296`).
///
/// Every score is 0 when no two nodes share an edge: a network without edges,
/// or one whose edges are all singletons, has a zero clique-motif matrix. An
/// all-zero vector has no L1 normalization, so it is returned as it is, zeros.
/// XGI returns zeros for a network without edges, but for singleton edges it
/// divides by the zero norm and returns NaN for every node (register D51).
/// An empty network gives an empty map (XGI raises `XGIError`, as the Python
/// binding does).
pub fn katz_centrality<N, E, M>(h: &Hypergraph<N, E, M>, cutoff: usize) -> IndexMap<String, f64> {
    let n = h.num_nodes();
    let mut result: IndexMap<String, f64> = IndexMap::new();
    if n == 0 {
        return result;
    }
    let node_ids = h.node_ids();
    if h.num_edges() == 0 {
        for nid in node_ids {
            result.insert(nid, 0.0);
        }
        return result;
    }
    let (a, _rows) = clique_motif_matrix(h);
    let alpha = katz_alpha(n);
    let mut mat = a.clone();
    // Bounded loop: `cutoff` iterations.
    for _ in 1..cutoff {
        mat = mat.dot(&a) * alpha + &a;
    }
    let u = ndarray::Array1::<f64>::from_elem(n, 1.0 / n as f64);
    let mut c = mat.dot(&u);
    let norm = l1(c.as_slice().unwrap());
    if norm != 0.0 {
        c.mapv_inplace(|x| x / norm);
    }
    for (i, nid) in node_ids.into_iter().enumerate() {
        result.insert(nid, c[i]);
    }
    result
}

/// Clique-motif eigenvector centrality: the Perron vector of the weighted
/// clique-motif matrix, 1-normalized.
///
/// XGI parity: `clique_eigenvector_centrality(H, tol)` (`centrality.py:26-67`).
/// XGI calls ARPACK's `eigsh(which="LM")`; this finds the largest algebraic
/// eigenvalue by Lanczos iteration, stopping when the residual is at most
/// `tol` times the eigenvalue or after `max_iter` matrix-vector products
/// (register D71). An empty network gives an empty map, a disconnected one
/// NaN for every node, and a single node 1 (XGI raises `TypeError` from
/// `eigsh`, register D73).
pub fn clique_eigenvector_centrality<N, E, M>(
    h: &Hypergraph<N, E, M>,
    tol: f64,
    max_iter: usize,
) -> IndexMap<String, f64> {
    let node_ids = h.node_ids();
    if node_ids.is_empty() {
        return IndexMap::new();
    }
    if !is_connected(h) {
        return all_nan(&node_ids);
    }
    let n = node_ids.len();
    let (w, _rows) = clique_motif_matrix(h);
    let (v, _converged) = perron_vector(
        n,
        |x, y| {
            for (i, row) in w.rows().into_iter().enumerate() {
                y[i] = row.iter().zip(x).map(|(a, b)| a * b).sum();
            }
        },
        &vec![1.0; n],
        tol,
        max_iter,
    );
    scores(&node_ids, &l1_normalized(&v))
}

/// H-eigenvector centrality: the positive H-eigenvector `x` of the adjacency
/// tensor `T` of [`crate::utils::tensor`], `T x^{r−1} = λ x^{[r−1]}`,
/// 1-normalized.
///
/// The iteration is XGI's (Ng, Qi and Zhou): `x ← (T x^{r−1})^{1/(r−1)}`,
/// 1-normalized, until the Collatz–Wielandt ratios `(T x^{r−1})ᵢ / xᵢ^{r−1}`
/// are within a relative spread of `tol`, or `max_iter` steps. It converges
/// for a primitive tensor; for a bipartite graph (`r = 2`) it oscillates and
/// reports `converged: false`, as XGI warns. `start` is the first iterate (XGI
/// draws it uniformly at random from `seed`); `None` starts from the uniform
/// vector.
///
/// XGI parity: `h_eigenvector_centrality(H, max_iter, tol, seed)`. Differs
/// where an edge has about 20 nodes or more (register D72); a single node
/// scores 1 (XGI raises, register D73).
///
/// # Errors
///
/// [`CentralityError::StartLength`] when `start` has the wrong length.
pub fn h_eigenvector_centrality<N, E, M>(
    h: &Hypergraph<N, E, M>,
    start: Option<&[f64]>,
    max_iter: usize,
    tol: f64,
) -> Result<IterativeCentrality, CentralityError> {
    let ix = indexed(h);
    let n = ix.nodes.len();
    check_start(start, n)?;
    if n == 0 {
        return Ok(IterativeCentrality {
            scores: IndexMap::new(),
            converged: true,
        });
    }
    if !is_connected(h) {
        return Ok(IterativeCentrality {
            scores: all_nan(&ix.nodes),
            converged: true,
        });
    }
    if n == 1 {
        return Ok(IterativeCentrality {
            scores: scores(&ix.nodes, &[1.0]),
            converged: true,
        });
    }
    let r = ix.members.iter().map(Vec::len).max().unwrap_or(0);
    let apply = |x: &[f64]| -> Vec<f64> {
        tensor::ttsv1(&ix.memberships, &ix.members, r, x)
            .expect("positions are in range and r >= 2")
            .into_iter()
            .map(f64::abs)
            .collect()
    };
    let mut x = l1_normalized(&start.map_or_else(|| vec![1.0; n], <[f64]>::to_vec));
    let mut y = apply(&x);
    let root = 1.0 / (r - 1) as f64;
    let power = (r - 1) as f64;
    let mut converged = false;
    for _ in 0..max_iter {
        let scaled: Vec<f64> = y.iter().map(|v| v.powf(root)).collect();
        x = l1_normalized(&scaled);
        y = apply(&x);
        let ratios: Vec<f64> = y.iter().zip(&x).map(|(a, b)| a / b.powf(power)).collect();
        if relative_spread(&ratios) < tol {
            converged = true;
            break;
        }
    }
    Ok(IterativeCentrality {
        scores: scores(&ix.nodes, &l1_normalized(&x)),
        converged,
    })
}

/// Z-eigenvector centrality: a positive Z-eigenvector `x` of the adjacency
/// tensor `T`, `T x^{r−1} = λ x` with `‖x‖₂ = 1`, 1-normalized.
///
/// The iteration is XGI's dynamical system (Benson and Gleich): from the
/// uniform vector, `x ← x + ½ (Λ(T x^{r−2}) − x)`, where `Λ(A)` is the
/// 1-normalized Perron vector of the matrix `A` (from
/// [`tensor::ttsv2_matrix`]), until the ratios of successive iterates are
/// within a relative spread of `tol`, or `max_iter` steps. A tensor can have
/// several Z-eigenvectors, and on a nonuniform hypergraph the iteration can
/// drift to one with zero entries and not converge.
///
/// XGI parity: `z_eigenvector_centrality(H, max_iter, tol)`. Differs for
/// every nonuniform hypergraph whose smaller edges make XGI's `ttsv2`
/// diagonal wrong (register D70), where XGI's `eigsh` picks `−ρ` (D71), and
/// where an edge has about 20 nodes or more (D72); a single node scores 1
/// (XGI raises, D73). `converged` is also `false` when an inner eigenvector
/// solve did not converge.
pub fn z_eigenvector_centrality<N, E, M>(
    h: &Hypergraph<N, E, M>,
    max_iter: usize,
    tol: f64,
) -> IterativeCentrality {
    let ix = indexed(h);
    let n = ix.nodes.len();
    if n == 0 {
        return IterativeCentrality {
            scores: IndexMap::new(),
            converged: true,
        };
    }
    if !is_connected(h) {
        return IterativeCentrality {
            scores: all_nan(&ix.nodes),
            converged: true,
        };
    }
    if n == 1 {
        return IterativeCentrality {
            scores: scores(&ix.nodes, &[1.0]),
            converged: true,
        };
    }
    let r = ix.members.iter().map(Vec::len).max().unwrap_or(0);
    let mut x = vec![1.0 / n as f64; n];
    let mut warm = vec![1.0; n];
    let mut inner_ok = true;
    let mut converged = false;
    for _ in 0..max_iter {
        let y =
            tensor::ttsv2_matrix(&ix.members, r, &x).expect("positions are in range and r >= 2");
        let (v, ok) = perron_vector(
            n,
            |a, b| csr_matvec(&y, a, b),
            &warm,
            INNER_TOL,
            inner_budget(n),
        );
        inner_ok &= ok;
        let lambda = l1_normalized(&v);
        warm = v;
        let x_new: Vec<f64> = x
            .iter()
            .zip(&lambda)
            .map(|(xi, li)| xi + 0.5 * (li - xi))
            .collect();
        let ratios: Vec<f64> = x_new.iter().zip(&x).map(|(a, b)| a / b).collect();
        if relative_spread(&ratios) < tol {
            converged = true;
            break;
        }
        x = x_new;
    }
    IterativeCentrality {
        scores: scores(&ix.nodes, &l1_normalized(&x)),
        converged: converged && inner_ok,
    }
}

/// H-eigenvector centrality of a uniform hypergraph (Benson): the positive
/// `x` with `Σ_{e ∋ i} Π_{j ∈ e∖i} x_j = λ x_i^m` for edges of `m + 1` nodes,
/// 1-normalized.
///
/// XGI's iteration: `x ← (A x)^{1/m}`, 1-normalized, until successive iterates
/// are within `tol` in the 2-norm, or `max_iter` steps (then
/// `converged: false`). `start` is the first iterate (XGI draws it from
/// `seed`); `None` starts from the uniform vector.
///
/// Singleton edges are left out, as [`is_uniform`] leaves them out; XGI adds 1
/// (the empty product) for each, a constant that makes the update
/// inhomogeneous, so its result depends on the normalization (register D76).
/// With `max_iter == 0` this returns the normalized start (XGI raises
/// `UnboundLocalError`, D74).
///
/// # Errors
///
/// [`CentralityError::NotUniform`] when the hypergraph is not uniform (checked
/// after connectivity, as XGI checks it), and
/// [`CentralityError::StartLength`].
pub fn uniform_h_eigenvector_centrality<N, E, M>(
    h: &Hypergraph<N, E, M>,
    start: Option<&[f64]>,
    max_iter: usize,
    tol: f64,
) -> Result<IterativeCentrality, CentralityError> {
    let ix = indexed(h);
    let n = ix.nodes.len();
    check_start(start, n)?;
    if n == 0 {
        return Ok(IterativeCentrality {
            scores: IndexMap::new(),
            converged: true,
        });
    }
    if !is_connected(h) {
        return Ok(IterativeCentrality {
            scores: all_nan(&ix.nodes),
            converged: true,
        });
    }
    let m = is_uniform(h).ok_or(CentralityError::NotUniform)?;
    let root = 1.0 / m as f64;
    let mut x = l1_normalized(&start.map_or_else(|| vec![1.0; n], <[f64]>::to_vec));
    let mut x_new = x.clone();
    let mut converged = false;
    let mut prefix: Vec<f64> = Vec::new();
    for _ in 0..max_iter {
        let mut acc = vec![0.0f64; n];
        for members in ix.members.iter().filter(|m| m.len() > 1) {
            // Product of the other members at each position, from prefix and
            // suffix products (no division, so zeros are safe).
            prefix.clear();
            prefix.push(1.0);
            for &v in members {
                let last = *prefix.last().expect("non-empty");
                prefix.push(last * x[v]);
            }
            let mut suffix = 1.0f64;
            for (p, &v) in members.iter().enumerate().rev() {
                acc[v] += prefix[p] * suffix;
                suffix *= x[v];
            }
        }
        let powered: Vec<f64> = acc.iter().map(|v| v.powf(root)).collect();
        let sign = np_sign(powered[0]);
        let norm = l1(&powered);
        x_new = powered.iter().map(|v| sign * v / norm).collect();
        let diff: Vec<f64> = x.iter().zip(&x_new).map(|(a, b)| a - b).collect();
        if l2(&diff) <= tol {
            converged = true;
            break;
        }
        x.clone_from(&x_new);
    }
    Ok(IterativeCentrality {
        scores: scores(&ix.nodes, &x_new),
        converged,
    })
}

/// [`node_edge_centrality`] with the four functions of Tudisco and Higham
/// given: each maps a vector to a vector of the same length (XGI passes
/// numpy arrays). A function's error is returned as it is.
///
/// From `x = 1/n` and `y = 1/m`, each step sets
/// `u = √(x ∘ g(I f(y)))`, `v = √(y ∘ ψ(Iᵀ φ(x)))` (`I` the incidence
/// matrix) and 1-normalizes them, signed by their first entries, until
/// `‖x' − x‖₂ + ‖y' − y‖₂ < tol`, or `max_iter` steps.
///
/// XGI parity: `node_edge_centrality(H, f, g, phi, psi, max_iter, tol)`. An
/// empty or disconnected network, or one without edges, gives NaN for every
/// node and edge. With `max_iter == 0` this returns the uniform start (XGI
/// raises `UnboundLocalError`, register D74).
///
/// # Errors
///
/// The first error a function returns.
///
/// # Panics
///
/// When a function returns a vector of another length than it was given.
#[allow(clippy::too_many_arguments)]
pub fn node_edge_centrality_with<N, E, M, Err>(
    h: &Hypergraph<N, E, M>,
    mut f: impl FnMut(&[f64]) -> Result<Vec<f64>, Err>,
    mut g: impl FnMut(&[f64]) -> Result<Vec<f64>, Err>,
    mut phi: impl FnMut(&[f64]) -> Result<Vec<f64>, Err>,
    mut psi: impl FnMut(&[f64]) -> Result<Vec<f64>, Err>,
    max_iter: usize,
    tol: f64,
) -> Result<NodeEdgeCentrality, Err> {
    let ix = indexed(h);
    let (n, m) = (ix.nodes.len(), ix.edges.len());
    if n == 0 || m == 0 || !is_connected(h) {
        return Ok(NodeEdgeCentrality {
            nodes: all_nan(&ix.nodes),
            edges: all_nan(&ix.edges),
            converged: true,
        });
    }
    let checked = |out: Vec<f64>, len: usize, name: &str| -> Vec<f64> {
        assert_eq!(
            out.len(),
            len,
            "node_edge_centrality: `{name}` changed the vector length"
        );
        out
    };
    let mut x = vec![1.0 / n as f64; n];
    let mut y = vec![1.0 / m as f64; m];
    let (mut new_x, mut new_y) = (x.clone(), y.clone());
    let mut converged = false;
    for _ in 0..max_iter {
        let fy = checked(f(&y)?, m, "f");
        let ify: Vec<f64> = ix
            .memberships
            .iter()
            .map(|es| es.iter().fold(0.0, |acc, &e| acc + fy[e]))
            .collect();
        let gi = checked(g(&ify)?, n, "g");
        let u: Vec<f64> = x.iter().zip(&gi).map(|(a, b)| (a * b).sqrt()).collect();
        let px = checked(phi(&x)?, n, "phi");
        let itpx: Vec<f64> = ix
            .members
            .iter()
            .map(|vs| vs.iter().fold(0.0, |acc, &v| acc + px[v]))
            .collect();
        let ps = checked(psi(&itpx)?, m, "psi");
        let v: Vec<f64> = y.iter().zip(&ps).map(|(a, b)| (a * b).sqrt()).collect();
        let (su, nu) = (np_sign(u[0]), l1(&u));
        let (sv, nv) = (np_sign(v[0]), l1(&v));
        new_x = u.iter().map(|a| su * a / nu).collect();
        new_y = v.iter().map(|a| sv * a / nv).collect();
        let dx: Vec<f64> = new_x.iter().zip(&x).map(|(a, b)| a - b).collect();
        let dy: Vec<f64> = new_y.iter().zip(&y).map(|(a, b)| a - b).collect();
        if l2(&dx) + l2(&dy) < tol {
            converged = true;
            break;
        }
        x.clone_from(&new_x);
        y.clone_from(&new_y);
    }
    Ok(NodeEdgeCentrality {
        nodes: scores(&ix.nodes, &new_x),
        edges: scores(&ix.edges, &new_y),
        converged,
    })
}

/// Node and edge nonlinear eigenvector centralities (Tudisco and Higham) with
/// XGI's default functions `f(x) = x²`, `g(x) = √x`, `φ(x) = x²`,
/// `ψ(x) = √x`, applied entrywise. See [`node_edge_centrality_with`].
pub fn node_edge_centrality<N, E, M>(
    h: &Hypergraph<N, E, M>,
    max_iter: usize,
    tol: f64,
) -> NodeEdgeCentrality {
    let square = |v: &[f64]| Ok::<_, Infallible>(v.iter().map(|x| x * x).collect());
    let root = |v: &[f64]| Ok::<_, Infallible>(v.iter().map(|x| x.sqrt()).collect());
    match node_edge_centrality_with(h, square, root, square, root, max_iter, tol) {
        Ok(c) => c,
        Err(never) => match never {},
    }
}

/// Vector centrality (Kovalenko et al.): for each node, one score per edge
/// size `k = 2, …, D` (`D` the largest size), the sum over the node's edges of
/// size `k` of their eigenvector centrality in the line graph, divided by
/// `k`.
///
/// The line graph joins two edges that share a node; its eigenvector
/// centrality is the Perron vector of its adjacency matrix with 2-norm 1, as
/// networkx's `eigenvector_centrality` normalizes it.
///
/// XGI parity: `line_vector_centrality(H)`. XGI needs the node ids to be
/// `0, …, n − 1` (other ids raise `ValueError`, negative ones can land on
/// another node), keys edges by their members so that edges with the same
/// members count once, and stops networkx's power iteration at 100 steps;
/// this takes any ids, counts every edge, and solves the eigenproblem to
/// rounding (register D77). A single node without edges gets an empty list
/// (XGI raises, register D73).
///
/// # Errors
///
/// [`CentralityError::Disconnected`] for a disconnected hypergraph, and
/// [`CentralityError::NoConvergence`] if the eigenvector solve fails.
pub fn line_vector_centrality<N, E, M>(
    h: &Hypergraph<N, E, M>,
) -> Result<IndexMap<String, Vec<f64>>, CentralityError> {
    let ix = indexed(h);
    let n = ix.nodes.len();
    if n == 0 {
        return Ok(IndexMap::new());
    }
    if !is_connected(h) {
        return Err(CentralityError::Disconnected);
    }
    let m = ix.edges.len();
    let mut neighbors: Vec<BTreeSet<usize>> = vec![BTreeSet::new(); m];
    for edges in &ix.memberships {
        for &a in edges {
            for &b in edges {
                if a != b {
                    neighbors[a].insert(b);
                }
            }
        }
    }
    let (c, ok) = perron_vector(
        m,
        |x, y| {
            for (e, nb) in neighbors.iter().enumerate() {
                y[e] = nb.iter().fold(0.0, |acc, &f| acc + x[f]);
            }
        },
        &vec![1.0; m],
        INNER_TOL,
        inner_budget(m),
    );
    if !ok {
        return Err(CentralityError::NoConvergence);
    }
    let largest = ix.members.iter().map(Vec::len).max().unwrap_or(0);
    let mut out: IndexMap<String, Vec<f64>> = IndexMap::new();
    for (i, node) in ix.nodes.iter().enumerate() {
        let mut per_size = Vec::with_capacity(largest.saturating_sub(1));
        for k in 2..=largest {
            // A fold from +0.0, as numpy's zeros start: `Sum` starts from −0.0.
            let total = ix.memberships[i]
                .iter()
                .filter(|&&e| ix.members[e].len() == k)
                .fold(0.0, |acc, &e| acc + c[e]);
            per_size.push(total * (1.0 / k as f64));
        }
        out.insert(node.clone(), per_size);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::katz_alpha;

    /// Python's `1 / 2**n` for these n: 0.5, 1.1125369292536007e-308, 8.691694759794e-311, 5e-324, 0.0.
    #[test]
    fn katz_alpha_is_xgis_integer_division() {
        assert_eq!(katz_alpha(1), 0.5);
        assert_eq!(katz_alpha(1023), 1.112_536_929_253_600_7e-308);
        assert_eq!(katz_alpha(1030), 8.691_694_759_794e-311);
        assert_eq!(katz_alpha(1074), 5e-324);
        assert_eq!(katz_alpha(1075), 0.0);
        assert_eq!(katz_alpha(usize::MAX), 0.0);
    }
}
