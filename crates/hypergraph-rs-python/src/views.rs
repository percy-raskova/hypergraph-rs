//! `PyNodeView` / `PyEdgeView` proxy objects (Task 5).
//!
//! XGI parity: `H.nodes` / `H.edges` are lazy, insertion-ordered, iterable/filterable views —
//! never materialized lists (Task 4's stub getters). Wraps Phase 2's `NodeView`/`EdgeView` +
//! `FilterMode` (`hypergraph_rs::core::views`) for the filtering logic; the binding re-borrows the
//! parent `PyHypergraph` under the GIL per call (`#[pyclass]` cannot hold a Rust borrow, so views
//! hold a `Py<PyHypergraph>` back-reference — standard PyO3 pattern).
//!
//! The stats (`H.nodes.degree`, `H.edges.order`, `H.nodes.multi(...)`, a stat registered with
//! `nodestat_func`) and `filterby` go through `hypergraph_rs.stats`, the Python port of XGI's
//! stats package, whose stat functions call the kernels in `crate::stats`.

use pyo3::exceptions::{PyTypeError, PyValueError};
use pyo3::gc::PyVisit;
use pyo3::prelude::*;
use pyo3::types::{PyDict, PyList, PySet, PyString, PyTuple};
use pyo3::PyTraverseError;

use hypergraph_rs::FilterMode;

use crate::errors::id_not_found;
use crate::hypergraph::PyHypergraph;
use crate::pyid::PyIdMap;

/// The core ids of `bunch` for a view made with its class, `NodeView(H, bunch)` and its
/// siblings: in `bunch`'s order, as XGI's `IDView.__init__` keeps `ids`, and each once, since a
/// view is a set. An id the network does not hold raises `IDNotFound`, as `H.nodes(bunch)` does,
/// where XGI keeps it and fails when the view reads it.
pub(crate) fn bunch_core_ids(
    py: Python<'_>,
    map: &PyIdMap,
    all: impl Fn() -> Vec<String>,
    bunch: &Bound<'_, PyAny>,
) -> PyResult<Vec<String>> {
    let items: Vec<Bound<'_, PyAny>> = bunch.try_iter()?.collect::<PyResult<_>>()?;
    let mut seen = std::collections::HashSet::new();
    let mut ids = Vec::with_capacity(items.len());
    for item in &items {
        match map.get_key(item)? {
            Some(core) => {
                if seen.insert(core.clone()) {
                    ids.push(core);
                }
            }
            None => {
                let all = all().iter().filter_map(|c| map.get_obj(py, c)).collect();
                return Err(crate::errors::ids_not_in_hypergraph(py, &items, all));
            }
        }
    }
    Ok(ids)
}

/// `ids` in the network's order (`order`), as XGI's `from_view` lists a filtered view's ids
/// (`[i for i in view._id_dict if i in bunch]`), whatever order the view they were filtered from
/// holds: only a view made with its class, `NodeView(H, bunch)`, holds another.
pub(crate) fn network_order(ids: Vec<String>, order: Vec<String>) -> Vec<String> {
    if ids.len() < 2 {
        return ids;
    }
    let keep: std::collections::HashSet<String> = ids.into_iter().collect();
    order.into_iter().filter(|i| keep.contains(i)).collect()
}

/// A view's `__reduce__`, which pickles and copies it. A network's own view (`H.nodes`) is
/// `getattr(network, "nodes")`, so a view copied with its network is that copy's own view; a
/// filtered view is its class called with the network and its ids, in its order. XGI's views
/// mean to pickle (`IDView.__getstate__`), but its `__setstate__` reads `_id_kind`, which
/// `__getstate__` never writes, so pickling or copying one raises `KeyError('_id_kind')`.
pub(crate) fn view_reduce<'py>(
    view: &Bound<'py, PyAny>,
    net: Bound<'py, PyAny>,
    attr: &str,
    ids: Option<Vec<Bound<'py, PyAny>>>,
) -> PyResult<(Bound<'py, PyAny>, Bound<'py, PyTuple>)> {
    let py = view.py();
    Ok(match ids {
        None => (
            py.import("builtins")?.getattr("getattr")?,
            PyTuple::new(py, [net, PyString::new(py, attr).into_any()])?,
        ),
        Some(ids) => (
            view.get_type().into_any(),
            PyTuple::new(py, [net, PyList::new(py, ids)?.into_any()])?,
        ),
    })
}

/// XGI's views hand out `self._id_dict[id].copy()`, not the stored set. A copy is built at once
/// from the stored set, so for string ids its iteration order can differ from the stored set's
/// (whose table grew one insertion at a time), and a `SimplicialComplex` made from a hypergraph
/// numbers its faces in that order. The stored set here is built as XGI builds its own, one
/// member at a time in the order they were added, and is copied the same way, so both libraries
/// iterate a view's set alike. A `frozenset` (a complex's members) is its own copy.
fn xgi_view_copy(set: Bound<'_, PyAny>) -> PyResult<Bound<'_, PyAny>> {
    if set.is_instance_of::<PySet>() {
        set.call_method0("copy")
    } else {
        Ok(set)
    }
}

/// XGI's `IDView.neighbors(idx, s)` (views.py:390-432), step for step, so that the set it returns
/// iterates as XGI's does: walk `idx`'s bipartite ids (`adj`), and for each the ids it holds
/// (`back`), each as a set built one id at a time in the order they were added, as XGI's stored
/// sets are; keep an id that shares at least `s` bipartite ids with `idx` (every one when `s` is
/// 1); and take `idx` out with `set.difference`. `own` and `bi` map the ids of the two sides.
pub(crate) fn xgi_neighbors<'py>(
    idx: &Bound<'py, PyAny>,
    core: &str,
    own: &PyIdMap,
    bi: &PyIdMap,
    adj: impl Fn(&str) -> Vec<String>,
    back: impl Fn(&str) -> Vec<String>,
    s: i64,
) -> PyResult<Bound<'py, PyAny>> {
    let py = idx.py();
    let mine = adj(core);
    let shared: std::collections::HashMap<String, i64> = if s == 1 {
        std::collections::HashMap::new()
    } else {
        let mut counts = std::collections::HashMap::new();
        for b in &mine {
            for i in back(b) {
                *counts.entry(i).or_insert(0) += 1;
            }
        }
        counts
    };
    let stored = |ids: Vec<String>, map: &PyIdMap| -> PyResult<Bound<'py, PySet>> {
        let set = PySet::empty(py)?;
        for c in ids {
            if let Some(o) = map.get_obj(py, &c) {
                set.add(o)?;
            }
        }
        Ok(set)
    };
    let found = PySet::empty(py)?;
    for b_obj in stored(mine, bi)?.iter() {
        let Some(b) = bi.get_key(&b_obj)? else {
            continue;
        };
        for i_obj in stored(back(&b), own)?.iter() {
            let keep = s == 1
                || match own.get_key(&i_obj)? {
                    Some(i) => shared.get(&i).copied().unwrap_or(0) >= s,
                    None => false,
                };
            if keep {
                found.add(i_obj)?;
            }
        }
    }
    let me = PySet::new(py, [idx])?;
    found.call_method1("difference", (me,))
}

/// XGI's `IDView.duplicates` over a network's duplicate groups (`groups`, in order of first
/// occurrence): each group's ids are put through Python's `sorted`, and left in the order they were
/// added when they do not compare (`TypeError`); all but the first are duplicates. They come back in
/// network order (`order`), as XGI's `from_view` lists them. Like XGI, the groups are the whole
/// network's, whatever the view filters.
pub(crate) fn xgi_duplicates(
    py: Python<'_>,
    groups: Vec<Vec<String>>,
    ids: &PyIdMap,
    order: Vec<String>,
) -> PyResult<Vec<String>> {
    let sorted = py.import("builtins")?.getattr("sorted")?;
    let mut dups: std::collections::HashSet<String> = std::collections::HashSet::new();
    for group in groups {
        let objs: Vec<Bound<'_, PyAny>> = group.iter().filter_map(|c| ids.get_obj(py, c)).collect();
        let list = PyList::new(py, objs)?;
        let ordered = match sorted.call1((&list,)) {
            Ok(l) => l,
            Err(e) if e.is_instance_of::<PyTypeError>(py) => list.into_any(),
            Err(e) => return Err(e),
        };
        for obj in ordered.try_iter()?.skip(1) {
            if let Some(k) = ids.get_key(&obj?)? {
                dups.insert(k);
            }
        }
    }
    Ok(order.into_iter().filter(|c| dups.contains(c)).collect())
}

/// `set(neighbors)`, as XGI's `IDView.lookup` builds it (its `TypeError` for an unhashable or
/// non-iterable argument included). Built before the network is borrowed, since iterating
/// `neighbors` runs Python code.
pub(crate) fn lookup_set<'py>(neighbors: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>> {
    neighbors.py().get_type::<PySet>().call1((neighbors,))
}

/// The core ids of `sought` (a set from [`lookup_set`]), sorted; `None` when one of them is not in
/// `ids`, so that no id of the network can match.
pub(crate) fn lookup_keys(
    sought: &Bound<'_, PyAny>,
    ids: &PyIdMap,
) -> PyResult<Option<Vec<String>>> {
    let mut keys = Vec::new();
    for m in sought.try_iter()? {
        match ids.get_key(&m?)? {
            Some(k) => keys.push(k),
            None => return Ok(None),
        }
    }
    keys.sort();
    Ok(Some(keys))
}

/// XGI's `IDView.__repr__`: the class name and the ids as a tuple, `NodeView((1, 2, 3))`.
pub(crate) fn id_view_repr(view: &Bound<'_, PyAny>) -> PyResult<String> {
    let name = view.get_type().name()?;
    let ids =
        pyo3::types::PyTuple::new(view.py(), view.try_iter()?.collect::<PyResult<Vec<_>>>()?)?;
    Ok(format!("{name}({})", ids.repr()?))
}

/// XGI's `IDView.__str__`: the ids as a list, `[1, 2, 3]`.
pub(crate) fn id_view_str(view: &Bound<'_, PyAny>) -> PyResult<String> {
    let ids = PyList::new(view.py(), view.try_iter()?.collect::<PyResult<Vec<_>>>()?)?;
    Ok(ids.str()?.to_string())
}

fn parse_mode(mode: &str) -> PyResult<FilterMode> {
    match mode {
        "eq" => Ok(FilterMode::Eq),
        "neq" => Ok(FilterMode::Neq),
        "lt" => Ok(FilterMode::Lt),
        "gt" => Ok(FilterMode::Gt),
        "leq" => Ok(FilterMode::Leq),
        "geq" => Ok(FilterMode::Geq),
        other => Err(PyValueError::new_err(format!(
            "unrecognized filterby mode: {other}"
        ))),
    }
}

// ---------------------------------------------------------------------------------------------
// Stats on views: the Python port of XGI's stats package (`hypergraph_rs.stats`) does the work
// ---------------------------------------------------------------------------------------------

/// `hypergraph_rs.stats.dispatch_stat(kind, net, view, name)`: the stat `name` of `view`, a
/// `NodeStat`, `EdgeStat`, `DiNodeStat` or `DiEdgeStat` (`kind` is `"node"`, `"edge"`,
/// `"dinode"` or `"diedge"`). An unknown name raises `AttributeError`.
pub(crate) fn dispatch_stat<'py>(
    view: &Bound<'py, PyAny>,
    kind: &str,
    net: &Py<PyAny>,
    name: &str,
) -> PyResult<Bound<'py, PyAny>> {
    let py = view.py();
    py.import("hypergraph_rs.stats")?
        .call_method1("dispatch_stat", (kind, net.clone_ref(py), view, name))
}

/// A view's `__getattr__`: any name that is not an attribute is looked up as a stat, which is
/// how a stat registered with `nodestat_func` and its siblings is reached (XGI's
/// `IDView.__getattr__`). Dunder names are not stats: `hasattr(view, "__array__")` and the
/// other protocol probes get a plain `AttributeError`.
pub(crate) fn stat_getattr<'py>(
    view: &Bound<'py, PyAny>,
    kind: &str,
    net: &Py<PyAny>,
    name: &str,
) -> PyResult<Bound<'py, PyAny>> {
    if name.starts_with("__") && name.ends_with("__") {
        return Err(pyo3::exceptions::PyAttributeError::new_err(format!(
            "'{}' object has no attribute '{name}'",
            view.get_type().name()?
        )));
    }
    view_stat(view, kind, net, name)
}

/// The stat `name` of `view`, made on first access and kept in the view's `__dict__`, as XGI's
/// `IDView.__getattr__` and `_stat_property` keep it: `H.nodes.degree is H.nodes.degree`. A stat
/// is lazy, so a kept one still reads the network as it is when it is evaluated.
pub(crate) fn view_stat<'py>(
    view: &Bound<'py, PyAny>,
    kind: &str,
    net: &Py<PyAny>,
    name: &str,
) -> PyResult<Bound<'py, PyAny>> {
    let dict = view
        .getattr(pyo3::intern!(view.py(), "__dict__"))?
        .cast_into::<PyDict>()?;
    if let Some(stat) = dict.get_item(name)? {
        return Ok(stat);
    }
    let stat = dispatch_stat(view, kind, net, name)?;
    dict.set_item(name, &stat)?;
    Ok(stat)
}

/// The views a network keeps, `H.nodes` and `H.edges`, each made on first access: XGI's
/// `_nodeview` and `_edgeview`, so `H.nodes is H.nodes`, and the stats a view keeps last as long
/// as the network.
pub struct ViewCache<N, E> {
    pub nodes: Option<Py<N>>,
    pub edges: Option<Py<E>>,
}

impl<N, E> Default for ViewCache<N, E> {
    fn default() -> Self {
        Self {
            nodes: None,
            edges: None,
        }
    }
}

impl<N, E> ViewCache<N, E> {
    /// Reports both views to Python's garbage collector, for the network's `__traverse__`.
    pub fn traverse(&self, visit: &PyVisit<'_>) -> Result<(), PyTraverseError> {
        visit.call(&self.nodes)?;
        visit.call(&self.edges)
    }
}

/// The view a network keeps in the slot `get` reads and `set` fills, made by `make` on first
/// access. While the network is borrowed mutably (a method of it is running and has called back
/// into Python) the slot cannot be read or filled, and a new view is made and not kept.
pub(crate) fn kept_view<Net, V>(
    net: &Bound<'_, Net>,
    get: fn(&Net) -> &Option<Py<V>>,
    set: fn(&mut Net, Py<V>),
    make: impl FnOnce(Py<Net>) -> V,
) -> PyResult<Py<V>>
where
    Net: pyo3::PyClass<Frozen = pyo3::pyclass::boolean_struct::False>,
    V: pyo3::PyClass + Into<pyo3::PyClassInitializer<V>>,
{
    let py = net.py();
    if let Ok(n) = net.try_borrow() {
        if let Some(view) = get(&n) {
            return Ok(view.clone_ref(py));
        }
    }
    let view = Py::new(py, make(net.clone().unbind()))?;
    if let Ok(mut n) = net.try_borrow_mut() {
        set(&mut n, view.clone_ref(py));
    }
    Ok(view)
}

/// A network's `__getattr__` (`Hypergraph`, `DiHypergraph`): `net.<stat>` is the stat of
/// `net.nodes` or, failing that, of `net.edges`, as a function `f(node=None, *args, **kwargs)`;
/// any other name is an `AttributeError` naming the network (`network`) and its stat classes.
/// `symbol` is how the docstring of the function names the network (`H`, `DH`).
pub(crate) fn network_getattr<'py>(
    net: &Bound<'py, PyAny>,
    name: &str,
    network: &str,
    node_stat: &str,
    edge_stat: &str,
    symbol: &str,
) -> PyResult<Bound<'py, PyAny>> {
    if name.starts_with("__") && name.ends_with("__") {
        return Err(pyo3::exceptions::PyAttributeError::new_err(format!(
            "'{network}' object has no attribute '{name}'"
        )));
    }
    let py = net.py();
    py.import("hypergraph_rs.stats")?.call_method1(
        "_network_stat",
        (net, name, network, node_stat, edge_stat, symbol),
    )
}

/// `hypergraph_rs.stats.dispatch_many_stats(kind, net, view, stats)`: `view.multi(stats)`.
pub(crate) fn dispatch_many_stats<'py>(
    view: &Bound<'py, PyAny>,
    kind: &str,
    net: &Py<PyAny>,
    stats: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let py = view.py();
    py.import("hypergraph_rs.stats")?.call_method1(
        "dispatch_many_stats",
        (kind, net.clone_ref(py), view, stats),
    )
}

/// The comparison of `IDView.filterby` and `filterby_attr`, checked once before any value is
/// compared, as XGI's `if mode == "eq": ... else: raise ValueError(...)` chain is.
enum StatMode<'py> {
    Op(pyo3::basic::CompareOp),
    Between,
    Callable(Bound<'py, PyAny>),
}

impl<'py> StatMode<'py> {
    fn parse(mode: Option<Bound<'py, PyAny>>) -> PyResult<Self> {
        use pyo3::basic::CompareOp;
        let Some(mode) = mode else {
            return Ok(Self::Op(CompareOp::Eq));
        };
        if let Ok(s) = mode.cast::<PyString>() {
            match s.to_str()? {
                "eq" => return Ok(Self::Op(CompareOp::Eq)),
                "neq" => return Ok(Self::Op(CompareOp::Ne)),
                "lt" => return Ok(Self::Op(CompareOp::Lt)),
                "gt" => return Ok(Self::Op(CompareOp::Gt)),
                "leq" => return Ok(Self::Op(CompareOp::Le)),
                "geq" => return Ok(Self::Op(CompareOp::Ge)),
                "between" => return Ok(Self::Between),
                _ => {}
            }
        } else if mode.is_callable() {
            return Ok(Self::Callable(mode));
        }
        Err(PyValueError::new_err(format!(
            "Unrecognized mode {}. mode must be one of 'eq', 'neq', 'lt', 'gt', 'leq', 'geq', \
             or 'between'.",
            mode.str()?
        )))
    }

    /// `value <op> val`, `val[0] <= value <= val[1]`, or `mode(value, val)`.
    fn keeps(&self, value: &Bound<'py, PyAny>, val: &Bound<'py, PyAny>) -> PyResult<bool> {
        use pyo3::basic::CompareOp;
        match self {
            Self::Op(op) => value.rich_compare(val, *op)?.is_truthy(),
            Self::Between => {
                let lo = val.get_item(0)?;
                if !lo.rich_compare(value, CompareOp::Le)?.is_truthy()? {
                    return Ok(false);
                }
                let hi = val.get_item(1)?;
                value.rich_compare(&hi, CompareOp::Le)?.is_truthy()
            }
            Self::Callable(f) => f.call1((value, val))?.is_truthy(),
        }
    }
}

/// XGI's `IDView.filterby(stat, val, mode)` over `ids`, the (core id, Python id) pairs of
/// `view` in its order: `stat` is a stat object or the name of one (`AttributeError` if there
/// is no such stat), evaluated once with `asdict()`; the ids kept are those whose value passes
/// `mode`. With `skip_none`, an id whose value is `None` is never kept (`filterby_attr`).
pub(crate) fn filter_by_stat<'py>(
    view: &Bound<'py, PyAny>,
    ids: Vec<(String, Bound<'py, PyAny>)>,
    stat: &Bound<'py, PyAny>,
    val: &Bound<'py, PyAny>,
    mode: Option<Bound<'py, PyAny>>,
    skip_none: bool,
) -> PyResult<Vec<String>> {
    let py = view.py();
    let idstat = py.import("hypergraph_rs.stats")?.getattr("IDStat")?;
    let stat = if stat.is_instance(&idstat)? {
        stat.clone()
    } else {
        match py
            .import("builtins")?
            .getattr("getattr")?
            .call1((view, stat))
        {
            Ok(s) => s,
            Err(e) if e.is_instance_of::<pyo3::exceptions::PyAttributeError>(py) => {
                let err = pyo3::exceptions::PyAttributeError::new_err(format!(
                    "Statistic with name \"{}\" not found",
                    stat.str()?
                ));
                err.set_cause(py, Some(e));
                return Err(err);
            }
            Err(e) => return Err(e),
        }
    };
    let values = stat.call_method0("asdict")?;
    let mode = StatMode::parse(mode)?;
    let mut kept = Vec::new();
    for (core, obj) in ids {
        let value = values.get_item(&obj)?;
        if skip_none && value.is_none() {
            continue;
        }
        if mode.keeps(&value, val)? {
            kept.push(core);
        }
    }
    Ok(kept)
}

/// XGI's `IDView.filterby_attr(attr, val, mode, missing)`: `filterby` over the stat
/// `view.attrs(attr, missing)`, leaving out every id whose value is `None`.
pub(crate) fn filter_by_attr<'py>(
    view: &Bound<'py, PyAny>,
    ids: Vec<(String, Bound<'py, PyAny>)>,
    attr: &Bound<'py, PyAny>,
    val: &Bound<'py, PyAny>,
    mode: Option<Bound<'py, PyAny>>,
    missing: Option<Bound<'py, PyAny>>,
) -> PyResult<Vec<String>> {
    let py = view.py();
    let missing = missing.unwrap_or_else(|| py.None().into_bound(py));
    let stat = view.getattr("attrs")?.call1((attr, missing))?;
    filter_by_stat(view, ids, &stat, val, mode, true)
}

// ---------------------------------------------------------------------------------------------
// NodeView
// ---------------------------------------------------------------------------------------------

/// The `dtype` of a node view's `memberships`-like method: `None` and `dict` give a dict (`true`),
/// `list` a list (`false`), anything else raises `XGIError("Unrecognized dtype ...")`.
pub(crate) fn node_dtype_is_dict(
    py: Python<'_>,
    dtype: Option<&Bound<'_, PyAny>>,
) -> PyResult<bool> {
    match dtype {
        None => Ok(true),
        Some(d) if d.is_none() || d.is(py.get_type::<PyDict>()) => Ok(true),
        Some(d) if d.is(py.get_type::<PyList>()) => Ok(false),
        Some(d) => Err(crate::errors::xgi_error(format!(
            "Unrecognized dtype {}",
            d.str()?
        ))),
    }
}

#[pyclass(name = "NodeView", module = "hypergraph_rs.core.views", dict, weakref)]
pub struct PyNodeView {
    pub hg: Py<PyHypergraph>,
    /// `None` = the full node set (the `H.nodes` root view); `Some` = a filtered sub-view.
    pub ids: Option<Vec<String>>,
}

impl PyNodeView {
    fn effective_ids(&self, hg: &PyHypergraph) -> Vec<String> {
        self.ids.clone().unwrap_or_else(|| hg.inner.node_ids())
    }

    /// The view of this view's network over `ids`, in the network's order (see
    /// [`network_order`]); a network's own view is already in it.
    fn sub(&self, py: Python<'_>, ids: Vec<String>) -> PyNodeView {
        let ids = match self.ids {
            Some(_) => network_order(ids, self.hg.borrow(py).inner.node_ids()),
            None => ids,
        };
        PyNodeView {
            hg: self.hg.clone_ref(py),
            ids: Some(ids),
        }
    }

    /// The node stat `name` of this view.
    fn stat<'py>(slf: &Bound<'py, Self>, name: &str) -> PyResult<Bound<'py, PyAny>> {
        let net = slf.borrow().hg.clone_ref(slf.py()).into_any();
        view_stat(slf.as_any(), "node", &net, name)
    }

    /// The (core id, Python id) pairs of this view, in its order.
    fn id_pairs<'py>(slf: &Bound<'py, Self>) -> Vec<(String, Bound<'py, PyAny>)> {
        let py = slf.py();
        let this = slf.borrow();
        let hg = this.hg.borrow(py);
        this.effective_ids(&hg)
            .into_iter()
            .filter_map(|c| hg.node_ids.get_obj(py, &c).map(|o| (c, o)))
            .collect()
    }
}

#[pymethods]
impl PyNodeView {
    /// XGI's `NodeView(H, bunch=None)`: the nodes of `H`, or those in `bunch`, in its order (see
    /// [`bunch_core_ids`]). `H` is a `Hypergraph` or a `SimplicialComplex`.
    #[new]
    #[pyo3(signature = (H, bunch=None))]
    #[allow(non_snake_case)]
    fn py_new(
        py: Python<'_>,
        H: Py<PyHypergraph>,
        bunch: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<Self> {
        let ids = match bunch.filter(|b| !b.is_none()) {
            None => None,
            Some(b) => {
                let hg = H.borrow(py);
                Some(bunch_core_ids(py, &hg.node_ids, || hg.inner.node_ids(), b)?)
            }
        };
        Ok(PyNodeView { hg: H, ids })
    }

    /// See [`view_reduce`].
    fn __reduce__<'py>(
        slf: &Bound<'py, Self>,
    ) -> PyResult<(Bound<'py, PyAny>, Bound<'py, PyTuple>)> {
        let net = slf.borrow().hg.bind(slf.py()).clone().into_any();
        let ids = slf
            .borrow()
            .ids
            .is_some()
            .then(|| Self::id_pairs(slf).into_iter().map(|(_, o)| o).collect());
        view_reduce(slf.as_any(), net, "nodes", ids)
    }

    /// Reports the network this view reads to Python's garbage collector, so a cycle through the
    /// view (`H["v"] = H.nodes`) is collected. The network's `__clear__` breaks such a cycle.
    fn __traverse__(&self, visit: PyVisit<'_>) -> Result<(), PyTraverseError> {
        visit.call(&self.hg)
    }

    fn __repr__(slf: &Bound<'_, Self>) -> PyResult<String> {
        id_view_repr(slf.as_any())
    }

    fn __str__(slf: &Bound<'_, Self>) -> PyResult<String> {
        id_view_str(slf.as_any())
    }

    fn __len__(&self, py: Python<'_>) -> usize {
        let hg = self.hg.borrow(py);
        self.effective_ids(&hg).len()
    }

    fn __iter__(&self, py: Python<'_>) -> PyResult<Py<pyo3::types::PyIterator>> {
        let hg = self.hg.borrow(py);
        let items: Vec<Py<PyAny>> = self
            .effective_ids(&hg)
            .iter()
            .filter_map(|c| hg.node_ids.get_obj(py, c).map(|o| o.unbind()))
            .collect();
        drop(hg);
        Ok(PyList::new(py, items)?.into_any().try_iter()?.unbind())
    }

    fn __contains__(&self, py: Python<'_>, n: &Bound<'_, PyAny>) -> bool {
        let hg = self.hg.borrow(py);
        match hg.node_ids.get_key(n) {
            Ok(Some(core)) => match &self.ids {
                None => hg.inner.has_node(&core),
                Some(ids) => ids.contains(&core),
            },
            _ => false,
        }
    }

    fn __bool__(&self, py: Python<'_>) -> bool {
        self.__len__(py) > 0
    }

    fn __getitem__(&self, py: Python<'_>, n: &Bound<'_, PyAny>) -> PyResult<Py<PyDict>> {
        let hg = self.hg.borrow(py);
        let repr = crate::errors::id_str(n);
        let core = hg
            .node_ids
            .get_key(n)?
            .filter(|c| self.ids.as_ref().is_none_or(|ids| ids.contains(c)))
            .ok_or_else(|| crate::errors::not_in_view(&repr))?;
        // XGI's `self._id_attr[id]`: the stored dict itself, so a write to it is a write to
        // the network.
        match hg.inner.node_attrs(&core) {
            Some(a) => Ok(a.dict(py).clone().unbind()),
            None => Err(crate::errors::not_in_view(&repr)),
        }
    }

    /// `H.nodes(bunch)` — a view scoped to `bunch`, IDs ordered by the GLOBAL node order
    /// (views.py `from_view`: `[i for i in view._id_dict if i in bunch]`, not `bunch`'s own
    /// order). Every item of `bunch` must be a currently-known node id or this raises
    /// `IDNotFound` (views.py:512-545: `wrong = bunch - all_ids`).
    fn __call__(&self, py: Python<'_>, bunch: &Bound<'_, PyAny>) -> PyResult<PyNodeView> {
        let hg = self.hg.borrow(py);
        let items: Vec<Bound<'_, PyAny>> = bunch.try_iter()?.collect::<PyResult<_>>()?;
        let mut wanted: std::collections::HashSet<String> = std::collections::HashSet::new();
        for item in &items {
            match hg.node_ids.get_key(item)? {
                Some(core) => {
                    wanted.insert(core);
                }
                None => {
                    let all = hg
                        .inner
                        .node_ids()
                        .iter()
                        .filter_map(|c| hg.node_ids.get_obj(py, c))
                        .collect();
                    return Err(crate::errors::ids_not_in_hypergraph(py, &items, all));
                }
            }
        }
        let ids: Vec<String> = hg
            .inner
            .node_ids()
            .into_iter()
            .filter(|i| wanted.contains(i))
            .collect();
        drop(hg);
        Ok(self.sub(py, ids))
    }

    /// `View.from_view(view, bunch=None)` (views.py:512-545) — reachable as an instance method
    /// (`H.edges.from_view(H.edges, bunch=[...])`, matching the oracle test's call shape) even
    /// though XGI declares it a `@classmethod`; `self` is unused.
    #[pyo3(signature = (view, bunch=None))]
    // XGI API-surface constraint: `from_view` is a deliberate port of XGI's Python-facing
    // classmethod name (views.py:512-545); renaming would break conformance.
    #[allow(clippy::wrong_self_convention)]
    fn from_view(
        &self,
        py: Python<'_>,
        view: PyRef<'_, PyNodeView>,
        bunch: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<PyNodeView> {
        match bunch {
            Some(b) => view.__call__(py, b),
            None => Ok(PyNodeView {
                hg: view.hg.clone_ref(py),
                ids: None,
            }),
        }
    }

    #[getter]
    fn ids(&self, py: Python<'_>) -> PyResult<Py<PySet>> {
        let hg = self.hg.borrow(py);
        let set = PySet::empty(py)?;
        for c in self.effective_ids(&hg) {
            if let Some(o) = hg.node_ids.get_obj(py, &c) {
                set.add(o)?;
            }
        }
        Ok(set.unbind())
    }

    /// `H.nodes.memberships(n=None, dtype=dict)` -> a SET of edge ids for `n`, or, when `n` is
    /// omitted, the sets of all nodes in this view as a dict (`dtype=dict`, the default) or a list
    /// in view order (`dtype=list`). Anything else raises `XGIError`.
    #[pyo3(signature = (n=None, dtype=None))]
    fn memberships(
        &self,
        py: Python<'_>,
        n: Option<&Bound<'_, PyAny>>,
        dtype: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<Py<PyAny>> {
        let hg = self.hg.borrow(py);
        match n {
            Some(n) => {
                let repr = crate::errors::id_str(n);
                let core = hg.node_ids.get_key(n)?.ok_or_else(|| id_not_found(&repr))?;
                let set = PySet::empty(py)?;
                for e in hg.inner.memberships(&core).unwrap_or_default() {
                    if let Some(o) = hg.edge_ids.get_obj(py, &e) {
                        set.add(o)?;
                    }
                }
                Ok(xgi_view_copy(set.into_any())?.unbind())
            }
            None => {
                let as_dict = node_dtype_is_dict(py, dtype)?;
                let d = PyDict::new(py);
                for nid in self.effective_ids(&hg) {
                    let Some(obj) = hg.node_ids.get_obj(py, &nid) else {
                        continue;
                    };
                    let set = PySet::empty(py)?;
                    for e in hg.inner.memberships(&nid).unwrap_or_default() {
                        if let Some(o) = hg.edge_ids.get_obj(py, &e) {
                            set.add(o)?;
                        }
                    }
                    d.set_item(obj, xgi_view_copy(set.into_any())?)?;
                }
                if as_dict {
                    Ok(d.into_any().unbind())
                } else {
                    Ok(d.values().into_any().unbind())
                }
            }
        }
    }

    /// `H.nodes.neighbors(idx, s=1)`: the nodes that share at least `s` edges with `idx` (at least
    /// one, whatever `s` is), as a set built as XGI builds it (views.py:390-432).
    #[pyo3(signature = (idx, s=1))]
    fn neighbors<'py>(
        &self,
        py: Python<'py>,
        idx: &Bound<'py, PyAny>,
        s: i64,
    ) -> PyResult<Bound<'py, PyAny>> {
        let hg = self.hg.borrow(py);
        let repr = crate::errors::id_str(idx);
        let core = hg
            .node_ids
            .get_key(idx)?
            .ok_or_else(|| id_not_found(&repr))?;
        let net = &hg.inner;
        xgi_neighbors(
            idx,
            &core,
            &hg.node_ids,
            &hg.edge_ids,
            |n| net.memberships(n).unwrap_or_default(),
            |e| net.members(e).unwrap_or_default(),
            s,
        )
    }

    /// `H.nodes.lookup(neighbors)`: the nodes of the network whose edges are exactly
    /// `set(neighbors)`, in network order, whatever this view filters, as XGI's `IDView.lookup`
    /// reads the whole network (views.py:541-584).
    fn lookup(&self, py: Python<'_>, neighbors: &Bound<'_, PyAny>) -> PyResult<PyNodeView> {
        let sought = lookup_set(neighbors)?;
        let hg = self.hg.borrow(py);
        let ids = match lookup_keys(&sought, &hg.edge_ids)? {
            None => Vec::new(),
            Some(sought) => hg
                .inner
                .node_ids()
                .into_iter()
                .filter(|n| {
                    let mut mem = hg.inner.memberships(n).unwrap_or_default();
                    mem.sort();
                    mem.dedup();
                    mem == sought
                })
                .collect(),
        };
        drop(hg);
        Ok(self.sub(py, ids))
    }

    /// `H.nodes.multi(names)`: several stats side by side, a `MultiNodeStat` (XGI's
    /// `IDView.multi`). Each entry is a stat name or a `NodeStat`.
    fn multi<'py>(
        slf: &Bound<'py, Self>,
        names: &Bound<'py, PyAny>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let net = slf.borrow().hg.clone_ref(slf.py()).into_any();
        dispatch_many_stats(slf.as_any(), "node", &net, names)
    }

    /// A stat registered with `nodestat_func`, looked up by name (XGI's `IDView.__getattr__`).
    fn __getattr__<'py>(slf: &Bound<'py, Self>, name: &str) -> PyResult<Bound<'py, PyAny>> {
        let net = slf.borrow().hg.clone_ref(slf.py()).into_any();
        stat_getattr(slf.as_any(), "node", &net, name)
    }

    /// `H.nodes.attrs`: each node's attribute dict; `H.nodes.attrs("color", missing=0)` one
    /// attribute. The node stats below are `hypergraph_rs.stats.nodestats`, as XGI's
    /// `NodeView` exposes `xgi.stats.nodestats`.
    #[getter]
    fn attrs<'py>(slf: &Bound<'py, Self>) -> PyResult<Bound<'py, PyAny>> {
        Self::stat(slf, "attrs")
    }

    #[getter]
    fn degree<'py>(slf: &Bound<'py, Self>) -> PyResult<Bound<'py, PyAny>> {
        Self::stat(slf, "degree")
    }

    #[getter]
    fn average_neighbor_degree<'py>(slf: &Bound<'py, Self>) -> PyResult<Bound<'py, PyAny>> {
        Self::stat(slf, "average_neighbor_degree")
    }

    #[getter]
    fn clustering_coefficient<'py>(slf: &Bound<'py, Self>) -> PyResult<Bound<'py, PyAny>> {
        Self::stat(slf, "clustering_coefficient")
    }

    #[getter]
    fn local_clustering_coefficient<'py>(slf: &Bound<'py, Self>) -> PyResult<Bound<'py, PyAny>> {
        Self::stat(slf, "local_clustering_coefficient")
    }

    #[getter]
    fn two_node_clustering_coefficient<'py>(slf: &Bound<'py, Self>) -> PyResult<Bound<'py, PyAny>> {
        Self::stat(slf, "two_node_clustering_coefficient")
    }

    #[getter]
    fn clique_eigenvector_centrality<'py>(slf: &Bound<'py, Self>) -> PyResult<Bound<'py, PyAny>> {
        Self::stat(slf, "clique_eigenvector_centrality")
    }

    #[getter]
    fn h_eigenvector_centrality<'py>(slf: &Bound<'py, Self>) -> PyResult<Bound<'py, PyAny>> {
        Self::stat(slf, "h_eigenvector_centrality")
    }

    #[getter]
    fn z_eigenvector_centrality<'py>(slf: &Bound<'py, Self>) -> PyResult<Bound<'py, PyAny>> {
        Self::stat(slf, "z_eigenvector_centrality")
    }

    #[getter]
    fn node_edge_centrality<'py>(slf: &Bound<'py, Self>) -> PyResult<Bound<'py, PyAny>> {
        Self::stat(slf, "node_edge_centrality")
    }

    #[getter]
    fn katz_centrality<'py>(slf: &Bound<'py, Self>) -> PyResult<Bound<'py, PyAny>> {
        Self::stat(slf, "katz_centrality")
    }

    #[getter]
    fn local_simplicial_fraction<'py>(slf: &Bound<'py, Self>) -> PyResult<Bound<'py, PyAny>> {
        Self::stat(slf, "local_simplicial_fraction")
    }

    #[getter]
    fn local_edit_simpliciality<'py>(slf: &Bound<'py, Self>) -> PyResult<Bound<'py, PyAny>> {
        Self::stat(slf, "local_edit_simpliciality")
    }

    #[getter]
    fn local_face_edit_simpliciality<'py>(slf: &Bound<'py, Self>) -> PyResult<Bound<'py, PyAny>> {
        Self::stat(slf, "local_face_edit_simpliciality")
    }

    /// `H.nodes.pos`: the node attribute `"pos"`, `None` for a node without one.
    #[getter]
    fn pos<'py>(slf: &Bound<'py, Self>) -> PyResult<Bound<'py, PyAny>> {
        Self::stat(slf, "pos")
    }

    /// `H.nodes.isolates(ignore_singletons=False)`: this view's nodes in no edge; with
    /// `ignore_singletons=True`, the network's nodes in no edge of two or more nodes, whatever this
    /// view filters. XGI's `NodeView.isolates` (views.py:722-757).
    #[pyo3(signature = (ignore_singletons=false))]
    fn isolates(&self, py: Python<'_>, ignore_singletons: bool) -> PyNodeView {
        let hg = self.hg.borrow(py);
        let full = hg.inner.nodes();
        let ids: Vec<String> = if ignore_singletons {
            // XGI reads the whole network here (views.py:748-755), whatever this view filters.
            full.isolates_ignoring_singletons().ids().to_vec()
        } else {
            // XGI's `self.filterby("degree", 0)`: this view's isolates.
            let isolates: std::collections::HashSet<String> =
                full.isolates().ids().iter().cloned().collect();
            self.effective_ids(&hg)
                .into_iter()
                .filter(|i| isolates.contains(i))
                .collect()
        };
        drop(hg);
        self.sub(py, ids)
    }

    /// `H.nodes.duplicate_groups()`: groups of nodes with the same edge memberships. Like XGI,
    /// groups the whole network whatever this view filters, one view per group.
    fn duplicate_groups(&self, py: Python<'_>) -> Vec<PyNodeView> {
        let groups = self.hg.borrow(py).inner.nodes().duplicate_groups();
        groups.into_iter().map(|g| self.sub(py, g)).collect()
    }

    /// `H.nodes.duplicates()`: in each group of [`Self::duplicate_groups`], the nodes after the
    /// first by Python's `sorted` (the order they were added when they do not compare), in network
    /// order, whatever this view filters. XGI's `IDView.duplicates` (views.py:484-539).
    fn duplicates(&self, py: Python<'_>) -> PyResult<PyNodeView> {
        let hg = self.hg.borrow(py);
        let groups = hg.inner.nodes().duplicate_groups();
        let ids = xgi_duplicates(py, groups, &hg.node_ids, hg.inner.node_ids())?;
        drop(hg);
        Ok(self.sub(py, ids))
    }

    /// `H.nodes.filterby(stat, val, mode="eq")`: the nodes whose value of `stat` (a `NodeStat` or
    /// the name of one) passes `mode` (`"eq"`, `"neq"`, `"lt"`, `"gt"`, `"leq"`, `"geq"`,
    /// `"between"`, or a callable `mode(value, val)`). XGI's `IDView.filterby`.
    #[pyo3(signature = (stat, val, mode=None), text_signature = "($self, stat, val, mode='eq')")]
    fn filterby<'py>(
        slf: &Bound<'py, Self>,
        stat: &Bound<'py, PyAny>,
        val: &Bound<'py, PyAny>,
        mode: Option<Bound<'py, PyAny>>,
    ) -> PyResult<PyNodeView> {
        let ids = Self::id_pairs(slf);
        let kept = filter_by_stat(slf.as_any(), ids, stat, val, mode, false)?;
        Ok(slf.borrow().sub(slf.py(), kept))
    }

    /// `H.nodes.filterby_attr(attr, val, mode="eq", missing=None)`: `filterby` over
    /// `attrs(attr, missing)`, leaving out the nodes whose value is `None`. XGI's
    /// `IDView.filterby_attr`.
    #[pyo3(
        signature = (attr, val, mode=None, missing=None),
        text_signature = "($self, attr, val, mode='eq', missing=None)"
    )]
    fn filterby_attr<'py>(
        slf: &Bound<'py, Self>,
        attr: &Bound<'py, PyAny>,
        val: &Bound<'py, PyAny>,
        mode: Option<Bound<'py, PyAny>>,
        missing: Option<Bound<'py, PyAny>>,
    ) -> PyResult<PyNodeView> {
        let ids = Self::id_pairs(slf);
        let kept = filter_by_attr(slf.as_any(), ids, attr, val, mode, missing)?;
        Ok(slf.borrow().sub(slf.py(), kept))
    }
}

// ---------------------------------------------------------------------------------------------
// EdgeView
// ---------------------------------------------------------------------------------------------

#[pyclass(name = "EdgeView", module = "hypergraph_rs.core.views", dict, weakref)]
pub struct PyEdgeView {
    pub hg: Py<PyHypergraph>,
    /// `None` = the full edge set (the `H.edges` root view); `Some` = a filtered sub-view.
    pub ids: Option<Vec<String>>,
}

impl PyEdgeView {
    fn effective_ids(&self, hg: &PyHypergraph) -> Vec<String> {
        self.ids.clone().unwrap_or_else(|| hg.inner.edge_ids())
    }

    /// The view of this view's network over `ids`, in the network's order (see
    /// [`network_order`]); a network's own view is already in it.
    fn sub(&self, py: Python<'_>, ids: Vec<String>) -> PyEdgeView {
        let ids = match self.ids {
            Some(_) => network_order(ids, self.hg.borrow(py).inner.edge_ids()),
            None => ids,
        };
        PyEdgeView {
            hg: self.hg.clone_ref(py),
            ids: Some(ids),
        }
    }

    /// The edge stat `name` of this view.
    fn stat<'py>(slf: &Bound<'py, Self>, name: &str) -> PyResult<Bound<'py, PyAny>> {
        let net = slf.borrow().hg.clone_ref(slf.py()).into_any();
        view_stat(slf.as_any(), "edge", &net, name)
    }

    /// The (core id, Python id) pairs of this view, in its order.
    fn id_pairs<'py>(slf: &Bound<'py, Self>) -> Vec<(String, Bound<'py, PyAny>)> {
        let py = slf.py();
        let this = slf.borrow();
        let hg = this.hg.borrow(py);
        this.effective_ids(&hg)
            .into_iter()
            .filter_map(|c| hg.edge_ids.get_obj(py, &c).map(|o| (c, o)))
            .collect()
    }

    /// Intersect a core-view filter result (computed over ALL edges) with this view's current
    /// scope.
    fn narrow(&self, hg: &PyHypergraph, filtered: Vec<String>) -> Vec<String> {
        let keep: std::collections::HashSet<String> = filtered.into_iter().collect();
        let scope = self.effective_ids(hg);
        scope.into_iter().filter(|i| keep.contains(i)).collect()
    }

    /// `true` for `dict` (and for no `dtype`, XGI 1.x's default), `false` for `list`; anything
    /// else raises `XGIError("Unrecognized dtype ...")`.
    pub(crate) fn dtype_is_valid(
        py: Python<'_>,
        dtype: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<bool> {
        match dtype {
            None => Ok(true),
            Some(d) => {
                if d.is(py.get_type::<PyDict>()) {
                    Ok(true)
                } else if d.is(py.get_type::<PyList>()) {
                    Ok(false)
                } else {
                    Err(crate::errors::xgi_error(format!(
                        "Unrecognized dtype {}",
                        d.repr()?
                    )))
                }
            }
        }
    }
}

#[pymethods]
impl PyEdgeView {
    /// XGI's `EdgeView(H, bunch=None)`: the edges of `H`, or those in `bunch`, in its order (see
    /// [`bunch_core_ids`]). `H` is a `Hypergraph` or a `SimplicialComplex`.
    #[new]
    #[pyo3(signature = (H, bunch=None))]
    #[allow(non_snake_case)]
    fn py_new(
        py: Python<'_>,
        H: Py<PyHypergraph>,
        bunch: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<Self> {
        let ids = match bunch.filter(|b| !b.is_none()) {
            None => None,
            Some(b) => {
                let hg = H.borrow(py);
                Some(bunch_core_ids(py, &hg.edge_ids, || hg.inner.edge_ids(), b)?)
            }
        };
        Ok(PyEdgeView { hg: H, ids })
    }

    /// See [`view_reduce`].
    fn __reduce__<'py>(
        slf: &Bound<'py, Self>,
    ) -> PyResult<(Bound<'py, PyAny>, Bound<'py, PyTuple>)> {
        let net = slf.borrow().hg.bind(slf.py()).clone().into_any();
        let ids = slf
            .borrow()
            .ids
            .is_some()
            .then(|| Self::id_pairs(slf).into_iter().map(|(_, o)| o).collect());
        view_reduce(slf.as_any(), net, "edges", ids)
    }

    /// Reports the network this view reads to Python's garbage collector, so a cycle through the
    /// view (`H["v"] = H.nodes`) is collected. The network's `__clear__` breaks such a cycle.
    fn __traverse__(&self, visit: PyVisit<'_>) -> Result<(), PyTraverseError> {
        visit.call(&self.hg)
    }

    fn __repr__(slf: &Bound<'_, Self>) -> PyResult<String> {
        id_view_repr(slf.as_any())
    }

    fn __str__(slf: &Bound<'_, Self>) -> PyResult<String> {
        id_view_str(slf.as_any())
    }

    fn __len__(&self, py: Python<'_>) -> usize {
        let hg = self.hg.borrow(py);
        self.effective_ids(&hg).len()
    }

    fn __iter__(&self, py: Python<'_>) -> PyResult<Py<pyo3::types::PyIterator>> {
        let hg = self.hg.borrow(py);
        let items: Vec<Py<PyAny>> = self
            .effective_ids(&hg)
            .iter()
            .filter_map(|c| hg.edge_ids.get_obj(py, c).map(|o| o.unbind()))
            .collect();
        drop(hg);
        Ok(PyList::new(py, items)?.into_any().try_iter()?.unbind())
    }

    fn __contains__(&self, py: Python<'_>, e: &Bound<'_, PyAny>) -> bool {
        let hg = self.hg.borrow(py);
        match hg.edge_ids.get_key(e) {
            Ok(Some(core)) => match &self.ids {
                None => hg.inner.has_edge(&core),
                Some(ids) => ids.contains(&core),
            },
            _ => false,
        }
    }

    fn __bool__(&self, py: Python<'_>) -> bool {
        self.__len__(py) > 0
    }

    /// `H.edges[e]` -> attribute dict.
    fn __getitem__(&self, py: Python<'_>, e: &Bound<'_, PyAny>) -> PyResult<Py<PyDict>> {
        let hg = self.hg.borrow(py);
        let repr = crate::errors::id_str(e);
        let core = hg
            .edge_ids
            .get_key(e)?
            .filter(|c| self.ids.as_ref().is_none_or(|ids| ids.contains(c)))
            .ok_or_else(|| crate::errors::not_in_view(&repr))?;
        // XGI's `self._id_attr[id]`: the stored dict itself, so a write to it is a write to
        // the network.
        match hg.inner.edge_attrs(&core) {
            Some(a) => Ok(a.dict(py).clone().unbind()),
            None => Err(crate::errors::not_in_view(&repr)),
        }
    }

    /// `H.edges(bunch)` — see `PyNodeView::__call__`.
    fn __call__(&self, py: Python<'_>, bunch: &Bound<'_, PyAny>) -> PyResult<PyEdgeView> {
        let hg = self.hg.borrow(py);
        let items: Vec<Bound<'_, PyAny>> = bunch.try_iter()?.collect::<PyResult<_>>()?;
        let mut wanted: std::collections::HashSet<String> = std::collections::HashSet::new();
        for item in &items {
            match hg.edge_ids.get_key(item)? {
                Some(core) => {
                    wanted.insert(core);
                }
                None => {
                    let all = hg
                        .inner
                        .edge_ids()
                        .iter()
                        .filter_map(|c| hg.edge_ids.get_obj(py, c))
                        .collect();
                    return Err(crate::errors::ids_not_in_hypergraph(py, &items, all));
                }
            }
        }
        let ids: Vec<String> = hg
            .inner
            .edge_ids()
            .into_iter()
            .filter(|i| wanted.contains(i))
            .collect();
        drop(hg);
        Ok(self.sub(py, ids))
    }

    #[pyo3(signature = (view, bunch=None))]
    // XGI API-surface constraint: `from_view` is a deliberate port of XGI's Python-facing
    // classmethod name (views.py:512-545); renaming would break conformance.
    #[allow(clippy::wrong_self_convention)]
    fn from_view(
        &self,
        py: Python<'_>,
        view: PyRef<'_, PyEdgeView>,
        bunch: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<PyEdgeView> {
        match bunch {
            Some(b) => view.__call__(py, b),
            None => Ok(PyEdgeView {
                hg: view.hg.clone_ref(py),
                ids: None,
            }),
        }
    }

    #[getter]
    fn ids(&self, py: Python<'_>) -> PyResult<Py<PySet>> {
        let hg = self.hg.borrow(py);
        let set = PySet::empty(py)?;
        for c in self.effective_ids(&hg) {
            if let Some(o) = hg.edge_ids.get_obj(py, &c) {
                set.add(o)?;
            }
        }
        Ok(set.unbind())
    }

    /// `H.edges.neighbors(idx, s=1)`: the edges that share at least `s` members with `idx` (at
    /// least one, whatever `s` is), as a set built as XGI builds it (views.py:390-432).
    #[pyo3(signature = (idx, s=1))]
    fn neighbors<'py>(
        &self,
        py: Python<'py>,
        idx: &Bound<'py, PyAny>,
        s: i64,
    ) -> PyResult<Bound<'py, PyAny>> {
        let hg = self.hg.borrow(py);
        let repr = crate::errors::id_str(idx);
        let core = hg
            .edge_ids
            .get_key(idx)?
            .ok_or_else(|| id_not_found(&repr))?;
        let net = &hg.inner;
        xgi_neighbors(
            idx,
            &core,
            &hg.edge_ids,
            &hg.node_ids,
            |e| net.members(e).unwrap_or_default(),
            |n| net.memberships(n).unwrap_or_default(),
            s,
        )
    }

    /// `H.edges.lookup(neighbors)`: the edges of the network whose members are exactly
    /// `set(neighbors)`, in network order, whatever this view filters, as XGI's `IDView.lookup`
    /// reads the whole network (views.py:541-584).
    fn lookup(&self, py: Python<'_>, neighbors: &Bound<'_, PyAny>) -> PyResult<PyEdgeView> {
        let sought = lookup_set(neighbors)?;
        let hg = self.hg.borrow(py);
        let ids = match lookup_keys(&sought, &hg.node_ids)? {
            None => Vec::new(),
            Some(sought) => hg
                .inner
                .edge_ids()
                .into_iter()
                .filter(|e| {
                    let mut mem = hg.inner.members(e).unwrap_or_default();
                    mem.sort();
                    mem.dedup();
                    mem == sought
                })
                .collect(),
        };
        drop(hg);
        Ok(self.sub(py, ids))
    }

    /// `H.edges.members(e=None, dtype=dict)` (XGI 1.1 `views.py:799`).
    #[pyo3(signature = (e=None, dtype=None))]
    pub(crate) fn members(
        &self,
        py: Python<'_>,
        e: Option<&Bound<'_, PyAny>>,
        dtype: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<Py<PyAny>> {
        let frozen = crate::hypergraph::is_complex(self.hg.bind(py).as_any());
        let hg = self.hg.borrow(py);
        match e {
            Some(e) => {
                let repr = crate::errors::id_str(e);
                let core = hg
                    .edge_ids
                    .get_key(e)?
                    .ok_or_else(|| crate::errors::not_in_this_view(&repr))?;
                if !self.effective_ids(&hg).contains(&core) {
                    return Err(crate::errors::not_in_this_view(&repr));
                }
                Ok(xgi_view_copy(hg.member_set(py, &core, frozen)?)?.unbind())
            }
            None => {
                let is_dict = Self::dtype_is_valid(py, dtype)?;
                if is_dict {
                    let d = PyDict::new(py);
                    for eid in self.effective_ids(&hg) {
                        let Some(obj) = hg.edge_ids.get_obj(py, &eid) else {
                            continue;
                        };
                        d.set_item(obj, xgi_view_copy(hg.member_set(py, &eid, frozen)?)?)?;
                    }
                    Ok(d.into_any().unbind())
                } else {
                    let list = PyList::empty(py);
                    for eid in self.effective_ids(&hg) {
                        list.append(xgi_view_copy(hg.member_set(py, &eid, frozen)?)?)?;
                    }
                    Ok(list.into_any().unbind())
                }
            }
        }
    }

    /// `H.edges.multi(names)`: several stats side by side, a `MultiEdgeStat` (XGI's
    /// `IDView.multi`). Each entry is a stat name or an `EdgeStat`.
    fn multi<'py>(
        slf: &Bound<'py, Self>,
        names: &Bound<'py, PyAny>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let net = slf.borrow().hg.clone_ref(slf.py()).into_any();
        dispatch_many_stats(slf.as_any(), "edge", &net, names)
    }

    /// A stat registered with `edgestat_func`, looked up by name (XGI's `IDView.__getattr__`).
    fn __getattr__<'py>(slf: &Bound<'py, Self>, name: &str) -> PyResult<Bound<'py, PyAny>> {
        let net = slf.borrow().hg.clone_ref(slf.py()).into_any();
        stat_getattr(slf.as_any(), "edge", &net, name)
    }

    /// `H.edges.attrs`: each edge's attribute dict; `H.edges.attrs("color", missing=0)` one
    /// attribute. The edge stats are `hypergraph_rs.stats.edgestats`.
    #[getter]
    fn attrs<'py>(slf: &Bound<'py, Self>) -> PyResult<Bound<'py, PyAny>> {
        Self::stat(slf, "attrs")
    }

    #[getter]
    fn order<'py>(slf: &Bound<'py, Self>) -> PyResult<Bound<'py, PyAny>> {
        Self::stat(slf, "order")
    }

    #[getter]
    fn size<'py>(slf: &Bound<'py, Self>) -> PyResult<Bound<'py, PyAny>> {
        Self::stat(slf, "size")
    }

    #[getter]
    fn node_edge_centrality<'py>(slf: &Bound<'py, Self>) -> PyResult<Bound<'py, PyAny>> {
        Self::stat(slf, "node_edge_centrality")
    }

    /// Sub-view of size-1 edges. XGI parity: `H.edges.singletons()`.
    fn singletons(&self, py: Python<'_>) -> PyEdgeView {
        let hg = self.hg.borrow(py);
        let filtered = hg.inner.edges().singletons().ids().to_vec();
        let ids = self.narrow(&hg, filtered);
        drop(hg);
        self.sub(py, ids)
    }

    /// Sub-view of size-0 edges. XGI parity: `H.edges.empty()`.
    fn empty(&self, py: Python<'_>) -> PyEdgeView {
        let hg = self.hg.borrow(py);
        let filtered = hg.inner.edges().empty().ids().to_vec();
        let ids = self.narrow(&hg, filtered);
        drop(hg);
        self.sub(py, ids)
    }

    #[pyo3(signature = (val, mode="eq".to_string()))]
    fn filterby_size(&self, py: Python<'_>, val: usize, mode: String) -> PyResult<PyEdgeView> {
        let m = parse_mode(&mode)?;
        let hg = self.hg.borrow(py);
        let filtered = hg.inner.edges().filterby_size(val, m).ids().to_vec();
        let ids = self.narrow(&hg, filtered);
        drop(hg);
        Ok(self.sub(py, ids))
    }

    #[pyo3(signature = (val, mode="eq".to_string()))]
    fn filterby_order(&self, py: Python<'_>, val: usize, mode: String) -> PyResult<PyEdgeView> {
        let m = parse_mode(&mode)?;
        let hg = self.hg.borrow(py);
        let filtered = hg.inner.edges().filterby_order(val, m).ids().to_vec();
        let ids = self.narrow(&hg, filtered);
        drop(hg);
        Ok(self.sub(py, ids))
    }

    /// `H.edges.filterby(stat, val, mode="eq")`: the edges whose value of `stat` (an `EdgeStat`
    /// or the name of one) passes `mode`. XGI's `IDView.filterby`; see `NodeView.filterby`.
    #[pyo3(signature = (stat, val, mode=None), text_signature = "($self, stat, val, mode='eq')")]
    fn filterby<'py>(
        slf: &Bound<'py, Self>,
        stat: &Bound<'py, PyAny>,
        val: &Bound<'py, PyAny>,
        mode: Option<Bound<'py, PyAny>>,
    ) -> PyResult<PyEdgeView> {
        let ids = Self::id_pairs(slf);
        let kept = filter_by_stat(slf.as_any(), ids, stat, val, mode, false)?;
        Ok(slf.borrow().sub(slf.py(), kept))
    }

    /// `H.edges.filterby_attr(attr, val, mode="eq", missing=None)`. XGI's
    /// `IDView.filterby_attr`; see `NodeView.filterby_attr`.
    #[pyo3(
        signature = (attr, val, mode=None, missing=None),
        text_signature = "($self, attr, val, mode='eq', missing=None)"
    )]
    fn filterby_attr<'py>(
        slf: &Bound<'py, Self>,
        attr: &Bound<'py, PyAny>,
        val: &Bound<'py, PyAny>,
        mode: Option<Bound<'py, PyAny>>,
        missing: Option<Bound<'py, PyAny>>,
    ) -> PyResult<PyEdgeView> {
        let ids = Self::id_pairs(slf);
        let kept = filter_by_attr(slf.as_any(), ids, attr, val, mode, missing)?;
        Ok(slf.borrow().sub(slf.py(), kept))
    }

    /// `H.edges.duplicate_groups()`: groups of edges with the same members. Like XGI, groups the
    /// whole network whatever this view filters, one view per group.
    fn duplicate_groups(&self, py: Python<'_>) -> Vec<PyEdgeView> {
        let groups = self.hg.borrow(py).inner.edges().duplicate_groups();
        groups.into_iter().map(|g| self.sub(py, g)).collect()
    }

    /// `H.edges.duplicates()`: in each group of [`Self::duplicate_groups`], the edges after the
    /// first by Python's `sorted` (the order they were added when they do not compare), in network
    /// order, whatever this view filters. XGI's `IDView.duplicates` (views.py:484-539).
    fn duplicates(&self, py: Python<'_>) -> PyResult<PyEdgeView> {
        let hg = self.hg.borrow(py);
        let groups = hg.inner.edges().duplicate_groups();
        let ids = xgi_duplicates(py, groups, &hg.edge_ids, hg.inner.edge_ids())?;
        drop(hg);
        Ok(self.sub(py, ids))
    }

    /// `H.edges.maximal(strict=False)`: the maximal edges of the network, in network order,
    /// whatever this view filters, as XGI's `EdgeView.maximal` reads the whole network
    /// (views.py:871-941). An empty edge is maximal only when no other edge holds it and more
    /// (`strict=True`: when it is the only edge); XGI raises `TypeError` on any empty edge (D91).
    #[pyo3(signature = (strict=false))]
    fn maximal(&self, py: Python<'_>, strict: bool) -> PyEdgeView {
        let hg = self.hg.borrow(py);
        let ids = hg.inner.edges().maximal(strict).ids().to_vec();
        drop(hg);
        self.sub(py, ids)
    }
}

pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyNodeView>()?;
    m.add_class::<PyEdgeView>()?;
    Ok(())
}
