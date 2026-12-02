//! `readwrite` bindings (plan Task 12a) — file I/O over Phase 4's `readwrite/` core module.
//!
//! The readers build their own id maps (plain `str`, or `nodetype` / `edgetype` of it) rather
//! than reusing the `int`-if-numeric heuristic `PyHypergraph::from_core_with_int_ids` uses for
//! generator output. HIF is read and written in Python (`hypergraph_rs.readwrite.hif`, over
//! `hypergraph_rs.convert.to_hif_dict` / `from_hif_dict`), so that ids keep their JSON types and
//! all three network classes are covered; this module gives it xopen's file handling
//! (`_write_text`, `_read_text`). XGI 1.1 dropped its own JSON format (`read_json`,
//! `write_json`, `to_hypergraph_dict`); so did this library.
//!
//! The online data loaders (`load_bigg_data` among them) are XGI's Python code
//! (`python/hypergraph_rs/readwrite/*_data.py`); none of them is bound here.

use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;
use pyo3::types::{PyDict, PyString};

use hypergraph_rs::readwrite as rw;

use crate::attrs::Attrs;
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
    /// An `int`: edgelist edge ids, which are XGI's automatic ids.
    Int,
}

/// What a reader's cast converts, worded as XGI's `TypeError` words it.
#[derive(Clone, Copy)]
enum Cast {
    /// The members of an edgelist line (`edgelist.py`: "Failed to convert nodes to type ...").
    Nodes,
    /// A node of a bipartite edgelist (`bipartite.py`: "Failed to convert the node with ID ...").
    Node,
    /// An edge of a bipartite edgelist.
    Edge,
}

/// Cast a core string id to a Python object: `cast(idx)` if a cast callable is given, else by
/// `default`.
fn cast_id<'py>(
    py: Python<'py>,
    core_id: &str,
    cast: Option<&Bound<'py, PyAny>>,
    what: Cast,
    default: IdDefault,
) -> PyResult<Bound<'py, PyAny>> {
    match (cast, default) {
        // XGI parity: a `ValueError` from the cast callable (e.g. `int("test")`) is converted
        // to `TypeError` (`edgelist.py` and `bipartite.py` catch `ValueError` and re-raise
        // `TypeError`).
        (Some(f), _) => f.call1((core_id,)).map_err(|e| {
            if !e.is_instance_of::<pyo3::exceptions::PyValueError>(py) {
                return e;
            }
            let ty = crate::errors::id_str(f);
            let msg = match what {
                Cast::Nodes => format!("Failed to convert nodes to type {ty}."),
                Cast::Node => format!("Failed to convert the node with ID {core_id} to type {ty}."),
                Cast::Edge => format!("Failed to convert the edge with ID {core_id} to type {ty}."),
            };
            let err = pyo3::exceptions::PyTypeError::new_err(msg);
            err.set_cause(py, Some(e));
            err
        }),
        (None, IdDefault::Int) => crate::hypergraph::int_or_str_pyobj(py, core_id),
        (None, IdDefault::Str) => Ok(PyString::new(py, core_id).into_any()),
    }
}

/// How a reader adds an edge's members, which sets the order of the nodes.
#[derive(Clone, Copy)]
enum Members {
    /// As XGI's `parse_edgelist` does, with `H.add_edge(line)`: the line as a Python set, its new
    /// nodes in that set's order.
    Set,
    /// As XGI's `parse_bipartite_edgelist` does, with `H.add_node_to_edge(edge, node)` line by
    /// line: the nodes in the order the core parsed them.
    Lines,
}

/// Build a `PyHypergraph` from a freshly-parsed core `Hypergraph`, casting every node id through
/// `nodetype` (else `node_default`) and every edge id through `edgetype` (else `edge_default`).
///
/// The network is rebuilt from the cast ids, as XGI builds it from them (`add_edge`,
/// `add_node_to_edge`): the cast ids get their own core keys (`PyIdMap::canonical`), so a `str` edge
/// id does not advance the edge-id counter, and two file ids cast to one id (`"1"` and `"01"`
/// through `int`) are one node or one edge, the edge holding the members of both.
#[allow(clippy::too_many_arguments)]
fn wrap_core_typed(
    py: Python<'_>,
    core: hypergraph_rs::Hypergraph,
    members: Members,
    nodetype: Option<&Bound<'_, PyAny>>,
    node_cast: Cast,
    node_default: IdDefault,
    edgetype: Option<&Bound<'_, PyAny>>,
    edge_default: IdDefault,
) -> PyResult<PyHypergraph> {
    let mut out = PyHypergraph::empty(py);
    let mut node_obj = std::collections::HashMap::new();
    for nid in core.node_ids() {
        let obj = cast_id(py, &nid, nodetype, node_cast, node_default)?;
        if let Members::Lines = members {
            let key = out.node_ids.intern(&obj)?;
            if !out.inner.has_node(&key) {
                let attrs = match core.node_attrs(&nid) {
                    Some(v) => Attrs::from_json(py, v)?,
                    None => Attrs::new(py),
                };
                out.inner.add_node(&key, attrs);
            }
        }
        node_obj.insert(nid, obj);
    }
    for eid in core.edge_ids() {
        let obj = cast_id(py, &eid, edgetype, Cast::Edge, edge_default)?;
        let key = out.edge_ids.intern(&obj)?;
        let objs: Vec<Bound<'_, PyAny>> = core
            .members(&eid)
            .unwrap_or_default()
            .iter()
            .filter_map(|m| node_obj.get(m).cloned())
            .collect();
        let objs: Vec<Bound<'_, PyAny>> = match members {
            Members::Set => pyo3::types::PySet::new(py, &objs)?.iter().collect(),
            Members::Lines => objs,
        };
        // `add_edge` and `add_node_to_edge` add a new member as a node, in this order
        let keys = objs
            .iter()
            .map(|o| out.node_ids.intern(o))
            .collect::<PyResult<Vec<_>>>()?;
        if out.inner.has_edge(&key) {
            for k in &keys {
                out.inner
                    .add_node_to_edge(&key, k)
                    .map_err(|e| xgi_error(e.to_string()))?;
            }
        } else {
            let attrs = match core.edge_attrs(&eid) {
                Some(v) => Attrs::from_json(py, v)?,
                None => Attrs::new(py),
            };
            out.inner
                .add_edge(keys, Some(key), attrs)
                .map_err(|e| xgi_error(e.to_string()))?;
        }
    }
    Ok(out)
}

// ---------------------------------------------------------------------------------------------
// HIF: `hypergraph_rs.readwrite.hif` (Python) builds the HIF dict with `to_hif_dict` /
// `from_hif_dict` and reads and writes its JSON through these two, which open, decompress and
// compress files as xopen does for the other readers and writers.
// ---------------------------------------------------------------------------------------------

/// `xopen(path, "w", **kwargs).write(text)`: `text` encoded (`encoding=`, UTF-8 by default) and
/// compressed as `format=` or the file name says. The JSON writers of `readwrite.hif` use it.
#[pyfunction]
#[pyo3(signature = (path, text, **kwargs))]
fn _write_text(
    path: &Bound<'_, PyAny>,
    text: &str,
    kwargs: Option<&Bound<'_, PyDict>>,
) -> PyResult<()> {
    let options = WriteOptions::from_kwargs(kwargs, true)?;
    let encoding = options
        .encoding
        .clone()
        .unwrap_or_else(|| "utf-8".to_string());
    write_text(path, text, &encoding, &options)
}

/// `xopen(path).read()`: the file decompressed as its name or first bytes say and decoded with
/// `encoding`. The JSON readers of `readwrite.hif` use it.
#[pyfunction]
#[pyo3(signature = (path, encoding="utf-8"))]
fn _read_text(path: &Bound<'_, PyAny>, encoding: &str) -> PyResult<String> {
    read_text(path, encoding)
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
        Members::Set,
        nodetype,
        Cast::Nodes,
        IdDefault::Str,
        None,
        IdDefault::Int,
    )?;
    match network {
        Network::Native => Ok(Py::new(py, r)?.into_any()),
        Network::Object(h) => {
            copy_into(&h, &r, false)?;
            Ok(h.unbind())
        }
    }
}

#[doc = include_str!("../xgi-docs/parse_edgelist.txt")]
// `xgi.parse_edgelist(lines, comments="#", delimiter=None, create_using=None, nodetype=None)`.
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

#[doc = include_str!("../xgi-docs/read_edgelist.txt")]
// `xgi.read_edgelist(path, comments="#", delimiter=None, create_using=None, nodetype=None,
// encoding="utf-8")`. The file may be compressed (see [`read_text`]).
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

#[doc = include_str!("../xgi-docs/write_edgelist.txt")]
// `xgi.write_edgelist(H, path, delimiter=" ", encoding="utf-8", **kwargs)`: one line per edge,
// `str()` of each member, members in insertion order. `**kwargs` go to xopen (`compresslevel`,
// `format`, `threads`).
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
        Members::Lines,
        nodetype,
        Cast::Node,
        IdDefault::Str,
        edgetype,
        IdDefault::Str,
    )?;
    match network {
        Network::Native => Ok(Py::new(py, r)?.into_any()),
        Network::Object(h) => {
            copy_into(&h, &r, true)?;
            Ok(h.unbind())
        }
    }
}

#[doc = include_str!("../xgi-docs/parse_bipartite_edgelist.txt")]
// `xgi.parse_bipartite_edgelist(lines, comments="#", delimiter=None, create_using=None,
// nodetype=None, edgetype=None, dual=False)`.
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

#[doc = include_str!("../xgi-docs/read_bipartite_edgelist.txt")]
// `xgi.read_bipartite_edgelist(path, comments="#", delimiter=None, create_using=None,
// nodetype=None, edgetype=None, dual=False, encoding="utf-8")`.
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

#[doc = include_str!("../xgi-docs/write_bipartite_edgelist.txt")]
// `xgi.write_bipartite_edgelist(H, path, delimiter=" ", encoding="utf-8", **kwargs)`: one
// `str(node)<delimiter>str(edge)` line per membership.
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

#[doc = include_str!("../xgi-docs/read_incidence_matrix.txt")]
// `xgi.read_incidence_matrix(path, comments="#", delimiter=None, create_using=None,
// encoding="utf-8")`. Rows are nodes and columns edges, ids the `int` positions; read as
// `numpy.loadtxt` reads (a cell that is not a number, or a ragged row, is a `ValueError`). Every
// row is a node, an all-zero one an isolated node (registered: XGI drops it).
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

#[doc = include_str!("../xgi-docs/write_incidence_matrix.txt")]
// `xgi.write_incidence_matrix(H, path, delimiter=" ", encoding="utf-8")`. Cells are `0`/`1`
// (registered: numpy's `savetxt` writes `%.18e` floats). The file is compressed by its extension,
// as `numpy.savetxt` does for `.gz`.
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
    m.add_function(pyo3::wrap_pyfunction!(_write_text, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(_read_text, m)?)?;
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
