//! Kernels behind `hypergraph_rs.stats`.
//!
//! The stat objects themselves (`NodeStat`, `EdgeStat`, `DiNodeStat`, `DiEdgeStat`, the
//! multi-stats, `dispatch_stat` and the `*stat_func` decorators) are the Python port of XGI's
//! `xgi/stats/__init__.py` in `python/hypergraph_rs/stats/`. Each stat function there,
//! `f(net, bunch, ...)`, returns a dict over `bunch`; the ones XGI computes inline from the
//! network's dicts call a kernel here, which computes the same values natively. A kernel returns
//! the Python types XGI's code produces: `int` for counts, `float` for ratios, the attribute's own
//! value for attributes.
//!
//! An id of `bunch` that is not in the network raises `KeyError(id)`, as XGI's
//! `net._node[n]` does.

use std::collections::HashSet;

use pyo3::basic::CompareOp;
use pyo3::exceptions::{PyKeyError, PyTypeError, PyValueError};
use pyo3::prelude::*;
use pyo3::types::{PyDict, PyList, PyString};
use serde_json::Value;

use crate::dihypergraph::PyDiHypergraph;
use crate::hypergraph::PyHypergraph;
use crate::pyid::{json_to_py, PyIdMap};

/// The network a kernel reads.
enum Net<'py> {
    Undirected(PyRef<'py, PyHypergraph>),
    Directed(PyRef<'py, PyDiHypergraph>),
}

impl<'py> Net<'py> {
    fn of(net: &Bound<'py, PyAny>) -> PyResult<Self> {
        if let Ok(h) = net.cast::<PyHypergraph>() {
            return Ok(Self::Undirected(h.try_borrow()?));
        }
        if let Ok(d) = net.cast::<PyDiHypergraph>() {
            return Ok(Self::Directed(d.try_borrow()?));
        }
        Err(PyTypeError::new_err(format!(
            "expected a Hypergraph or a DiHypergraph, not {}",
            net.get_type().name()?
        )))
    }

    fn undirected(net: &Bound<'py, PyAny>) -> PyResult<PyRef<'py, PyHypergraph>> {
        match Self::of(net)? {
            Self::Undirected(h) => Ok(h),
            Self::Directed(_) => Err(PyTypeError::new_err(
                "this statistic is defined for a Hypergraph, not a DiHypergraph",
            )),
        }
    }

    fn ids(&self, kind: Kind) -> &PyIdMap {
        match (self, kind) {
            (Self::Undirected(h), Kind::Node) => &h.node_ids,
            (Self::Undirected(h), Kind::Edge) => &h.edge_ids,
            (Self::Directed(d), Kind::Node) => &d.node_ids,
            (Self::Directed(d), Kind::Edge) => &d.edge_ids,
        }
    }

    fn has(&self, kind: Kind, core: &str) -> bool {
        match (self, kind) {
            (Self::Undirected(h), Kind::Node) => h.inner.has_node(core),
            (Self::Undirected(h), Kind::Edge) => h.inner.has_edge(core),
            (Self::Directed(d), Kind::Node) => d.inner.has_node(core),
            (Self::Directed(d), Kind::Edge) => d.inner.has_edge(core),
        }
    }

    /// The ids of `bunch` of kind `kind`, with their core keys. See [`resolve`].
    fn resolve<'b>(
        &self,
        kind: Kind,
        bunch: &Bound<'b, PyAny>,
    ) -> PyResult<Vec<(Bound<'b, PyAny>, String)>> {
        resolve(self.ids(kind), |c| self.has(kind, c), bunch)
    }

    fn attrs(&self, kind: Kind, core: &str) -> Option<&Value> {
        match (self, kind) {
            (Self::Undirected(h), Kind::Node) => h.inner.node_attrs(core),
            (Self::Undirected(h), Kind::Edge) => h.inner.edge_attrs(core),
            (Self::Directed(d), Kind::Node) => d.inner.node_attrs(core),
            (Self::Directed(d), Kind::Edge) => d.inner.edge_attrs(core),
        }
    }

    /// The edges a node belongs to: all of them, or (directed only) those it is a head of
    /// (`"in"`) or a tail of (`"out"`). XGI's `net._node[n]` and `net._node[n]["in"|"out"]`.
    fn memberships(&self, core: &str, part: Part) -> PyResult<Vec<String>> {
        match (self, part) {
            (Self::Undirected(h), Part::All) => Ok(h.inner.memberships(core).unwrap_or_default()),
            (Self::Undirected(_), _) => Err(PyValueError::new_err(
                "an undirected node has no in- or out-memberships",
            )),
            (Self::Directed(d), Part::All) => Ok(d.inner.memberships(core).unwrap_or_default()),
            (Self::Directed(d), Part::In) => Ok(d.inner.dimemberships(core).unwrap_or_default().0),
            (Self::Directed(d), Part::Out) => Ok(d.inner.dimemberships(core).unwrap_or_default().1),
        }
    }

    /// The members of an edge: all of them, or (directed only) its tail (`"in"`) or head
    /// (`"out"`). XGI's `net._edge[e]` and `net._edge[e]["in"|"out"]`.
    fn members(&self, core: &str, part: Part) -> PyResult<Vec<String>> {
        match (self, part) {
            (Self::Undirected(h), Part::All) => Ok(h.inner.members(core).unwrap_or_default()),
            (Self::Undirected(_), _) => Err(PyValueError::new_err(
                "an undirected edge has no tail or head",
            )),
            (Self::Directed(d), Part::All) => Ok(d.inner.members(core).unwrap_or_default()),
            (Self::Directed(d), Part::In) => Ok(d.inner.tail(core).unwrap_or_default()),
            (Self::Directed(d), Part::Out) => Ok(d.inner.head(core).unwrap_or_default()),
        }
    }

    /// The number of edges a node belongs to, whichever their direction.
    fn degree(&self, core: &str) -> usize {
        match self {
            Self::Undirected(h) => h.inner.node_degree(core, None).unwrap_or(0),
            Self::Directed(d) => d.inner.degree(core),
        }
    }

    /// The number of nodes in an edge, whichever their role.
    fn size(&self, core: &str) -> usize {
        match self {
            Self::Undirected(h) => h.inner.edge_size(core).unwrap_or(0),
            Self::Directed(d) => d.inner.size(core),
        }
    }
}

#[derive(Clone, Copy)]
enum Kind {
    Node,
    Edge,
}

impl Kind {
    fn parse(kind: &str) -> PyResult<Self> {
        match kind {
            "node" => Ok(Self::Node),
            "edge" => Ok(Self::Edge),
            _ => Err(PyValueError::new_err(format!("unknown id kind {kind:?}"))),
        }
    }
}

#[derive(Clone, Copy)]
enum Part {
    All,
    In,
    Out,
}

impl Part {
    fn parse(part: &str) -> PyResult<Self> {
        match part {
            "all" => Ok(Self::All),
            "in" => Ok(Self::In),
            "out" => Ok(Self::Out),
            _ => Err(PyValueError::new_err(format!("unknown part {part:?}"))),
        }
    }
}

/// The ids of `bunch` with their core keys, in `bunch`'s order. An id the network does not have
/// (`has` is false for its key) raises `KeyError(id)`.
fn resolve<'py>(
    ids: &PyIdMap,
    has: impl Fn(&str) -> bool,
    bunch: &Bound<'py, PyAny>,
) -> PyResult<Vec<(Bound<'py, PyAny>, String)>> {
    let mut out = Vec::new();
    for item in bunch.try_iter()? {
        let item = item?;
        match ids.get_key(&item)? {
            Some(core) if has(&core) => out.push((item, core)),
            _ => return Err(PyKeyError::new_err(item.unbind())),
        }
    }
    Ok(out)
}

/// The right-hand side of XGI's `len(...) == target` tests (`order + 1`, or an edge stat's
/// `degree`), compared the way Python compares an `int` with it.
enum Target<'py> {
    Int(i64),
    Float(f64),
    Object(Bound<'py, PyAny>),
}

impl<'py> Target<'py> {
    fn new(obj: Bound<'py, PyAny>) -> Self {
        // A Python float is not an index, so `extract::<i64>` takes only ints, bools and
        // `__index__` types; a float compares exactly with every count below 2**53.
        if let Ok(i) = obj.extract::<i64>() {
            return Self::Int(i);
        }
        if obj.is_instance_of::<pyo3::types::PyFloat>() {
            if let Ok(f) = obj.extract::<f64>() {
                return Self::Float(f);
            }
        }
        Self::Object(obj)
    }

    fn matches(&self, n: usize) -> PyResult<bool> {
        match self {
            Self::Int(i) => Ok(i64::try_from(n).is_ok_and(|n| n == *i)),
            Self::Float(f) => Ok(n as f64 == *f),
            Self::Object(o) => {
                let py = o.py();
                (n as u64)
                    .into_pyobject(py)?
                    .rich_compare(o, CompareOp::Eq)?
                    .is_truthy()
            }
        }
    }
}

/// `net._edge_attr[e].get(weight, 1)` for every edge, summed the way XGI's `sum(...)` does,
/// except that a total with a `float` in it is correctly rounded (`math.fsum`) rather than
/// accumulated in the order of a `set`: the same total whatever the order, and the closest
/// `float` to the exact one. A total of `int`s (and `bool`s) is an exact `int`. A weight that is
/// not a number raises the `TypeError` Python's `+` raises.
fn weighted_total<'py>(
    py: Python<'py>,
    net: &Net<'_>,
    edges: &[String],
    weight: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let key: Option<String> = match weight.cast::<PyString>() {
        Ok(s) => Some(s.to_str()?.to_owned()),
        // Attribute names are str, so any other hashable key finds nothing and every edge
        // weighs 1; an unhashable one raises from `dict.get`, as in XGI.
        Err(_) => {
            if !edges.is_empty() {
                weight.hash()?;
            }
            None
        }
    };
    let mut int_total: i128 = 0;
    let mut has_float = false;
    let mut values: Vec<Value> = Vec::with_capacity(edges.len());
    for e in edges {
        let v = key
            .as_deref()
            .and_then(|k| net.attrs(Kind::Edge, e).and_then(|a| a.get(k)))
            .cloned()
            .unwrap_or(Value::from(1));
        match &v {
            Value::Bool(b) => int_total += i128::from(*b),
            Value::Number(n) if n.is_i64() => int_total += i128::from(n.as_i64().unwrap_or(0)),
            Value::Number(n) if n.is_u64() => int_total += i128::from(n.as_u64().unwrap_or(0)),
            Value::Number(_) => has_float = true,
            _ => {
                // Not a number: Python's own `sum` raises the TypeError XGI raises.
                let list = PyList::empty(py);
                for v in values.iter().chain(std::iter::once(&v)) {
                    list.append(json_to_py(py, v)?)?;
                }
                return py.import("builtins")?.getattr("sum")?.call1((list,));
            }
        }
        values.push(v);
    }
    if !has_float {
        return Ok(int_total.into_pyobject(py)?.into_any());
    }
    let list = PyList::empty(py);
    for v in &values {
        list.append(json_to_py(py, v)?)?;
    }
    py.import("math")?.getattr("fsum")?.call1((list,))
}

/// `attrs(net, bunch, attr, missing)` for nodes or edges, after the stat function has checked
/// that `attr` is a `str` or `None`. `None` gives each id's whole attribute dict; a key gives
/// that attribute, or `missing` itself (the same object) for an id without it.
#[pyfunction]
#[pyo3(signature = (net, bunch, kind, attr, missing))]
fn _stat_attrs<'py>(
    py: Python<'py>,
    net: &Bound<'py, PyAny>,
    bunch: &Bound<'py, PyAny>,
    kind: &str,
    attr: Option<String>,
    missing: Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyDict>> {
    let net = Net::of(net)?;
    let kind = Kind::parse(kind)?;
    let out = PyDict::new(py);
    for (obj, core) in net.resolve(kind, bunch)? {
        let attrs = net.attrs(kind, &core);
        let value = match &attr {
            // A node or edge added without attributes holds `null`: its attribute dict is empty.
            None => match attrs {
                Some(a) if !a.is_null() => json_to_py(py, a)?,
                _ => PyDict::new(py).into_any(),
            },
            Some(key) => match attrs.and_then(|a| a.get(key)) {
                Some(v) => json_to_py(py, v)?,
                None => missing.clone(),
            },
        };
        out.set_item(obj, value)?;
    }
    Ok(out)
}

/// A node degree: the number of edges each node of `bunch` belongs to (`part` picks in-, out-
/// or all memberships), only those of size `size` when it is given (XGI's
/// `len(edge) == order + 1`), each counting `1` or, with `weight`, its weight.
#[pyfunction]
#[pyo3(signature = (net, bunch, part, size, weight))]
fn _stat_degree<'py>(
    py: Python<'py>,
    net: &Bound<'py, PyAny>,
    bunch: &Bound<'py, PyAny>,
    part: &str,
    size: Option<Bound<'py, PyAny>>,
    weight: Option<Bound<'py, PyAny>>,
) -> PyResult<Bound<'py, PyDict>> {
    let net = Net::of(net)?;
    let part = Part::parse(part)?;
    let size = size.map(Target::new);
    let out = PyDict::new(py);
    for (obj, core) in net.resolve(Kind::Node, bunch)? {
        let mut edges = net.memberships(&core, part)?;
        if let Some(size) = &size {
            let mut kept = Vec::with_capacity(edges.len());
            for e in edges {
                if size.matches(net.size(&e))? {
                    kept.push(e);
                }
            }
            edges = kept;
        }
        let value = match &weight {
            None => edges.len().into_pyobject(py)?.into_any(),
            Some(w) => weighted_total(py, &net, &edges, w)?,
        };
        out.set_item(obj, value)?;
    }
    Ok(out)
}

/// An edge size: the number of members of each edge of `bunch` (`part` picks the tail, the head
/// or all of them), only those whose node degree equals `degree` when it is given, minus
/// `offset` (`1` for an order). An `int`.
#[pyfunction]
#[pyo3(signature = (net, bunch, part, degree, offset))]
fn _stat_size<'py>(
    py: Python<'py>,
    net: &Bound<'py, PyAny>,
    bunch: &Bound<'py, PyAny>,
    part: &str,
    degree: Option<Bound<'py, PyAny>>,
    offset: i64,
) -> PyResult<Bound<'py, PyDict>> {
    let net = Net::of(net)?;
    let part = Part::parse(part)?;
    let degree = degree.map(Target::new);
    let out = PyDict::new(py);
    for (obj, core) in net.resolve(Kind::Edge, bunch)? {
        let members = net.members(&core, part)?;
        let count = match &degree {
            None => members.len(),
            Some(target) => {
                let mut c = 0;
                for n in &members {
                    if target.matches(net.degree(n))? {
                        c += 1;
                    }
                }
                c
            }
        };
        let count = i64::try_from(count).unwrap_or(i64::MAX) - offset;
        out.set_item(obj, count)?;
    }
    Ok(out)
}

/// The nodes sharing an edge with `core`, without `core` itself (`H.nodes.neighbors(n)`).
fn neighbors(h: &PyHypergraph, core: &str) -> HashSet<String> {
    let mut out = HashSet::new();
    for e in h.inner.memberships(core).unwrap_or_default() {
        for m in h.inner.members(&e).unwrap_or_default() {
            if m != core {
                out.insert(m);
            }
        }
    }
    out
}

/// `average_neighbor_degree`: the mean degree of each node's neighbors, a `float`; the `int`
/// `0` for a node without neighbors, as XGI's `... if neighbors else 0` gives.
#[pyfunction]
fn _stat_average_neighbor_degree<'py>(
    py: Python<'py>,
    net: &Bound<'py, PyAny>,
    bunch: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyDict>> {
    let h = Net::undirected(net)?;
    let out = PyDict::new(py);
    for (obj, core) in resolve(&h.node_ids, |c| h.inner.has_node(c), bunch)? {
        let nbrs = neighbors(&h, &core);
        if nbrs.is_empty() {
            out.set_item(obj, 0)?;
        } else {
            let total: usize = nbrs
                .iter()
                .map(|n| h.inner.node_degree(n, None).unwrap_or(0))
                .sum();
            // Both operands are exact below 2**53, so the quotient is Python's `int / int`.
            out.set_item(obj, total as f64 / nbrs.len() as f64)?;
        }
    }
    Ok(out)
}

/// `local_simplicial_fraction`, `local_edit_simpliciality` and `local_face_edit_simpliciality`:
/// the measure `which` of the subhypergraph induced by each node and its neighbors; NaN for a
/// node without neighbors, as XGI's `np.nan`.
#[pyfunction]
#[pyo3(signature = (net, bunch, which, min_size, exclude_min_size))]
fn _stat_local_simpliciality<'py>(
    py: Python<'py>,
    net: &Bound<'py, PyAny>,
    bunch: &Bound<'py, PyAny>,
    which: &str,
    min_size: usize,
    exclude_min_size: bool,
) -> PyResult<Bound<'py, PyDict>> {
    use hypergraph_rs::algorithms::simpliciality as s;
    let measure: fn(&hypergraph_rs::Hypergraph<Value, Value, Value>, usize, bool) -> f64 =
        match which {
            "simplicial_fraction" => s::simplicial_fraction,
            "edit_simpliciality" => s::edit_simpliciality,
            "face_edit_simpliciality" => s::face_edit_simpliciality,
            _ => return Err(PyValueError::new_err(format!("unknown measure {which:?}"))),
        };
    let h = Net::undirected(net)?;
    let out = PyDict::new(py);
    for (obj, core) in resolve(&h.node_ids, |c| h.inner.has_node(c), bunch)? {
        let mut nbrs = neighbors(&h, &core);
        let value = if nbrs.is_empty() {
            f64::NAN
        } else {
            nbrs.insert(core);
            // `subhypergraph` keeps the network's own node and edge order, whatever the order
            // of `nodes`.
            let nodes: Vec<String> = nbrs.into_iter().collect();
            let sub = hypergraph_rs::subhypergraph(&h.inner, Some(&nodes), None, true);
            measure(&sub, min_size, exclude_min_size)
        };
        out.set_item(obj, value)?;
    }
    Ok(out)
}

pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_function(wrap_pyfunction!(_stat_attrs, m)?)?;
    m.add_function(wrap_pyfunction!(_stat_degree, m)?)?;
    m.add_function(wrap_pyfunction!(_stat_size, m)?)?;
    m.add_function(wrap_pyfunction!(_stat_average_neighbor_degree, m)?)?;
    m.add_function(wrap_pyfunction!(_stat_local_simpliciality, m)?)?;
    Ok(())
}
