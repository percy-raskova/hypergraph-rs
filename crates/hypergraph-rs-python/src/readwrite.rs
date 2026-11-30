//! `readwrite` bindings (plan Task 12a) — file I/O over Phase 4's `readwrite/` core module.
//!
//! XGI parity note (verified against the installed package): `xgi.readwrite.hif.read_hif`/
//! `write_hif` default `nodetype`/`edgetype` to `None`, which means node/edge ids round-trip as
//! **plain strings**, NOT the `int`-if-numeric heuristic `PyHypergraph::from_core_with_int_ids`
//! uses for generator output. This module therefore builds its own id maps (plain `str`) rather
//! than reusing `from_core_with_int_ids`, and supports `nodetype`/`edgetype` callables where XGI
//! does. XGI 1.1 dropped its own JSON format (`read_json`, `write_json`, `to_hypergraph_dict`);
//! so did this library.
//!
//! `load_bigg_data` is gated behind the core's `network` feature (OFF in this workspace — spec
//! `#C`, no network reads in the gate); it is intentionally left unbound here. The Python skeleton
//! (`python/hypergraph_rs/readwrite/__init__.py`) already falls back to `make_deferred` for any
//! `_BOUND` name this module does not register, so `load_bigg_data` degrades gracefully and
//! `test_bigg_data.py` stays a documented D7 exclusion.

use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;
use pyo3::types::{PyDict, PyString};
use serde_json::Value;

use hypergraph_rs::readwrite as rw;

use crate::errors::xgi_error;
use crate::fileio::{read_text, write_text, WriteOptions};
use crate::hypergraph::PyHypergraph;
use crate::network::{copy_into, empty_network, Network};
use crate::pyid::PyIdMap;

/// What a core id becomes when no cast callable is given.
#[derive(Clone, Copy)]
enum IdDefault {
    /// The id as a `str`: the entries of an edgelist or bipartite edgelist (XGI parses them with
    /// `str.split` and converts only through `nodetype` / `edgetype`).
    Str,
    /// An `int` when the id parses as one, else a `str`: edgelist edge ids (XGI's auto ids) and
    /// HIF's JSON-native ids (numbers stay numbers).
    Int,
}

/// Cast a core string id to a Python object: `cast(idx)` if a cast callable is given, else by
/// `default`.
fn cast_id<'py>(
    py: Python<'py>,
    core_id: &str,
    cast: Option<&Bound<'py, PyAny>>,
    default: IdDefault,
) -> PyResult<Bound<'py, PyAny>> {
    match (cast, default) {
        // XGI parity: a `ValueError` from the cast callable (e.g. `int("test")`) is converted
        // to `TypeError` (`edgelist.py`, `bipartite.py` and `hif_dict.py` all catch `ValueError`
        // and re-raise `TypeError`).
        (Some(f), _) => f.call1((core_id,)).map_err(|e| {
            if e.is_instance_of::<pyo3::exceptions::PyValueError>(py) {
                pyo3::exceptions::PyTypeError::new_err("Failed to convert id to the given type.")
            } else {
                e
            }
        }),
        (None, IdDefault::Int) => match core_id.parse::<i64>() {
            Ok(n) => Ok(n.into_pyobject(py)?.into_any()),
            Err(_) => Ok(PyString::new(py, core_id).into_any()),
        },
        (None, IdDefault::Str) => Ok(PyString::new(py, core_id).into_any()),
    }
}

/// Build a `PyHypergraph` from a freshly-parsed core `Hypergraph`, casting every node id through
/// `nodetype` (else `node_default`) and every edge id through `edgetype` (else `edge_default`),
/// and seeding `net_attr` from `hypergraph_data`.
fn wrap_core_typed(
    py: Python<'_>,
    core: hypergraph_rs::Hypergraph,
    nodetype: Option<&Bound<'_, PyAny>>,
    node_default: IdDefault,
    edgetype: Option<&Bound<'_, PyAny>>,
    edge_default: IdDefault,
    hypergraph_data: Option<&serde_json::Map<String, Value>>,
) -> PyResult<PyHypergraph> {
    // `bind`, not `intern`: the cast object must map onto THIS exact core id (the one the
    // freshly-parsed `core::Hypergraph` actually uses internally) — `intern` would instead
    // compute its own `canonical()` key for the object, which only matches by coincidence for
    // int/str casts of numeric strings (see `PyIdMap::bind`'s doc).
    let mut node_ids = PyIdMap::new();
    for nid in core.node_ids() {
        let obj = cast_id(py, &nid, nodetype, node_default)?;
        node_ids.bind(&obj, nid)?;
    }
    let mut edge_ids = PyIdMap::new();
    for eid in core.edge_ids() {
        let obj = cast_id(py, &eid, edgetype, edge_default)?;
        edge_ids.bind(&obj, eid)?;
    }
    Ok(PyHypergraph {
        inner: core,
        node_ids,
        edge_ids,
        net_attr: hypergraph_data.cloned().unwrap_or_default(),
    })
}

// ---------------------------------------------------------------------------------------------
// HIF (`xgi.readwrite.hif`; `write_hif`/`read_hif` ARE part of `xgi.readwrite.__all__`).
// ---------------------------------------------------------------------------------------------

/// Recursively substitute the core `String` id at every HIF `"node"`/`"edge"` field with the
/// original Python id's native JSON representation (int stays int, str stays str) — XGI parity:
/// `to_hif_dict` writes the network's actual node/edge ids verbatim, never `str()`-cast
/// (`convert/hif_dict.py`, contrast with the always-`str` keys of XGI's removed JSON format).
fn nativize_hif_ids(data: &mut Value, node_ids: &PyIdMap, edge_ids: &PyIdMap, py: Python<'_>) {
    let native = |map: &PyIdMap, core: &str| -> Value {
        map.get_obj(py, core)
            .and_then(|o| crate::pyid::py_any_to_json(&o).ok())
            .unwrap_or_else(|| Value::String(core.to_string()))
    };
    for key in ["nodes", "edges", "incidences"] {
        if let Some(arr) = data.get_mut(key).and_then(|v| v.as_array_mut()) {
            for rec in arr {
                if let Some(Value::String(s)) = rec.get("node").cloned() {
                    rec["node"] = native(node_ids, &s);
                }
                if let Some(Value::String(s)) = rec.get("edge").cloned() {
                    rec["edge"] = native(edge_ids, &s);
                }
            }
        }
    }
}

/// `xgi.write_hif(H, path, **kwargs)`. XGI parity: `json.dumps(to_hif_dict(H), indent=2)` written
/// through `xopen(path, "w", **kwargs)`, so `compresslevel`, `format` and `encoding` apply.
#[pyfunction]
#[allow(non_snake_case)]
#[pyo3(signature = (H, path, **kwargs))]
fn write_hif(
    py: Python<'_>,
    H: PyRef<'_, PyHypergraph>,
    path: &Bound<'_, PyAny>,
    kwargs: Option<&Bound<'_, PyDict>>,
) -> PyResult<()> {
    let options = WriteOptions::from_kwargs(kwargs, true)?;
    let mut data = rw::to_hif_dict(&H.inner);
    data["metadata"] = Value::Object(H.net_attr.clone());
    nativize_hif_ids(&mut data, &H.node_ids, &H.edge_ids, py);
    let s = serde_json::to_string_pretty(&data).map_err(|e| xgi_error(e.to_string()))?;
    let encoding = options.encoding.as_deref().unwrap_or("utf-8");
    write_text(path, &s, encoding, &options)
}

/// `xgi.read_hif(path, nodetype=None, edgetype=None)`, read through xopen's text mode (UTF-8).
#[pyfunction]
#[pyo3(signature = (path, nodetype=None, edgetype=None))]
fn read_hif(
    py: Python<'_>,
    path: &Bound<'_, PyAny>,
    nodetype: Option<Bound<'_, PyAny>>,
    edgetype: Option<Bound<'_, PyAny>>,
) -> PyResult<PyHypergraph> {
    let s = read_text(path, "utf-8")?;
    let data: Value = serde_json::from_str(&s).map_err(|e| xgi_error(e.to_string()))?;
    let core = rw::from_hif_dict(&data).map_err(|e| xgi_error(e.to_string()))?;
    let metadata = data.get("metadata").and_then(|v| v.as_object());
    wrap_core_typed(
        py,
        core,
        nodetype.as_ref(),
        IdDefault::Int,
        edgetype.as_ref(),
        IdDefault::Int,
        metadata,
    )
}

// ---------------------------------------------------------------------------------------------
// Edgelist.
// ---------------------------------------------------------------------------------------------

/// Python's `str.split` raises for an empty separator; the core parsers return a format error.
fn check_delimiter(delimiter: Option<&str>) -> PyResult<()> {
    if delimiter == Some("") {
        return Err(PyValueError::new_err("empty separator"));
    }
    Ok(())
}

/// A core parse error: XGI's own `XGIError` text for a short bipartite line, else as it is.
fn parse_error(e: rw::ReadWriteError) -> PyErr {
    match e {
        rw::ReadWriteError::Format(msg) => xgi_error(msg),
        other => xgi_error(other.to_string()),
    }
}

/// The lines of a Python iterable of `str`.
fn py_lines(lines: &Bound<'_, PyAny>) -> PyResult<Vec<String>> {
    lines
        .try_iter()?
        .map(|line| line?.extract::<String>())
        .collect()
}

/// An edgelist hypergraph: nodes are the `str` entries (or `nodetype(entry)`), edges get `int`
/// ids `0..m`. XGI parity (`edgelist.py`): only `nodetype` converts, there is no `edgetype`.
fn edgelist_network(
    py: Python<'_>,
    core: hypergraph_rs::Hypergraph,
    create_using: Option<&Bound<'_, PyAny>>,
    nodetype: Option<&Bound<'_, PyAny>>,
) -> PyResult<Py<PyAny>> {
    let network = empty_network(py, create_using, None)?;
    let r = wrap_core_typed(
        py,
        core,
        nodetype,
        IdDefault::Str,
        None,
        IdDefault::Int,
        None,
    )?;
    match network {
        Network::Native => Ok(Py::new(py, r)?.into_any()),
        Network::Object(h) => {
            copy_into(&h, &r, false)?;
            Ok(h.unbind())
        }
    }
}

/// `xgi.parse_edgelist(lines, comments="#", delimiter=None, create_using=None, nodetype=None)`.
#[pyfunction]
#[pyo3(signature = (lines, comments=Some("#"), delimiter=None, create_using=None, nodetype=None))]
fn parse_edgelist(
    py: Python<'_>,
    lines: &Bound<'_, PyAny>,
    comments: Option<&str>,
    delimiter: Option<&str>,
    create_using: Option<&Bound<'_, PyAny>>,
    nodetype: Option<&Bound<'_, PyAny>>,
) -> PyResult<Py<PyAny>> {
    check_delimiter(delimiter)?;
    let core = rw::parse_edgelist(py_lines(lines)?, delimiter, comments).map_err(parse_error)?;
    edgelist_network(py, core, create_using, nodetype)
}

/// `xgi.read_edgelist(path, comments="#", delimiter=None, create_using=None, nodetype=None,
/// encoding="utf-8")`. The file may be compressed (see [`read_text`]).
#[pyfunction]
#[pyo3(signature = (path, comments=Some("#"), delimiter=None, create_using=None, nodetype=None, encoding="utf-8"))]
fn read_edgelist(
    py: Python<'_>,
    path: &Bound<'_, PyAny>,
    comments: Option<&str>,
    delimiter: Option<&str>,
    create_using: Option<&Bound<'_, PyAny>>,
    nodetype: Option<&Bound<'_, PyAny>>,
    encoding: &str,
) -> PyResult<Py<PyAny>> {
    check_delimiter(delimiter)?;
    let text = read_text(path, encoding)?;
    let core = rw::parse_edgelist(rw::lines_of(&text), delimiter, comments).map_err(parse_error)?;
    edgelist_network(py, core, create_using, nodetype)
}

/// `str(obj)` for each id in `ids`, joined by `delimiter`.
fn joined_str(py: Python<'_>, map: &PyIdMap, ids: &[String], delimiter: &str) -> PyResult<String> {
    let mut parts = Vec::with_capacity(ids.len());
    for id in ids {
        match map.get_obj(py, id) {
            Some(obj) => parts.push(obj.str()?.to_str()?.to_owned()),
            None => parts.push(id.clone()),
        }
    }
    Ok(parts.join(delimiter))
}

/// `xgi.write_edgelist(H, path, delimiter=" ", encoding="utf-8", **kwargs)`: one line per edge,
/// `str()` of each member, members in insertion order. `**kwargs` go to xopen (`compresslevel`,
/// `format`, `threads`).
#[pyfunction]
#[allow(non_snake_case)]
#[pyo3(signature = (H, path, delimiter=" ", encoding="utf-8", **kwargs))]
fn write_edgelist(
    py: Python<'_>,
    H: PyRef<'_, PyHypergraph>,
    path: &Bound<'_, PyAny>,
    delimiter: &str,
    encoding: &str,
    kwargs: Option<&Bound<'_, PyDict>>,
) -> PyResult<()> {
    let options = WriteOptions::from_kwargs(kwargs, false)?;
    let mut text = String::new();
    for e in H.inner.edge_ids() {
        let members = H.inner.members(&e).unwrap_or_default();
        text.push_str(&joined_str(py, &H.node_ids, &members, delimiter)?);
        text.push('\n');
    }
    write_text(path, &text, encoding, &options)
}

// ---------------------------------------------------------------------------------------------
// Bipartite edgelist.
// ---------------------------------------------------------------------------------------------

/// A bipartite-edgelist hypergraph: node and edge ids are the `str` entries, or
/// `nodetype(entry)` / `edgetype(entry)`. With `create_using`, edges keep these ids.
fn bipartite_network(
    py: Python<'_>,
    core: hypergraph_rs::Hypergraph,
    create_using: Option<&Bound<'_, PyAny>>,
    nodetype: Option<&Bound<'_, PyAny>>,
    edgetype: Option<&Bound<'_, PyAny>>,
) -> PyResult<Py<PyAny>> {
    let network = empty_network(py, create_using, None)?;
    let r = wrap_core_typed(
        py,
        core,
        nodetype,
        IdDefault::Str,
        edgetype,
        IdDefault::Str,
        None,
    )?;
    match network {
        Network::Native => Ok(Py::new(py, r)?.into_any()),
        Network::Object(h) => {
            copy_into(&h, &r, true)?;
            Ok(h.unbind())
        }
    }
}

/// `xgi.parse_bipartite_edgelist(lines, comments="#", delimiter=None, create_using=None,
/// nodetype=None, edgetype=None, dual=False)`.
#[pyfunction]
#[pyo3(signature = (lines, comments=Some("#"), delimiter=None, create_using=None, nodetype=None, edgetype=None, dual=false))]
#[allow(clippy::too_many_arguments)]
fn parse_bipartite_edgelist(
    py: Python<'_>,
    lines: &Bound<'_, PyAny>,
    comments: Option<&str>,
    delimiter: Option<&str>,
    create_using: Option<&Bound<'_, PyAny>>,
    nodetype: Option<&Bound<'_, PyAny>>,
    edgetype: Option<&Bound<'_, PyAny>>,
    dual: bool,
) -> PyResult<Py<PyAny>> {
    check_delimiter(delimiter)?;
    let core = rw::parse_bipartite_edgelist(py_lines(lines)?, delimiter, comments, dual)
        .map_err(parse_error)?;
    bipartite_network(py, core, create_using, nodetype, edgetype)
}

/// `xgi.read_bipartite_edgelist(path, comments="#", delimiter=None, create_using=None,
/// nodetype=None, edgetype=None, dual=False, encoding="utf-8")`.
#[pyfunction]
#[pyo3(signature = (path, comments=Some("#"), delimiter=None, create_using=None, nodetype=None, edgetype=None, dual=false, encoding="utf-8"))]
#[allow(clippy::too_many_arguments)]
fn read_bipartite_edgelist(
    py: Python<'_>,
    path: &Bound<'_, PyAny>,
    comments: Option<&str>,
    delimiter: Option<&str>,
    create_using: Option<&Bound<'_, PyAny>>,
    nodetype: Option<&Bound<'_, PyAny>>,
    edgetype: Option<&Bound<'_, PyAny>>,
    dual: bool,
    encoding: &str,
) -> PyResult<Py<PyAny>> {
    check_delimiter(delimiter)?;
    let text = read_text(path, encoding)?;
    let core = rw::parse_bipartite_edgelist(rw::lines_of(&text), delimiter, comments, dual)
        .map_err(parse_error)?;
    bipartite_network(py, core, create_using, nodetype, edgetype)
}

/// `xgi.write_bipartite_edgelist(H, path, delimiter=" ", encoding="utf-8", **kwargs)`: one
/// `str(node)<delimiter>str(edge)` line per membership.
#[pyfunction]
#[allow(non_snake_case)]
#[pyo3(signature = (H, path, delimiter=" ", encoding="utf-8", **kwargs))]
fn write_bipartite_edgelist(
    py: Python<'_>,
    H: PyRef<'_, PyHypergraph>,
    path: &Bound<'_, PyAny>,
    delimiter: &str,
    encoding: &str,
    kwargs: Option<&Bound<'_, PyDict>>,
) -> PyResult<()> {
    let options = WriteOptions::from_kwargs(kwargs, false)?;
    let mut text = String::new();
    for e in H.inner.edge_ids() {
        let edge = joined_str(py, &H.edge_ids, std::slice::from_ref(&e), "")?;
        for m in H.inner.members(&e).unwrap_or_default() {
            text.push_str(&joined_str(py, &H.node_ids, std::slice::from_ref(&m), "")?);
            text.push_str(delimiter);
            text.push_str(&edge);
            text.push('\n');
        }
    }
    write_text(path, &text, encoding, &options)
}

// ---------------------------------------------------------------------------------------------
// Incidence matrix.
// ---------------------------------------------------------------------------------------------

/// `xgi.read_incidence_matrix(path, comments="#", delimiter=None, create_using=None,
/// encoding="utf-8")`. Rows are nodes and columns edges, ids the `int` positions; read as
/// `numpy.loadtxt` reads (a cell that is not a number, or a ragged row, is a `ValueError`). Every
/// row is a node, an all-zero one an isolated node (registered: XGI drops it).
#[pyfunction]
#[pyo3(signature = (path, comments=Some("#"), delimiter=None, create_using=None, encoding="utf-8"))]
fn read_incidence_matrix(
    py: Python<'_>,
    path: &Bound<'_, PyAny>,
    comments: Option<&str>,
    delimiter: Option<&str>,
    create_using: Option<&Bound<'_, PyAny>>,
    encoding: &str,
) -> PyResult<Py<PyAny>> {
    check_delimiter(delimiter)?;
    let text = read_text(path, encoding)?;
    let core = rw::parse_incidence_matrix(rw::lines_of(&text), delimiter, comments).map_err(
        |e| match e {
            rw::ReadWriteError::Format(msg) => PyValueError::new_err(msg),
            other => xgi_error(other.to_string()),
        },
    )?;
    let network = empty_network(py, create_using, None)?;
    let r = PyHypergraph::from_core_with_int_ids(py, core)?;
    match network {
        Network::Native => Ok(Py::new(py, r)?.into_any()),
        Network::Object(h) => {
            copy_into(&h, &r, true)?;
            Ok(h.unbind())
        }
    }
}

/// `xgi.write_incidence_matrix(H, path, delimiter=" ", encoding="utf-8")`. Cells are `0`/`1`
/// (registered: numpy's `savetxt` writes `%.18e` floats). The file is compressed by its extension,
/// as `numpy.savetxt` does for `.gz`.
#[pyfunction]
#[allow(non_snake_case)]
#[pyo3(signature = (H, path, delimiter=" ", encoding="utf-8"))]
fn write_incidence_matrix(
    H: PyRef<'_, PyHypergraph>,
    path: &Bound<'_, PyAny>,
    delimiter: &str,
    encoding: &str,
) -> PyResult<()> {
    let mut buf = Vec::new();
    rw::write_incidence_matrix_to(&H.inner, &mut buf, delimiter)
        .map_err(|e| xgi_error(e.to_string()))?;
    let text = String::from_utf8(buf).map_err(|e| xgi_error(e.to_string()))?;
    write_text(path, &text, encoding, &WriteOptions::none())
}

pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_function(pyo3::wrap_pyfunction!(write_hif, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(read_hif, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(parse_edgelist, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(read_edgelist, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(write_edgelist, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(parse_bipartite_edgelist, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(read_bipartite_edgelist, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(write_bipartite_edgelist, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(read_incidence_matrix, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(write_incidence_matrix, m)?)?;
    Ok(())
}
