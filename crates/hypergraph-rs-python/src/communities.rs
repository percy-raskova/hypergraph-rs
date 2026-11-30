//! `communities` bindings (plan Task 12e) — `spectral_clustering` over Phase 6's
//! `communities/` core module.

use pyo3::prelude::*;
use pyo3::types::PyDict;

use hypergraph_rs::communities as core_comm;

use crate::errors::xgi_error;
use crate::hypergraph::PyHypergraph;

/// `xgi.spectral_clustering(H, k=2, max_iter=1_000, seed=None)`. Returns a `dict` mapping
/// node ids to their cluster (clusters begin at 0). Deterministic under `seed`; structural
/// (not exact-XGI) parity per §9.4 (eigendecomposition/k-means, not a bit-for-bit contract).
#[pyfunction]
#[allow(non_snake_case)]
#[pyo3(signature = (H, k=2, max_iter=1_000, seed=None))]
fn spectral_clustering(
    py: Python<'_>,
    H: PyRef<'_, PyHypergraph>,
    k: usize,
    max_iter: usize,
    seed: Option<&Bound<'_, PyAny>>,
) -> PyResult<Py<PyDict>> {
    let seed = crate::seed::extract_seed(seed)?;
    let labels = core_comm::spectral_clustering(&H.inner, k, max_iter, seed)
        .map_err(|e| xgi_error(e.to_string()))?;
    let out = PyDict::new(py);
    for (nid, cluster) in labels {
        if let Some(obj) = H.node_ids.get_obj(py, &nid) {
            out.set_item(obj, cluster)?;
        }
    }
    Ok(out.unbind())
}

pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_function(pyo3::wrap_pyfunction!(spectral_clustering, m)?)?;
    Ok(())
}
