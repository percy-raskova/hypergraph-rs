//! Node and edge attributes as XGI keeps them: one Python `dict` per node and per edge.
//!
//! The core is generic over its attribute types, and the binding instantiates it with [`Attrs`],
//! a handle to the dict itself. So `H.nodes[n]` is the stored dict, and a write to it
//! (`H.nodes[n]["color"] = "red"`, `del H.edges[e]["w"]`, `.update(...)`) is a write to the
//! network, as in XGI. Values and keys are any Python objects, kept as given: a tuple stays a
//! tuple, `nan` and `inf` stay floats, an `int` key stays an `int`, and the insertion order is
//! kept.

use hypergraph_rs::NodeKind;
use pyo3::gc::PyVisit;
use pyo3::prelude::*;
use pyo3::types::PyDict;
use pyo3::PyTraverseError;
use serde_json::Value;

use crate::pyid::json_to_py;

/// The attributes of one node or edge: a handle to its Python `dict`.
pub struct Attrs(Py<PyDict>);

/// Reports each attribute dict of a network to Python's garbage collector, for a network's
/// `__traverse__`: no allocation and no call into the interpreter, as `tp_traverse` requires.
pub fn traverse<'a>(
    attrs: impl Iterator<Item = NodeKind<&'a Attrs, &'a Attrs>>,
    visit: &PyVisit<'_>,
) -> Result<(), PyTraverseError> {
    for a in attrs {
        let (NodeKind::Agent(a) | NodeKind::Hyperedge(a)) = a;
        visit.call(&a.0)?;
    }
    Ok(())
}

impl Attrs {
    /// An empty dict, XGI's `_node_attr_dict_factory()`.
    pub fn new(py: Python<'_>) -> Self {
        Self(PyDict::new(py).unbind())
    }

    /// The dict `d` itself, not a copy.
    pub fn adopt(d: &Bound<'_, PyDict>) -> Self {
        Self(d.clone().unbind())
    }

    /// A new dict holding the items of each of `parts` in turn, a later one winning: XGI's
    /// `factory()` followed by `update(...)`. Values are shared, not copied.
    pub fn of(py: Python<'_>, parts: &[Option<&Bound<'_, PyDict>>]) -> PyResult<Self> {
        let d = PyDict::new(py);
        for part in parts.iter().flatten() {
            d.update(part.as_mapping())?;
        }
        Ok(Self(d.unbind()))
    }

    /// The dict.
    pub fn dict<'py>(&self, py: Python<'py>) -> &Bound<'py, PyDict> {
        self.0.bind(py)
    }

    /// `d.update(other)`, in place.
    pub fn update(&self, py: Python<'_>, other: &Bound<'_, PyDict>) -> PyResult<()> {
        self.dict(py).update(other.as_mapping())
    }

    /// `d.copy()`: a new dict whose values are shared.
    pub fn shallow_copy(&self, py: Python<'_>) -> PyResult<Self> {
        Ok(Self(self.dict(py).copy()?.unbind()))
    }

    /// `copy.deepcopy(d)`, as XGI's `copy`, `dual` and `merge_duplicate_edges` take attributes.
    pub fn deep_copy(&self, py: Python<'_>) -> PyResult<Self> {
        Ok(Self(deepcopy(py, self.dict(py))?))
    }

    /// The attributes a core reader or generator stored as JSON: an object's entries, and none
    /// for anything else (`Value::Null` is the core's default).
    pub fn from_json(py: Python<'_>, v: &Value) -> PyResult<Self> {
        let d = PyDict::new(py);
        if let Value::Object(m) = v {
            for (k, val) in m {
                d.set_item(k, json_to_py(py, val)?)?;
            }
        }
        Ok(Self(d.unbind()))
    }
}

impl Attrs {
    /// The attributes as JSON, for a scene graph or a file format that holds JSON: a key is
    /// written as its `str()` (its `repr()` when another key has that `str()`), and a value JSON
    /// cannot hold as its `repr()` (`nan` and `inf` as
    /// `null`, as serde_json writes them).
    pub fn to_json_lossy(&self, py: Python<'_>) -> Value {
        crate::pyid::py_any_to_json_lossy(self.dict(py).as_any())
    }
}

/// The `**attr` of a method, as Python checks them when it calls a function written in Python:
/// every key a `str`, or `TypeError("keywords must be strings")`. A call from Python passes
/// only `str` keys; `f(**{1: x})` passes others to a function written in Rust, which XGI's
/// methods, written in Python, refuse.
pub fn check_keywords(attr: Option<&Bound<'_, PyDict>>) -> PyResult<()> {
    if let Some(a) = attr {
        for k in a.keys() {
            if !k.is_instance_of::<pyo3::types::PyString>() {
                return Err(pyo3::exceptions::PyTypeError::new_err(
                    "keywords must be strings",
                ));
            }
        }
    }
    Ok(())
}

/// `copy.deepcopy(d)`.
pub fn deepcopy(py: Python<'_>, d: &Bound<'_, PyDict>) -> PyResult<Py<PyDict>> {
    Ok(py
        .import("copy")?
        .call_method1("deepcopy", (d,))?
        .cast_into::<PyDict>()?
        .unbind())
}

/// An empty dict. The core creates a node with `N::default()` when an edge names a node that
/// does not exist yet, as XGI creates one with an empty dict.
impl Default for Attrs {
    fn default() -> Self {
        Python::attach(Self::new)
    }
}

impl std::fmt::Debug for Attrs {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        Python::attach(|py| match self.dict(py).repr() {
            Ok(r) => write!(f, "Attrs({r})"),
            Err(_) => f.write_str("Attrs(<dict>)"),
        })
    }
}

/// The core network type the binding's `Hypergraph` and `SimplicialComplex` hold.
pub type CoreHypergraph = hypergraph_rs::Hypergraph<Attrs, Attrs, Value>;

/// The core network type the binding's `DiHypergraph` holds.
pub type CoreDiHypergraph = hypergraph_rs::DiHypergraph<Attrs, Attrs, Value>;

/// A network a core reader or generator made, with its JSON attributes as dicts.
pub fn from_json_network(
    py: Python<'_>,
    core: &hypergraph_rs::Hypergraph<Value, Value, Value>,
) -> PyResult<CoreHypergraph> {
    core.try_map_attrs(|v| Attrs::from_json(py, v), |v| Attrs::from_json(py, v))
}

/// A copy of `core` whose every attribute dict is a deep copy, as XGI's `copy()`.
pub fn deep_copy_network(py: Python<'_>, core: &CoreHypergraph) -> PyResult<CoreHypergraph> {
    core.try_map_attrs(|a| a.deep_copy(py), |a| a.deep_copy(py))
}

/// A copy of `core` whose every attribute dict is a deep copy, as XGI's `copy()`.
pub fn deep_copy_dinetwork(py: Python<'_>, core: &CoreDiHypergraph) -> PyResult<CoreDiHypergraph> {
    core.try_map_attrs(|a| a.deep_copy(py), |a| a.deep_copy(py))
}

/// The network with its attributes as JSON ([`Attrs::to_json_lossy`]), for the core functions
/// that read JSON attributes, such as `render`.
pub fn json_network(
    py: Python<'_>,
    core: &CoreHypergraph,
) -> hypergraph_rs::Hypergraph<Value, Value, Value> {
    match core.try_map_attrs(
        |a| Ok::<_, std::convert::Infallible>(a.to_json_lossy(py)),
        |a| Ok(a.to_json_lossy(py)),
    ) {
        Ok(h) => h,
        Err(never) => match never {},
    }
}

/// XGI's `subhypergraph(H, nodes, edges, keep_isolates)` (`globalviews.py:57-73`) on the
/// binding's network, not frozen: the kept nodes in order, then the kept edges all of whose
/// members are kept, each with `copy` of its dict (XGI's `add_nodes_from` and `add_edges_from`
/// copy each dict); then, unless `keep_isolates`, the nodes left in no edge are removed. An
/// empty edge is kept, as a subset of any node set. `None` keeps every node, or every edge.
pub fn induced_sub(
    h: &CoreHypergraph,
    nodes: Option<&[String]>,
    edges: Option<&[String]>,
    keep_isolates: bool,
    copy: impl Fn(&Attrs) -> PyResult<Attrs>,
) -> PyResult<CoreHypergraph> {
    use std::collections::HashSet;
    let node_set: HashSet<&str> = match nodes {
        None => HashSet::new(),
        Some(ns) => ns.iter().map(String::as_str).collect(),
    };
    let edge_set: HashSet<&str> = match edges {
        None => HashSet::new(),
        Some(es) => es.iter().map(String::as_str).collect(),
    };
    let keeps_node = |n: &str| nodes.is_none() || node_set.contains(n);
    let mut new = CoreHypergraph::new();
    for nid in h.node_ids() {
        if let (true, Some(a)) = (keeps_node(&nid), h.node_attrs(&nid)) {
            new.add_node(&nid, copy(a)?);
        }
    }
    for eid in h.edge_ids() {
        if edges.is_some() && !edge_set.contains(eid.as_str()) {
            continue;
        }
        let members = h.members(&eid).unwrap_or_default();
        if !members.iter().all(|m| keeps_node(m)) {
            continue;
        }
        let Some(a) = h.edge_attrs(&eid) else {
            continue;
        };
        new.add_edge(members, Some(eid.clone()), copy(a)?)
            .map_err(|e| crate::errors::xgi_error(format!("{e:?}")))?;
    }
    if !keep_isolates {
        let isolates = new.isolate_node_ids();
        let _ = new.remove_nodes_from(&isolates, false, true);
    }
    Ok(new)
}

/// The network's shape with no attributes, for the core functions that read only the structure
/// but take JSON attributes.
pub fn shape_network(core: &CoreHypergraph) -> hypergraph_rs::Hypergraph<Value, Value, Value> {
    match core.try_map_attrs(
        |_| Ok::<_, std::convert::Infallible>(Value::Null),
        |_| Ok(Value::Null),
    ) {
        Ok(h) => h,
        Err(never) => match never {},
    }
}
