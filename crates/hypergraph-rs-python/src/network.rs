//! XGI's `create_using` / `default` arguments (`xgi/generators/classic.py::_empty_network`): the
//! network a generator, converter or reader fills.

use pyo3::prelude::*;
use pyo3::types::{PyDict, PyList, PyType};

use crate::hypergraph::PyHypergraph;

/// The network to fill.
pub(crate) enum Network<'py> {
    /// A new `Hypergraph`, built in Rust without a call through Python.
    Native,
    /// Any other network: an emptied instance, or what a constructor returned. It is filled
    /// through its own Python methods, as XGI fills it.
    Object(Bound<'py, PyAny>),
}

/// XGI's `_empty_network(create_using, default)`, with `default=None` meaning `Hypergraph`:
/// `create_using=None` calls `default`; an instance (an object with `_node` or `_node_in`) is
/// cleared and reused; anything else is called as a constructor. A call that would make a plain
/// `Hypergraph` gives [`Network::Native`].
pub(crate) fn empty_network<'py>(
    py: Python<'py>,
    create_using: Option<&Bound<'py, PyAny>>,
    default: Option<&Bound<'py, PyAny>>,
) -> PyResult<Network<'py>> {
    let hypergraph = py.get_type::<PyHypergraph>();
    let Some(c) = create_using.filter(|c| !c.is_none()) else {
        return match default.filter(|d| !d.is_none()) {
            None => Ok(Network::Native),
            Some(d) if d.is(&hypergraph) => Ok(Network::Native),
            Some(d) => Ok(Network::Object(d.call0()?)),
        };
    };
    if c.is(&hypergraph) {
        return Ok(Network::Native);
    }
    if !c.is_instance_of::<PyType>() && (c.hasattr("_node")? || c.hasattr("_node_in")?) {
        c.call_method0("clear")?;
        return Ok(Network::Object(c.clone()));
    }
    Ok(Network::Object(c.call0()?))
}

impl Network<'_> {
    /// The network as a Python object: `native` for [`Network::Native`], else the object, after
    /// `fill` has added to it.
    pub(crate) fn finish(
        self,
        py: Python<'_>,
        native: impl FnOnce() -> PyResult<PyHypergraph>,
        fill: impl FnOnce(&Bound<'_, PyAny>) -> PyResult<()>,
    ) -> PyResult<Py<PyAny>> {
        match self {
            Network::Native => Ok(Py::new(py, native()?)?.into_any()),
            Network::Object(h) => {
                fill(&h)?;
                Ok(h.unbind())
            }
        }
    }
}

/// Add `r`'s nodes and then its edges to `h` through `h`'s Python methods: edges keep their ids
/// when `keep_edge_ids`, else `h` assigns them from its own counter, as XGI's `add_edge` does.
pub(crate) fn copy_into(
    h: &Bound<'_, PyAny>,
    r: &PyHypergraph,
    keep_edge_ids: bool,
) -> PyResult<()> {
    let py = h.py();
    let nodes = PyList::empty(py);
    for n in r.inner.node_ids() {
        if let Some(obj) = r.node_ids.get_obj(py, &n) {
            nodes.append(obj)?;
        }
    }
    h.call_method1("add_nodes_from", (nodes,))?;
    let members_of = |e: &str| -> PyResult<Bound<'_, PyList>> {
        let list = PyList::empty(py);
        for m in r.inner.members(e).unwrap_or_default() {
            if let Some(obj) = r.node_ids.get_obj(py, &m) {
                list.append(obj)?;
            }
        }
        Ok(list)
    };
    if keep_edge_ids {
        let edges = PyDict::new(py);
        for e in r.inner.edge_ids() {
            if let Some(obj) = r.edge_ids.get_obj(py, &e) {
                edges.set_item(obj, members_of(&e)?)?;
            }
        }
        h.call_method1("add_edges_from", (edges,))?;
    } else {
        let edges = PyList::empty(py);
        for e in r.inner.edge_ids() {
            edges.append(members_of(&e)?)?;
        }
        h.call_method1("add_edges_from", (edges,))?;
    }
    Ok(())
}
