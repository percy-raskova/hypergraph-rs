//! `utils` bindings (plan Task 12c) — over Phase 6's `utils/` core module: `dual_dict`,
//! `powerset`, `subfaces`, `get_network_type`, `convert_labels_to_integers`. `IDDict` lives in
//! pure Python (`python/hypergraph_rs/utils/__init__.py`, Task 1). Deferred: the ~10
//! numeric/network utils + `crest_r` + `Trie` (Python-side stubs, unchanged by this task).
//!
//! `dual_dict`/`powerset`/`subfaces` operate on arbitrary hashables that are NOT necessarily
//! tied to any `PyHypergraph` (e.g. `xgi.powerset([1, 2, 3])`), so each call builds a
//! throwaway `PyIdMap` purely to bridge Python ids through the core's `String`-keyed
//! implementation for the duration of the call.
//!
//! **Signature note (Task 6 finding, still true):** XGI's positional order is
//! `powerset(iterable, include_empty, include_full, include_singletons, max_size)`; the core
//! Rust signature is `(items, include_empty, include_singletons, include_full, max_size)` —
//! `include_full`/`include_singletons` swapped. This binding accepts XGI's order and remaps.

use pyo3::prelude::*;
use pyo3::types::{PyDict, PyList, PySet, PyTuple};
use pyo3::{PyRefMut, Python};

use serde_json::Value;

use hypergraph_rs::utils as core_utils;

use crate::errors::xgi_error;
use crate::hypergraph::PyHypergraph;
use crate::pyid::PyIdMap;

/// `xgi.dual_dict(edge_dict)` — XGI parity: values are Python `set`s, not lists
/// (`xgi/utils/utilities.py:65-94`: `node_dict = defaultdict(set)`).
#[pyfunction]
fn dual_dict(py: Python<'_>, edge_dict: Bound<'_, PyDict>) -> PyResult<Py<PyDict>> {
    let mut ids = PyIdMap::new();
    let mut core_dict: indexmap::IndexMap<String, Vec<String>> = indexmap::IndexMap::new();
    for (k, v) in edge_dict.iter() {
        let ek = ids.intern(&k)?;
        let mut members = Vec::new();
        for m in v.try_iter()? {
            members.push(ids.intern(&m?)?);
        }
        core_dict.insert(ek, members);
    }
    let node_dict = core_utils::dual_dict(&core_dict);
    let out = PyDict::new(py);
    for (node_key, edge_keys) in node_dict {
        let Some(node_obj) = ids.get_obj(py, &node_key) else {
            continue;
        };
        let set = PySet::empty(py)?;
        for ek in edge_keys {
            if let Some(obj) = ids.get_obj(py, &ek) {
                set.add(obj)?;
            }
        }
        out.set_item(node_obj, set)?;
    }
    Ok(out.unbind())
}

/// `xgi.powerset(iterable, include_empty=False, include_full=False, include_singletons=True,
/// max_size=None)` — returns a `list` of `tuple`s (core `chain.from_iterable(combinations(...))`
/// is XGI's lazy equivalent; a materialized `list` is an accepted, documented deviation).
#[pyfunction]
#[pyo3(signature = (iterable, include_empty=false, include_full=false, include_singletons=true, max_size=None))]
fn powerset(
    py: Python<'_>,
    iterable: Bound<'_, PyAny>,
    include_empty: bool,
    include_full: bool,
    include_singletons: bool,
    max_size: Option<usize>,
) -> PyResult<Py<PyList>> {
    let mut ids = PyIdMap::new();
    let mut items = Vec::new();
    for it in iterable.try_iter()? {
        items.push(ids.intern(&it?)?);
    }
    // Core signature order is (items, include_empty, include_singletons, include_full, max_size)
    // — swapped from XGI's positional order (see module doc).
    let subsets = core_utils::powerset(
        &items,
        include_empty,
        include_singletons,
        include_full,
        max_size,
    );
    let out = PyList::empty(py);
    for subset in subsets {
        let mut items_py = Vec::with_capacity(subset.len());
        for k in &subset {
            if let Some(obj) = ids.get_obj(py, k) {
                items_py.push(obj);
            }
        }
        out.append(PyTuple::new(py, items_py)?)?;
    }
    Ok(out.unbind())
}

/// `xgi.subfaces(edges, order=None)`.
#[pyfunction]
#[pyo3(signature = (edges, order=None))]
fn subfaces(py: Python<'_>, edges: Bound<'_, PyAny>, order: Option<i64>) -> PyResult<Py<PyList>> {
    let mut ids = PyIdMap::new();
    let mut core_edges: Vec<Vec<String>> = Vec::new();
    for edge in edges.try_iter()? {
        let edge = edge?;
        let mut members = Vec::new();
        for m in edge.try_iter()? {
            members.push(ids.intern(&m?)?);
        }
        core_edges.push(members);
    }
    let faces = core_utils::subfaces(&core_edges, order).map_err(|e| xgi_error(e.to_string()))?;
    let out = PyList::empty(py);
    for face in faces {
        let mut items_py = Vec::with_capacity(face.len());
        for k in &face {
            if let Some(obj) = ids.get_obj(py, k) {
                items_py.push(obj);
            }
        }
        out.append(PyTuple::new(py, items_py)?)?;
    }
    Ok(out.unbind())
}

/// `xgi.get_network_type(H)`. Implemented via Python type-name reflection (`type(H).__name__
/// .lower()`), matching `xgi/utils/utilities.py:560-561`'s `str(type(H))...lower()` exactly —
/// strictly more general than the core `get_network_type` stub (which hardcodes
/// `"hypergraph"` regardless of input; see `utils/mod.rs` doc), so this also gets
/// `DiHypergraph`/`SimplicialComplex` right without needing per-type dispatch here.
#[pyfunction]
#[allow(non_snake_case)]
fn get_network_type(H: Bound<'_, PyAny>) -> PyResult<String> {
    Ok(H.get_type().name()?.to_string().to_lowercase())
}

/// `xgi.convert_labels_to_integers(net, label_attribute="label", in_place=False)`.
#[pyfunction]
#[pyo3(signature = (net, label_attribute="label", in_place=false))]
fn convert_labels_to_integers(
    py: Python<'_>,
    net: Bound<'_, PyAny>,
    label_attribute: &str,
    in_place: bool,
) -> PyResult<Py<PyAny>> {
    let net = net.cast::<PyHypergraph>()?;
    let mut h: PyRefMut<'_, PyHypergraph> = net.borrow_mut();
    // Old-id enumeration order matches `core_utils::convert_labels_to_integers`'s own
    // `h.node_ids()`/`h.edge_ids()` enumeration exactly (new int id `i` <-> old id at index `i`).
    let old_node_ids = h.inner.node_ids();
    let old_edge_ids = h.inner.edge_ids();
    let new_core = core_utils::convert_labels_to_integers(&h.inner, label_attribute);
    let mut new_hg = PyHypergraph::from_core_with_int_ids(py, new_core)?;
    // XGI parity: the `label_attribute` value is the ORIGINAL Python id (its native type — e.g.
    // `int` `0`, not the core's `String` "0"), not a stringified core id.
    for (i, old_id) in old_node_ids.iter().enumerate() {
        if let Some(obj) = h.node_ids.get_obj(py, old_id) {
            let label = crate::pyid::py_any_to_json(&obj)?;
            if let Some(Value::Object(attrs)) = new_hg.inner.node_attrs_mut(&i.to_string()) {
                attrs.insert(label_attribute.to_string(), label);
            }
        }
    }
    for (i, old_id) in old_edge_ids.iter().enumerate() {
        if let Some(obj) = h.edge_ids.get_obj(py, old_id) {
            let label = crate::pyid::py_any_to_json(&obj)?;
            if let Some(Value::Object(attrs)) = new_hg.inner.edge_attrs_mut(&i.to_string()) {
                attrs.insert(label_attribute.to_string(), label);
            }
        }
    }
    if in_place {
        h.inner = new_hg.inner;
        h.node_ids = new_hg.node_ids;
        h.edge_ids = new_hg.edge_ids;
        Ok(py.None())
    } else {
        // XGI relabels `net.copy()`: the result has the network's class.
        new_hg.net_attr = h.net_attr.clone();
        drop(h);
        Ok(crate::hypergraph::new_of_class(net, new_hg)?.unbind())
    }
}

/// `xgi.update_uid_counter(H, idx)`: when `idx` is an integral number (neither a `str` nor a
/// `tuple`, and `float(idx).is_integer()`) and `H._edge_uid <= idx`, the next id an edge added
/// without one gets becomes `int(idx) + 1`. The counter only rises, so no automatic id can
/// collide with an existing one. XGI parity: `utilities.py:162-187`, whose checks run in this
/// order and raise what they raise there (`float(idx)` on a non-number is a `TypeError`).
#[pyfunction]
#[allow(non_snake_case)]
fn update_uid_counter(H: &Bound<'_, PyAny>, idx: &Bound<'_, PyAny>) -> PyResult<()> {
    if idx.is_instance_of::<pyo3::types::PyString>() || idx.is_instance_of::<PyTuple>() {
        return Ok(());
    }
    let py = H.py();
    let as_float = py.get_type::<pyo3::types::PyFloat>().call1((idx,))?;
    if !as_float.call_method0("is_integer")?.is_truthy()? {
        return Ok(());
    }
    if !H.getattr("_edge_uid")?.le(idx)? {
        return Ok(());
    }
    let int_idx = py.get_type::<pyo3::types::PyInt>().call1((idx,))?;
    if let Ok(h) = H.cast::<PyHypergraph>() {
        h.borrow_mut().inner.update_uid_counter(int_idx.extract()?);
    } else if let Ok(d) = H.cast::<crate::dihypergraph::PyDiHypergraph>() {
        d.borrow_mut().inner.update_uid_counter(int_idx.extract()?);
    } else {
        // Any other object with an `_edge_uid`, as XGI's assignment allows.
        H.setattr("_edge_uid", int_idx.add(1)?)?;
    }
    Ok(())
}

pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_function(pyo3::wrap_pyfunction!(update_uid_counter, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(dual_dict, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(powerset, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(subfaces, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(get_network_type, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(convert_labels_to_integers, m)?)?;
    Ok(())
}
