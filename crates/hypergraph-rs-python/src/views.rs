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

use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;
use pyo3::types::{PyDict, PyList, PySet, PyString};
use serde_json::Value;

use hypergraph_rs::FilterMode;

use crate::errors::id_not_found;
use crate::hypergraph::PyHypergraph;
use crate::pyid::json_to_py;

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

/// `IDView.filterby`/`filterby_attr`'s `mode` — a string (`"eq"`/`"neq"`/`"lt"`/`"gt"`/`"leq"`/
/// `"geq"`/`"between"`) or an arbitrary callable `mode(value, val) -> bool` (views.py:289-364).
pub(crate) fn eval_mode(
    mode: &Bound<'_, PyAny>,
    value: &Bound<'_, PyAny>,
    target: &Bound<'_, PyAny>,
) -> PyResult<bool> {
    use pyo3::basic::CompareOp;
    if let Ok(s) = mode.cast::<PyString>() {
        let s = s.to_string_lossy();
        let op = match s.as_ref() {
            "eq" => CompareOp::Eq,
            "neq" => CompareOp::Ne,
            "lt" => CompareOp::Lt,
            "gt" => CompareOp::Gt,
            "leq" => CompareOp::Le,
            "geq" => CompareOp::Ge,
            "between" => {
                let lo = target.get_item(0)?;
                let hi = target.get_item(1)?;
                let ge_lo = value.rich_compare(&lo, CompareOp::Ge)?.is_truthy()?;
                let le_hi = value.rich_compare(&hi, CompareOp::Le)?.is_truthy()?;
                return Ok(ge_lo && le_hi);
            }
            other => {
                return Err(PyValueError::new_err(format!(
                    "Unrecognized mode {other}. mode must be one of 'eq', 'neq', 'lt', 'gt', \
                     'leq', 'geq', or 'between'."
                )))
            }
        };
        return value.rich_compare(target, op)?.is_truthy();
    }
    if mode.is_callable() {
        return mode.call1((value, target))?.is_truthy();
    }
    Err(PyValueError::new_err(
        "mode must be a string or a callable mode(value, val) -> bool",
    ))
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
    dispatch_stat(view, kind, net, name)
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

#[pyclass(name = "NodeView", module = "hypergraph_rs")]
pub struct PyNodeView {
    pub hg: Py<PyHypergraph>,
    /// `None` = the full node set (the `H.nodes` root view); `Some` = a filtered sub-view.
    pub ids: Option<Vec<String>>,
}

impl PyNodeView {
    fn effective_ids(&self, hg: &PyHypergraph) -> Vec<String> {
        self.ids.clone().unwrap_or_else(|| hg.inner.node_ids())
    }

    fn sub(&self, py: Python<'_>, ids: Vec<String>) -> PyNodeView {
        PyNodeView {
            hg: self.hg.clone_ref(py),
            ids: Some(ids),
        }
    }

    /// The node stat `name` of this view.
    fn stat<'py>(slf: &Bound<'py, Self>, name: &str) -> PyResult<Bound<'py, PyAny>> {
        let net = slf.borrow().hg.clone_ref(slf.py()).into_any();
        dispatch_stat(slf.as_any(), "node", &net, name)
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

    /// `H.nodes == H2.nodes` — XGI's `IDView` is a `Set`, so equality compares the ID sets
    /// (views.py: `IDView(Mapping, Set)`), not attrs.
    fn __eq__(&self, py: Python<'_>, other: &Bound<'_, PyAny>) -> PyResult<bool> {
        let Ok(other_view) = other.extract::<PyRef<PyNodeView>>() else {
            return Ok(false);
        };
        let hg1 = self.hg.borrow(py);
        let ids1 = hg1.node_ids.clone_via_py(py);
        let a = reprs_of(py, ids1, &self.effective_ids(&hg1))?;
        drop(hg1);
        let hg2 = other_view.hg.borrow(py);
        let ids2 = hg2.node_ids.clone_via_py(py);
        let b = reprs_of(py, ids2, &other_view.effective_ids(&hg2))?;
        Ok(a == b)
    }

    fn __getitem__(&self, py: Python<'_>, n: &Bound<'_, PyAny>) -> PyResult<Py<PyDict>> {
        let hg = self.hg.borrow(py);
        let repr = n.repr().map(|r| r.to_string()).unwrap_or_default();
        let core = hg.node_ids.get_key(n)?.ok_or_else(|| id_not_found(&repr))?;
        let d = PyDict::new(py);
        if let Some(Value::Object(m)) = hg.inner.node_attrs(&core).cloned() {
            for (k, v) in m {
                d.set_item(k, json_to_py(py, &v)?)?;
            }
        }
        Ok(d.unbind())
    }

    /// `H.nodes(bunch)` — a view scoped to `bunch`, IDs ordered by the GLOBAL node order
    /// (views.py `from_view`: `[i for i in view._id_dict if i in bunch]`, not `bunch`'s own
    /// order). Every item of `bunch` must be a currently-known node id or this raises
    /// `IDNotFound` (views.py:512-545: `wrong = bunch - all_ids`).
    fn __call__(&self, py: Python<'_>, bunch: &Bound<'_, PyAny>) -> PyResult<PyNodeView> {
        let hg = self.hg.borrow(py);
        let mut wanted: std::collections::HashSet<String> = std::collections::HashSet::new();
        for item in bunch.try_iter()? {
            let item = item?;
            let repr = item.repr().map(|r| r.to_string()).unwrap_or_default();
            let core = hg
                .node_ids
                .get_key(&item)?
                .ok_or_else(|| id_not_found(&repr))?;
            wanted.insert(core);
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

    fn __sub__(&self, py: Python<'_>, other: PyRef<'_, PyNodeView>) -> PyNodeView {
        let hg = self.hg.borrow(py);
        let ob: std::collections::HashSet<String> = other.effective_ids(&hg).into_iter().collect();
        let ids: Vec<String> = self
            .effective_ids(&hg)
            .into_iter()
            .filter(|i| !ob.contains(i))
            .collect();
        drop(hg);
        self.sub(py, ids)
    }

    fn __and__(&self, py: Python<'_>, other: PyRef<'_, PyNodeView>) -> PyNodeView {
        let hg = self.hg.borrow(py);
        let ob: std::collections::HashSet<String> = other.effective_ids(&hg).into_iter().collect();
        let ids: Vec<String> = self
            .effective_ids(&hg)
            .into_iter()
            .filter(|i| ob.contains(i))
            .collect();
        drop(hg);
        self.sub(py, ids)
    }

    fn __or__(&self, py: Python<'_>, other: PyRef<'_, PyNodeView>) -> PyNodeView {
        let hg = self.hg.borrow(py);
        let mut ids = self.effective_ids(&hg);
        let existing: std::collections::HashSet<String> = ids.iter().cloned().collect();
        for i in other.effective_ids(&hg) {
            if !existing.contains(&i) {
                ids.push(i);
            }
        }
        drop(hg);
        self.sub(py, ids)
    }

    fn __xor__(&self, py: Python<'_>, other: PyRef<'_, PyNodeView>) -> PyNodeView {
        let hg = self.hg.borrow(py);
        let a: std::collections::HashSet<String> = self.effective_ids(&hg).into_iter().collect();
        let b: std::collections::HashSet<String> = other.effective_ids(&hg).into_iter().collect();
        let mut ids: Vec<String> = hg.inner.node_ids();
        ids.retain(|i| a.contains(i) ^ b.contains(i));
        drop(hg);
        self.sub(py, ids)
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
                let repr = n.repr().map(|r| r.to_string()).unwrap_or_default();
                let core = hg.node_ids.get_key(n)?.ok_or_else(|| id_not_found(&repr))?;
                let set = PySet::empty(py)?;
                for e in hg.inner.memberships(&core).unwrap_or_default() {
                    if let Some(o) = hg.edge_ids.get_obj(py, &e) {
                        set.add(o)?;
                    }
                }
                Ok(set.into_any().unbind())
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
                    d.set_item(obj, set)?;
                }
                if as_dict {
                    Ok(d.into_any().unbind())
                } else {
                    Ok(d.values().into_any().unbind())
                }
            }
        }
    }

    /// `H.nodes.neighbors(idx, s=1)` — nodes sharing at least `s` edges with `idx` (and at least
    /// one, whatever `s` is) (views.py:390-432).
    #[pyo3(signature = (idx, s=1))]
    fn neighbors(&self, py: Python<'_>, idx: &Bound<'_, PyAny>, s: i64) -> PyResult<Py<PySet>> {
        let hg = self.hg.borrow(py);
        let repr = idx.repr().map(|r| r.to_string()).unwrap_or_default();
        let core = hg
            .node_ids
            .get_key(idx)?
            .ok_or_else(|| id_not_found(&repr))?;
        let mut shared: std::collections::HashMap<String, i64> = std::collections::HashMap::new();
        for eid in hg.inner.memberships(&core).unwrap_or_default() {
            for m in hg.inner.members(&eid).unwrap_or_default() {
                if m != core {
                    *shared.entry(m).or_insert(0) += 1;
                }
            }
        }
        let result = shared.into_iter().filter(|&(_, k)| k >= s).map(|(m, _)| m);
        let set = PySet::empty(py)?;
        for c in result {
            if let Some(o) = hg.node_ids.get_obj(py, &c) {
                set.add(o)?;
            }
        }
        Ok(set.unbind())
    }

    /// `H.nodes.lookup(neighbors)` — nodes whose exact membership set equals `neighbors`
    /// (views.py:467-509).
    fn lookup(&self, py: Python<'_>, neighbors: &Bound<'_, PyAny>) -> PyResult<PyNodeView> {
        let hg = self.hg.borrow(py);
        let mut sought: Vec<String> = Vec::new();
        for m in neighbors.try_iter()? {
            let m = m?;
            match hg.edge_ids.get_key(&m)? {
                Some(c) => sought.push(c),
                None => {
                    drop(hg);
                    return Ok(self.sub(py, Vec::new()));
                }
            }
        }
        sought.sort();
        sought.dedup();
        let mut ids = Vec::new();
        for nid in self.effective_ids(&hg) {
            let mut mem = hg.inner.memberships(&nid).unwrap_or_default();
            mem.sort();
            mem.dedup();
            if mem == sought {
                ids.push(nid);
            }
        }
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

    /// Sub-view of degree-0 nodes. XGI parity: `H.nodes.isolates()`.
    #[pyo3(signature = (ignore_singletons=false))]
    fn isolates(&self, py: Python<'_>, ignore_singletons: bool) -> PyNodeView {
        let hg = self.hg.borrow(py);
        let full = hg.inner.nodes();
        let sub_ids: Vec<String> = if ignore_singletons {
            full.isolates_ignoring_singletons().ids().to_vec()
        } else {
            full.isolates().ids().to_vec()
        };
        let ids: Vec<String> = sub_ids
            .into_iter()
            .filter(|i| self.effective_ids(&hg).contains(i))
            .collect();
        drop(hg);
        self.sub(py, ids)
    }

    /// `H.nodes.duplicate_groups()`: groups of nodes with the same edge memberships. Like XGI,
    /// groups the whole network whatever this view filters, one view per group.
    fn duplicate_groups(&self, py: Python<'_>) -> Vec<PyNodeView> {
        let groups = self.hg.borrow(py).inner.nodes().duplicate_groups();
        groups.into_iter().map(|g| self.sub(py, g)).collect()
    }

    /// Sub-view of nodes that duplicate an earlier one (same edge-membership set). XGI parity:
    /// `H.nodes.duplicates()` (views.py:409-465, mirrored for nodes).
    fn duplicates(&self, py: Python<'_>) -> PyNodeView {
        let hg = self.hg.borrow(py);
        use std::collections::BTreeMap;
        let mut groups: BTreeMap<Vec<String>, Vec<String>> = BTreeMap::new();
        for nid in self.effective_ids(&hg) {
            let mut m = hg.inner.memberships(&nid).unwrap_or_default();
            m.sort();
            groups.entry(m).or_default().push(nid);
        }
        let mut dups: Vec<String> = Vec::new();
        for group in groups.values() {
            if group.len() > 1 {
                let mut sorted = group.clone();
                sorted.sort();
                dups.extend(sorted.into_iter().skip(1));
            }
        }
        let ids: Vec<String> = self
            .effective_ids(&hg)
            .into_iter()
            .filter(|n| dups.contains(n))
            .collect();
        drop(hg);
        self.sub(py, ids)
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

fn reprs_of(py: Python<'_>, ids: crate::pyid::PyIdMap, cores: &[String]) -> PyResult<Vec<String>> {
    let mut out: Vec<String> = cores
        .iter()
        .filter_map(|c| ids.get_obj(py, c))
        .filter_map(|o| o.repr().ok())
        .map(|r| r.to_string())
        .collect();
    out.sort();
    Ok(out)
}

// ---------------------------------------------------------------------------------------------
// EdgeView
// ---------------------------------------------------------------------------------------------

#[pyclass(name = "EdgeView", module = "hypergraph_rs")]
pub struct PyEdgeView {
    pub hg: Py<PyHypergraph>,
    /// `None` = the full edge set (the `H.edges` root view); `Some` = a filtered sub-view.
    pub ids: Option<Vec<String>>,
}

impl PyEdgeView {
    fn effective_ids(&self, hg: &PyHypergraph) -> Vec<String> {
        self.ids.clone().unwrap_or_else(|| hg.inner.edge_ids())
    }

    fn sub(&self, py: Python<'_>, ids: Vec<String>) -> PyEdgeView {
        PyEdgeView {
            hg: self.hg.clone_ref(py),
            ids: Some(ids),
        }
    }

    /// The edge stat `name` of this view.
    fn stat<'py>(slf: &Bound<'py, Self>, name: &str) -> PyResult<Bound<'py, PyAny>> {
        let net = slf.borrow().hg.clone_ref(slf.py()).into_any();
        dispatch_stat(slf.as_any(), "edge", &net, name)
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
    /// scope, preserving this view's insertion order.
    fn narrow(&self, hg: &PyHypergraph, filtered: Vec<String>) -> Vec<String> {
        let scope = self.effective_ids(hg);
        scope.into_iter().filter(|i| filtered.contains(i)).collect()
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

    /// `H.edges == H2.edges` — id-set equality (see `PyNodeView::__eq__`).
    fn __eq__(&self, py: Python<'_>, other: &Bound<'_, PyAny>) -> PyResult<bool> {
        let Ok(other_view) = other.extract::<PyRef<PyEdgeView>>() else {
            return Ok(false);
        };
        let hg1 = self.hg.borrow(py);
        let ids1 = hg1.edge_ids.clone_via_py(py);
        let a = reprs_of(py, ids1, &self.effective_ids(&hg1))?;
        drop(hg1);
        let hg2 = other_view.hg.borrow(py);
        let ids2 = hg2.edge_ids.clone_via_py(py);
        let b = reprs_of(py, ids2, &other_view.effective_ids(&hg2))?;
        Ok(a == b)
    }

    /// `H.edges[e]` -> attribute dict.
    fn __getitem__(&self, py: Python<'_>, e: &Bound<'_, PyAny>) -> PyResult<Py<PyDict>> {
        let hg = self.hg.borrow(py);
        let repr = e.repr().map(|r| r.to_string()).unwrap_or_default();
        let core = hg.edge_ids.get_key(e)?.ok_or_else(|| id_not_found(&repr))?;
        let d = PyDict::new(py);
        if let Some(Value::Object(m)) = hg.inner.edge_attrs(&core).cloned() {
            for (k, v) in m {
                d.set_item(k, json_to_py(py, &v)?)?;
            }
        }
        Ok(d.unbind())
    }

    /// `H.edges(bunch)` — see `PyNodeView::__call__`.
    fn __call__(&self, py: Python<'_>, bunch: &Bound<'_, PyAny>) -> PyResult<PyEdgeView> {
        let hg = self.hg.borrow(py);
        let mut wanted: std::collections::HashSet<String> = std::collections::HashSet::new();
        for item in bunch.try_iter()? {
            let item = item?;
            let repr = item.repr().map(|r| r.to_string()).unwrap_or_default();
            let core = hg
                .edge_ids
                .get_key(&item)?
                .ok_or_else(|| id_not_found(&repr))?;
            wanted.insert(core);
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

    fn __sub__(&self, py: Python<'_>, other: PyRef<'_, PyEdgeView>) -> PyEdgeView {
        let hg = self.hg.borrow(py);
        let ob: std::collections::HashSet<String> = other.effective_ids(&hg).into_iter().collect();
        let ids: Vec<String> = self
            .effective_ids(&hg)
            .into_iter()
            .filter(|i| !ob.contains(i))
            .collect();
        drop(hg);
        self.sub(py, ids)
    }

    fn __and__(&self, py: Python<'_>, other: PyRef<'_, PyEdgeView>) -> PyEdgeView {
        let hg = self.hg.borrow(py);
        let ob: std::collections::HashSet<String> = other.effective_ids(&hg).into_iter().collect();
        let ids: Vec<String> = self
            .effective_ids(&hg)
            .into_iter()
            .filter(|i| ob.contains(i))
            .collect();
        drop(hg);
        self.sub(py, ids)
    }

    fn __or__(&self, py: Python<'_>, other: PyRef<'_, PyEdgeView>) -> PyEdgeView {
        let hg = self.hg.borrow(py);
        let mut ids = self.effective_ids(&hg);
        let existing: std::collections::HashSet<String> = ids.iter().cloned().collect();
        for i in other.effective_ids(&hg) {
            if !existing.contains(&i) {
                ids.push(i);
            }
        }
        drop(hg);
        self.sub(py, ids)
    }

    fn __xor__(&self, py: Python<'_>, other: PyRef<'_, PyEdgeView>) -> PyEdgeView {
        let hg = self.hg.borrow(py);
        let a: std::collections::HashSet<String> = self.effective_ids(&hg).into_iter().collect();
        let b: std::collections::HashSet<String> = other.effective_ids(&hg).into_iter().collect();
        let mut ids: Vec<String> = hg.inner.edge_ids();
        ids.retain(|i| a.contains(i) ^ b.contains(i));
        drop(hg);
        self.sub(py, ids)
    }

    /// `H.edges.neighbors(idx, s=1)` — edges sharing at least `s` members with `idx` (and at least
    /// one, whatever `s` is) (views.py:390-432).
    #[pyo3(signature = (idx, s=1))]
    fn neighbors(&self, py: Python<'_>, idx: &Bound<'_, PyAny>, s: i64) -> PyResult<Py<PySet>> {
        let hg = self.hg.borrow(py);
        let repr = idx.repr().map(|r| r.to_string()).unwrap_or_default();
        let core = hg
            .edge_ids
            .get_key(idx)?
            .ok_or_else(|| id_not_found(&repr))?;
        let mut shared: std::collections::HashMap<String, i64> = std::collections::HashMap::new();
        for n in hg.inner.members(&core).unwrap_or_default() {
            for other in hg.inner.memberships(&n).unwrap_or_default() {
                if other != core {
                    *shared.entry(other).or_insert(0) += 1;
                }
            }
        }
        let set = PySet::empty(py)?;
        for (other, k) in shared {
            if k >= s {
                if let Some(o) = hg.edge_ids.get_obj(py, &other) {
                    set.add(o)?;
                }
            }
        }
        Ok(set.unbind())
    }

    /// `H.edges.lookup(members)` — edges whose exact member-set equals `members`.
    fn lookup(&self, py: Python<'_>, neighbors: &Bound<'_, PyAny>) -> PyResult<PyEdgeView> {
        let hg = self.hg.borrow(py);
        let mut sought: Vec<String> = Vec::new();
        for m in neighbors.try_iter()? {
            let m = m?;
            match hg.node_ids.get_key(&m)? {
                Some(c) => sought.push(c),
                None => {
                    drop(hg);
                    return Ok(self.sub(py, Vec::new()));
                }
            }
        }
        sought.sort();
        sought.dedup();
        let mut ids = Vec::new();
        for eid in self.effective_ids(&hg) {
            let mut mem = hg.inner.members(&eid).unwrap_or_default();
            mem.sort();
            mem.dedup();
            if mem == sought {
                ids.push(eid);
            }
        }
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
        let hg = self.hg.borrow(py);
        match e {
            Some(e) => {
                let repr = e.repr().map(|r| r.to_string()).unwrap_or_default();
                let core = hg.edge_ids.get_key(e)?.ok_or_else(|| id_not_found(&repr))?;
                if !self.effective_ids(&hg).contains(&core) {
                    return Err(id_not_found(&repr));
                }
                let set = PySet::empty(py)?;
                for n in hg.inner.members(&core).unwrap_or_default() {
                    if let Some(o) = hg.node_ids.get_obj(py, &n) {
                        set.add(o)?;
                    }
                }
                Ok(set.into_any().unbind())
            }
            None => {
                let is_dict = Self::dtype_is_valid(py, dtype)?;
                if is_dict {
                    let d = PyDict::new(py);
                    for eid in self.effective_ids(&hg) {
                        let Some(obj) = hg.edge_ids.get_obj(py, &eid) else {
                            continue;
                        };
                        let set = PySet::empty(py)?;
                        for n in hg.inner.members(&eid).unwrap_or_default() {
                            if let Some(o) = hg.node_ids.get_obj(py, &n) {
                                set.add(o)?;
                            }
                        }
                        d.set_item(obj, set)?;
                    }
                    Ok(d.into_any().unbind())
                } else {
                    let list = PyList::empty(py);
                    for eid in self.effective_ids(&hg) {
                        let set = PySet::empty(py)?;
                        for n in hg.inner.members(&eid).unwrap_or_default() {
                            if let Some(o) = hg.node_ids.get_obj(py, &n) {
                                set.add(o)?;
                            }
                        }
                        list.append(set)?;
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

    /// Sub-view of edges that duplicate an earlier one (same member-set). XGI parity:
    /// `H.edges.duplicates()`.
    fn duplicates(&self, py: Python<'_>) -> PyEdgeView {
        let hg = self.hg.borrow(py);
        let filtered = hg.inner.edges().duplicates().ids().to_vec();
        let ids = self.narrow(&hg, filtered);
        drop(hg);
        self.sub(py, ids)
    }

    /// Sub-view of maximal edges (not a subset of any other edge). XGI parity: `H.edges.maximal()`.
    #[pyo3(signature = (strict=false))]
    fn maximal(&self, py: Python<'_>, strict: bool) -> PyEdgeView {
        let hg = self.hg.borrow(py);
        let filtered = hg.inner.edges().maximal(strict).ids().to_vec();
        let ids = self.narrow(&hg, filtered);
        drop(hg);
        self.sub(py, ids)
    }
}

pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyNodeView>()?;
    m.add_class::<PyEdgeView>()?;
    Ok(())
}
