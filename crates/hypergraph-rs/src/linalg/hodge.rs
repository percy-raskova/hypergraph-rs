//! Boundary matrices and Hodge Laplacians of an oriented simplicial complex.
//!
//! XGI parity: `xgi/linalg/hodge_matrix.py` (`boundary_matrix`,
//! `hodge_laplacian`). Both take the hypergraph a complex holds
//! ([`crate::core::simplicialcomplex::SimplicialComplex::as_hypergraph`]), or any hypergraph
//! closed under faces.
//!
//! # Orientation
//!
//! Each simplex of order 1 or more gets a reference orientation from the
//! order of its vertices: by default the order in which the nodes were added
//! ([`boundary_matrix_with`] takes any other; XGI sorts the node ids, numbers
//! before strings). `orientations` maps a simplex id to `true` when its
//! orientation is the reverse of the reference one. For the oriented
//! simplex `[v₀, …, v_k]`,
//!
//! ```text
//! ∂[v₀, …, v_k] = Σᵢ (−1)ⁱ [v₀, …, v̂ᵢ, …, v_k],
//! ```
//!
//! so the entry of the boundary matrix at (face omitting `vᵢ`, simplex) is
//! `(−1)^(i + o_simplex + o_face)`, with `o` 1 for a reversed simplex (nodes
//! have no orientation). `B_k B_{k+1} = 0` for every `k`.
//!
//! The Hodge Laplacian of order `k` is `L_k = B_kᵀ B_k + B_{k+1} B_{k+1}ᵀ`;
//! the dimension of its kernel is the `k`-th Betti number.
//!
//! # Reference
//!
//! Leo J. Grady and Jonathan R. Polimeni, *Discrete Calculus*, Springer
//! (2010), <https://doi.org/10.1007/978-1-84996-290-2>.

use std::collections::HashMap;
use std::convert::Infallible;

use indexmap::IndexMap;
use sprs::{CsMat, TriMat};
use thiserror::Error;

use crate::Hypergraph;

/// A boundary matrix with the simplex ids of its rows and columns.
#[derive(Debug, Clone, PartialEq)]
pub struct BoundaryMatrix {
    /// `rows.len() × cols.len()`, in CSR form.
    pub matrix: CsMat<f64>,
    /// The simplices of order `k − 1` (the nodes when `k == 1`), in insertion order.
    pub rows: Vec<String>,
    /// The simplices of order `k` (the nodes when `k == 0`), in insertion order.
    pub cols: Vec<String>,
}

/// Errors from [`boundary_matrix`] and [`hodge_laplacian`].
#[derive(Debug, Clone, PartialEq, Error)]
pub enum HodgeError<E = Infallible> {
    /// `orientations` has no entry for a simplex it was asked about. XGI
    /// raises `KeyError(id)`.
    #[error("no orientation for the simplex {0}")]
    MissingOrientation(String),
    /// A face of a simplex is not in the hypergraph, which is then not a
    /// simplicial complex.
    #[error("the face {0:?} of a simplex is not in the hypergraph")]
    MissingFace(Vec<String>),
    /// The reference-order callback of [`boundary_matrix_with`] failed.
    #[error("the reference order of a simplex could not be computed")]
    ReferenceOrder(E),
}

/// The boundary matrix of order `order` (rows: simplices of order
/// `order − 1`, columns: simplices of order `order`), with each simplex
/// oriented by the order in which its nodes were added and reversed where
/// `orientations` says `true`. `None` reverses none.
///
/// XGI parity: `boundary_matrix(S, order, orientations)`, except that XGI
/// orients by sorted node ids (pass that order to [`boundary_matrix_with`]).
/// Order 0 gives a `0 × n` matrix and a negative order a `0 × 0` one, as in
/// XGI.
///
/// # Errors
///
/// [`HodgeError::MissingOrientation`] when `orientations` lacks a simplex it
/// is asked about, and [`HodgeError::MissingFace`] when `h` is not closed
/// under faces.
pub fn boundary_matrix<N, E, M>(
    h: &Hypergraph<N, E, M>,
    order: i64,
    orientations: Option<&HashMap<String, bool>>,
) -> Result<BoundaryMatrix, HodgeError> {
    let rank: HashMap<String, usize> = h
        .node_ids()
        .into_iter()
        .enumerate()
        .map(|(i, n)| (n, i))
        .collect();
    boundary_matrix_with(h, order, orientations, |members| {
        let mut sorted = members.to_vec();
        sorted.sort_by_key(|n| rank.get(n).copied().unwrap_or(usize::MAX));
        Ok::<_, Infallible>(sorted)
    })
}

/// [`boundary_matrix`] with the reference orientation of each simplex given
/// by `reference_order`, which receives the simplex's members and returns them
/// in the order of the reference orientation (a permutation of its input).
///
/// # Errors
///
/// As [`boundary_matrix`], and [`HodgeError::ReferenceOrder`] when the
/// callback fails.
pub fn boundary_matrix_with<N, E, M, Err>(
    h: &Hypergraph<N, E, M>,
    order: i64,
    orientations: Option<&HashMap<String, bool>>,
    mut reference_order: impl FnMut(&[String]) -> Result<Vec<String>, Err>,
) -> Result<BoundaryMatrix, HodgeError<Err>> {
    let edges_of_order = |k: i64| -> Vec<String> {
        h.edge_ids()
            .into_iter()
            .filter(|e| h.members(e).map(|m| m.len() as i64 - 1) == Some(k))
            .collect()
    };
    let rows = if order == 1 {
        h.node_ids()
    } else {
        edges_of_order(order - 1)
    };
    let cols = if order == 0 {
        h.node_ids()
    } else {
        edges_of_order(order)
    };
    let mut tri = TriMat::<f64>::new((rows.len(), cols.len()));
    if !rows.is_empty() && !cols.is_empty() {
        // order ≥ 1 here: order 0 has no rows and a negative order no columns.
        let row_of: HashMap<&str, usize> = rows
            .iter()
            .enumerate()
            .map(|(i, r)| (r.as_str(), i))
            .collect();
        let flipped = |id: &str| -> Result<bool, HodgeError<Err>> {
            match orientations {
                None => Ok(false),
                Some(map) => map
                    .get(id)
                    .copied()
                    .ok_or_else(|| HodgeError::MissingOrientation(id.to_string())),
            }
        };
        // Faces by their member set, the first id of each set kept, as XGI's
        // `list.index` lookup keeps it.
        let mut face_of: HashMap<Vec<String>, &str> = HashMap::new();
        if order >= 2 {
            for r in &rows {
                let mut key = h.members(r).unwrap_or_default();
                key.sort();
                face_of.entry(key).or_insert(r.as_str());
            }
        }
        for (col, u) in cols.iter().enumerate() {
            let members = h.members(u).unwrap_or_default();
            let ordered = reference_order(&members).map_err(HodgeError::ReferenceOrder)?;
            let o_u = flipped(u)?;
            let k = ordered.len() - 1;
            // XGI visits the faces as `combinations(ordered, k)` does: the
            // face omitting the last vertex first.
            for omitted in (0..=k).rev() {
                let face: Vec<String> = ordered
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| *i != omitted)
                    .map(|(_, v)| v.clone())
                    .collect();
                let (row, o_face) = if order == 1 {
                    let row = *row_of
                        .get(face[0].as_str())
                        .ok_or_else(|| HodgeError::MissingFace(face.clone()))?;
                    (row, false)
                } else {
                    let mut key = face.clone();
                    key.sort();
                    let id = *face_of.get(&key).ok_or(HodgeError::MissingFace(face))?;
                    (row_of[id], flipped(id)?)
                };
                let odd = (omitted % 2 == 1) ^ o_u ^ o_face;
                tri.add_triplet(row, col, if odd { -1.0 } else { 1.0 });
            }
        }
    }
    Ok(BoundaryMatrix {
        matrix: tri.to_csr(),
        rows,
        cols,
    })
}

/// `a · b` for CSR matrices, allowing zero dimensions.
fn product(a: &CsMat<f64>, b: &CsMat<f64>) -> CsMat<f64> {
    let (n, k) = a.shape();
    let m = b.cols();
    if n == 0 || k == 0 || m == 0 {
        return CsMat::zero((n, m));
    }
    a * b
}

/// The transpose of a CSR matrix, in CSR form.
fn transpose(a: &CsMat<f64>) -> CsMat<f64> {
    let (n, m) = a.shape();
    if n == 0 || m == 0 {
        return CsMat::zero((m, n));
    }
    a.transpose_view().to_csr()
}

/// The Hodge Laplacian of order `order`, `B_kᵀ B_k + B_{k+1} B_{k+1}ᵀ`, with
/// the ids of the simplices of order `order` (the nodes for order 0) that
/// index its rows and columns. Orientations as in [`boundary_matrix`]; the
/// Laplacian does not depend on them up to the signs of its off-diagonal
/// entries.
///
/// XGI parity: `hodge_laplacian(S, order, orientations)`.
///
/// # Errors
///
/// As [`boundary_matrix`].
pub fn hodge_laplacian<N, E, M>(
    h: &Hypergraph<N, E, M>,
    order: i64,
    orientations: Option<&HashMap<String, bool>>,
) -> Result<(CsMat<f64>, Vec<String>), HodgeError> {
    let rank: HashMap<String, usize> = h
        .node_ids()
        .into_iter()
        .enumerate()
        .map(|(i, n)| (n, i))
        .collect();
    hodge_laplacian_with(h, order, orientations, |members| {
        let mut sorted = members.to_vec();
        sorted.sort_by_key(|n| rank.get(n).copied().unwrap_or(usize::MAX));
        Ok::<_, Infallible>(sorted)
    })
}

/// [`hodge_laplacian`] with the reference orientations of
/// [`boundary_matrix_with`].
///
/// # Errors
///
/// As [`boundary_matrix_with`].
pub fn hodge_laplacian_with<N, E, M, Err>(
    h: &Hypergraph<N, E, M>,
    order: i64,
    orientations: Option<&HashMap<String, bool>>,
    mut reference_order: impl FnMut(&[String]) -> Result<Vec<String>, Err>,
) -> Result<(CsMat<f64>, Vec<String>), HodgeError<Err>> {
    let down = boundary_matrix_with(h, order, orientations, &mut reference_order)?;
    let up = boundary_matrix_with(h, order + 1, orientations, &mut reference_order)?;
    let lower = product(&transpose(&down.matrix), &down.matrix);
    let upper = product(&up.matrix, &transpose(&up.matrix));
    let n = down.cols.len();
    // Both terms are n × n; add them entry by entry (sprs's `+` needs equal,
    // nonzero shapes).
    let mut sum: IndexMap<(usize, usize), f64> = IndexMap::new();
    for term in [&lower, &upper] {
        for (v, (i, j)) in term.iter() {
            *sum.entry((i, j)).or_insert(0.0) += *v;
        }
    }
    let mut tri = TriMat::<f64>::new((n, n));
    for ((i, j), v) in sum {
        if v != 0.0 {
            tri.add_triplet(i, j, v);
        }
    }
    Ok((tri.to_csr(), down.cols))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::simplicialcomplex::SimplicialComplex;

    fn complex(simplices: &[&[&str]]) -> SimplicialComplex {
        let mut s = SimplicialComplex::new();
        let list = simplices
            .iter()
            .map(|m| {
                (
                    m.iter().map(|v| v.to_string()).collect::<Vec<_>>(),
                    None,
                    serde_json::Value::Null,
                )
            })
            .collect();
        s.add_simplices_from(list);
        s
    }

    fn dense(m: &CsMat<f64>) -> Vec<Vec<f64>> {
        let a = m.to_dense();
        a.rows().into_iter().map(|r| r.to_vec()).collect()
    }

    #[test]
    fn boundary_of_a_filled_triangle() {
        let s = complex(&[&["1", "2", "3"], &["3", "4"]]);
        let h = s.as_hypergraph();
        let b1 = boundary_matrix(h, 1, None).unwrap();
        assert_eq!(b1.rows, vec!["1", "2", "3", "4"]);
        let b2 = boundary_matrix(h, 2, None).unwrap();
        assert_eq!(b2.cols.len(), 1);
        // ∂[1,2,3] = [2,3] − [1,3] + [1,2]
        let col: HashMap<Vec<String>, f64> = b2
            .rows
            .iter()
            .enumerate()
            .map(|(i, r)| {
                let mut m = h.members(r).unwrap();
                m.sort();
                (m, dense(&b2.matrix)[i][0])
            })
            .collect();
        let key = |a: &str, b: &str| vec![a.to_string(), b.to_string()];
        assert_eq!(col[&key("2", "3")], 1.0);
        assert_eq!(col[&key("1", "3")], -1.0);
        assert_eq!(col[&key("1", "2")], 1.0);
        assert_eq!(col[&key("3", "4")], 0.0);
        // ∂∂ = 0
        let bb = product(&b1.matrix, &b2.matrix);
        assert!(bb.iter().all(|(v, _)| *v == 0.0));
    }

    #[test]
    fn boundary_of_boundary_vanishes_on_a_4_simplex_with_orientations() {
        let s = complex(&[&["0", "1", "2", "3", "4"]]);
        let h = s.as_hypergraph();
        let mut flips = HashMap::new();
        for (i, e) in h.edge_ids().into_iter().enumerate() {
            flips.insert(e, i % 3 == 0);
        }
        for k in 1..4 {
            let a = boundary_matrix(h, k, Some(&flips)).unwrap();
            let b = boundary_matrix(h, k + 1, Some(&flips)).unwrap();
            assert_eq!(a.cols, b.rows);
            let bb = product(&a.matrix, &b.matrix);
            assert!(bb.iter().all(|(v, _)| *v == 0.0), "B{k} B{}", k + 1);
        }
    }

    #[test]
    fn hodge_laplacian_kernel_counts_holes() {
        // A hollow triangle has one 1-dimensional hole: L1 is 2I + J − ... and
        // singular once; a filled one has none.
        let hollow = complex(&[&["0", "1"], &["1", "2"], &["0", "2"]]);
        let (l1, ids) = hodge_laplacian(hollow.as_hypergraph(), 1, None).unwrap();
        assert_eq!(ids.len(), 3);
        let d = dense(&l1);
        // rank 2: the rows sum (with orientation signs) to a kernel vector
        let det = d[0][0] * (d[1][1] * d[2][2] - d[1][2] * d[2][1])
            - d[0][1] * (d[1][0] * d[2][2] - d[1][2] * d[2][0])
            + d[0][2] * (d[1][0] * d[2][1] - d[1][1] * d[2][0]);
        assert_eq!(det, 0.0);
        let filled = complex(&[&["0", "1", "2"]]);
        let (l1, _) = hodge_laplacian(filled.as_hypergraph(), 1, None).unwrap();
        let d = dense(&l1);
        assert_eq!(
            d,
            vec![
                vec![3.0, 0.0, 0.0],
                vec![0.0, 3.0, 0.0],
                vec![0.0, 0.0, 3.0]
            ]
        );
        // L0 is the graph Laplacian
        let (l0, nodes) = hodge_laplacian(filled.as_hypergraph(), 0, None).unwrap();
        assert_eq!(nodes, vec!["0", "1", "2"]);
        assert_eq!(
            dense(&l0),
            vec![
                vec![2.0, -1.0, -1.0],
                vec![-1.0, 2.0, -1.0],
                vec![-1.0, -1.0, 2.0]
            ]
        );
    }

    #[test]
    fn shapes_at_the_ends_and_errors() {
        let s = complex(&[&["a", "b", "c"]]);
        let h = s.as_hypergraph();
        assert_eq!(boundary_matrix(h, 0, None).unwrap().matrix.shape(), (0, 3));
        assert_eq!(boundary_matrix(h, -1, None).unwrap().matrix.shape(), (0, 0));
        assert_eq!(boundary_matrix(h, 3, None).unwrap().matrix.shape(), (1, 0));
        let (l2, ids) = hodge_laplacian(h, 2, None).unwrap();
        assert_eq!(ids.len(), 1);
        assert_eq!(dense(&l2), vec![vec![3.0]]);
        let none = HashMap::new();
        assert!(matches!(
            boundary_matrix(h, 2, Some(&none)),
            Err(HodgeError::MissingOrientation(_))
        ));
        let mut open = Hypergraph::<serde_json::Value, serde_json::Value, serde_json::Value>::new();
        let strs = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        open.add_edge(strs(&["x", "y", "z"]), None, serde_json::Value::Null)
            .unwrap();
        open.add_edge(strs(&["x", "y"]), None, serde_json::Value::Null)
            .unwrap();
        assert!(matches!(
            boundary_matrix(&open, 2, None),
            Err(HodgeError::MissingFace(_))
        ));
        let empty = Hypergraph::<serde_json::Value, serde_json::Value, serde_json::Value>::new();
        let (l, ids) = hodge_laplacian(&empty, 1, None).unwrap();
        assert_eq!(l.shape(), (0, 0));
        assert!(ids.is_empty());
    }
}
