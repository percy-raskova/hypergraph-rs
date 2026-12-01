//! Bridge core `EdgeError`/`NodeError`/`SwapError` → XGI-compatible Python exceptions.
//!
//! Tests catch `xgi.exception.XGIError` and `xgi.exception.IDNotFound`
//! (`tests/core/test_hypergraph.py:7`). `IDNotFound` subclasses KeyError (`xgi/exception.py:31`),
//! so it also satisfies `pytest.raises(KeyError)`.

use pyo3::prelude::*;

// pyo3 0.29 has NO `import_exception_bound!` (verified in the cached crate source — only
// `import_exception!` exists, and it already yields Bound-compatible types with `::new_err(...)`).
pyo3::import_exception!(hypergraph_rs.exception, XGIError);
pyo3::import_exception!(hypergraph_rs.exception, IDNotFound);
pyo3::import_exception!(hypergraph_rs.exception, XGIException);

// A missing id is worded as the XGI code path that meets it words it, with the id as `str()`
// prints it (XGI's f-strings): `id_not_found` for a lookup in a network's own dicts, which is what
// `remove_node`, `remove_edge`, `memberships` and `neighbors` do; `not_in_view` for `H.nodes[n]`
// and `H.edges[e]`; `not_in_this_view` for `members`, `dimembers`, `head`, `tail` and the stats;
// `ids_not_in_hypergraph` for `H.nodes(bunch)`.

/// `IDNotFound("ID {id} not found")`: XGI's `IDDict` lookups (`utilities.py:47-65`).
pub fn id_not_found(id: &str) -> PyErr {
    IDNotFound::new_err(format!("ID {id} not found"))
}

/// `IDNotFound("The ID {id} is not in this view")`: XGI's `IDView.__getitem__` (`views.py:187`).
pub fn not_in_view(id: &str) -> PyErr {
    IDNotFound::new_err(format!("The ID {id} is not in this view"))
}

/// `IDNotFound('ID "{id}" not in this view')`: XGI's `members`, `dimembers`, `head` and `tail`
/// (`views.py:839-1338`).
pub fn not_in_this_view(id: &str) -> PyErr {
    IDNotFound::new_err(format!("ID \"{id}\" not in this view"))
}

/// `IDNotFound(f"IDs {wrong} not in the hypergraph")`, `wrong = set(bunch) - set(all_ids)`, both
/// Python sets: XGI's `IDView.from_view` (`views.py:611-618`), behind `H.nodes(bunch)`.
pub fn ids_not_in_hypergraph<'py>(
    py: Python<'py>,
    bunch: &[Bound<'py, PyAny>],
    all_ids: Vec<Bound<'py, PyAny>>,
) -> PyErr {
    let build = || -> PyResult<PyErr> {
        let wrong = pyo3::types::PySet::new(py, bunch)?
            .call_method1("difference", (pyo3::types::PySet::new(py, &all_ids)?,))?;
        Ok(IDNotFound::new_err(format!(
            "IDs {} not in the hypergraph",
            wrong.repr()?
        )))
    };
    build().unwrap_or_else(|e| e)
}

/// An id as XGI's f-strings print it: `str(id)`.
pub fn id_str(id: &Bound<'_, PyAny>) -> String {
    id.str().map(|s| s.to_string()).unwrap_or_default()
}
pub fn xgi_error(msg: impl Into<String>) -> PyErr {
    XGIError::new_err(msg.into())
}

/// Registrar (nothing to add to `_core`; the classes live in pure Python). Kept for uniformity.
pub fn register(_m: &Bound<'_, PyModule>) -> PyResult<()> {
    Ok(())
}
