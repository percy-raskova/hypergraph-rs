//! `linalg` bindings: the CSR structure of the incidence matrix, for the Python matrices.
//!
//! The matrices and Laplacians of `xgi.linalg` are XGI's own code in Python
//! (`python/hypergraph_rs/linalg/hypergraph_matrix.py` and `laplacian_matrix.py`), so their formats,
//! dtypes, structures and values are XGI's. With XGI's default weight, `incidence_matrix` takes its
//! structure from here instead of looping over the members in Python. The core's own matrix
//! operators (`hypergraph_rs::linalg`) are unchanged for Rust callers.

use numpy::IntoPyArray;
use pyo3::prelude::*;

use crate::hypergraph::PyHypergraph;

/// `indptr`, `indices` (numpy `int64` arrays) and the shape of a CSR matrix.
type CsrStructure<'py> = (Bound<'py, PyAny>, Bound<'py, PyAny>, (usize, usize));

/// `(indptr, indices, (rows, cols))` of the unweighted incidence matrix of `H`: a row per node and a
/// column per edge of `order` (all edges when `None`), both in the network's order, with each row's
/// column indices sorted (canonical CSR, as scipy builds it from XGI's coordinate lists). The index
/// arrays are `int64`; scipy narrows them to `int32` where the shape allows, as it does for XGI.
#[pyfunction]
#[allow(non_snake_case)]
#[pyo3(signature = (H, order=None))]
fn _incidence_structure<'py>(
    py: Python<'py>,
    H: PyRef<'py, PyHypergraph>,
    order: Option<usize>,
) -> PyResult<CsrStructure<'py>> {
    let (m, _, _) = hypergraph_rs::linalg::incidence_matrix_sparse(&H.inner, order);
    let to_i64 = |v: &[usize]| -> PyResult<Vec<i64>> {
        v.iter()
            .map(|&i| {
                i64::try_from(i).map_err(|_| {
                    pyo3::exceptions::PyOverflowError::new_err("incidence index past int64")
                })
            })
            .collect()
    };
    let indptr_owned = m.indptr();
    let indptr = to_i64(indptr_owned.raw_storage())?;
    let indices = to_i64(m.indices())?;
    Ok((
        indptr.into_pyarray(py).into_any(),
        indices.into_pyarray(py).into_any(),
        (m.rows(), m.cols()),
    ))
}

pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_function(pyo3::wrap_pyfunction!(_incidence_structure, m)?)?;
    Ok(())
}
