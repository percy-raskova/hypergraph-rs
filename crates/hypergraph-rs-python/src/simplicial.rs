//! PyO3 binding for the core `SimplicialComplex` (Task 7) + the `subhypergraph` global view.
//!
//! XGI parity: `xgi.SimplicialComplex` (simplicialcomplex.py) — a `Hypergraph` variant closed
//! under faces; `add_edge`/`add_edges_from`/`remove_edge`/`remove_edges_from` are blocked (raise
//! `XGIError`); `add_simplex`/`add_simplices_from`/`close` are the mutators. `xgi.subhypergraph`
//! (globalviews.py:19) wraps `core::globalviews::subhypergraph`.
//!
//! Node/edge id auto-assignment for simplices closes over faces inside the core (`add_simplex`,
//! `close`) and does not report which ids it minted. The binding recovers the full post-call edge
//! id set (`self.inner.edge_ids()`) and registers any id not yet known to `self.edge_ids` — this
//! covers both the requested top simplex id (already interned before the call) and every
//! auto-assigned face id the core created underneath it.

use pyo3::exceptions::{PyTypeError, PyValueError};
use pyo3::prelude::*;
use pyo3::types::{PyDict, PyList, PySet, PyTuple};
use serde_json::Value;

use hypergraph_rs::SimplicialComplex as CoreSC;

use crate::errors::{id_not_found, xgi_error};
use crate::hypergraph::PyHypergraph;
use crate::pyid::{json_to_py, node_items, py_any_to_json, split_node_item, PyIdMap};

/// Auto-assigned core ids are numeric strings ("0", "1", …) — register them as Python `int`
/// (XGI auto-ids are ints), falling back to `str` for the (unreachable in practice) non-numeric case.
fn int_or_str_pyobj<'py>(py: Python<'py>, core_id: &str) -> PyResult<Bound<'py, PyAny>> {
    if let Ok(n) = core_id.parse::<i64>() {
        return Ok(n.into_pyobject(py)?.into_any());
    }
    Ok(core_id.into_pyobject(py)?.into_any())
}

// `unsendable`: the core `SimplicialComplex` caches its face lattice in a `std::cell::OnceCell`
// (interior mutability, not `Sync`) — pyo3 pyclasses are already GIL-single-threaded per instance,
// so this only opts out of pyo3's stricter (unneeded) cross-thread-Send guarantee.
#[pyclass(name = "SimplicialComplex", module = "hypergraph_rs", unsendable)]
pub struct PySimplicialComplex {
    pub inner: CoreSC<Value, Value, Value>,
    pub node_ids: PyIdMap,
    pub edge_ids: PyIdMap,
    pub net_attr: serde_json::Map<String, Value>,
}

#[pymethods]
impl PySimplicialComplex {
    #[new]
    #[pyo3(signature = (incoming_data=None, **attr))]
    fn new(
        py: Python<'_>,
        incoming_data: Option<Bound<'_, PyAny>>,
        attr: Option<Bound<'_, PyDict>>,
    ) -> PyResult<Self> {
        let mut sc = Self {
            inner: CoreSC::new(),
            node_ids: PyIdMap::new(),
            edge_ids: PyIdMap::new(),
            net_attr: serde_json::Map::new(),
        };
        if let Some(a) = attr {
            for (k, v) in a.iter() {
                sc.net_attr
                    .insert(k.str()?.to_string(), py_any_to_json(&v)?);
            }
        }
        if let Some(data) = incoming_data {
            sc.ingest(py, &data)?;
        }
        Ok(sc)
    }

    #[getter]
    fn num_nodes(&self) -> usize {
        self.inner.num_nodes()
    }
    #[getter]
    fn num_edges(&self) -> usize {
        self.inner.num_edges()
    }

    fn has_node(&self, n: &Bound<'_, PyAny>) -> bool {
        matches!(self.node_ids.get_key(n), Ok(Some(_)))
    }

    fn __contains__(&self, n: &Bound<'_, PyAny>) -> bool {
        self.has_node(n)
    }

    fn __len__(&self) -> usize {
        self.inner.num_nodes()
    }

    /// `for n in S` iterates NODES (XGI parity: `Hypergraph.__iter__`, inherited unchanged).
    fn __iter__(&self, py: Python<'_>) -> PyResult<Py<pyo3::types::PyIterator>> {
        let items: Vec<Py<PyAny>> = self
            .inner
            .node_ids()
            .iter()
            .filter_map(|c| self.node_ids.get_obj(py, c).map(|o| o.unbind()))
            .collect();
        Ok(PyList::new(py, items)?.into_any().try_iter()?.unbind())
    }

    /// `S["name"]` — network-level attr; missing -> XGIError.
    fn __getitem__(&self, py: Python<'_>, key: &str) -> PyResult<Py<PyAny>> {
        match self.net_attr.get(key) {
            Some(v) => Ok(json_to_py(py, v)?.unbind()),
            None => Err(xgi_error(format!("{key} is not a network attribute"))),
        }
    }

    fn __setitem__(&mut self, key: &str, value: &Bound<'_, PyAny>) -> PyResult<()> {
        self.net_attr
            .insert(key.to_string(), py_any_to_json(value)?);
        Ok(())
    }

    #[getter]
    fn _net_attr(&self, py: Python<'_>) -> PyResult<Py<PyDict>> {
        let d = PyDict::new(py);
        for (k, v) in &self.net_attr {
            d.set_item(k, json_to_py(py, v)?)?;
        }
        Ok(d.unbind())
    }

    /// `S._edge` — `{edge_id: {member_ids...}}` (XGI's `_edge` values are `frozenset`s; a plain
    /// `set` compares equal to a `frozenset` with the same elements, so a `set` suffices here).
    #[getter]
    fn _edge(&self, py: Python<'_>) -> PyResult<Py<PyDict>> {
        let d = PyDict::new(py);
        for eid in self.inner.edge_ids() {
            let Some(obj) = self.edge_ids.get_obj(py, &eid) else {
                continue;
            };
            let set = PySet::empty(py)?;
            for nid in self.inner.members(&eid).unwrap_or_default() {
                if let Some(o) = self.node_ids.get_obj(py, &nid) {
                    set.add(o)?;
                }
            }
            d.set_item(obj, set)?;
        }
        Ok(d.unbind())
    }

    fn __repr__(slf: &Bound<'_, Self>) -> PyResult<String> {
        let py = slf.py();
        let edges = PySCEdgeView {
            sc: slf.clone().unbind(),
            ids: None,
        };
        let members = edges.members(py, None, None)?;
        Ok(format!(
            "{}({})",
            slf.get_type().name()?,
            members.bind(py).repr()?
        ))
    }

    fn __str__(&self, py: Python<'_>) -> PyResult<String> {
        let cls = "SimplicialComplex";
        match self.net_attr.get("name") {
            Some(v) => {
                let s = json_to_py(py, v)?.str()?.to_string();
                Ok(format!(
                    "{cls} named '{s}' with {} nodes and {} simplices",
                    self.inner.num_nodes(),
                    self.inner.num_edges()
                ))
            }
            None => Ok(format!(
                "Unnamed {cls} with {} nodes and {} simplices",
                self.inner.num_nodes(),
                self.inner.num_edges()
            )),
        }
    }

    fn __eq__(&self, other: &Bound<'_, PyAny>) -> bool {
        let Ok(o) = other.extract::<PyRef<PySimplicialComplex>>() else {
            return false;
        };
        let mut n1 = self.inner.node_ids();
        n1.sort();
        let mut n2 = o.inner.node_ids();
        n2.sort();
        if n1 != n2 {
            return false;
        }
        let mut e1 = self.inner.edge_ids();
        e1.sort();
        let mut e2 = o.inner.edge_ids();
        e2.sort();
        if e1 != e2 {
            return false;
        }
        for eid in &e1 {
            let mut m1 = self.inner.members(eid).unwrap_or_default();
            m1.sort();
            let mut m2 = o.inner.members(eid).unwrap_or_default();
            m2.sort();
            if m1 != m2 {
                return false;
            }
        }
        self.net_attr == o.net_attr
    }

    /// `S._edge_uid` — the id the next simplex added without an id will get (read-only here).
    #[getter]
    fn _edge_uid(&self) -> u64 {
        self.inner.next_edge_id()
    }

    #[getter]
    fn is_frozen(&self) -> bool {
        self.inner.is_frozen()
    }

    fn freeze(&mut self) {
        self.inner.freeze();
    }

    fn copy(&self, py: Python<'_>) -> PySimplicialComplex {
        PySimplicialComplex {
            inner: self.inner.copy(),
            node_ids: self.node_ids.clone_via_py(py),
            edge_ids: self.edge_ids.clone_via_py(py),
            net_attr: self.net_attr.clone(),
        }
    }

    fn __copy__(&self, py: Python<'_>) -> PySimplicialComplex {
        self.copy(py)
    }

    #[pyo3(signature = (_memo=None))]
    fn __deepcopy__(&self, py: Python<'_>, _memo: Option<Bound<'_, PyAny>>) -> PySimplicialComplex {
        self.copy(py)
    }

    /// `S.add_node(n, **attr)` — merges the incoming dict into any existing attrs (Task 4 D6
    /// pattern, mirrored from `PyHypergraph::add_node`).
    #[pyo3(signature = (node, **attr))]
    fn add_node(
        &mut self,
        node: &Bound<'_, PyAny>,
        attr: Option<Bound<'_, PyDict>>,
    ) -> PyResult<()> {
        self.frozen_check()?;
        let core_id = self.node_ids.intern(node)?;
        let mut merged = match self.inner.node_attrs(&core_id) {
            Some(Value::Object(m)) => m.clone(),
            _ => serde_json::Map::new(),
        };
        if let Some(a) = attr {
            for (k, v) in a.iter() {
                merged.insert(k.str()?.to_string(), py_any_to_json(&v)?);
            }
        }
        self.inner.add_node(&core_id, Value::Object(merged));
        Ok(())
    }

    /// `S.add_nodes_from(nodes_for_adding, **attr)`.
    #[pyo3(signature = (nodes_for_adding, **attr))]
    fn add_nodes_from(
        &mut self,
        nodes_for_adding: Bound<'_, PyAny>,
        attr: Option<Bound<'_, PyDict>>,
    ) -> PyResult<()> {
        self.frozen_check()?;
        for item in node_items(&nodes_for_adding)? {
            let (id_obj, item_attr) = split_node_item(item?)?;
            let core_id = self.node_ids.intern(&id_obj)?;
            let mut merged = match self.inner.node_attrs(&core_id) {
                Some(Value::Object(m)) => m.clone(),
                _ => serde_json::Map::new(),
            };
            if let Some(a) = &attr {
                for (k, v) in a.iter() {
                    merged.insert(k.str()?.to_string(), py_any_to_json(&v)?);
                }
            }
            if let Some(a) = &item_attr {
                for (k, v) in a.iter() {
                    merged.insert(k.str()?.to_string(), py_any_to_json(&v)?);
                }
            }
            self.inner.add_node(&core_id, Value::Object(merged));
        }
        Ok(())
    }

    /// `S.remove_simplex_id(idx)`.
    fn remove_simplex_id(&mut self, idx: &Bound<'_, PyAny>) -> PyResult<()> {
        self.frozen_check()?;
        let repr = idx.repr().map(|r| r.to_string()).unwrap_or_default();
        let core = self
            .edge_ids
            .get_key(idx)?
            .ok_or_else(|| id_not_found(&repr))?;
        self.inner
            .remove_simplex_id(&core)
            .map_err(|e| xgi_error(format!("{e:?}")))?;
        self.edge_ids.forget(&core);
        Ok(())
    }

    /// `S.remove_simplex_ids_from(ids)`.
    fn remove_simplex_ids_from(&mut self, ebunch: &Bound<'_, PyAny>) -> PyResult<()> {
        self.frozen_check()?;
        let mut cores = Vec::new();
        for id in ebunch.try_iter()? {
            let id = id?;
            let repr = id.repr().map(|r| r.to_string()).unwrap_or_default();
            cores.push(
                self.edge_ids
                    .get_key(&id)?
                    .ok_or_else(|| id_not_found(&repr))?,
            );
        }
        self.inner.remove_simplex_ids_from(&cores);
        for c in &cores {
            self.edge_ids.forget(c);
        }
        Ok(())
    }

    /// `S.add_edge(...)` is not available on a simplicial complex.
    /// XGI parity: raises `XGIError` (simplicialcomplex.py:135-139).
    #[pyo3(signature = (*_args, **_kwargs))]
    fn add_edge(
        &self,
        _args: &Bound<'_, PyTuple>,
        _kwargs: Option<&Bound<'_, PyDict>>,
    ) -> PyResult<()> {
        Err(xgi_error(
            "Cannot add_edge to a SimplicialComplex; use add_simplex/add_simplices_from",
        ))
    }

    /// `S.remove_edge(...)` is not available on a simplicial complex.
    /// XGI parity: raises `XGIError` (simplicialcomplex.py:153-157).
    #[pyo3(signature = (*_args, **_kwargs))]
    fn remove_edge(
        &self,
        _args: &Bound<'_, PyTuple>,
        _kwargs: Option<&Bound<'_, PyDict>>,
    ) -> PyResult<()> {
        Err(xgi_error(
            "Cannot remove_edge from a SimplicialComplex; use remove_simplex_id",
        ))
    }

    /// `S.has_simplex(members)` — unknown members (never interned) cannot match, so this is a
    /// read-only lookup (`get_key`, not `intern`).
    fn has_simplex(&self, simplex: Bound<'_, PyAny>) -> PyResult<bool> {
        let mut core_members = Vec::new();
        for m in simplex.try_iter()? {
            match self.node_ids.get_key(&m?)? {
                Some(c) => core_members.push(c),
                None => return Ok(false),
            }
        }
        Ok(self.inner.has_simplex(&core_members))
    }

    /// `S.add_simplex(members, idx=None, **attr)` — closes under faces (core `add_simplex`).
    #[pyo3(signature = (members, idx=None, **attr))]
    fn add_simplex(
        &mut self,
        py: Python<'_>,
        members: Bound<'_, PyAny>,
        idx: Option<Bound<'_, PyAny>>,
        attr: Option<Bound<'_, PyDict>>,
    ) -> PyResult<()> {
        self.add_simplex_impl(py, &members, idx.as_ref(), attr.as_ref())
    }

    /// `S.add_weighted_simplices_from(ebunch_to_add, max_order=None, weight="weight", **attr)`:
    /// every simplex is `(*members, weight_value)`; goes through `add_simplices_from`, `max_order`
    /// included.
    #[pyo3(
        signature = (ebunch_to_add, max_order=None, weight=None, **attr),
        text_signature = "($self, ebunch_to_add, max_order=None, weight='weight', **attr)"
    )]
    fn add_weighted_simplices_from(
        slf: &Bound<'_, Self>,
        ebunch_to_add: Bound<'_, PyAny>,
        max_order: Option<Bound<'_, PyAny>>,
        weight: Option<Bound<'_, PyAny>>,
        attr: Option<Bound<'_, PyDict>>,
    ) -> PyResult<()> {
        let py = slf.py();
        let max_order = max_order_arg(max_order)?;
        let weight = match weight {
            Some(w) => w,
            None => pyo3::types::PyString::new(py, "weight").into_any(),
        };
        // XGI's frozen complex replaces the method itself: the refusal comes before the bunch is read.
        slf.borrow().frozen_check()?;
        let (bunch, stopped) = crate::hypergraph::weighted_bunch(
            py,
            &ebunch_to_add,
            &weight,
            "Empty or invalid simplices specified.",
        )?;
        let Some(stopped) = stopped else {
            return slf
                .borrow_mut()
                .add_simplices_impl(py, bunch.as_any(), attr.as_ref(), true, max_order)
                .map_err(|e| {
                    crate::hypergraph::index_key_to_value_error(
                        py,
                        e,
                        "Empty or invalid simplices specified.",
                    )
                });
        };
        // XGI feeds a generator to `add_simplices_from`, which adds the subfaces only after its loop:
        // an error inside the loop leaves the simplices read so far WITHOUT their faces, then raises.
        slf.borrow_mut()
            .add_simplices_impl(py, bunch.as_any(), attr.as_ref(), false, max_order)
            .map_err(|e| {
                crate::hypergraph::index_key_to_value_error(
                    py,
                    e,
                    "Empty or invalid simplices specified.",
                )
            })?;
        Err(stopped)
    }

    /// `S.add_simplices_from(ebunch, max_order=None, **attr)` — Formats 1-5, mirroring
    /// `PyHypergraph::add_edges_from`'s format-detection exactly (a simplex's `members` are a flat
    /// node set, same shape as an undirected edge's). A simplex larger than `max_order` is replaced
    /// by its faces up to `max_order` (D44, compat/divergences.toml).
    #[pyo3(signature = (ebunch_to_add, max_order=None, **attr))]
    fn add_simplices_from(
        &mut self,
        py: Python<'_>,
        ebunch_to_add: Bound<'_, PyAny>,
        max_order: Option<Bound<'_, PyAny>>,
        attr: Option<Bound<'_, PyDict>>,
    ) -> PyResult<()> {
        let max_order = max_order_arg(max_order)?;
        self.add_simplices_impl(py, &ebunch_to_add, attr.as_ref(), true, max_order)
    }

    /// `S.close()` — adds every missing subface of every existing simplex.
    fn close(&mut self, py: Python<'_>) -> PyResult<()> {
        self.inner.close();
        self.register_new_edge_ids(py)?;
        Ok(())
    }

    /// Pickle support: nodes, simplices in id order (faces included, so the rebuild adds none),
    /// network attributes and the edge-id counter.
    fn __reduce__(&self, py: Python<'_>) -> PyResult<Py<PyTuple>> {
        let nodes = PyDict::new(py);
        for nid in self.inner.node_ids() {
            let Some(obj) = self.node_ids.get_obj(py, &nid) else {
                continue;
            };
            let attrs = match self.inner.node_attrs(&nid).cloned() {
                Some(Value::Object(m)) => Value::Object(m),
                _ => Value::Object(serde_json::Map::new()),
            };
            nodes.set_item(obj, json_to_py(py, &attrs)?)?;
        }
        let edges = PyList::empty(py);
        for eid in self.inner.edge_ids() {
            let Some(obj) = self.edge_ids.get_obj(py, &eid) else {
                continue;
            };
            let members_list = PyList::empty(py);
            for nid in self.inner.members(&eid).unwrap_or_default() {
                if let Some(o) = self.node_ids.get_obj(py, &nid) {
                    members_list.append(o)?;
                }
            }
            let attrs = match self.inner.edge_attrs(&eid).cloned() {
                Some(Value::Object(m)) => Value::Object(m),
                _ => Value::Object(serde_json::Map::new()),
            };
            edges.append(PyTuple::new(
                py,
                [obj, members_list.into_any(), json_to_py(py, &attrs)?],
            )?)?;
        }
        let net = PyDict::new(py);
        for (k, v) in &self.net_attr {
            net.set_item(k, json_to_py(py, v)?)?;
        }
        let state = PyDict::new(py);
        state.set_item("nodes", nodes)?;
        state.set_item("edges", edges)?;
        state.set_item("net_attr", net)?;
        state.set_item("edge_uid", self.inner.next_edge_id())?;

        let func = py
            .import("hypergraph_rs")?
            .getattr("_reconstruct_simplicial_complex")?;
        Ok(PyTuple::new(py, [func.into_any(), PyTuple::new(py, [state])?.into_any()])?.unbind())
    }

    /// `S.nodes` — the `NodeView` proxy (mirrors Task 5's `PyNodeView`, scoped to this complex).
    #[getter]
    fn nodes(slf: Py<Self>) -> PySCNodeView {
        PySCNodeView { sc: slf, ids: None }
    }

    /// `S.edges` — the `EdgeView` proxy (mirrors Task 5's `PyEdgeView`, scoped to this complex).
    #[getter]
    fn edges(slf: Py<Self>) -> PySCEdgeView {
        PySCEdgeView { sc: slf, ids: None }
    }
}

impl PySimplicialComplex {
    /// The core's `assert_not_frozen()` PANICS rather than returning a `Result` — check here
    /// first so a frozen-complex mutation raises `XGIError` instead of crashing the process
    /// (same pattern as `PyHypergraph::frozen_check`).
    fn frozen_check(&self) -> PyResult<()> {
        if self.inner.is_frozen() {
            Err(xgi_error("Frozen higher-order network can't be modified"))
        } else {
            Ok(())
        }
    }

    /// Build a `PySimplicialComplex` from a core complex whose String node/edge keys are
    /// decimal integers (as produced by `random_simplicial_complex` — Task 10) — registers
    /// them as Python `int`s, preserving insertion order.
    pub fn from_core_with_int_ids(
        py: Python<'_>,
        core: CoreSC<Value, Value, Value>,
    ) -> PyResult<Self> {
        let mut node_ids = PyIdMap::new();
        for nid in core.node_ids() {
            node_ids.intern(&int_or_str_pyobj(py, &nid)?)?;
        }
        let mut edge_ids = PyIdMap::new();
        for eid in core.edge_ids() {
            edge_ids.intern(&int_or_str_pyobj(py, &eid)?)?;
        }
        Ok(Self {
            inner: core,
            node_ids,
            edge_ids,
            net_attr: serde_json::Map::new(),
        })
    }

    /// Accepts a simplex list, a `{idx: members}` dict, another `SimplicialComplex`, or a
    /// `Hypergraph` (each of the hypergraph's edges becomes a simplex, closing under faces —
    /// XGI parity: `convert.to_simplicial_complex`). numpy/pandas inputs are a documented
    /// exclusion (matches `PyHypergraph::ingest`'s deviation).
    fn ingest(&mut self, py: Python<'_>, data: &Bound<'_, PyAny>) -> PyResult<()> {
        // XGI 1.1 `to_simplicial_complex`: a list is handed whole to `add_simplices_from` (format detection
        // included); a dict is handed over as the pairs `(members, uid)`, the pair form of the list path
        // (`from_simplex_dict`), not the dict form.
        if let Ok(list) = data.cast::<PyList>() {
            return self.add_simplices_impl(py, list.as_any(), None, true, None);
        }
        if let Ok(dict) = data.cast::<PyDict>() {
            let pairs = PyList::empty(py);
            for (idx, members) in dict.iter() {
                pairs.append(PyTuple::new(py, [members, idx])?)?;
            }
            return self.add_simplices_impl(py, pairs.as_any(), None, true, None);
        }
        if let Ok(other) = data.extract::<PyRef<PySimplicialComplex>>() {
            self.inner = other.inner.copy();
            self.node_ids = other.node_ids.clone_via_py(py);
            self.edge_ids = other.edge_ids.clone_via_py(py);
            self.net_attr = other.net_attr.clone();
            return Ok(());
        }
        if let Ok(hg) = data.extract::<PyRef<PyHypergraph>>() {
            for eid in hg.inner.edge_ids() {
                let member_objs: Vec<Bound<PyAny>> = hg
                    .inner
                    .members(&eid)
                    .unwrap_or_default()
                    .iter()
                    .filter_map(|nid| hg.node_ids.get_obj(py, nid))
                    .collect();
                let members_list = PyList::new(py, &member_objs)?;
                self.add_simplex_impl_attrs(
                    py,
                    members_list.as_any(),
                    None,
                    serde_json::Map::new(),
                    true,
                    false,
                )?;
            }
            self.net_attr = hg.net_attr.clone();
            return Ok(());
        }
        Err(xgi_error(
            "could not interpret data as a simplicial complex",
        ))
    }

    fn add_simplex_impl(
        &mut self,
        py: Python<'_>,
        members: &Bound<'_, PyAny>,
        idx: Option<&Bound<'_, PyAny>>,
        attr: Option<&Bound<'_, PyDict>>,
    ) -> PyResult<()> {
        let mut e_attrs = serde_json::Map::new();
        if let Some(a) = attr {
            for (k, v) in a.iter() {
                e_attrs.insert(k.str()?.to_string(), py_any_to_json(&v)?);
            }
        }
        self.add_simplex_impl_attrs2(py, members, idx, e_attrs, false, true, true)
    }

    /// `add_simplices_from`'s per-item entry point: `attr` is already a merged JSON map (base
    /// kwargs + per-item attrs), and the duplicate-uid warning gets the trailing period XGI's
    /// `add_simplices_from` uses (vs. `add_simplex`'s, which omits it).
    fn add_simplex_impl_attrs(
        &mut self,
        py: Python<'_>,
        members: &Bound<'_, PyAny>,
        idx: Option<&Bound<'_, PyAny>>,
        attr: serde_json::Map<String, Value>,
        with_faces: bool,
        none_check: bool,
    ) -> PyResult<()> {
        self.add_simplex_impl_attrs2(py, members, idx, attr, true, with_faces, none_check)
    }

    /// `none_check` is true for the two XGI paths that go through `_add_simplex` (`add_simplex` and the dict
    /// form of `add_simplices_from`): they refuse `None` as a new node. The list forms add nodes inline
    /// and accept it.
    #[allow(clippy::too_many_arguments)]
    fn add_simplex_impl_attrs2(
        &mut self,
        py: Python<'_>,
        members: &Bound<'_, PyAny>,
        idx: Option<&Bound<'_, PyAny>>,
        e_attrs: serde_json::Map<String, Value>,
        warn_with_period: bool,
        with_faces: bool,
        none_check: bool,
    ) -> PyResult<()> {
        self.frozen_check()?;
        let mut member_objs: Vec<Bound<PyAny>> = Vec::new();
        match members.try_iter() {
            Ok(it) => {
                for m in it {
                    member_objs.push(m?);
                }
            }
            // XGI 1.1: `add_simplex` cannot cast the members to a frozenset (TypeError);
            // `add_simplices_from` finds them not iterable (ValueError). Both before any change.
            Err(_) if warn_with_period => {
                return Err(PyValueError::new_err("Invalid ebunch format"))
            }
            Err(_) => {
                return Err(PyTypeError::new_err(
                    "The simplex cannot be cast to a frozenset.",
                ))
            }
        }
        if let Some(o) = idx {
            if self.edge_ids.get_key(o)?.is_some() {
                // XGI parity: duplicate simplex uid -> warn + no-op
                // (simplicialcomplex.py:314: "uid {idx} already exists, cannot add simplex {members}").
                let set = PySet::new(py, &member_objs)?;
                let dot = if warn_with_period { "." } else { "" };
                let msg = format!(
                    "uid {} already exists, cannot add simplex {}{dot}",
                    o.str()?,
                    set.repr()?
                );
                let warnings = py.import("warnings")?;
                warnings.call_method1(
                    "warn",
                    (msg, py.get_type::<pyo3::exceptions::PyUserWarning>()),
                )?;
                return Ok(());
            }
        }

        // XGI's `_add_simplex` raises when None is a member and not yet a node, after the duplicate
        // checks. XGI leaves an edge id with an empty set behind; here nothing is added.
        if none_check
            && member_objs.iter().any(|m| m.is_none())
            && self.node_ids.get_key(&py.None().into_bound(py))?.is_none()
        {
            return Err(PyValueError::new_err("None cannot be a node"));
        }
        let mut core_members = Vec::new();
        for m in &member_objs {
            core_members.push(self.node_ids.intern(m)?);
        }
        let requested_core = match idx {
            Some(o) => Some(self.edge_ids.intern(o)?),
            None => None,
        };

        let added = if with_faces {
            self.inner
                .add_simplex(core_members, requested_core, Value::Object(e_attrs))
        } else {
            self.inner.add_simplex_without_faces(
                core_members,
                requested_core,
                Value::Object(e_attrs),
            )
        };
        added.map_err(|e| xgi_error(format!("{e:?}")))?;
        self.register_new_edge_ids(py)
    }

    /// The body of `add_simplices_from`. `with_faces` is false only for a weighted bunch that ended in
    /// an error: XGI adds the subfaces after its loop, so the simplices read so far are left without them.
    fn add_simplices_impl(
        &mut self,
        py: Python<'_>,
        ebunch_to_add: &Bound<'_, PyAny>,
        attr: Option<&Bound<'_, PyDict>>,
        with_faces: bool,
        max_order: Option<i64>,
    ) -> PyResult<()> {
        let mut base_attr = serde_json::Map::new();
        if let Some(a) = &attr {
            for (k, v) in a.iter() {
                base_attr.insert(k.str()?.to_string(), py_any_to_json(&v)?);
            }
        }

        if let Ok(dict) = ebunch_to_add.cast::<PyDict>() {
            for (idx, members) in dict.iter() {
                // XGI first evaluates `not members or self.has_simplex(members)`, and `has_simplex` is
                // `frozenset(members) in ...`: members that are not iterable, or hold an unhashable
                // element, raise CPython's own TypeError before the duplicate-id check.
                if !members.is_truthy()? {
                    continue;
                }
                // XGI checks the id before `max_order`: a taken id warns, through the call below.
                if self.edge_ids.get_key(&idx)?.is_none()
                    && self.add_truncated(py, &members, max_order, with_faces, false)?
                {
                    continue;
                }
                py.import("builtins")?
                    .getattr("frozenset")?
                    .call1((&members,))?;
                // XGI's dict form calls `_add_simplex(frozenset(members), idx)` with no keyword attributes:
                // `add_simplices_from({'a': [1, 2]}, color='red')` sets no colour on 'a'.
                self.add_simplex_impl_attrs(
                    py,
                    &members,
                    Some(&idx),
                    serde_json::Map::new(),
                    with_faces,
                    true,
                )?;
            }
            return Ok(());
        }

        let mut iter = ebunch_to_add.try_iter()?;
        let Some(first_res) = iter.next() else {
            return Ok(());
        };
        let first = first_res?;

        let elem: Option<Bound<PyAny>> = match first.try_iter() {
            Ok(mut it) => match it.next() {
                Some(r) => Some(r?),
                None => None,
            },
            Err(_) => None,
        };
        let elem_is_iterable = match &elem {
            Some(e) => e.try_iter().is_ok(),
            None => false,
        };

        #[derive(Clone, Copy, PartialEq)]
        enum Fmt {
            One,
            Two,
            Three,
            Four,
        }
        let fmt = if elem_is_iterable {
            let mut all_str = true;
            for it in first.try_iter()? {
                if it?.cast::<pyo3::types::PyString>().is_err() {
                    all_str = false;
                    break;
                }
            }
            if all_str {
                Fmt::One
            } else {
                let len = first.len()?;
                if len == 2 {
                    let second = first.get_item(1)?;
                    if second.cast::<PyDict>().is_ok() {
                        Fmt::Three
                    } else {
                        Fmt::Two
                    }
                } else if len == 3 {
                    Fmt::Four
                } else {
                    return Err(xgi_error("Invalid ebunch format"));
                }
            }
        } else {
            Fmt::One
        };

        let elem_is_str = elem
            .as_ref()
            .map(|e| e.cast::<pyo3::types::PyString>().is_ok())
            .unwrap_or(false);
        if (fmt == Fmt::One && first.cast::<pyo3::types::PyString>().is_ok())
            || (fmt != Fmt::One && elem_is_str)
        {
            return Err(PyTypeError::new_err(
                "Members cannot be specified as a string",
            ));
        }

        let mut current = first;
        loop {
            let (members, idx, extra_attrs): (
                Bound<PyAny>,
                Option<Bound<PyAny>>,
                serde_json::Map<String, Value>,
            ) = match fmt {
                Fmt::One => (current.clone(), None, serde_json::Map::new()),
                Fmt::Two => (
                    current.get_item(0)?,
                    Some(current.get_item(1)?),
                    serde_json::Map::new(),
                ),
                Fmt::Three => {
                    let d = current
                        .get_item(1)?
                        .cast_into::<PyDict>()
                        .map_err(|_| xgi_error("Invalid ebunch format"))?;
                    let mut m = serde_json::Map::new();
                    for (k, v) in d.iter() {
                        m.insert(k.str()?.to_string(), py_any_to_json(&v)?);
                    }
                    (current.get_item(0)?, None, m)
                }
                Fmt::Four => {
                    let d = current
                        .get_item(2)?
                        .cast_into::<PyDict>()
                        .map_err(|_| xgi_error("Invalid ebunch format"))?;
                    let mut m = serde_json::Map::new();
                    for (k, v) in d.iter() {
                        m.insert(k.str()?.to_string(), py_any_to_json(&v)?);
                    }
                    (current.get_item(0)?, Some(current.get_item(1)?), m)
                }
            };
            // XGI spends an auto id on the dropped simplex in formats 1 and 3.
            let spend_id = matches!(fmt, Fmt::One | Fmt::Three);
            if self.add_truncated(py, &members, max_order, with_faces, spend_id)? {
                match iter.next() {
                    Some(r) => current = r?,
                    None => break,
                }
                continue;
            }
            let mut merged = base_attr.clone();
            for (k, v) in extra_attrs {
                merged.insert(k, v);
            }
            self.add_simplex_impl_attrs(py, &members, idx.as_ref(), merged, with_faces, false)?;

            match iter.next() {
                Some(r) => current = r?,
                None => break,
            }
        }
        Ok(())
    }

    /// `max_order` truncation for `add_simplices_from`. Returns false, changing nothing, when the
    /// simplex is added as usual: no `max_order`, it fits (at most `max_order + 1` members), it is
    /// empty, or it is already in the complex (XGI checks those two first and skips the simplex).
    /// Otherwise the simplex itself is dropped and its faces of order at most `max_order` are added
    /// without attributes; with `max_order < 1` that leaves only its nodes. XGI 1.1 adds every proper
    /// face of size >= 2 instead, whatever `max_order` is (D44). `spend_id` gives the dropped simplex
    /// the next auto id first, so the faces come after it.
    fn add_truncated(
        &mut self,
        py: Python<'_>,
        members: &Bound<'_, PyAny>,
        max_order: Option<i64>,
        with_faces: bool,
        spend_id: bool,
    ) -> PyResult<bool> {
        let Some(k) = max_order else {
            return Ok(false);
        };
        let Ok(it) = members.try_iter() else {
            return Ok(false); // the usual path raises XGI's error
        };
        let mut objs: Vec<Bound<PyAny>> = Vec::new();
        for m in it {
            objs.push(m?);
        }
        let n = objs.len() as i64;
        if n == 0 || n <= k.saturating_add(1) {
            return Ok(false);
        }
        let mut keys = Vec::with_capacity(objs.len());
        for o in &objs {
            match self.node_ids.get_key(o)? {
                Some(key) => keys.push(key),
                None => break,
            }
        }
        if keys.len() == objs.len() && self.inner.has_simplex(&keys) {
            return Ok(false);
        }
        self.frozen_check()?;
        if spend_id {
            let next = self.inner.next_edge_id();
            self.inner.update_uid_counter(next);
        }
        let size = k.saturating_add(1);
        if size < 2 {
            for o in &objs {
                let key = self.node_ids.intern(o)?;
                if !self.inner.has_node(&key) {
                    self.inner
                        .add_node(&key, Value::Object(serde_json::Map::new()));
                }
            }
            return Ok(true);
        }
        let size = size as usize;
        // Every `size`-subset in lexicographic index order; each brings its own faces.
        let mut pick: Vec<usize> = (0..size).collect();
        loop {
            let face = PyTuple::new(py, pick.iter().map(|&i| &objs[i]))?;
            self.add_simplex_impl_attrs(
                py,
                face.as_any(),
                None,
                serde_json::Map::new(),
                with_faces,
                false,
            )?;
            let Some(i) = (0..size).rev().find(|&i| pick[i] != i + objs.len() - size) else {
                break;
            };
            pick[i] += 1;
            for j in i + 1..size {
                pick[j] = pick[j - 1] + 1;
            }
        }
        Ok(true)
    }

    /// Register every core edge id not yet known to `self.edge_ids` as a fresh Python `int` id —
    /// covers auto-assigned top-simplex ids and every auto-assigned face id `add_simplex`/`close`
    /// minted underneath (the core does not report which ids it created).
    fn register_new_edge_ids(&mut self, py: Python<'_>) -> PyResult<()> {
        for eid in self.inner.edge_ids() {
            if self.edge_ids.get_obj(py, &eid).is_none() {
                self.edge_ids.intern(&int_or_str_pyobj(py, &eid)?)?;
            }
        }
        Ok(())
    }
}

// ---------------------------------------------------------------------------------------------
// NodeView / EdgeView (scoped to a SimplicialComplex)
// ---------------------------------------------------------------------------------------------

#[pyclass(name = "SCNodeView", module = "hypergraph_rs")]
pub struct PySCNodeView {
    pub sc: Py<PySimplicialComplex>,
    /// `None` = every node; `Some` = a group returned by `duplicate_groups`.
    pub ids: Option<Vec<String>>,
}

impl PySCNodeView {
    fn effective_ids(&self, sc: &PySimplicialComplex) -> Vec<String> {
        self.ids.clone().unwrap_or_else(|| sc.inner.node_ids())
    }
}

#[pymethods]
impl PySCNodeView {
    fn __len__(&self, py: Python<'_>) -> usize {
        let sc = self.sc.borrow(py);
        self.effective_ids(&sc).len()
    }

    /// `S.nodes(bunch)` — a sub-view scoped to `bunch`, ordered by the global node order. XGI
    /// parity: `IDView.__call__` → `from_view` (xgi/core/views.py), which raises `IDNotFound` for
    /// an id not in the complex.
    fn __call__(&self, py: Python<'_>, bunch: &Bound<'_, PyAny>) -> PyResult<PySCNodeView> {
        let sc = self.sc.borrow(py);
        let mut wanted: std::collections::HashSet<String> = std::collections::HashSet::new();
        for item in bunch.try_iter()? {
            let item = item?;
            let repr = item.repr().map(|r| r.to_string()).unwrap_or_default();
            let core = sc
                .node_ids
                .get_key(&item)?
                .ok_or_else(|| id_not_found(&repr))?;
            wanted.insert(core);
        }
        let ids: Vec<String> = sc
            .inner
            .node_ids()
            .into_iter()
            .filter(|i| wanted.contains(i))
            .collect();
        Ok(PySCNodeView {
            sc: self.sc.clone_ref(py),
            ids: Some(ids),
        })
    }

    fn __iter__(&self, py: Python<'_>) -> PyResult<Py<pyo3::types::PyIterator>> {
        let sc = self.sc.borrow(py);
        let items: Vec<Py<PyAny>> = self
            .effective_ids(&sc)
            .iter()
            .filter_map(|c| sc.node_ids.get_obj(py, c).map(|o| o.unbind()))
            .collect();
        drop(sc);
        Ok(PyList::new(py, items)?.into_any().try_iter()?.unbind())
    }

    fn __contains__(&self, py: Python<'_>, n: &Bound<'_, PyAny>) -> bool {
        let sc = self.sc.borrow(py);
        match sc.node_ids.get_key(n) {
            Ok(Some(k)) => self.effective_ids(&sc).contains(&k),
            _ => false,
        }
    }

    /// `S.nodes.memberships(n=None, dtype=dict)`: the SET of simplex ids of `n`, or, without `n`, the
    /// sets of every node of this view as a dict (the default) or a list in view order; any other
    /// `dtype` raises `XGIError("Unrecognized dtype ...")`, as on a hypergraph's node view.
    #[pyo3(signature = (n=None, dtype=None))]
    fn memberships(
        &self,
        py: Python<'_>,
        n: Option<&Bound<'_, PyAny>>,
        dtype: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<Py<PyAny>> {
        let sc = self.sc.borrow(py);
        let set_of = |nid: &str| -> PyResult<Bound<'_, PySet>> {
            let set = PySet::empty(py)?;
            for e in sc.inner.memberships(nid).unwrap_or_default() {
                if let Some(o) = sc.edge_ids.get_obj(py, &e) {
                    set.add(o)?;
                }
            }
            Ok(set)
        };
        match n {
            Some(n) => {
                let repr = n.repr().map(|r| r.to_string()).unwrap_or_default();
                let core = sc.node_ids.get_key(n)?.ok_or_else(|| id_not_found(&repr))?;
                Ok(set_of(&core)?.into_any().unbind())
            }
            None => {
                let as_dict = crate::views::node_dtype_is_dict(py, dtype)?;
                let d = PyDict::new(py);
                for nid in self.effective_ids(&sc) {
                    let Some(obj) = sc.node_ids.get_obj(py, &nid) else {
                        continue;
                    };
                    d.set_item(obj, set_of(&nid)?)?;
                }
                if as_dict {
                    Ok(d.into_any().unbind())
                } else {
                    Ok(d.values().into_any().unbind())
                }
            }
        }
    }

    /// `S.nodes.duplicate_groups()`: groups of nodes with the same edge memberships. Like XGI's
    /// `IDView.duplicate_groups` (xgi/core/views.py), which iterates the whole network's ids
    /// (`self._id_dict`), it groups the whole complex whatever this view is scoped to.
    fn duplicate_groups(&self, py: Python<'_>) -> Vec<PySCNodeView> {
        let sc = self.sc.borrow(py);
        let groups = sc.inner.node_duplicate_groups();
        drop(sc);
        groups
            .into_iter()
            .map(|g| PySCNodeView {
                sc: self.sc.clone_ref(py),
                ids: Some(g),
            })
            .collect()
    }

    /// Sub-view of nodes that duplicate an earlier one (same edge-membership set).
    fn duplicates(&self, py: Python<'_>) -> PyResult<Py<PyList>> {
        let sc = self.sc.borrow(py);
        use std::collections::BTreeMap;
        let mut groups: BTreeMap<Vec<String>, Vec<String>> = BTreeMap::new();
        for nid in sc.inner.node_ids() {
            let mut memberships: Vec<String> = sc
                .inner
                .edge_ids()
                .into_iter()
                .filter(|eid| sc.inner.members(eid).unwrap_or_default().contains(&nid))
                .collect();
            memberships.sort();
            groups.entry(memberships).or_default().push(nid);
        }
        let mut dups: Vec<String> = Vec::new();
        for group in groups.values() {
            if group.len() > 1 {
                let mut sorted = group.clone();
                sorted.sort();
                dups.extend(sorted.into_iter().skip(1));
            }
        }
        let list = PyList::empty(py);
        for nid in dups {
            if let Some(obj) = sc.node_ids.get_obj(py, &nid) {
                list.append(obj)?;
            }
        }
        Ok(list.unbind())
    }
}

#[pyclass(name = "SCEdgeView", module = "hypergraph_rs")]
pub struct PySCEdgeView {
    pub sc: Py<PySimplicialComplex>,
    pub ids: Option<Vec<String>>,
}

impl PySCEdgeView {
    fn effective_ids(&self, sc: &PySimplicialComplex) -> Vec<String> {
        self.ids.clone().unwrap_or_else(|| sc.inner.edge_ids())
    }
}

#[pymethods]
impl PySCEdgeView {
    fn __len__(&self, py: Python<'_>) -> usize {
        let sc = self.sc.borrow(py);
        self.effective_ids(&sc).len()
    }

    /// `S.edges(bunch)` — a sub-view scoped to `bunch`, ordered by the global edge order.
    fn __call__(&self, py: Python<'_>, bunch: &Bound<'_, PyAny>) -> PyResult<PySCEdgeView> {
        let sc = self.sc.borrow(py);
        let mut wanted: std::collections::HashSet<String> = std::collections::HashSet::new();
        for item in bunch.try_iter()? {
            let item = item?;
            let repr = item.repr().map(|r| r.to_string()).unwrap_or_default();
            let core = sc
                .edge_ids
                .get_key(&item)?
                .ok_or_else(|| id_not_found(&repr))?;
            wanted.insert(core);
        }
        let ids: Vec<String> = sc
            .inner
            .edge_ids()
            .into_iter()
            .filter(|i| wanted.contains(i))
            .collect();
        Ok(PySCEdgeView {
            sc: self.sc.clone_ref(py),
            ids: Some(ids),
        })
    }

    fn __iter__(&self, py: Python<'_>) -> PyResult<Py<pyo3::types::PyIterator>> {
        let sc = self.sc.borrow(py);
        let items: Vec<Py<PyAny>> = self
            .effective_ids(&sc)
            .iter()
            .filter_map(|c| sc.edge_ids.get_obj(py, c).map(|o| o.unbind()))
            .collect();
        drop(sc);
        Ok(PyList::new(py, items)?.into_any().try_iter()?.unbind())
    }

    fn __contains__(&self, py: Python<'_>, e: &Bound<'_, PyAny>) -> bool {
        let sc = self.sc.borrow(py);
        match sc.edge_ids.get_key(e) {
            Ok(Some(core)) => self.effective_ids(&sc).contains(&core),
            _ => false,
        }
    }

    /// `S.edges.members(e=None, dtype=dict)` — node ids of simplex `e` (a SET), or all simplices
    /// as a list/dict of sets when `e` is omitted.
    #[pyo3(signature = (e=None, dtype=None))]
    fn members(
        &self,
        py: Python<'_>,
        e: Option<&Bound<'_, PyAny>>,
        dtype: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<Py<PyAny>> {
        let sc = self.sc.borrow(py);
        // XGI parity: SimplicialComplex simplex-member sets are `frozenset`s (immutable, hashable
        // — `set(S.edges.members())` must work), unlike Hypergraph's mutable-`set` edges.
        let set_for = |py: Python<'_>, core: &str| -> PyResult<Py<pyo3::types::PyFrozenSet>> {
            let members: Vec<Py<PyAny>> = sc
                .inner
                .members(core)
                .unwrap_or_default()
                .iter()
                .filter_map(|nid| sc.node_ids.get_obj(py, nid).map(|o| o.unbind()))
                .collect();
            Ok(pyo3::types::PyFrozenSet::new(py, &members)?.unbind())
        };
        match e {
            Some(e) => {
                let repr = e.repr().map(|r| r.to_string()).unwrap_or_default();
                let core = sc.edge_ids.get_key(e)?.ok_or_else(|| id_not_found(&repr))?;
                if !self.effective_ids(&sc).contains(&core) {
                    return Err(id_not_found(&repr));
                }
                Ok(set_for(py, &core)?.into_any())
            }
            None => {
                let is_dict = crate::views::PyEdgeView::dtype_is_valid(py, dtype)?;
                if is_dict {
                    let d = PyDict::new(py);
                    for eid in self.effective_ids(&sc) {
                        let Some(obj) = sc.edge_ids.get_obj(py, &eid) else {
                            continue;
                        };
                        d.set_item(obj, set_for(py, &eid)?)?;
                    }
                    Ok(d.into_any().unbind())
                } else {
                    let list = PyList::empty(py);
                    for eid in self.effective_ids(&sc) {
                        list.append(set_for(py, &eid)?)?;
                    }
                    Ok(list.into_any().unbind())
                }
            }
        }
    }

    /// `S.edges.filterby(stat, val, mode="eq")`: `stat` is `"size"`, `"order"` or, as on
    /// `EdgeView.filterby`, the name of a simplex attribute (simplices without it are left out). `mode` is
    /// one of `EdgeView.filterby`'s modes or a callable `mode(value, val) -> bool`.
    #[pyo3(signature = (stat, val, mode=None), text_signature = "($self, stat, val, mode='eq')")]
    fn filterby(
        &self,
        py: Python<'_>,
        stat: &str,
        val: Bound<'_, PyAny>,
        mode: Option<Bound<'_, PyAny>>,
    ) -> PyResult<PySCEdgeView> {
        let mode_obj = mode.unwrap_or_else(|| pyo3::types::PyString::new(py, "eq").into_any());
        let sc = self.sc.borrow(py);
        let mut ids = Vec::new();
        for eid in self.effective_ids(&sc) {
            let size = sc.inner.members(&eid).map(|m| m.len()).unwrap_or(0) as i64;
            let value: Bound<'_, PyAny> = match stat {
                "size" => size.into_pyobject(py)?.into_any(),
                "order" => (size - 1).into_pyobject(py)?.into_any(),
                other => match sc
                    .inner
                    .edge_attrs(&eid)
                    .and_then(|a| a.get(other))
                    .cloned()
                {
                    Some(v) => json_to_py(py, &v)?,
                    None => continue,
                },
            };
            if crate::views::eval_mode(&mode_obj, &value, &val)? {
                ids.push(eid);
            }
        }
        drop(sc);
        Ok(PySCEdgeView {
            sc: self.sc.clone_ref(py),
            ids: Some(ids),
        })
    }

    /// `S.edges.duplicate_groups()`: groups of simplices with the same members (always empty for
    /// a valid complex). Like XGI's `IDView.duplicate_groups` (xgi/core/views.py), which iterates the
    /// whole network's ids (`self._id_dict`), it groups the whole complex whatever this view filters.
    fn duplicate_groups(&self, py: Python<'_>) -> Vec<PySCEdgeView> {
        let sc = self.sc.borrow(py);
        let groups = sc.inner.edge_duplicate_groups();
        drop(sc);
        groups
            .into_iter()
            .map(|g| PySCEdgeView {
                sc: self.sc.clone_ref(py),
                ids: Some(g),
            })
            .collect()
    }

    /// Sub-view of edges that duplicate an earlier one (same member-set).
    fn duplicates(&self, py: Python<'_>) -> PyResult<Py<PyList>> {
        let sc = self.sc.borrow(py);
        use std::collections::BTreeMap;
        let mut groups: BTreeMap<Vec<String>, Vec<String>> = BTreeMap::new();
        for eid in sc.inner.edge_ids() {
            let mut mem = sc.inner.members(&eid).unwrap_or_default();
            mem.sort();
            groups.entry(mem).or_default().push(eid);
        }
        let mut dups: Vec<String> = Vec::new();
        for group in groups.values() {
            if group.len() > 1 {
                let mut sorted = group.clone();
                sorted.sort();
                dups.extend(sorted.into_iter().skip(1));
            }
        }
        let list = PyList::empty(py);
        for eid in dups {
            if let Some(obj) = sc.edge_ids.get_obj(py, &eid) {
                list.append(obj)?;
            }
        }
        Ok(list.unbind())
    }

    /// Sub-view of maximal simplices (not a face of any other simplex).
    #[pyo3(signature = (strict=false))]
    fn maximal(&self, py: Python<'_>, strict: bool) -> PyResult<Py<PyList>> {
        let sc = self.sc.borrow(py);
        let mut member_sets: Vec<(String, std::collections::BTreeSet<String>)> = sc
            .inner
            .edge_ids()
            .into_iter()
            .map(|eid| {
                let m: std::collections::BTreeSet<String> = sc
                    .inner
                    .members(&eid)
                    .unwrap_or_default()
                    .into_iter()
                    .collect();
                (eid, m)
            })
            .collect();
        member_sets.sort_by(|a, b| a.0.cmp(&b.0));
        let ids: Vec<String> = member_sets
            .iter()
            .filter(|(eid, m)| {
                !member_sets.iter().any(|(other_eid, other_m)| {
                    if other_eid == eid {
                        return false;
                    }
                    let is_subset = m.is_subset(other_m);
                    if strict {
                        is_subset && m != other_m
                    } else {
                        is_subset
                    }
                })
            })
            .map(|(eid, _)| eid.clone())
            .collect();
        let list = PyList::empty(py);
        for eid in sc.inner.edge_ids() {
            if ids.contains(&eid) {
                if let Some(obj) = sc.edge_ids.get_obj(py, &eid) {
                    list.append(obj)?;
                }
            }
        }
        Ok(list.unbind())
    }

    /// `S.edges[e]` -> attribute dict.
    fn __getitem__(&self, py: Python<'_>, e: &Bound<'_, PyAny>) -> PyResult<Py<PyDict>> {
        let sc = self.sc.borrow(py);
        let repr = e.repr().map(|r| r.to_string()).unwrap_or_default();
        let core = sc
            .edge_ids
            .get_key(e)?
            .ok_or_else(|| crate::errors::id_not_found(&repr))?;
        let d = PyDict::new(py);
        if let Some(Value::Object(m)) = sc.inner.edge_attrs(&core).cloned() {
            for (k, v) in m {
                d.set_item(k, json_to_py(py, &v)?)?;
            }
        }
        Ok(d.unbind())
    }
}

// ---------------------------------------------------------------------------------------------
// subhypergraph (module-level global view; works over PyHypergraph)
// ---------------------------------------------------------------------------------------------

/// `xgi.subhypergraph(H, nodes=None, edges=None, keep_isolates=True)`.
/// XGI parity: globalviews.py:19-74. Unknown ids in `nodes`/`edges` are simply not present in the
/// selection (never interned — read-only, matches `has_node`/`has_edge` id lookups elsewhere).
#[pyfunction]
#[allow(non_snake_case)]
#[pyo3(signature = (H, nodes=None, edges=None, keep_isolates=true))]
fn subhypergraph(
    py: Python<'_>,
    H: PyRef<'_, PyHypergraph>,
    nodes: Option<Bound<'_, PyAny>>,
    edges: Option<Bound<'_, PyAny>>,
    keep_isolates: bool,
) -> PyResult<PyHypergraph> {
    let node_core: Option<Vec<String>> = match nodes {
        Some(ns) => {
            let mut v = Vec::new();
            for n in ns.try_iter()? {
                if let Some(c) = H.node_ids.get_key(&n?)? {
                    v.push(c);
                }
            }
            Some(v)
        }
        None => None,
    };
    let edge_core: Option<Vec<String>> = match edges {
        Some(es) => {
            let mut v = Vec::new();
            for e in es.try_iter()? {
                if let Some(c) = H.edge_ids.get_key(&e?)? {
                    v.push(c);
                }
            }
            Some(v)
        }
        None => None,
    };

    let new_inner = hypergraph_rs::subhypergraph(
        &H.inner,
        node_core.as_deref(),
        edge_core.as_deref(),
        keep_isolates,
    );

    // Rebuild id maps over the retained ids only, reusing the parent's Python objects
    // (so `nodes`/`edges` on the sub-hypergraph still yield the original ints/strings/tuples).
    let mut node_ids = PyIdMap::new();
    for nid in new_inner.node_ids() {
        if let Some(obj) = H.node_ids.get_obj(py, &nid) {
            node_ids.intern(&obj)?;
        }
    }
    let mut edge_ids = PyIdMap::new();
    for eid in new_inner.edge_ids() {
        if let Some(obj) = H.edge_ids.get_obj(py, &eid) {
            edge_ids.intern(&obj)?;
        }
    }

    Ok(PyHypergraph {
        inner: new_inner,
        node_ids,
        edge_ids,
        net_attr: H.net_attr.clone(),
    })
}

/// `hypergraph_rs._reconstruct_simplicial_complex(state)` — the pickle `__reduce__` reconstruction
/// hook. `state` is `{"nodes": {obj: attrs}, "edges": [(idx, members, attrs), ...] in id order,
/// "net_attr": {...}, "edge_uid": int}`; every face of each simplex must be in the list.
#[pyfunction(name = "_reconstruct_simplicial_complex")]
fn reconstruct_simplicial_complex(state: Bound<'_, PyDict>) -> PyResult<PySimplicialComplex> {
    let mut node_ids = PyIdMap::new();
    let mut edge_ids = PyIdMap::new();
    let nodes: Bound<PyDict> = state
        .get_item("nodes")?
        .ok_or_else(|| xgi_error("missing 'nodes' in pickled state"))?
        .cast_into()
        .map_err(|_| xgi_error("'nodes' must be a dict"))?;
    let mut core_nodes: Vec<(String, Value)> = Vec::new();
    for (k, v) in nodes.iter() {
        let attrd: Bound<PyDict> = v
            .cast_into()
            .map_err(|_| xgi_error("node attrs must be a dict"))?;
        core_nodes.push((node_ids.intern(&k)?, py_dict_to_json(&attrd)?));
    }
    let edges: Bound<PyList> = state
        .get_item("edges")?
        .ok_or_else(|| xgi_error("missing 'edges' in pickled state"))?
        .cast_into()
        .map_err(|_| xgi_error("'edges' must be a list"))?;
    let mut core_edges: Vec<(String, Vec<String>, Value)> = Vec::new();
    for item in edges.iter() {
        let t: Bound<PyTuple> = item
            .cast_into()
            .map_err(|_| xgi_error("edge entry must be a tuple"))?;
        let idx = edge_ids.intern(&t.get_item(0)?)?;
        let mut members = Vec::new();
        for m in t.get_item(1)?.try_iter()? {
            members.push(node_ids.intern(&m?)?);
        }
        let attrd: Bound<PyDict> = t
            .get_item(2)?
            .cast_into()
            .map_err(|_| xgi_error("edge attrs must be a dict"))?;
        core_edges.push((idx, members, py_dict_to_json(&attrd)?));
    }
    let inner = CoreSC::from_closed_simplices(core_nodes, core_edges)
        .map_err(|e| xgi_error(format!("cannot rebuild the simplicial complex: {e}")))?;
    let mut sc = PySimplicialComplex {
        inner,
        node_ids,
        edge_ids,
        net_attr: serde_json::Map::new(),
    };
    let net: Bound<PyDict> = state
        .get_item("net_attr")?
        .ok_or_else(|| xgi_error("missing 'net_attr' in pickled state"))?
        .cast_into()
        .map_err(|_| xgi_error("'net_attr' must be a dict"))?;
    for (k, v) in net.iter() {
        sc.net_attr
            .insert(k.str()?.to_string(), py_any_to_json(&v)?);
    }
    crate::hypergraph::restore_edge_uid(&state, |i| sc.inner.update_uid_counter(i))?;
    Ok(sc)
}

/// A Python dict of attributes as a JSON object (keys as strings, as the other hooks do).
fn py_dict_to_json(d: &Bound<'_, PyDict>) -> PyResult<Value> {
    let mut m = serde_json::Map::new();
    for (k, v) in d.iter() {
        m.insert(k.str()?.to_string(), py_any_to_json(&v)?);
    }
    Ok(Value::Object(m))
}

pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PySimplicialComplex>()?;
    m.add_class::<PySCNodeView>()?;
    m.add_class::<PySCEdgeView>()?;
    m.add_function(pyo3::wrap_pyfunction!(subhypergraph, m)?)?;
    let func = pyo3::wrap_pyfunction!(reconstruct_simplicial_complex, m)?;
    func.setattr("__module__", "hypergraph_rs")?;
    m.add_function(func)?;
    Ok(())
}

/// `max_order=None` or an int (XGI compares it with `len(members)`).
fn max_order_arg(max_order: Option<Bound<'_, PyAny>>) -> PyResult<Option<i64>> {
    match max_order {
        Some(m) if !m.is_none() => Ok(Some(m.extract::<i64>()?)),
        _ => Ok(None),
    }
}
