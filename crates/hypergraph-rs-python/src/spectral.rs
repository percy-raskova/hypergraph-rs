//! Private kernels for the linear algebra and spectral centralities of the
//! seventh parity batch: `boundary_matrix`, `hodge_laplacian`,
//! `adjacency_tensor`, the tensor products of `xgi/utils/tensor.py`, and the
//! h, uniform h, z, node-edge and line-vector centralities.
//!
//! XGI's signatures, docstrings, random starts (`seed`) and warnings live in
//! the Python wrappers (`hypergraph_rs.linalg.hodge_matrix`,
//! `hypergraph_rs.linalg.hypergraph_matrix`, `hypergraph_rs.utils.tensor`,
//! `hypergraph_rs.algorithms.centrality`); each function here is the numeric
//! core of one of them and is named with a leading underscore.

use std::collections::HashMap;

use numpy::{IntoPyArray, PyArrayMethods, PyReadonlyArray1};
use pyo3::exceptions::{PyIndexError, PyKeyError, PyValueError};
use pyo3::prelude::*;
use pyo3::types::{PyDict, PyList};

use hypergraph_rs::algorithms::centrality::{self as core, CentralityError};
use hypergraph_rs::linalg::hodge::{self, HodgeError};
use hypergraph_rs::utils::tensor::{self, TensorError};

use crate::algorithms::node_f64_dict;
use crate::errors::xgi_error;
use crate::hypergraph::PyHypergraph;
use crate::pyid::PyIdMap;

fn ids_list<'py>(py: Python<'py>, ids: &[String], map: &PyIdMap) -> PyResult<Bound<'py, PyList>> {
    let list = PyList::empty(py);
    for id in ids {
        if let Some(o) = map.get_obj(py, id) {
            list.append(o)?;
        }
    }
    Ok(list)
}

/// A CSR matrix as a dense row-major numpy array (D11: flat `Vec<f64>` and a
/// reshape).
fn csr_to_dense<'py>(py: Python<'py>, m: &sprs::CsMat<f64>) -> PyResult<Bound<'py, PyAny>> {
    let (rows, cols) = m.shape();
    let mut flat = vec![0.0f64; rows * cols];
    for (v, (i, j)) in m.iter() {
        flat[i * cols + j] = *v;
    }
    Ok(flat.into_pyarray(py).reshape((rows, cols))?.into_any())
}

/// `{edge id: reversed}` with Python edge ids translated; ids that are not
/// edges are dropped (XGI never looks them up).
fn orientation_map(
    h: &PyHypergraph,
    orientations: Option<&Bound<'_, PyDict>>,
) -> PyResult<Option<HashMap<String, bool>>> {
    let Some(d) = orientations else {
        return Ok(None);
    };
    let mut out = HashMap::new();
    for (k, v) in d.iter() {
        if let Some(core) = h.edge_ids.get_key(&k)? {
            out.insert(core, v.is_truthy()?);
        }
    }
    Ok(Some(out))
}

fn hodge_error(py: Python<'_>, h: &PyHypergraph, e: HodgeError<PyErr>) -> PyErr {
    match e {
        HodgeError::MissingOrientation(core) => match h.edge_ids.get_obj(py, &core) {
            Some(obj) => PyKeyError::new_err(obj.unbind()),
            None => PyKeyError::new_err(core),
        },
        HodgeError::MissingFace(face) => xgi_error(format!(
            "a face of a simplex is missing: {} nodes",
            face.len()
        )),
        HodgeError::ReferenceOrder(err) => err,
    }
}

/// `sorted(members, key=key)` over the Python node ids, as XGI orients a
/// simplex.
fn sort_with_key<'py>(
    py: Python<'py>,
    h: &PyHypergraph,
    key: &Bound<'py, PyAny>,
    members: &[String],
) -> PyResult<Vec<String>> {
    let objs = ids_list(py, members, &h.node_ids)?;
    let kwargs = PyDict::new(py);
    kwargs.set_item("key", key)?;
    let sorted = py
        .import("builtins")?
        .getattr("sorted")?
        .call((objs,), Some(&kwargs))?;
    let mut out = Vec::with_capacity(members.len());
    for o in sorted.try_iter()? {
        let o = o?;
        out.push(
            h.node_ids
                .get_key(&o)?
                .ok_or_else(|| PyValueError::new_err("sorted returned an unknown node"))?,
        );
    }
    Ok(out)
}

/// `(B, row ids, column ids)` of `boundary_matrix(S, order, orientations)`,
/// each simplex oriented by its members sorted with `key`.
#[pyfunction]
#[allow(non_snake_case)]
fn _boundary_matrix<'py>(
    py: Python<'py>,
    H: PyRef<'py, PyHypergraph>,
    order: i64,
    orientations: Option<Bound<'py, PyDict>>,
    key: Bound<'py, PyAny>,
) -> PyResult<(Bound<'py, PyAny>, Bound<'py, PyList>, Bound<'py, PyList>)> {
    let orient = orientation_map(&H, orientations.as_ref())?;
    let b = hodge::boundary_matrix_with(&H.inner, order, orient.as_ref(), |m| {
        sort_with_key(py, &H, &key, m)
    })
    .map_err(|e| hodge_error(py, &H, e))?;
    let row_map = if order == 1 { &H.node_ids } else { &H.edge_ids };
    let col_map = if order == 0 { &H.node_ids } else { &H.edge_ids };
    Ok((
        csr_to_dense(py, &b.matrix)?,
        ids_list(py, &b.rows, row_map)?,
        ids_list(py, &b.cols, col_map)?,
    ))
}

/// `(L, ids)` of `hodge_laplacian(S, order, orientations)`.
#[pyfunction]
#[allow(non_snake_case)]
fn _hodge_laplacian<'py>(
    py: Python<'py>,
    H: PyRef<'py, PyHypergraph>,
    order: i64,
    orientations: Option<Bound<'py, PyDict>>,
    key: Bound<'py, PyAny>,
) -> PyResult<(Bound<'py, PyAny>, Bound<'py, PyList>)> {
    let orient = orientation_map(&H, orientations.as_ref())?;
    let (l, ids) = hodge::hodge_laplacian_with(&H.inner, order, orient.as_ref(), |m| {
        sort_with_key(py, &H, &key, m)
    })
    .map_err(|e| hodge_error(py, &H, e))?;
    let map = if order == 0 { &H.node_ids } else { &H.edge_ids };
    Ok((csr_to_dense(py, &l)?, ids_list(py, &ids, map)?))
}

/// `(entries, node ids)`: the nonzero positions of the order-`order`
/// adjacency tensor as an `int64` array of shape `(k, order + 1)`.
#[pyfunction]
#[allow(non_snake_case)]
fn _adjacency_tensor_entries<'py>(
    py: Python<'py>,
    H: PyRef<'py, PyHypergraph>,
    order: usize,
) -> PyResult<(Bound<'py, PyAny>, Bound<'py, PyList>)> {
    let (entries, nodes) = hypergraph_rs::linalg::adjacency_tensor_entries(&H.inner, order);
    let k = entries.len();
    let flat: Vec<i64> = entries.into_iter().flatten().map(|i| i as i64).collect();
    let arr = flat.into_pyarray(py).reshape((k, order + 1))?.into_any();
    Ok((arr, ids_list(py, &nodes, &H.node_ids)?))
}

fn tensor_error(e: TensorError) -> PyErr {
    match e {
        TensorError::MaxSizeTooSmall => PyValueError::new_err(e.to_string()),
        TensorError::OutOfBounds { .. } => PyIndexError::new_err(e.to_string()),
    }
}

/// `r` as a `usize`, a negative one being too small.
fn max_size(r: i64) -> PyResult<usize> {
    usize::try_from(r).map_err(|_| tensor_error(TensorError::MaxSizeTooSmall))
}

/// `banerjee_coeff(size, max_size)`.
#[pyfunction]
fn _banerjee_coeff(size: usize, max_size: usize) -> f64 {
    tensor::banerjee_coeff(size, max_size)
}

/// `ttsv1` over positions: `memberships[i]` the edges of node position `i`.
#[pyfunction]
fn _ttsv1(
    memberships: Vec<Vec<usize>>,
    edges: Vec<Vec<usize>>,
    r: i64,
    a: PyReadonlyArray1<'_, f64>,
) -> PyResult<Vec<f64>> {
    let a = a.as_slice()?;
    tensor::ttsv1(&memberships, &edges, max_size(r)?, a).map_err(tensor_error)
}

/// `ttsv2` over positions: one value per pair, the diagonal halved.
#[pyfunction]
fn _ttsv2(
    pairs: Vec<((usize, usize), Vec<usize>)>,
    edges: Vec<Vec<usize>>,
    r: i64,
    a: PyReadonlyArray1<'_, f64>,
) -> PyResult<Vec<f64>> {
    let a = a.as_slice()?;
    tensor::ttsv2(&pairs, &edges, max_size(r)?, a).map_err(tensor_error)
}

fn centrality_error(e: CentralityError) -> PyErr {
    match e {
        CentralityError::StartLength { .. } => PyValueError::new_err(e.to_string()),
        _ => xgi_error(e.to_string()),
    }
}

/// `(scores, converged)` of the H-eigenvector iteration from `start`.
#[pyfunction]
#[allow(non_snake_case)]
fn _h_eigenvector_centrality(
    py: Python<'_>,
    H: PyRef<'_, PyHypergraph>,
    start: Option<PyReadonlyArray1<'_, f64>>,
    max_iter: usize,
    tol: f64,
) -> PyResult<(Py<PyDict>, bool)> {
    let start = start.as_ref().map(|s| s.as_slice()).transpose()?;
    let c =
        core::h_eigenvector_centrality(&H.inner, start, max_iter, tol).map_err(centrality_error)?;
    Ok((node_f64_dict(py, c.scores, &H.node_ids)?, c.converged))
}

/// `(scores, converged)` of the uniform H-eigenvector iteration from `start`.
#[pyfunction]
#[allow(non_snake_case)]
fn _uniform_h_eigenvector_centrality(
    py: Python<'_>,
    H: PyRef<'_, PyHypergraph>,
    start: Option<PyReadonlyArray1<'_, f64>>,
    max_iter: usize,
    tol: f64,
) -> PyResult<(Py<PyDict>, bool)> {
    let start = start.as_ref().map(|s| s.as_slice()).transpose()?;
    let c = core::uniform_h_eigenvector_centrality(&H.inner, start, max_iter, tol)
        .map_err(centrality_error)?;
    Ok((node_f64_dict(py, c.scores, &H.node_ids)?, c.converged))
}

/// `(scores, converged)` of the Z-eigenvector dynamical system.
#[pyfunction]
#[allow(non_snake_case)]
fn _z_eigenvector_centrality(
    py: Python<'_>,
    H: PyRef<'_, PyHypergraph>,
    max_iter: usize,
    tol: f64,
) -> PyResult<(Py<PyDict>, bool)> {
    let c = core::z_eigenvector_centrality(&H.inner, max_iter, tol);
    Ok((node_f64_dict(py, c.scores, &H.node_ids)?, c.converged))
}

/// `(node scores, edge scores, converged)` of the node-edge iteration, with
/// the four Python functions applied to numpy arrays.
#[pyfunction]
#[allow(non_snake_case, clippy::too_many_arguments)]
fn _node_edge_centrality(
    py: Python<'_>,
    H: PyRef<'_, PyHypergraph>,
    f: Bound<'_, PyAny>,
    g: Bound<'_, PyAny>,
    phi: Bound<'_, PyAny>,
    psi: Bound<'_, PyAny>,
    max_iter: usize,
    tol: f64,
) -> PyResult<(Py<PyDict>, Py<PyDict>, bool)> {
    let np = py.import("numpy")?;
    // Call a Python function on a numpy copy of `v` and broadcast what it
    // returns to `v`'s length, as numpy broadcasts it in XGI's arithmetic.
    let call = |func: &Bound<'_, PyAny>, v: &[f64]| -> PyResult<Vec<f64>> {
        let out = func.call1((v.to_vec().into_pyarray(py),))?;
        let kwargs = PyDict::new(py);
        kwargs.set_item("dtype", np.getattr("float64")?)?;
        let arr = np.call_method("asarray", (out,), Some(&kwargs))?;
        let arr = np.call_method1("broadcast_to", (arr, (v.len(),)))?;
        np.call_method1("ascontiguousarray", (arr,))?
            .extract::<Vec<f64>>()
    };
    let c = core::node_edge_centrality_with(
        &H.inner,
        |v| call(&f, v),
        |v| call(&g, v),
        |v| call(&phi, v),
        |v| call(&psi, v),
        max_iter,
        tol,
    )?;
    Ok((
        node_f64_dict(py, c.nodes, &H.node_ids)?,
        node_f64_dict(py, c.edges, &H.edge_ids)?,
        c.converged,
    ))
}

/// `{node: [score for each edge size 2..=D]}` of the vector centrality.
#[pyfunction]
#[allow(non_snake_case)]
fn _line_vector_centrality(py: Python<'_>, H: PyRef<'_, PyHypergraph>) -> PyResult<Py<PyDict>> {
    let c = core::line_vector_centrality(&H.inner).map_err(centrality_error)?;
    let d = PyDict::new(py);
    for (id, v) in c {
        if let Some(o) = H.node_ids.get_obj(py, &id) {
            d.set_item(o, v)?;
        }
    }
    Ok(d.unbind())
}

pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_function(pyo3::wrap_pyfunction!(_boundary_matrix, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(_hodge_laplacian, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(_adjacency_tensor_entries, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(_banerjee_coeff, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(_ttsv1, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(_ttsv2, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(_h_eigenvector_centrality, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(
        _uniform_h_eigenvector_centrality,
        m
    )?)?;
    m.add_function(pyo3::wrap_pyfunction!(_z_eigenvector_centrality, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(_node_edge_centrality, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(_line_vector_centrality, m)?)?;
    Ok(())
}
