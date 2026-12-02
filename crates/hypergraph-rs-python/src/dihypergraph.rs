//! PyO3 binding for the core `DiHypergraph` (Task 6). Mirrors Task 4's `PyHypergraph` CRUD +
//! Task 5's `PyNodeView`/`PyEdgeView` proxy pattern, adapted for directed `(tail, head)` edges.
//! XGI parity: `xgi.DiHypergraph` (dihypergraph.py). Directed `add_edge` takes a
//! `(tail_set, head_set)` pair (`conftest.py:diedgelist1` = `({1,2,3},{4})`).

use hypergraph_rs::core::error::EdgeError;
use hypergraph_rs::core::kinds::DiRole;
use hypergraph_rs::MembershipError;
use pyo3::exceptions::{PyTypeError, PyValueError};
use pyo3::gc::PyVisit;
use pyo3::prelude::*;
use pyo3::types::{PyDict, PyList, PySet, PyString, PyTuple};
use pyo3::PyTraverseError;

use crate::attrs::{self, Attrs, CoreDiHypergraph};
use crate::errors::{id_not_found, xgi_error};
use crate::hypergraph::int_or_str_pyobj;
use crate::pyid::{node_items, split_node_item, PyIdMap};
use crate::views::node_dtype_is_dict;

fn warn_user(py: Python<'_>, msg: &str) -> PyResult<()> {
    py.import("warnings")?.call_method1(
        "warn",
        (msg, py.get_type::<pyo3::exceptions::PyUserWarning>()),
    )?;
    Ok(())
}

fn parse_direction(direction: &str) -> PyResult<DiRole> {
    match direction {
        "in" => Ok(DiRole::Tail),
        "out" => Ok(DiRole::Head),
        _ => Err(PyValueError::new_err("Invalid direction!")),
    }
}

#[pyclass(name = "DiHypergraph", module = "hypergraph_rs", subclass, weakref)]
pub struct PyDiHypergraph {
    pub inner: CoreDiHypergraph,
    pub node_ids: PyIdMap,
    pub edge_ids: PyIdMap,
    /// The network attributes: XGI's `_net_attr` dict itself.
    pub net_attr: Py<PyDict>,
    /// `DH.nodes` and `DH.edges`, kept once made.
    pub views: crate::views::ViewCache<PyDiNodeView, PyDiEdgeView>,
}

#[pymethods]
impl PyDiHypergraph {
    /// Python's garbage collector asks for every object the network refers to, so that a cycle
    /// through it (`H["self"] = H`, an attribute holding `H.nodes`, an id that refers to `H`) is
    /// collected, as an XGI network's is. Without allocation or the interpreter, as `tp_traverse`
    /// requires.
    fn __traverse__(&self, visit: PyVisit<'_>) -> Result<(), PyTraverseError> {
        attrs::traverse(self.inner.attrs(), &visit)?;
        self.node_ids.traverse(&visit)?;
        self.edge_ids.traverse(&visit)?;
        self.views.traverse(&visit)?;
        visit.call(&self.net_attr)
    }

    /// Breaks a cycle the collector found: the network lets go of its nodes, edges, ids, views
    /// and attribute dicts, and is left empty. The dicts are not emptied, since one may still be in
    /// use elsewhere (`d = H.nodes[1]`), and they are released after the borrow ends, so a
    /// finalizer that runs then and reaches the network finds it empty rather than borrowed.
    fn __clear__(slf: &Bound<'_, Self>) {
        let Ok(mut net) = slf.try_borrow_mut() else {
            return;
        };
        let released = (
            std::mem::take(&mut net.inner),
            std::mem::take(&mut net.node_ids),
            std::mem::take(&mut net.edge_ids),
            std::mem::replace(&mut net.net_attr, PyDict::new(slf.py()).unbind()),
            std::mem::take(&mut net.views),
        );
        drop(net);
        drop(released);
    }

    #[doc = include_str!("../xgi-docs/DiHypergraph.clear.txt")]
    // `DH.clear(remove_net_attr=True)`: removes every node and edge with their attributes, and the
    // network attributes unless `remove_net_attr` is false. XGI parity (`dihypergraph.py:1066`):
    // the edge-id counter is not reset.
    #[pyo3(signature = (remove_net_attr=true))]
    fn clear(&mut self, py: Python<'_>, remove_net_attr: bool) -> PyResult<()> {
        self.frozen_check()?;
        self.inner.clear();
        self.node_ids = PyIdMap::new();
        self.edge_ids = PyIdMap::new();
        if remove_net_attr {
            self.net_attr.bind(py).clear();
        }
        Ok(())
    }
    /// As `Hypergraph`: `__new__` takes any arguments and makes an empty network, `__init__`
    /// fills it, so a subclass's own `__init__` can call `super().__init__(data, **attr)`.
    #[new]
    #[pyo3(signature = (*_args, **_kwargs), text_signature = "(incoming_data=None, **attr)")]
    fn new(
        py: Python<'_>,
        _args: &Bound<'_, PyTuple>,
        _kwargs: Option<&Bound<'_, PyDict>>,
    ) -> Self {
        Self::empty(py)
    }

    /// `DiHypergraph(incoming_data=None, **attr)`. XGI 1.1: start empty, read the data, then set
    /// the keyword attributes, which win over any the data brings.
    #[pyo3(signature = (incoming_data=None, **attr))]
    fn __init__(
        &mut self,
        py: Python<'_>,
        incoming_data: Option<Bound<'_, PyAny>>,
        attr: Option<Bound<'_, PyDict>>,
    ) -> PyResult<()> {
        crate::attrs::check_keywords(attr.as_ref())?;
        *self = Self::empty(py);
        if let Some(data) = incoming_data {
            self.ingest(py, &crate::hypergraph::plain_mapping(data)?)?;
        }
        if let Some(a) = attr {
            self.net_attr.bind(py).update(a.as_mapping())?;
        }
        Ok(())
    }

    /// `DH[attr]`: a network attribute. XGI 1.1 (`dihypergraph.py:230`): a missing one is
    /// `XGIError("This attribute has not been set.")`.
    fn __getitem__(&self, py: Python<'_>, key: &Bound<'_, PyAny>) -> PyResult<Py<PyAny>> {
        crate::hypergraph::net_attr_item(self.net_attr.bind(py), key)
    }

    /// `DH[attr] = value`: writes a network attribute.
    fn __setitem__(
        &self,
        py: Python<'_>,
        key: &Bound<'_, PyAny>,
        value: &Bound<'_, PyAny>,
    ) -> PyResult<()> {
        self.net_attr.bind(py).set_item(key, value)
    }

    fn __len__(&self) -> usize {
        self.inner.num_nodes()
    }

    /// `iter(DH)`: the node ids, in the order they were added (XGI's `DiHypergraph.__iter__`,
    /// `iter(self._node)`). Without it Python fell back to `DH[0]`, `DH[1]`, ..., the network
    /// attributes, and raised `XGIError`.
    fn __iter__(&self, py: Python<'_>) -> PyResult<Py<pyo3::types::PyIterator>> {
        let list = PyList::empty(py);
        for nid in self.inner.node_ids() {
            if let Some(obj) = self.node_ids.get_obj(py, &nid) {
                list.append(obj)?;
            }
        }
        Ok(list.into_any().try_iter()?.unbind())
    }

    fn __str__(slf: &Bound<'_, Self>) -> PyResult<String> {
        let py = slf.py();
        let cls = slf.get_type().name()?;
        let this = slf.borrow();
        let (n, m) = (this.inner.num_nodes(), this.inner.num_edges());
        match this.net_attr.bind(py).get_item("name")? {
            Some(v) => {
                let s = py
                    .import("builtins")?
                    .getattr("format")?
                    .call1((v,))?
                    .to_string();
                Ok(format!("{cls} named {s} with {n} nodes and {m} hyperedges"))
            }
            None => Ok(format!("Unnamed {cls} with {n} nodes and {m} hyperedges")),
        }
    }

    fn __repr__(slf: &Bound<'_, Self>) -> PyResult<String> {
        let py = slf.py();
        let edges = PyDiEdgeView {
            dh: slf.clone().unbind(),
            ids: None,
        };
        let members = edges.dimembers(py, None, None)?;
        Ok(format!(
            "{}({})",
            slf.get_type().name()?,
            members.bind(py).repr()?
        ))
    }

    /// `DH1 == DH2`. XGI 1.1 (`dihypergraph.py:209`): `algorithms.equal(self, H)`.
    fn __eq__(slf: &Bound<'_, Self>, other: &Bound<'_, PyAny>) -> PyResult<bool> {
        slf.py()
            .import("hypergraph_rs.algorithms")?
            .getattr("equal")?
            .call1((slf, other))?
            .is_truthy()
    }

    #[getter]
    fn num_nodes(&self) -> usize {
        self.inner.num_nodes()
    }
    #[getter]
    fn num_edges(&self) -> usize {
        self.inner.num_edges()
    }

    /// `DH._net_attr`: the network attributes' dict itself, as in XGI.
    #[getter]
    fn _net_attr(&self, py: Python<'_>) -> Py<PyDict> {
        self.net_attr.clone_ref(py)
    }

    /// `DH._net_attr = d`: the network attributes become `d` itself.
    #[setter(_net_attr)]
    fn set_net_attr(&mut self, d: Bound<'_, PyDict>) {
        self.net_attr = d.unbind();
    }

    /// `DH._node_attr`: `{node: attrs}`, each `attrs` the node's dict itself, as a live mapping
    /// over the network (D27), as `Hypergraph._node_attr`.
    #[getter]
    fn _node_attr(slf: &Bound<'_, Self>) -> PyResult<Py<PyAny>> {
        crate::hypergraph::network_dict(slf.as_any(), "NodeAttrDict")
    }

    /// `DH._edge_attr`: `{edge: attrs}`, as `_node_attr`.
    #[getter]
    fn _edge_attr(slf: &Bound<'_, Self>) -> PyResult<Py<PyAny>> {
        crate::hypergraph::network_dict(slf.as_any(), "EdgeAttrDict")
    }

    /// `DH._edge`: `{edge: {"in": tail, "out": head}}`, XGI's internal layout, as a live mapping.
    #[getter]
    fn _edge(slf: &Bound<'_, Self>) -> PyResult<Py<PyAny>> {
        crate::hypergraph::network_dict(slf.as_any(), "EdgeDict")
    }

    /// `DH._node`: `{node: {"in": edges, "out": edges}}`, `"in"` the edges whose head holds the
    /// node and `"out"` those whose tail does, as XGI's `add_edge` fills it; a live mapping.
    #[getter]
    fn _node(slf: &Bound<'_, Self>) -> PyResult<Py<PyAny>> {
        crate::hypergraph::network_dict(slf.as_any(), "NodeDict")
    }

    /// `DH._edge[e]`: `{"in": tail, "out": head}`, new sets. A missing id raises XGI's
    /// `IDNotFound("ID e not found")`, an unhashable one Python's error for a dict key.
    fn _edge_item<'py>(
        &self,
        py: Python<'py>,
        e: &Bound<'py, PyAny>,
    ) -> PyResult<Bound<'py, PyDict>> {
        let core = self
            .edge_ids
            .get_key(e)?
            .ok_or_else(|| id_not_found(&crate::errors::id_str(e)))?;
        let (tail, head) = self.inner.dimembers(&core).unwrap_or_default();
        let entry = PyDict::new(py);
        entry.set_item("in", self.node_set(py, tail)?)?;
        entry.set_item("out", self.node_set(py, head)?)?;
        Ok(entry)
    }

    /// `DH._node[n]`: `{"in": edges, "out": edges}`, new sets, as `_edge_item`.
    fn _node_item<'py>(
        &self,
        py: Python<'py>,
        n: &Bound<'py, PyAny>,
    ) -> PyResult<Bound<'py, PyDict>> {
        let core = self
            .node_ids
            .get_key(n)?
            .ok_or_else(|| id_not_found(&crate::errors::id_str(n)))?;
        let (in_e, out_e) = self.inner.dimemberships(&core).unwrap_or_default();
        let entry = PyDict::new(py);
        entry.set_item("in", self.edge_set(py, in_e)?)?;
        entry.set_item("out", self.edge_set(py, out_e)?)?;
        Ok(entry)
    }

    /// `DH._node_attr[n]`: `n`'s attribute dict itself, as `_edge_item`.
    fn _node_attr_item<'py>(
        &self,
        py: Python<'py>,
        n: &Bound<'py, PyAny>,
    ) -> PyResult<Bound<'py, PyDict>> {
        let core = self
            .node_ids
            .get_key(n)?
            .ok_or_else(|| id_not_found(&crate::errors::id_str(n)))?;
        let a = self
            .inner
            .node_attrs(&core)
            .ok_or_else(|| id_not_found(&core))?;
        Ok(a.dict(py).clone())
    }

    /// `DH._edge_attr[e]`, as `_node_attr_item`.
    fn _edge_attr_item<'py>(
        &self,
        py: Python<'py>,
        e: &Bound<'py, PyAny>,
    ) -> PyResult<Bound<'py, PyDict>> {
        let core = self
            .edge_ids
            .get_key(e)?
            .ok_or_else(|| id_not_found(&crate::errors::id_str(e)))?;
        let a = self
            .inner
            .edge_attrs(&core)
            .ok_or_else(|| id_not_found(&core))?;
        Ok(a.dict(py).clone())
    }

    /// `DH._node_attr[n] = d`: `d` itself becomes `n`'s attribute dict, as in XGI.
    fn _set_node_attr_item(&mut self, n: &Bound<'_, PyAny>, d: &Bound<'_, PyDict>) -> PyResult<()> {
        self.frozen_check()?;
        let core = self
            .node_ids
            .get_key(n)?
            .ok_or_else(|| id_not_found(&crate::errors::id_str(n)))?;
        let slot = self
            .inner
            .node_attrs_mut(&core)
            .ok_or_else(|| id_not_found(&core))?;
        *slot = Attrs::adopt(d);
        Ok(())
    }

    /// `DH._edge_attr[e] = d`, as `_set_node_attr_item`.
    fn _set_edge_attr_item(&mut self, e: &Bound<'_, PyAny>, d: &Bound<'_, PyDict>) -> PyResult<()> {
        self.frozen_check()?;
        let core = self
            .edge_ids
            .get_key(e)?
            .ok_or_else(|| id_not_found(&crate::errors::id_str(e)))?;
        let slot = self
            .inner
            .edge_attrs_mut(&core)
            .ok_or_else(|| id_not_found(&core))?;
        *slot = Attrs::adopt(d);
        Ok(())
    }

    /// The whole of `DH._node_attr` at once, as `_edge_dict`: `{node: attrs}`, each `attrs` the
    /// node's dict itself.
    fn _node_attr_dict(&self, py: Python<'_>) -> PyResult<Py<PyDict>> {
        let d = PyDict::new(py);
        for nid in self.inner.node_ids() {
            let (Some(obj), Some(a)) =
                (self.node_ids.get_obj(py, &nid), self.inner.node_attrs(&nid))
            else {
                continue;
            };
            d.set_item(obj, a.dict(py))?;
        }
        Ok(d.unbind())
    }

    /// The whole of `DH._edge_attr` at once, as `_edge_dict`: `{edge: attrs}`, as `_node_attr`.
    fn _edge_attr_dict(&self, py: Python<'_>) -> PyResult<Py<PyDict>> {
        let d = PyDict::new(py);
        for eid in self.inner.edge_ids() {
            let (Some(obj), Some(a)) =
                (self.edge_ids.get_obj(py, &eid), self.inner.edge_attrs(&eid))
            else {
                continue;
            };
            d.set_item(obj, a.dict(py))?;
        }
        Ok(d.unbind())
    }

    /// The whole of `DH._edge` at once, as a new dict, for the mapping's `copy()`, `items()`
    /// and `values()`: `{edge_id: {"in": tail_set, "out": head_set}}` (XGI internal layout;
    /// tests read it directly, e.g. `H2._edge.items()`).
    fn _edge_dict(&self, py: Python<'_>) -> PyResult<Py<PyDict>> {
        let d = PyDict::new(py);
        for eid in self.inner.edge_ids() {
            let Some(obj) = self.edge_ids.get_obj(py, &eid) else {
                continue;
            };
            let (tail, head) = self.inner.dimembers(&eid).unwrap_or_default();
            let tail_set = PySet::empty(py)?;
            for n in tail {
                if let Some(o) = self.node_ids.get_obj(py, &n) {
                    tail_set.add(o)?;
                }
            }
            let head_set = PySet::empty(py)?;
            for n in head {
                if let Some(o) = self.node_ids.get_obj(py, &n) {
                    head_set.add(o)?;
                }
            }
            let entry = PyDict::new(py);
            entry.set_item("in", tail_set)?;
            entry.set_item("out", head_set)?;
            d.set_item(obj, entry)?;
        }
        Ok(d.unbind())
    }

    /// The whole of `DH._node` at once, as `_edge_dict`: `{node_id: {"in": in_edge_ids, "out":
    /// out_edge_ids}}`, `"in"` the edges where the node is a head and `"out"` those where it is in
    /// the tail.
    fn _node_dict(&self, py: Python<'_>) -> PyResult<Py<PyDict>> {
        let d = PyDict::new(py);
        for nid in self.inner.node_ids() {
            let Some(obj) = self.node_ids.get_obj(py, &nid) else {
                continue;
            };
            let (in_e, out_e) = self.inner.dimemberships(&nid).unwrap_or_default();
            let in_set = PySet::empty(py)?;
            for e in in_e {
                if let Some(o) = self.edge_ids.get_obj(py, &e) {
                    in_set.add(o)?;
                }
            }
            let out_set = PySet::empty(py)?;
            for e in out_e {
                if let Some(o) = self.edge_ids.get_obj(py, &e) {
                    out_set.add(o)?;
                }
            }
            let entry = PyDict::new(py);
            entry.set_item("in", in_set)?;
            entry.set_item("out", out_set)?;
            d.set_item(obj, entry)?;
        }
        Ok(d.unbind())
    }

    /// `DH._edge_uid` — the id the next edge added without an id will get (read-only here).
    #[getter]
    fn _edge_uid(&self) -> u64 {
        self.inner.next_edge_id()
    }

    #[getter]
    fn is_frozen(&self) -> bool {
        self.inner.is_frozen()
    }

    #[doc = include_str!("../xgi-docs/DiHypergraph.freeze.txt")]
    fn freeze(&mut self) {
        self.inner.freeze();
    }

    #[doc = include_str!("../xgi-docs/DiHypergraph.add_edge.txt")]
    // `DH.add_edge((tail, head), idx=None, **attr)`. Shims: duplicate idx -> warn+no-op
    // (same deviation shim as `PyHypergraph`, Task 4).
    #[pyo3(signature = (members, idx=None, **attr))]
    fn add_edge(
        &mut self,
        py: Python<'_>,
        members: Bound<'_, PyAny>,
        idx: Option<Bound<'_, PyAny>>,
        attr: Option<Bound<'_, PyDict>>,
    ) -> PyResult<()> {
        crate::attrs::check_keywords(attr.as_ref())?;
        self.frozen_check()?;
        let e_attrs = Attrs::of(py, &[attr.as_ref()])?;
        self.try_add_one_edge(py, &members, idx.as_ref(), e_attrs, EdgeCaller::Single)
    }

    #[doc = include_str!("../xgi-docs/DiHypergraph.add_edges_from.txt")]
    // `DH.add_edges_from(ebunch_to_add, **attr)` — Formats 1,2,3,4,5 (dihypergraph.py:587-786).
    #[pyo3(signature = (ebunch_to_add, **attr))]
    fn add_edges_from(
        &mut self,
        py: Python<'_>,
        ebunch_to_add: Bound<'_, PyAny>,
        attr: Option<Bound<'_, PyDict>>,
    ) -> PyResult<()> {
        crate::attrs::check_keywords(attr.as_ref())?;
        self.frozen_check()?;
        let ebunch_to_add = crate::hypergraph::plain_mapping(ebunch_to_add)?;

        if let Ok(dict) = ebunch_to_add.cast::<PyDict>() {
            // XGI 1.1 (`dihypergraph.py:739-768`): each edge of the dict form gets an empty dict;
            // the keyword attributes are not applied.
            for (idx, members) in dict.iter() {
                self.try_add_one_edge(
                    py,
                    &members,
                    Some(&idx),
                    Attrs::new(py),
                    EdgeCaller::BunchDict,
                )?;
            }
            return Ok(());
        }

        let mut iter = ebunch_to_add.try_iter()?;
        let Some(first_res) = iter.next() else {
            return Ok(());
        };
        let first = first_res?;

        // second_elem = list(first_edge)[1] (dihypergraph.py:727).
        let second_elem: Option<Bound<PyAny>> = match first.try_iter() {
            Ok(mut it) => {
                let _ = it.next();
                match it.next() {
                    Some(r) => Some(r?),
                    None => None,
                }
            }
            Err(_) => None,
        };
        let second_is_edge_shaped = match &second_elem {
            Some(e) => {
                e.try_iter().is_ok() && e.cast::<PyString>().is_err() && e.cast::<PyDict>().is_err()
            }
            None => false,
        };

        #[derive(Clone, Copy, PartialEq)]
        enum Fmt {
            One,
            Two,
            Three,
            Four,
        }
        let fmt = if second_is_edge_shaped {
            Fmt::One
        } else {
            let len = first.len()?;
            if len == 3 {
                Fmt::Four
            } else if len == 2 {
                // XGI: `issubclass(type(first_edge[1]), Hashable)` reads an id, anything else
                // attributes.
                let hashable = py.import("collections.abc")?.getattr("Hashable")?;
                if first.get_item(1)?.is_instance(&hashable)? {
                    Fmt::Two
                } else {
                    Fmt::Three
                }
            } else {
                // XGI matches no format and fails on a variable it never set (D97); its
                // other refusals of an ebunch in this class are ValueErrors.
                return Err(PyValueError::new_err("Invalid ebunch format"));
            }
        };

        let mut current = first;
        loop {
            let (members, idx, extra_attrs): (
                Bound<PyAny>,
                Option<Bound<PyAny>>,
                Option<Bound<PyDict>>,
            ) = match fmt {
                Fmt::One => (current.clone(), None, None),
                Fmt::Two => (current.get_item(0)?, Some(current.get_item(1)?), None),
                Fmt::Three => (
                    current.get_item(0)?,
                    None,
                    Some(crate::hypergraph::edge_attr_items(&current.get_item(1)?)?),
                ),
                Fmt::Four => (
                    current.get_item(0)?,
                    Some(current.get_item(1)?),
                    Some(crate::hypergraph::edge_attr_items(&current.get_item(2)?)?),
                ),
            };
            // XGI: `factory()`, then `update(attr)`, then `update(eattr)`.
            let merged = Attrs::of(py, &[attr.as_ref(), extra_attrs.as_ref()])?;
            self.try_add_one_edge(py, &members, idx.as_ref(), merged, EdgeCaller::BunchList)?;

            match iter.next() {
                Some(r) => current = r?,
                None => break,
            }
        }
        Ok(())
    }

    fn __contains__(&self, n: &Bound<'_, PyAny>) -> bool {
        matches!(self.node_ids.get_key(n), Ok(Some(_)))
    }

    fn has_node(&self, n: &Bound<'_, PyAny>) -> bool {
        self.__contains__(n)
    }

    fn has_edge(&self, e: &Bound<'_, PyAny>) -> bool {
        matches!(self.edge_ids.get_key(e), Ok(Some(_)))
    }

    #[doc = include_str!("../xgi-docs/DiHypergraph.add_node.txt")]
    // `DH.add_node(n, **attr)`: XGI 1.1 (`dihypergraph.py:330-352`): a new node gets a new
    // dict, then the node's dict is updated in place with `attr`.
    #[pyo3(signature = (node, **attr))]
    pub(crate) fn add_node(
        &mut self,
        py: Python<'_>,
        node: &Bound<'_, PyAny>,
        attr: Option<Bound<'_, PyDict>>,
    ) -> PyResult<()> {
        crate::attrs::check_keywords(attr.as_ref())?;
        self.frozen_check()?;
        self.put_node(py, node, attr.as_ref())
    }

    #[doc = include_str!("../xgi-docs/DiHypergraph.add_nodes_from.txt")]
    // `DH.add_nodes_from(nodes_for_adding, **attr)`: XGI 1.1 (`dihypergraph.py:354-442`):
    // `newdict = attr.copy(); newdict.update(ndict)` for a pair, `attr` itself for a bare id,
    // then the node's dict is updated with it.
    #[pyo3(signature = (nodes_for_adding, **attr))]
    fn add_nodes_from(
        &mut self,
        py: Python<'_>,
        nodes_for_adding: Bound<'_, PyAny>,
        attr: Option<Bound<'_, PyDict>>,
    ) -> PyResult<()> {
        crate::attrs::check_keywords(attr.as_ref())?;
        self.frozen_check()?;
        for item in node_items(&nodes_for_adding)? {
            let (id_obj, item_attr) = split_node_item(item?)?;
            match item_attr {
                Some(ndict) => {
                    let newdict = Attrs::of(py, &[attr.as_ref(), Some(&ndict)])?;
                    self.put_node(py, &id_obj, Some(newdict.dict(py)))?;
                }
                None => self.put_node(py, &id_obj, attr.as_ref())?,
            }
        }
        Ok(())
    }

    #[doc = include_str!("../xgi-docs/DiHypergraph.remove_node.txt")]
    // `DH.remove_node(n, strong=False, remove_empty=True)`.
    #[pyo3(signature = (n, strong=false, remove_empty=true))]
    fn remove_node(
        &mut self,
        n: &Bound<'_, PyAny>,
        strong: bool,
        remove_empty: bool,
    ) -> PyResult<()> {
        self.frozen_check()?;
        let repr = crate::errors::id_str(n);
        let core = self
            .node_ids
            .get_key(n)?
            .ok_or_else(|| id_not_found(&repr))?;
        let edges = self.inner.memberships(&core).unwrap_or_default();
        self.inner
            .remove_node(&core, strong, remove_empty)
            .map_err(|_| id_not_found(&core))?;
        self.node_ids.forget(&core);
        self.forget_removed_edges(&edges);
        Ok(())
    }

    #[doc = include_str!("../xgi-docs/DiHypergraph.remove_nodes_from.txt")]
    // `DH.remove_nodes_from(nodes, strong=False, remove_empty=True)` — warns and continues
    // on a missing id. `slf: Py<Self>` for the same view-aliasing reason as
    // `PyHypergraph::remove_nodes_from`.
    #[pyo3(signature = (nodes, strong=false, remove_empty=true))]
    fn remove_nodes_from(
        slf: Py<Self>,
        py: Python<'_>,
        nodes: &Bound<'_, PyAny>,
        strong: bool,
        remove_empty: bool,
    ) -> PyResult<()> {
        {
            let dh = slf.borrow(py);
            dh.frozen_check()?;
        }
        let mut items: Vec<Py<PyAny>> = Vec::new();
        for n in nodes.try_iter()? {
            items.push(n?.unbind());
        }
        for item in items {
            let n = item.bind(py);
            let core = {
                let dh = slf.borrow(py);
                dh.node_ids.get_key(n)?
            };
            match core {
                None => {
                    warn_user(py, &format!("Node {} not in dihypergraph", n.str()?))?;
                }
                Some(core) => {
                    let mut dh = slf.borrow_mut(py);
                    let edges = dh.inner.memberships(&core).unwrap_or_default();
                    dh.inner
                        .remove_node(&core, strong, remove_empty)
                        .map_err(|_| id_not_found(&core))?;
                    dh.node_ids.forget(&core);
                    dh.forget_removed_edges(&edges);
                }
            }
        }
        Ok(())
    }

    #[doc = include_str!("../xgi-docs/DiHypergraph.remove_edge.txt")]
    // `DH.remove_edge(e)`.
    fn remove_edge(&mut self, idx: &Bound<'_, PyAny>) -> PyResult<()> {
        self.frozen_check()?;
        let repr = crate::errors::id_str(idx);
        let core = self
            .edge_ids
            .get_key(idx)?
            .ok_or_else(|| id_not_found(&repr))?;
        self.inner
            .remove_edge(&core)
            .map_err(|_| id_not_found(&core))?;
        self.edge_ids.forget(&core);
        Ok(())
    }

    #[doc = include_str!("../xgi-docs/DiHypergraph.remove_edges_from.txt")]
    // `DH.remove_edges_from(ebunch)` — `slf: Py<Self>` for the view-aliasing reason.
    fn remove_edges_from(slf: Py<Self>, py: Python<'_>, ebunch: &Bound<'_, PyAny>) -> PyResult<()> {
        {
            let dh = slf.borrow(py);
            dh.frozen_check()?;
        }
        let mut items: Vec<Py<PyAny>> = Vec::new();
        for e in ebunch.try_iter()? {
            items.push(e?.unbind());
        }
        for item in items {
            let e = item.bind(py);
            let repr = crate::errors::id_str(e);
            let core = {
                let dh = slf.borrow(py);
                dh.edge_ids.get_key(e)?
            }
            .ok_or_else(|| id_not_found(&repr))?;
            let mut dh = slf.borrow_mut(py);
            dh.inner
                .remove_edge(&core)
                .map_err(|_| id_not_found(&core))?;
            dh.edge_ids.forget(&core);
        }
        Ok(())
    }

    #[doc = include_str!("../xgi-docs/DiHypergraph.add_node_to_edge.txt")]
    // `DH.add_node_to_edge(edge, node, direction)` — `direction` is `"in"` (tail) or `"out"`
    // (head).
    pub(crate) fn add_node_to_edge(
        &mut self,
        edge: &Bound<'_, PyAny>,
        node: &Bound<'_, PyAny>,
        direction: &str,
    ) -> PyResult<()> {
        self.frozen_check()?;
        let role = parse_direction(direction)?;
        // Both ids are checked before either is stored (D7).
        PyIdMap::admit(node)?;
        let ecore = self.edge_ids.intern(edge)?;
        let ncore = self.node_ids.intern(node)?;
        self.inner
            .add_node_to_edge(&ecore, &ncore, role)
            .map_err(|e| xgi_error(format!("{e:?}")))
    }

    #[doc = include_str!("../xgi-docs/DiHypergraph.remove_node_from_edge.txt")]
    // `DH.remove_node_from_edge(edge, node, direction, remove_empty=True)`.
    #[pyo3(signature = (edge, node, direction, remove_empty=true))]
    fn remove_node_from_edge(
        &mut self,
        edge: &Bound<'_, PyAny>,
        node: &Bound<'_, PyAny>,
        direction: &str,
        remove_empty: bool,
    ) -> PyResult<()> {
        self.frozen_check()?;
        let role = parse_direction(direction)?;
        let ed = if direction == "in" { "in" } else { "out" };
        let edge_repr = edge.str()?.to_string();
        let node_repr = node.str()?.to_string();
        let ecore = self
            .edge_ids
            .get_key(edge)?
            .ok_or_else(|| xgi_error(format!("Edge {edge_repr} not in the hypergraph")))?;
        let ncore = self
            .node_ids
            .get_key(node)?
            .ok_or_else(|| xgi_error(format!("Node {node_repr} not in the hypergraph")))?;
        match self
            .inner
            .remove_node_from_edge(&ecore, &ncore, role, remove_empty)
        {
            Ok(()) => {
                if remove_empty && !self.inner.has_edge(&ecore) {
                    self.edge_ids.forget(&ecore);
                }
                Ok(())
            }
            Err(MembershipError::EdgeNotFound { .. }) => {
                Err(xgi_error(format!("Edge {edge_repr} not in the hypergraph")))
            }
            Err(MembershipError::NodeNotFound { .. }) => {
                Err(xgi_error(format!("Node {node_repr} not in the hypergraph")))
            }
            Err(MembershipError::NotAMember { .. }) => Err(xgi_error(format!(
                "{ed}-edge {edge_repr} does not contain node {node_repr}"
            ))),
        }
    }

    #[doc = include_str!("../xgi-docs/DiHypergraph.set_node_attributes.txt")]
    // `DH.set_node_attributes(values, name=None)`.
    #[pyo3(signature = (values, name=None))]
    fn set_node_attributes(
        &self,
        py: Python<'_>,
        values: Bound<'_, PyAny>,
        name: Option<Bound<'_, PyAny>>,
    ) -> PyResult<()> {
        self.set_attrs_impl(py, true, &values, name.as_ref())
    }

    #[doc = include_str!("../xgi-docs/DiHypergraph.set_edge_attributes.txt")]
    // `DH.set_edge_attributes(values, name=None)`.
    #[pyo3(signature = (values, name=None))]
    fn set_edge_attributes(
        &self,
        py: Python<'_>,
        values: Bound<'_, PyAny>,
        name: Option<Bound<'_, PyAny>>,
    ) -> PyResult<()> {
        self.set_attrs_impl(py, false, &values, name.as_ref())
    }

    #[doc = include_str!("../xgi-docs/DiHypergraph.copy.txt")]
    // `DH.copy()`: a deep copy of the same class (dihypergraph.py:1085-1108: `self.__class__()`,
    // filled with deep copies of every node's, edge's and the network's attributes). A subclass
    // is made by calling it with no argument; its network is then replaced.
    fn copy<'py>(slf: &Bound<'py, Self>) -> PyResult<Bound<'py, PyAny>> {
        let py = slf.py();
        let data = slf.borrow().clone_data(py)?;
        of_class(slf, data)
    }

    /// XGI: `return self.copy()`.
    fn __copy__<'py>(slf: &Bound<'py, Self>) -> PyResult<Bound<'py, PyAny>> {
        slf.call_method0("copy")
    }

    #[pyo3(signature = (_memo=None))]
    fn __deepcopy__<'py>(
        slf: &Bound<'py, Self>,
        _memo: Option<Bound<'py, PyAny>>,
    ) -> PyResult<Bound<'py, PyAny>> {
        slf.call_method0("copy")
    }

    /// `DH.cleanup(isolates=False, empties=False, relabel=True, in_place=True)`. XGI 1.1
    /// (`dihypergraph.py:1110-1125`): on the network itself or on `copy()`, remove the empty
    /// edges and the isolated nodes, then `convert_labels_to_integers` in place, which stamps
    /// each node and edge with its old id under `"label"`. The cleaned network is returned
    /// either way.
    #[pyo3(signature = (isolates=false, empties=false, relabel=true, in_place=true))]
    fn cleanup<'py>(
        slf: &Bound<'py, Self>,
        isolates: bool,
        empties: bool,
        relabel: bool,
        in_place: bool,
    ) -> PyResult<Bound<'py, PyAny>> {
        let py = slf.py();
        let dh = if in_place {
            // Refused before anything changes; XGI refuses at its first frozen method.
            slf.borrow().frozen_check()?;
            slf.clone().into_any()
        } else if slf.borrow().inner.is_frozen() {
            // XGI's copy of a frozen network can be cleaned; the library's stays frozen (D13).
            let data = slf.borrow().unfrozen_copy(py)?;
            of_class(slf, data)?
        } else {
            slf.call_method0("copy")?
        };
        if !empties {
            let e = dh.getattr("edges")?.call_method0("empty")?;
            dh.call_method1("remove_edges_from", (e,))?;
        }
        if !isolates {
            let i = dh.getattr("nodes")?.call_method0("isolates")?;
            dh.call_method1("remove_nodes_from", (i,))?;
        }
        if relabel {
            let in_place = PyDict::new(py);
            in_place.set_item("in_place", true)?;
            py.import("hypergraph_rs.utils")?
                .getattr("convert_labels_to_integers")?
                .call((&dh,), Some(&in_place))?;
        }
        Ok(dh)
    }

    /// `DH.degree()`, `DH.in_degree(n)`, `DH.order(order=...)`, ...: a stat of `DH.nodes` or
    /// `DH.edges` as a function, `f(node=None, *args, **kwargs)`, giving the stat's dict, or its
    /// value at `node` (XGI's `DiHypergraph.__getattr__`). Only stats are reached this way.
    fn __getattr__<'py>(slf: &Bound<'py, Self>, name: &str) -> PyResult<Bound<'py, PyAny>> {
        crate::views::network_getattr(
            slf.as_any(),
            name,
            "DiHypergraph",
            "DiNodeStat",
            "DiEdgeStat",
            "DH",
        )
    }

    /// `DH.nodes`: the network's `DiNodeView`, made on first access and kept, as XGI's `_nodeview`.
    #[getter]
    fn nodes(slf: &Bound<'_, Self>) -> PyResult<Py<PyDiNodeView>> {
        crate::views::kept_view(
            slf,
            |n| &n.views.nodes,
            |n, v| n.views.nodes = Some(v),
            |dh| PyDiNodeView { dh, ids: None },
        )
    }

    /// `DH.edges`: the network's `DiEdgeView`, made on first access and kept, as XGI's `_edgeview`.
    #[getter]
    fn edges(slf: &Bound<'_, Self>) -> PyResult<Py<PyDiEdgeView>> {
        crate::views::kept_view(
            slf,
            |n| &n.views.edges,
            |n, v| n.views.edges = Some(v),
            |dh| PyDiEdgeView { dh, ids: None },
        )
    }

    /// Pickle support (OQ-4): the data and the class, as XGI pickles it, with the attribute
    /// dicts themselves.
    fn __reduce__<'py>(slf: &Bound<'py, Self>) -> PyResult<Bound<'py, PyTuple>> {
        let py = slf.py();
        let this = slf.borrow();
        let this = &*this;
        let nodes = PyDict::new(py);
        for nid in this.inner.node_ids() {
            let Some(obj) = this.node_ids.get_obj(py, &nid) else {
                continue;
            };
            match this.inner.node_attrs(&nid) {
                Some(a) => nodes.set_item(obj, a.dict(py))?,
                None => nodes.set_item(obj, PyDict::new(py))?,
            }
        }
        let edges = PyList::empty(py);
        for eid in this.inner.edge_ids() {
            let Some(obj) = this.edge_ids.get_obj(py, &eid) else {
                continue;
            };
            let (tail, head) = this.inner.dimembers(&eid).unwrap_or_default();
            let tail_list = PyList::empty(py);
            for n in tail {
                if let Some(o) = this.node_ids.get_obj(py, &n) {
                    tail_list.append(o)?;
                }
            }
            let head_list = PyList::empty(py);
            for n in head {
                if let Some(o) = this.node_ids.get_obj(py, &n) {
                    head_list.append(o)?;
                }
            }
            let attrs = match this.inner.edge_attrs(&eid) {
                Some(a) => a.dict(py).clone(),
                None => PyDict::new(py),
            };
            edges.append(PyTuple::new(
                py,
                [
                    obj,
                    tail_list.into_any(),
                    head_list.into_any(),
                    attrs.into_any(),
                ],
            )?)?;
        }
        let state = PyDict::new(py);
        state.set_item("nodes", nodes)?;
        state.set_item("edges", edges)?;
        state.set_item("net_attr", this.net_attr.bind(py))?;
        state.set_item("edge_uid", this.inner.next_edge_id())?;

        crate::hypergraph::reduce_with_class(
            slf.as_any(),
            state,
            "_reconstruct_dihypergraph",
            &py.get_type::<PyDiHypergraph>(),
        )
    }
}

impl PyDiHypergraph {
    /// An empty dihypergraph, with no network attribute.
    pub(crate) fn empty(py: Python<'_>) -> Self {
        Self {
            inner: CoreDiHypergraph::new(),
            node_ids: PyIdMap::new(),
            edge_ids: PyIdMap::new(),
            net_attr: PyDict::new(py).unbind(),
            views: Default::default(),
        }
    }

    /// XGI's node insertion (`add_node`, `add_nodes_from`): a new node gets a new dict, then the
    /// node's dict is updated in place with `attr`.
    pub(crate) fn put_node(
        &mut self,
        py: Python<'_>,
        node: &Bound<'_, PyAny>,
        attr: Option<&Bound<'_, PyDict>>,
    ) -> PyResult<()> {
        let core_id = self.node_ids.intern(node)?;
        if let Some(a) = self.inner.node_attrs(&core_id) {
            if let Some(attr) = attr {
                a.update(py, attr)?;
            }
            return Ok(());
        }
        self.inner.add_node(&core_id, Attrs::of(py, &[attr])?);
        Ok(())
    }

    /// An independent deep copy of the data: XGI's `copy()` deep-copies every node's, edge's
    /// and the network's attributes.
    pub(crate) fn clone_data(&self, py: Python<'_>) -> PyResult<PyDiHypergraph> {
        Ok(PyDiHypergraph {
            views: Default::default(),
            inner: attrs::deep_copy_dinetwork(py, &self.inner)?,
            node_ids: self.node_ids.clone_via_py(py),
            edge_ids: self.edge_ids.clone_via_py(py),
            net_attr: attrs::deepcopy(py, self.net_attr.bind(py))?,
        })
    }

    /// A deep copy that is not frozen, for `cleanup(in_place=False)` of a frozen network: the
    /// nodes, then the edges, re-added in order with deep copies of their dicts, and the
    /// edge-id counter restored.
    fn unfrozen_copy(&self, py: Python<'_>) -> PyResult<PyDiHypergraph> {
        let mut inner = CoreDiHypergraph::new();
        for nid in self.inner.node_ids() {
            let attrs = match self.inner.node_attrs(&nid) {
                Some(a) => a.deep_copy(py)?,
                None => Attrs::new(py),
            };
            inner.add_node(&nid, attrs);
        }
        for eid in self.inner.edge_ids() {
            let attrs = match self.inner.edge_attrs(&eid) {
                Some(a) => a.deep_copy(py)?,
                None => Attrs::new(py),
            };
            let (tail, head) = self.inner.dimembers(&eid).unwrap_or_default();
            inner
                .add_edge(tail, head, Some(eid.clone()), attrs)
                .map_err(|e| xgi_error(format!("{e:?}")))?;
        }
        if let Some(last) = self.inner.next_edge_id().checked_sub(1) {
            inner.update_uid_counter(last);
        }
        Ok(PyDiHypergraph {
            views: Default::default(),
            inner,
            node_ids: self.node_ids.clone_via_py(py),
            edge_ids: self.edge_ids.clone_via_py(py),
            net_attr: attrs::deepcopy(py, self.net_attr.bind(py))?,
        })
    }

    /// The attribute dict of node (`is_node`) or edge `id`, or `None` when there is none.
    fn attrs_of<'py>(
        &self,
        py: Python<'py>,
        is_node: bool,
        id: &Bound<'py, PyAny>,
    ) -> PyResult<Option<Bound<'py, PyDict>>> {
        let ids = if is_node {
            &self.node_ids
        } else {
            &self.edge_ids
        };
        let Some(k) = ids.get_key(id)? else {
            return Ok(None);
        };
        let attrs = if is_node {
            self.inner.node_attrs(&k)
        } else {
            self.inner.edge_attrs(&k)
        };
        Ok(attrs.map(|a| a.dict(py).clone()))
    }

    /// The ids of the nodes (`is_node`) or edges, in order.
    fn ids_of<'py>(&self, py: Python<'py>, is_node: bool) -> Vec<Bound<'py, PyAny>> {
        let (core, ids) = if is_node {
            (self.inner.node_ids(), &self.node_ids)
        } else {
            (self.inner.edge_ids(), &self.edge_ids)
        };
        core.iter().filter_map(|k| ids.get_obj(py, k)).collect()
    }

    /// `set_node_attributes`/`set_edge_attributes`: see
    /// [`crate::hypergraph::set_attributes`].
    fn set_attrs_impl<'py>(
        &self,
        py: Python<'py>,
        is_node: bool,
        values: &Bound<'py, PyAny>,
        name: Option<&Bound<'py, PyAny>>,
    ) -> PyResult<()> {
        crate::hypergraph::set_attributes(
            py,
            is_node,
            values,
            name,
            |id| self.attrs_of(py, is_node, id),
            || self.ids_of(py, is_node),
        )
    }
}

/// `data` as a network of `net`'s class, as XGI's `self.__class__()`: a subclass is made by
/// calling it with no argument; its network is then replaced.
fn of_class<'py>(
    net: &Bound<'py, PyDiHypergraph>,
    data: PyDiHypergraph,
) -> PyResult<Bound<'py, PyAny>> {
    let py = net.py();
    let cls = net.get_type();
    if cls.is(py.get_type::<PyDiHypergraph>()) {
        return Ok(Bound::new(py, data)?.into_any());
    }
    let new = cls.call0()?;
    *new.cast::<PyDiHypergraph>()?.borrow_mut() = data;
    Ok(new)
}

/// Which XGI method a directed edge is added for: the order of its checks and its warning text follow it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum EdgeCaller {
    /// `add_edge` and the constructor.
    Single,
    /// The dict form of `add_edges_from`.
    BunchDict,
    /// The list forms of `add_edges_from`.
    BunchList,
}

impl EdgeCaller {
    /// `add_edges_from` writes the full stop that `add_edge` leaves out.
    fn warns_with_period(self) -> bool {
        self != Self::Single
    }
}

impl PyDiHypergraph {
    /// The node objects of core node ids, as a new set.
    fn node_set<'py>(&self, py: Python<'py>, ids: Vec<String>) -> PyResult<Bound<'py, PySet>> {
        let set = PySet::empty(py)?;
        for n in ids {
            if let Some(o) = self.node_ids.get_obj(py, &n) {
                set.add(o)?;
            }
        }
        Ok(set)
    }

    /// The edge objects of core edge ids, as a new set.
    fn edge_set<'py>(&self, py: Python<'py>, ids: Vec<String>) -> PyResult<Bound<'py, PySet>> {
        let set = PySet::empty(py)?;
        for e in ids {
            if let Some(o) = self.edge_ids.get_obj(py, &e) {
                set.add(o)?;
            }
        }
        Ok(set)
    }

    fn frozen_check(&self) -> PyResult<()> {
        if self.inner.is_frozen() {
            Err(xgi_error("Frozen higher-order network can't be modified"))
        } else {
            Ok(())
        }
    }

    /// Drop the Python ids of the edges among `edges` that the network no longer has: removing
    /// a node removes its edges with `strong=True`, and the edges it leaves empty with
    /// `remove_empty=True`.
    fn forget_removed_edges(&mut self, edges: &[String]) {
        for e in edges {
            if !self.inner.has_edge(e) {
                self.edge_ids.forget(e);
            }
        }
    }

    /// Accepts a list of `(tail, head)` pairs (`diedgelist1`-style) or a dict of
    /// `idx -> (tail, head)` (`dihypergraph1`-style, `conftest.py`).
    fn ingest(&mut self, py: Python<'_>, data: &Bound<'_, PyAny>) -> PyResult<()> {
        // XGI parity: `to_dihypergraph` hands a list or a dict to `from_hyperedge_list` /
        // `from_hyperedge_dict`, which call `add_edges_from`, so every format it reads works.
        if data.is_instance_of::<PyList>() || data.is_instance_of::<PyDict>() {
            return self.add_edges_from(py, data.clone(), None);
        }
        // XGI 1.1 `to_dihypergraph` copies the network attributes too.
        // XGI 1.1 (`higher_order_network.py:127-132`): `add_nodes_from` of `(node, attr)`
        // pairs (a new dict of the node's items), each edge with a deep copy of its dict, and
        // a deep copy of the network attributes.
        if let Ok(other) = data.extract::<PyRef<PyDiHypergraph>>() {
            self.inner = other
                .inner
                .try_map_attrs(|a| a.shallow_copy(py), |a| a.deep_copy(py))?;
            self.node_ids = other.node_ids.clone_via_py(py);
            self.edge_ids = other.edge_ids.clone_via_py(py);
            self.net_attr = attrs::deepcopy(py, other.net_attr.bind(py))?;
            return Ok(());
        }
        // XGI 1.1 `to_dihypergraph` reads nothing else.
        Err(xgi_error("Input data has unsupported type."))
    }

    /// Adds one directed edge, with the order of checks of the XGI 1.1 method that `caller` stands for.
    fn try_add_one_edge(
        &mut self,
        py: Python<'_>,
        members: &Bound<'_, PyAny>,
        idx: Option<&Bound<'_, PyAny>>,
        attrs: Attrs,
        caller: EdgeCaller,
    ) -> PyResult<()> {
        let warn_dup = |this: &Self, idx: &Bound<'_, PyAny>| -> PyResult<bool> {
            if this.edge_ids.get_key(idx)?.is_none() {
                return Ok(false);
            }
            // XGI writes the members as given, not as a set (`dihypergraph.py` `warn(f"uid {idx} ...")`).
            let msg = format!(
                "uid {} already exists, cannot add edge {}{}",
                idx.str()?,
                members.str()?,
                if caller.warns_with_period() { "." } else { "" }
            );
            warn_user(py, &msg)?;
            Ok(true)
        };
        // XGI 1.1: the dict form of `add_edges_from` warns about a duplicate id first, then checks
        // `isinstance(members, (tuple, list))`; `add_edge` checks the type and reads `members[0]` and
        // `members[1]` first (a short list is an `IndexError`), then warns, and only then iterates the
        // tail and the head. The other forms of `add_edges_from` warn first and index `members` inside a
        // `try` that turns a `TypeError` into `ValueError("Invalid ebunch format")`.
        if caller == EdgeCaller::BunchDict || caller == EdgeCaller::BunchList {
            if let Some(idx) = idx {
                if warn_dup(self, idx)? {
                    return Ok(());
                }
            }
        }
        if caller != EdgeCaller::BunchList
            && !(members.is_instance_of::<PyList>() || members.is_instance_of::<PyTuple>())
        {
            return Err(PyTypeError::new_err(
                "Directed edge must be a list or tuple!",
            ));
        }
        let invalid_bunch = |e: PyErr| -> PyErr {
            if caller != EdgeCaller::Single && e.is_instance_of::<PyTypeError>(py) {
                PyValueError::new_err("Invalid ebunch format")
            } else {
                e
            }
        };
        let tail_iterable = members.get_item(0).map_err(invalid_bunch)?;
        let head_iterable = members.get_item(1).map_err(invalid_bunch)?;
        if caller == EdgeCaller::Single {
            if let Some(idx) = idx {
                if warn_dup(self, idx)? {
                    return Ok(());
                }
            }
        }
        let mut tail_objs: Vec<Bound<PyAny>> = Vec::new();
        for m in tail_iterable.try_iter().map_err(invalid_bunch)? {
            tail_objs.push(m?);
        }
        let mut head_objs: Vec<Bound<PyAny>> = Vec::new();
        for m in head_iterable.try_iter().map_err(invalid_bunch)? {
            head_objs.push(m?);
        }

        // The edge is added whole or not at all: its tail, head and id are checked before any is
        // stored. XGI stores the edge before it refuses a `None` member, and leaves it behind with
        // the members before that one (D7). An unhashable member is XGI's
        // `ValueError("Invalid ebunch format")` in `add_edges_from`.
        let n_tail = tail_objs.len();
        tail_objs.extend(head_objs);
        let keys = PyIdMap::admit_all(&tail_objs).map_err(invalid_bunch)?;
        if let Some(idx) = idx {
            PyIdMap::admit(idx)?;
        }
        let mut tail = self.node_ids.intern_admitted(keys, &tail_objs);
        let head = tail.split_off(n_tail);
        let requested_core = match idx {
            Some(o) => Some(self.edge_ids.intern(o)?),
            None => None,
        };
        match self
            .inner
            .add_edge(tail, head, requested_core.clone(), attrs)
        {
            Ok(core_id) => {
                if requested_core.is_none() {
                    self.edge_ids.intern(&int_or_str_pyobj(py, &core_id)?)?;
                }
                Ok(())
            }
            Err(EdgeError::AlreadyExists { .. }) => Ok(()), // shimmed above; unreachable
            Err(e) => Err(xgi_error(format!("{e:?}"))),
        }
    }
}

/// `hypergraph_rs._reconstruct_dihypergraph(state)` — pickle `__reduce__` reconstruction hook.
/// `cls`, given for a subclass, is the class the network is rebuilt as.
#[pyfunction(name = "_reconstruct_dihypergraph")]
#[pyo3(signature = (state, cls=None))]
fn reconstruct_dihypergraph<'py>(
    py: Python<'py>,
    state: Bound<'py, PyDict>,
    cls: Option<Bound<'py, pyo3::types::PyType>>,
) -> PyResult<Bound<'py, PyAny>> {
    let dh = reconstruct_dihypergraph_data(py, state)?;
    match cls {
        Some(cls) => crate::hypergraph::unpickled_instance(&cls, dh),
        None => Ok(Bound::new(py, dh)?.into_any()),
    }
}

fn reconstruct_dihypergraph_data(
    py: Python<'_>,
    state: Bound<'_, PyDict>,
) -> PyResult<PyDiHypergraph> {
    let mut dh = PyDiHypergraph::empty(py);
    let nodes: Bound<PyDict> = state
        .get_item("nodes")?
        .ok_or_else(|| xgi_error("missing 'nodes' in pickled state"))?
        .cast_into()
        .map_err(|_| xgi_error("'nodes' must be a dict"))?;
    for (k, v) in nodes.iter() {
        let attrd: Bound<PyDict> = v
            .cast_into()
            .map_err(|_| xgi_error("node attrs must be a dict"))?;
        // XGI's `__setstate__` assigns the unpickled dicts themselves.
        let core_id = dh.node_ids.intern(&k)?;
        dh.inner.add_node(&core_id, Attrs::adopt(&attrd));
    }
    let edges: Bound<PyList> = state
        .get_item("edges")?
        .ok_or_else(|| xgi_error("missing 'edges' in pickled state"))?
        .cast_into()
        .map_err(|_| xgi_error("'edges' must be a list"))?;
    for item in edges.iter() {
        let t: Bound<PyTuple> = item
            .cast_into()
            .map_err(|_| xgi_error("edge entry must be a tuple"))?;
        let idx = t.get_item(0)?;
        let tail = t.get_item(1)?;
        let head = t.get_item(2)?;
        let attrd: Bound<PyDict> = t
            .get_item(3)?
            .cast_into()
            .map_err(|_| xgi_error("edge attrs must be a dict"))?;
        let pair = PyTuple::new(py, [tail, head])?;
        dh.try_add_one_edge(
            py,
            pair.as_any(),
            Some(&idx),
            Attrs::adopt(&attrd),
            EdgeCaller::Single,
        )?;
    }
    let net: Bound<PyDict> = state
        .get_item("net_attr")?
        .ok_or_else(|| xgi_error("missing 'net_attr' in pickled state"))?
        .cast_into()
        .map_err(|_| xgi_error("'net_attr' must be a dict"))?;
    dh.net_attr = net.unbind();
    crate::hypergraph::restore_edge_uid(&state, |i| dh.inner.update_uid_counter(i))?;
    Ok(dh)
}

// ---------------------------------------------------------------------------------------------
// DiNodeView
// ---------------------------------------------------------------------------------------------

#[pyclass(
    name = "DiNodeView",
    module = "hypergraph_rs.core.views",
    dict,
    weakref
)]
pub struct PyDiNodeView {
    pub dh: Py<PyDiHypergraph>,
    pub ids: Option<Vec<String>>,
}

impl PyDiNodeView {
    fn effective_ids(&self, dh: &PyDiHypergraph) -> Vec<String> {
        self.ids.clone().unwrap_or_else(|| dh.inner.node_ids())
    }

    /// The view of this view's network over `ids`, in the network's order (see
    /// [`crate::views::network_order`]); a network's own view is already in it.
    fn sub(&self, py: Python<'_>, ids: Vec<String>) -> PyDiNodeView {
        let ids = match self.ids {
            Some(_) => crate::views::network_order(ids, self.dh.borrow(py).inner.node_ids()),
            None => ids,
        };
        PyDiNodeView {
            dh: self.dh.clone_ref(py),
            ids: Some(ids),
        }
    }

    /// The node stat `name` of this view.
    fn stat<'py>(slf: &Bound<'py, Self>, name: &str) -> PyResult<Bound<'py, PyAny>> {
        let net = slf.borrow().dh.clone_ref(slf.py()).into_any();
        crate::views::view_stat(slf.as_any(), "dinode", &net, name)
    }

    /// The (core id, Python id) pairs of this view, in its order.
    fn id_pairs<'py>(slf: &Bound<'py, Self>) -> Vec<(String, Bound<'py, PyAny>)> {
        let py = slf.py();
        let this = slf.borrow();
        let dh = this.dh.borrow(py);
        this.effective_ids(&dh)
            .into_iter()
            .filter_map(|c| dh.node_ids.get_obj(py, &c).map(|o| (c, o)))
            .collect()
    }
}

#[pymethods]
impl PyDiNodeView {
    /// XGI's `DiNodeView(H, bunch=None)`: the nodes of the `DiHypergraph` `H`, or those in
    /// `bunch`, in its order (see [`crate::views::bunch_core_ids`]).
    #[new]
    #[pyo3(signature = (H, bunch=None))]
    #[allow(non_snake_case)]
    fn py_new(
        py: Python<'_>,
        H: Py<PyDiHypergraph>,
        bunch: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<Self> {
        let ids = match bunch.filter(|b| !b.is_none()) {
            None => None,
            Some(b) => {
                let dh = H.borrow(py);
                Some(crate::views::bunch_core_ids(
                    py,
                    &dh.node_ids,
                    || dh.inner.node_ids(),
                    b,
                )?)
            }
        };
        Ok(PyDiNodeView { dh: H, ids })
    }

    /// See [`crate::views::view_reduce`].
    fn __reduce__<'py>(
        slf: &Bound<'py, Self>,
    ) -> PyResult<(Bound<'py, PyAny>, Bound<'py, PyTuple>)> {
        let net = slf.borrow().dh.bind(slf.py()).clone().into_any();
        let ids = slf
            .borrow()
            .ids
            .is_some()
            .then(|| Self::id_pairs(slf).into_iter().map(|(_, o)| o).collect());
        crate::views::view_reduce(slf.as_any(), net, "nodes", ids)
    }

    /// Reports the network this view reads to Python's garbage collector, so a cycle through the
    /// view (`H["v"] = H.nodes`) is collected. The network's `__clear__` breaks such a cycle.
    fn __traverse__(&self, visit: PyVisit<'_>) -> Result<(), PyTraverseError> {
        visit.call(&self.dh)
    }

    fn __repr__(slf: &Bound<'_, Self>) -> PyResult<String> {
        crate::views::id_view_repr(slf.as_any())
    }

    fn __str__(slf: &Bound<'_, Self>) -> PyResult<String> {
        crate::views::id_view_str(slf.as_any())
    }

    fn __len__(&self, py: Python<'_>) -> usize {
        let dh = self.dh.borrow(py);
        self.effective_ids(&dh).len()
    }

    fn __iter__(&self, py: Python<'_>) -> PyResult<Py<pyo3::types::PyIterator>> {
        let dh = self.dh.borrow(py);
        let items: Vec<Py<PyAny>> = self
            .effective_ids(&dh)
            .iter()
            .filter_map(|c| dh.node_ids.get_obj(py, c).map(|o| o.unbind()))
            .collect();
        drop(dh);
        Ok(PyList::new(py, items)?.into_any().try_iter()?.unbind())
    }

    fn __contains__(&self, py: Python<'_>, n: &Bound<'_, PyAny>) -> bool {
        let dh = self.dh.borrow(py);
        match dh.node_ids.get_key(n) {
            Ok(Some(core)) => match &self.ids {
                None => dh.inner.has_node(&core),
                Some(ids) => ids.contains(&core),
            },
            _ => false,
        }
    }

    /// `DH.nodes(bunch)` — a view scoped to `bunch`, ordered by the GLOBAL node order (see
    /// `PyNodeView::__call__`). Raises `IDNotFound` for any `bunch` item that isn't a currently
    /// known node id.
    fn __call__(&self, py: Python<'_>, bunch: &Bound<'_, PyAny>) -> PyResult<PyDiNodeView> {
        let dh = self.dh.borrow(py);
        let items: Vec<Bound<'_, PyAny>> = bunch.try_iter()?.collect::<PyResult<_>>()?;
        let mut wanted: std::collections::HashSet<String> = std::collections::HashSet::new();
        for item in &items {
            match dh.node_ids.get_key(item)? {
                Some(core) => {
                    wanted.insert(core);
                }
                None => {
                    let all = dh
                        .inner
                        .node_ids()
                        .iter()
                        .filter_map(|c| dh.node_ids.get_obj(py, c))
                        .collect();
                    return Err(crate::errors::ids_not_in_hypergraph(py, &items, all));
                }
            }
        }
        let ids: Vec<String> = dh
            .inner
            .node_ids()
            .into_iter()
            .filter(|i| wanted.contains(i))
            .collect();
        drop(dh);
        Ok(self.sub(py, ids))
    }

    #[pyo3(signature = (view, bunch=None))]
    // XGI API-surface constraint: `from_view` is a deliberate port of XGI's Python-facing
    // classmethod name (views.py:512-545); renaming would break conformance.
    #[allow(clippy::wrong_self_convention)]
    fn from_view(
        &self,
        py: Python<'_>,
        view: PyRef<'_, PyDiNodeView>,
        bunch: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<PyDiNodeView> {
        match bunch {
            Some(b) => view.__call__(py, b),
            None => Ok(PyDiNodeView {
                dh: view.dh.clone_ref(py),
                ids: None,
            }),
        }
    }

    /// `DH.nodes[n]` -> attribute dict.
    fn __getitem__(&self, py: Python<'_>, n: &Bound<'_, PyAny>) -> PyResult<Py<PyDict>> {
        let dh = self.dh.borrow(py);
        let repr = crate::errors::id_str(n);
        let core = dh
            .node_ids
            .get_key(n)?
            .filter(|c| self.ids.as_ref().is_none_or(|ids| ids.contains(c)))
            .ok_or_else(|| crate::errors::not_in_view(&repr))?;
        // XGI's `self._id_attr[id]`: the stored dict itself.
        match dh.inner.node_attrs(&core) {
            Some(a) => Ok(a.dict(py).clone().unbind()),
            None => Err(crate::errors::not_in_view(&repr)),
        }
    }

    /// `DH.nodes.memberships(n=None, dtype=dict)` -> a SET of edge ids the node belongs to (head or
    /// tail), or, when `n` is omitted, the sets of all nodes in this view as a dict (the default) or
    /// a list in view order (`dtype=list`).
    #[pyo3(signature = (n=None, dtype=None))]
    fn memberships(
        &self,
        py: Python<'_>,
        n: Option<&Bound<'_, PyAny>>,
        dtype: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<Py<PyAny>> {
        let dh = self.dh.borrow(py);
        match n {
            Some(n) => {
                let repr = crate::errors::id_str(n);
                let core = dh.node_ids.get_key(n)?.ok_or_else(|| id_not_found(&repr))?;
                let set = PySet::empty(py)?;
                for e in dh.inner.memberships(&core).unwrap_or_default() {
                    if let Some(o) = dh.edge_ids.get_obj(py, &e) {
                        set.add(o)?;
                    }
                }
                Ok(set.into_any().unbind())
            }
            None => {
                let as_dict = node_dtype_is_dict(py, dtype)?;
                let d = PyDict::new(py);
                for nid in self.effective_ids(&dh) {
                    let Some(obj) = dh.node_ids.get_obj(py, &nid) else {
                        continue;
                    };
                    let set = PySet::empty(py)?;
                    for e in dh.inner.memberships(&nid).unwrap_or_default() {
                        if let Some(o) = dh.edge_ids.get_obj(py, &e) {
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

    /// `DH.nodes.dimemberships(n=None, dtype=dict)` -> `(in_edges, out_edges)` as a pair of SETs, or,
    /// when `n` is omitted, the pairs of all nodes in this view as a dict (the default) or a list in
    /// view order (`dtype=list`).
    #[pyo3(signature = (n=None, dtype=None))]
    fn dimemberships(
        &self,
        py: Python<'_>,
        n: Option<&Bound<'_, PyAny>>,
        dtype: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<Py<PyAny>> {
        let dh = self.dh.borrow(py);
        let pair_for = |py: Python<'_>, core: &str| -> PyResult<Py<PyTuple>> {
            let (in_e, out_e) = dh.inner.dimemberships(core).unwrap_or_default();
            let in_set = PySet::empty(py)?;
            for e in in_e {
                if let Some(o) = dh.edge_ids.get_obj(py, &e) {
                    in_set.add(o)?;
                }
            }
            let out_set = PySet::empty(py)?;
            for e in out_e {
                if let Some(o) = dh.edge_ids.get_obj(py, &e) {
                    out_set.add(o)?;
                }
            }
            Ok(PyTuple::new(py, [in_set.into_any(), out_set.into_any()])?.unbind())
        };
        match n {
            Some(n) => {
                let repr = crate::errors::id_str(n);
                let core = dh.node_ids.get_key(n)?.ok_or_else(|| id_not_found(&repr))?;
                Ok(pair_for(py, &core)?.into_any())
            }
            None => {
                let as_dict = node_dtype_is_dict(py, dtype)?;
                let d = PyDict::new(py);
                for nid in self.effective_ids(&dh) {
                    let Some(obj) = dh.node_ids.get_obj(py, &nid) else {
                        continue;
                    };
                    d.set_item(obj, pair_for(py, &nid)?)?;
                }
                if as_dict {
                    Ok(d.into_any().unbind())
                } else {
                    Ok(d.values().into_any().unbind())
                }
            }
        }
    }

    /// `DH.nodes.neighbors(n, s=1)`: the nodes that share at least `s` edges with `n` (at least
    /// one, whatever `s` is), an edge being shared when both nodes are in it, in its tail or its
    /// head, as `memberships` counts them; a set built as XGI builds the undirected one. XGI's
    /// raises `IDNotFound` for every node of a directed network (D40).
    #[pyo3(signature = (idx, s=1))]
    fn neighbors<'py>(
        &self,
        py: Python<'py>,
        idx: &Bound<'py, PyAny>,
        s: i64,
    ) -> PyResult<Bound<'py, PyAny>> {
        let dh = self.dh.borrow(py);
        let repr = crate::errors::id_str(idx);
        let core = dh
            .node_ids
            .get_key(idx)?
            .ok_or_else(|| id_not_found(&repr))?;
        let net = &dh.inner;
        crate::views::xgi_neighbors(
            idx,
            &core,
            &dh.node_ids,
            &dh.edge_ids,
            |n| net.memberships(n).unwrap_or_default(),
            |e| net.members(e).unwrap_or_default(),
            s,
        )
    }

    /// `DH.nodes.lookup(neighbors)`: the nodes of the network whose edges, tail and head together
    /// (as `memberships` gives them), are exactly `set(neighbors)`, in network order, whatever this
    /// view filters. XGI's finds no node of a directed network (D40).
    fn lookup(&self, py: Python<'_>, neighbors: &Bound<'_, PyAny>) -> PyResult<PyDiNodeView> {
        let sought = crate::views::lookup_set(neighbors)?;
        let dh = self.dh.borrow(py);
        let ids = match crate::views::lookup_keys(&sought, &dh.edge_ids)? {
            None => Vec::new(),
            Some(keys) => dh.inner.node_lookup(&keys),
        };
        drop(dh);
        Ok(self.sub(py, ids))
    }

    /// `DH.nodes.duplicate_groups()`: groups of nodes with the same in-edges and the same
    /// out-edges, one view per group, in order of first occurrence over the whole network. XGI's
    /// puts every node in one group (D40).
    fn duplicate_groups(&self, py: Python<'_>) -> Vec<PyDiNodeView> {
        let groups = self.dh.borrow(py).inner.node_duplicate_groups();
        groups.into_iter().map(|g| self.sub(py, g)).collect()
    }

    /// `DH.nodes.duplicates()`: in each group of `duplicate_groups`, the nodes after the first by
    /// Python's `sorted` (the order they were added when they do not compare), in network order,
    /// whatever this view filters: XGI's `IDView.duplicates` over directed groups (D40).
    fn duplicates(&self, py: Python<'_>) -> PyResult<PyDiNodeView> {
        let dh = self.dh.borrow(py);
        let groups = dh.inner.node_duplicate_groups();
        let ids = crate::views::xgi_duplicates(py, groups, &dh.node_ids, dh.inner.node_ids())?;
        drop(dh);
        Ok(self.sub(py, ids))
    }

    /// Sub-view of degree-0 nodes. XGI parity: `DH.nodes.isolates()`.
    fn isolates(&self, py: Python<'_>) -> PyDiNodeView {
        let dh = self.dh.borrow(py);
        let all_isolates = dh.inner.isolate_node_ids();
        let ids: Vec<String> = all_isolates
            .into_iter()
            .filter(|i| self.effective_ids(&dh).contains(i))
            .collect();
        drop(dh);
        self.sub(py, ids)
    }

    /// The ids in this view, as a set (XGI's `IDView.ids`).
    #[getter]
    fn ids(&self, py: Python<'_>) -> PyResult<Py<pyo3::types::PySet>> {
        let dh = self.dh.borrow(py);
        let s = pyo3::types::PySet::empty(py)?;
        for c in self.effective_ids(&dh) {
            if let Some(o) = dh.node_ids.get_obj(py, &c) {
                s.add(o)?;
            }
        }
        Ok(s.unbind())
    }

    /// `DH.nodes.multi(names)`: several stats side by side, a `MultiDiNodeStat`.
    fn multi<'py>(
        slf: &Bound<'py, Self>,
        names: &Bound<'py, PyAny>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let net = slf.borrow().dh.clone_ref(slf.py()).into_any();
        crate::views::dispatch_many_stats(slf.as_any(), "dinode", &net, names)
    }

    /// A stat registered with `dinodestat_func`, looked up by name.
    fn __getattr__<'py>(slf: &Bound<'py, Self>, name: &str) -> PyResult<Bound<'py, PyAny>> {
        let net = slf.borrow().dh.clone_ref(slf.py()).into_any();
        crate::views::stat_getattr(slf.as_any(), "dinode", &net, name)
    }

    /// `DH.nodes.attrs`: each node's attribute dict; `DH.nodes.attrs("color")` one attribute.
    /// The stats are `hypergraph_rs.stats.dinodestats`.
    #[getter]
    fn attrs<'py>(slf: &Bound<'py, Self>) -> PyResult<Bound<'py, PyAny>> {
        Self::stat(slf, "attrs")
    }

    /// `DH.nodes.pos`: the node attribute `"pos"`, `None` for a node without one.
    #[getter]
    fn pos<'py>(slf: &Bound<'py, Self>) -> PyResult<Bound<'py, PyAny>> {
        Self::stat(slf, "pos")
    }

    #[getter]
    fn degree<'py>(slf: &Bound<'py, Self>) -> PyResult<Bound<'py, PyAny>> {
        Self::stat(slf, "degree")
    }

    #[getter]
    fn in_degree<'py>(slf: &Bound<'py, Self>) -> PyResult<Bound<'py, PyAny>> {
        Self::stat(slf, "in_degree")
    }

    #[getter]
    fn out_degree<'py>(slf: &Bound<'py, Self>) -> PyResult<Bound<'py, PyAny>> {
        Self::stat(slf, "out_degree")
    }

    /// `DH.nodes.filterby(stat, val, mode="eq")`; see `NodeView.filterby`.
    #[pyo3(signature = (stat, val, mode=None), text_signature = "($self, stat, val, mode='eq')")]
    fn filterby<'py>(
        slf: &Bound<'py, Self>,
        stat: &Bound<'py, PyAny>,
        val: &Bound<'py, PyAny>,
        mode: Option<Bound<'py, PyAny>>,
    ) -> PyResult<PyDiNodeView> {
        let ids = Self::id_pairs(slf);
        let kept = crate::views::filter_by_stat(slf.as_any(), ids, stat, val, mode, false)?;
        Ok(slf.borrow().sub(slf.py(), kept))
    }

    /// `DH.nodes.filterby_attr(attr, val, mode="eq", missing=None)`; see
    /// `NodeView.filterby_attr`.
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
    ) -> PyResult<PyDiNodeView> {
        let ids = Self::id_pairs(slf);
        let kept = crate::views::filter_by_attr(slf.as_any(), ids, attr, val, mode, missing)?;
        Ok(slf.borrow().sub(slf.py(), kept))
    }
}

// ---------------------------------------------------------------------------------------------
// DiEdgeView
// ---------------------------------------------------------------------------------------------

/// `warnings.warn("DiEdgeView.<old> is deprecated ... Use DiEdgeView.<new> instead.",
/// DeprecationWarning, stacklevel=2)`: the warning points at the caller of the alias. Called
/// from Rust there is no Python frame of its own, so level 1 is already the Python caller.
fn warn_deprecated(py: Python<'_>, old: &str, new: &str) -> PyResult<()> {
    let msg = format!(
        "DiEdgeView.{old} is deprecated and will be removed in a future release. \
         Use DiEdgeView.{new} instead."
    );
    PyErr::warn(
        py,
        &py.get_type::<pyo3::exceptions::PyDeprecationWarning>(),
        &std::ffi::CString::new(msg).expect("no NUL in the message"),
        1,
    )
}

#[pyclass(
    name = "DiEdgeView",
    module = "hypergraph_rs.core.views",
    dict,
    weakref
)]
pub struct PyDiEdgeView {
    pub dh: Py<PyDiHypergraph>,
    pub ids: Option<Vec<String>>,
}

impl PyDiEdgeView {
    fn effective_ids(&self, dh: &PyDiHypergraph) -> Vec<String> {
        self.ids.clone().unwrap_or_else(|| dh.inner.edge_ids())
    }

    /// The edge stat `name` of this view.
    fn stat<'py>(slf: &Bound<'py, Self>, name: &str) -> PyResult<Bound<'py, PyAny>> {
        let net = slf.borrow().dh.clone_ref(slf.py()).into_any();
        crate::views::view_stat(slf.as_any(), "diedge", &net, name)
    }

    /// The (core id, Python id) pairs of this view, in its order.
    fn id_pairs<'py>(slf: &Bound<'py, Self>) -> Vec<(String, Bound<'py, PyAny>)> {
        let py = slf.py();
        let this = slf.borrow();
        let dh = this.dh.borrow(py);
        this.effective_ids(&dh)
            .into_iter()
            .filter_map(|c| dh.edge_ids.get_obj(py, &c).map(|o| (c, o)))
            .collect()
    }

    /// The view of this view's network over `ids`, in the network's order (see
    /// [`crate::views::network_order`]); a network's own view is already in it.
    fn sub(&self, py: Python<'_>, ids: Vec<String>) -> PyDiEdgeView {
        let ids = match self.ids {
            Some(_) => crate::views::network_order(ids, self.dh.borrow(py).inner.edge_ids()),
            None => ids,
        };
        PyDiEdgeView {
            dh: self.dh.clone_ref(py),
            ids: Some(ids),
        }
    }

    fn is_dict_dtype(py: Python<'_>, dtype: Option<&Bound<'_, PyAny>>) -> PyResult<bool> {
        match dtype {
            None => Ok(true),
            Some(d) => {
                if d.is(py.get_type::<PyDict>()) {
                    Ok(true)
                } else if d.is(py.get_type::<PyList>()) {
                    Ok(false)
                } else {
                    Err(xgi_error(format!("Unrecognized dtype {}", d.repr()?)))
                }
            }
        }
    }
}

#[pymethods]
impl PyDiEdgeView {
    /// XGI's `DiEdgeView(H, bunch=None)`: the edges of the `DiHypergraph` `H`, or those in
    /// `bunch`, in its order (see [`crate::views::bunch_core_ids`]).
    #[new]
    #[pyo3(signature = (H, bunch=None))]
    #[allow(non_snake_case)]
    fn py_new(
        py: Python<'_>,
        H: Py<PyDiHypergraph>,
        bunch: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<Self> {
        let ids = match bunch.filter(|b| !b.is_none()) {
            None => None,
            Some(b) => {
                let dh = H.borrow(py);
                Some(crate::views::bunch_core_ids(
                    py,
                    &dh.edge_ids,
                    || dh.inner.edge_ids(),
                    b,
                )?)
            }
        };
        Ok(PyDiEdgeView { dh: H, ids })
    }

    /// See [`crate::views::view_reduce`].
    fn __reduce__<'py>(
        slf: &Bound<'py, Self>,
    ) -> PyResult<(Bound<'py, PyAny>, Bound<'py, PyTuple>)> {
        let net = slf.borrow().dh.bind(slf.py()).clone().into_any();
        let ids = slf
            .borrow()
            .ids
            .is_some()
            .then(|| Self::id_pairs(slf).into_iter().map(|(_, o)| o).collect());
        crate::views::view_reduce(slf.as_any(), net, "edges", ids)
    }

    /// Reports the network this view reads to Python's garbage collector, so a cycle through the
    /// view (`H["v"] = H.nodes`) is collected. The network's `__clear__` breaks such a cycle.
    fn __traverse__(&self, visit: PyVisit<'_>) -> Result<(), PyTraverseError> {
        visit.call(&self.dh)
    }

    fn __repr__(slf: &Bound<'_, Self>) -> PyResult<String> {
        crate::views::id_view_repr(slf.as_any())
    }

    fn __str__(slf: &Bound<'_, Self>) -> PyResult<String> {
        crate::views::id_view_str(slf.as_any())
    }

    /// `DH.edges.neighbors(e, s=1)`: the edges that share at least `s` nodes with `e` (at least
    /// one, whatever `s` is), a node being shared when it is in both edges, in the tail or the
    /// head, as `members` counts them; a set built as XGI builds the undirected one. XGI's raises
    /// `IDNotFound` for every edge of a directed network (D40).
    #[pyo3(signature = (idx, s=1))]
    fn neighbors<'py>(
        &self,
        py: Python<'py>,
        idx: &Bound<'py, PyAny>,
        s: i64,
    ) -> PyResult<Bound<'py, PyAny>> {
        let dh = self.dh.borrow(py);
        let repr = crate::errors::id_str(idx);
        let core = dh
            .edge_ids
            .get_key(idx)?
            .ok_or_else(|| id_not_found(&repr))?;
        let net = &dh.inner;
        crate::views::xgi_neighbors(
            idx,
            &core,
            &dh.edge_ids,
            &dh.node_ids,
            |e| net.members(e).unwrap_or_default(),
            |n| net.memberships(n).unwrap_or_default(),
            s,
        )
    }

    /// `DH.edges.lookup(neighbors)`: the edges of the network whose members, tail and head
    /// together (as `members` gives them), are exactly `set(neighbors)`, in network order, whatever
    /// this view filters; `[1, 2, 3]` finds both `([1, 2], [3])` and `([3], [1, 2])`. XGI's finds
    /// no edge of a directed network (D40).
    fn lookup(&self, py: Python<'_>, neighbors: &Bound<'_, PyAny>) -> PyResult<PyDiEdgeView> {
        let sought = crate::views::lookup_set(neighbors)?;
        let dh = self.dh.borrow(py);
        let ids = match crate::views::lookup_keys(&sought, &dh.node_ids)? {
            None => Vec::new(),
            Some(keys) => dh.inner.edge_lookup(&keys),
        };
        drop(dh);
        Ok(self.sub(py, ids))
    }

    /// `DH.edges.duplicate_groups()`: groups of edges with the same tail and the same head
    /// (parallel edges; `([1], [2])` and `([2], [1])` are not in one group), one view per group,
    /// in order of first occurrence over the whole network. XGI's puts every edge in one group
    /// (D40).
    fn duplicate_groups(&self, py: Python<'_>) -> Vec<PyDiEdgeView> {
        let groups = self.dh.borrow(py).inner.edge_duplicate_groups();
        groups.into_iter().map(|g| self.sub(py, g)).collect()
    }

    /// `DH.edges.duplicates()`: in each group of `duplicate_groups`, the edges after the first by
    /// Python's `sorted` (the order they were added when they do not compare), in network order,
    /// whatever this view filters: XGI's `IDView.duplicates` over directed groups (D40).
    fn duplicates(&self, py: Python<'_>) -> PyResult<PyDiEdgeView> {
        let dh = self.dh.borrow(py);
        let groups = dh.inner.edge_duplicate_groups();
        let ids = crate::views::xgi_duplicates(py, groups, &dh.edge_ids, dh.inner.edge_ids())?;
        drop(dh);
        Ok(self.sub(py, ids))
    }

    /// `DH.edges.empty()` — the sub-view of edges whose tail and head are both empty
    /// (XGI: `filterby("size", 0)`).
    fn empty(&self, py: Python<'_>) -> PyDiEdgeView {
        let dh = self.dh.borrow(py);
        let ids: Vec<String> = self
            .effective_ids(&dh)
            .into_iter()
            .filter(|e| dh.inner.size(e) == 0)
            .collect();
        drop(dh);
        self.sub(py, ids)
    }

    fn __len__(&self, py: Python<'_>) -> usize {
        let dh = self.dh.borrow(py);
        self.effective_ids(&dh).len()
    }

    fn __iter__(&self, py: Python<'_>) -> PyResult<Py<pyo3::types::PyIterator>> {
        let dh = self.dh.borrow(py);
        let items: Vec<Py<PyAny>> = self
            .effective_ids(&dh)
            .iter()
            .filter_map(|c| dh.edge_ids.get_obj(py, c).map(|o| o.unbind()))
            .collect();
        drop(dh);
        Ok(PyList::new(py, items)?.into_any().try_iter()?.unbind())
    }

    fn __contains__(&self, py: Python<'_>, e: &Bound<'_, PyAny>) -> bool {
        let dh = self.dh.borrow(py);
        match dh.edge_ids.get_key(e) {
            Ok(Some(core)) => match &self.ids {
                None => dh.inner.has_edge(&core),
                Some(ids) => ids.contains(&core),
            },
            _ => false,
        }
    }

    /// `DH.edges(bunch)` — see `PyDiNodeView::__call__`.
    fn __call__(&self, py: Python<'_>, bunch: &Bound<'_, PyAny>) -> PyResult<PyDiEdgeView> {
        let dh = self.dh.borrow(py);
        let items: Vec<Bound<'_, PyAny>> = bunch.try_iter()?.collect::<PyResult<_>>()?;
        let mut wanted: std::collections::HashSet<String> = std::collections::HashSet::new();
        for item in &items {
            match dh.edge_ids.get_key(item)? {
                Some(core) => {
                    wanted.insert(core);
                }
                None => {
                    let all = dh
                        .inner
                        .edge_ids()
                        .iter()
                        .filter_map(|c| dh.edge_ids.get_obj(py, c))
                        .collect();
                    return Err(crate::errors::ids_not_in_hypergraph(py, &items, all));
                }
            }
        }
        let ids: Vec<String> = dh
            .inner
            .edge_ids()
            .into_iter()
            .filter(|i| wanted.contains(i))
            .collect();
        drop(dh);
        Ok(self.sub(py, ids))
    }

    #[pyo3(signature = (view, bunch=None))]
    // XGI API-surface constraint: `from_view` is a deliberate port of XGI's Python-facing
    // classmethod name (views.py:512-545); renaming would break conformance.
    #[allow(clippy::wrong_self_convention)]
    fn from_view(
        &self,
        py: Python<'_>,
        view: PyRef<'_, PyDiEdgeView>,
        bunch: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<PyDiEdgeView> {
        match bunch {
            Some(b) => view.__call__(py, b),
            None => Ok(PyDiEdgeView {
                dh: view.dh.clone_ref(py),
                ids: None,
            }),
        }
    }

    /// `DH.edges[e]` -> attribute dict.
    fn __getitem__(&self, py: Python<'_>, e: &Bound<'_, PyAny>) -> PyResult<Py<PyDict>> {
        let dh = self.dh.borrow(py);
        let repr = crate::errors::id_str(e);
        let core = dh
            .edge_ids
            .get_key(e)?
            .filter(|c| self.ids.as_ref().is_none_or(|ids| ids.contains(c)))
            .ok_or_else(|| crate::errors::not_in_view(&repr))?;
        // XGI's `self._id_attr[id]`: the stored dict itself.
        match dh.inner.edge_attrs(&core) {
            Some(a) => Ok(a.dict(py).clone().unbind()),
            None => Err(crate::errors::not_in_view(&repr)),
        }
    }

    /// `DH.edges.dimembers(e=None, dtype=dict)` -> `(tail, head)` pair(s) of SETs.
    #[pyo3(signature = (e=None, dtype=None))]
    fn dimembers(
        &self,
        py: Python<'_>,
        e: Option<&Bound<'_, PyAny>>,
        dtype: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<Py<PyAny>> {
        let dh = self.dh.borrow(py);
        let pair_for = |py: Python<'_>, core: &str| -> PyResult<Py<PyTuple>> {
            let (tail, head) = dh.inner.dimembers(core).unwrap_or_default();
            let tail_set = PySet::empty(py)?;
            for n in tail {
                if let Some(o) = dh.node_ids.get_obj(py, &n) {
                    tail_set.add(o)?;
                }
            }
            let head_set = PySet::empty(py)?;
            for n in head {
                if let Some(o) = dh.node_ids.get_obj(py, &n) {
                    head_set.add(o)?;
                }
            }
            Ok(PyTuple::new(py, [tail_set.into_any(), head_set.into_any()])?.unbind())
        };
        match e {
            Some(e) => {
                let repr = crate::errors::id_str(e);
                let core = dh
                    .edge_ids
                    .get_key(e)?
                    .ok_or_else(|| crate::errors::not_in_this_view(&repr))?;
                Ok(pair_for(py, &core)?.into_any())
            }
            None => {
                if Self::is_dict_dtype(py, dtype)? {
                    let d = PyDict::new(py);
                    for eid in self.effective_ids(&dh) {
                        let Some(obj) = dh.edge_ids.get_obj(py, &eid) else {
                            continue;
                        };
                        d.set_item(obj, pair_for(py, &eid)?)?;
                    }
                    Ok(d.into_any().unbind())
                } else {
                    let list = PyList::empty(py);
                    for eid in self.effective_ids(&dh) {
                        list.append(pair_for(py, &eid)?)?;
                    }
                    Ok(list.into_any().unbind())
                }
            }
        }
    }

    /// `DH.edges.members(e=None, dtype=dict)` -> `tail ∪ head` set(s).
    #[pyo3(signature = (e=None, dtype=None))]
    fn members(
        &self,
        py: Python<'_>,
        e: Option<&Bound<'_, PyAny>>,
        dtype: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<Py<PyAny>> {
        let dh = self.dh.borrow(py);
        let set_for = |py: Python<'_>, core: &str| -> PyResult<Py<PySet>> {
            let set = PySet::empty(py)?;
            for n in dh.inner.members(core).unwrap_or_default() {
                if let Some(o) = dh.node_ids.get_obj(py, &n) {
                    set.add(o)?;
                }
            }
            Ok(set.unbind())
        };
        match e {
            Some(e) => {
                let repr = crate::errors::id_str(e);
                let core = dh
                    .edge_ids
                    .get_key(e)?
                    .ok_or_else(|| crate::errors::not_in_this_view(&repr))?;
                if !self.effective_ids(&dh).contains(&core) {
                    return Err(crate::errors::not_in_this_view(&repr));
                }
                Ok(set_for(py, &core)?.into_any())
            }
            None => {
                if Self::is_dict_dtype(py, dtype)? {
                    let d = PyDict::new(py);
                    for eid in self.effective_ids(&dh) {
                        let Some(obj) = dh.edge_ids.get_obj(py, &eid) else {
                            continue;
                        };
                        d.set_item(obj, set_for(py, &eid)?)?;
                    }
                    Ok(d.into_any().unbind())
                } else {
                    let list = PyList::empty(py);
                    for eid in self.effective_ids(&dh) {
                        list.append(set_for(py, &eid)?)?;
                    }
                    Ok(list.into_any().unbind())
                }
            }
        }
    }

    /// `DH.edges.tail(e=None, dtype=dict)` -> the tail (sender) node ids.
    #[pyo3(signature = (e=None, dtype=None))]
    fn tail(
        &self,
        py: Python<'_>,
        e: Option<&Bound<'_, PyAny>>,
        dtype: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<Py<PyAny>> {
        let dh = self.dh.borrow(py);
        let set_for = |py: Python<'_>, core: &str| -> PyResult<Py<PySet>> {
            let set = PySet::empty(py)?;
            for n in dh.inner.tail(core).unwrap_or_default() {
                if let Some(o) = dh.node_ids.get_obj(py, &n) {
                    set.add(o)?;
                }
            }
            Ok(set.unbind())
        };
        match e {
            Some(e) => {
                let repr = crate::errors::id_str(e);
                let core = dh
                    .edge_ids
                    .get_key(e)?
                    .ok_or_else(|| crate::errors::not_in_this_view(&repr))?;
                if !self.effective_ids(&dh).contains(&core) {
                    return Err(crate::errors::not_in_this_view(&repr));
                }
                Ok(set_for(py, &core)?.into_any())
            }
            None => {
                if Self::is_dict_dtype(py, dtype)? {
                    let d = PyDict::new(py);
                    for eid in self.effective_ids(&dh) {
                        let Some(obj) = dh.edge_ids.get_obj(py, &eid) else {
                            continue;
                        };
                        d.set_item(obj, set_for(py, &eid)?)?;
                    }
                    Ok(d.into_any().unbind())
                } else {
                    let list = PyList::empty(py);
                    for eid in self.effective_ids(&dh) {
                        list.append(set_for(py, &eid)?)?;
                    }
                    Ok(list.into_any().unbind())
                }
            }
        }
    }

    /// Deprecated alias of [`Self::tail`]: warns, then returns exactly `tail(e, dtype)`.
    #[pyo3(signature = (e=None, dtype=None))]
    fn sources(
        &self,
        py: Python<'_>,
        e: Option<&Bound<'_, PyAny>>,
        dtype: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<Py<PyAny>> {
        warn_deprecated(py, "sources", "tail")?;
        self.tail(py, e, dtype)
    }

    /// Deprecated alias of [`Self::head`]: warns, then returns exactly `head(e, dtype)`.
    #[pyo3(signature = (e=None, dtype=None))]
    fn targets(
        &self,
        py: Python<'_>,
        e: Option<&Bound<'_, PyAny>>,
        dtype: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<Py<PyAny>> {
        warn_deprecated(py, "targets", "head")?;
        self.head(py, e, dtype)
    }

    /// `DH.edges.head(e=None, dtype=dict)` -> the head (receiver) node ids.
    #[pyo3(signature = (e=None, dtype=None))]
    fn head(
        &self,
        py: Python<'_>,
        e: Option<&Bound<'_, PyAny>>,
        dtype: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<Py<PyAny>> {
        let dh = self.dh.borrow(py);
        let set_for = |py: Python<'_>, core: &str| -> PyResult<Py<PySet>> {
            let set = PySet::empty(py)?;
            for n in dh.inner.head(core).unwrap_or_default() {
                if let Some(o) = dh.node_ids.get_obj(py, &n) {
                    set.add(o)?;
                }
            }
            Ok(set.unbind())
        };
        match e {
            Some(e) => {
                let repr = crate::errors::id_str(e);
                let core = dh
                    .edge_ids
                    .get_key(e)?
                    .ok_or_else(|| crate::errors::not_in_this_view(&repr))?;
                if !self.effective_ids(&dh).contains(&core) {
                    return Err(crate::errors::not_in_this_view(&repr));
                }
                Ok(set_for(py, &core)?.into_any())
            }
            None => {
                if Self::is_dict_dtype(py, dtype)? {
                    let d = PyDict::new(py);
                    for eid in self.effective_ids(&dh) {
                        let Some(obj) = dh.edge_ids.get_obj(py, &eid) else {
                            continue;
                        };
                        d.set_item(obj, set_for(py, &eid)?)?;
                    }
                    Ok(d.into_any().unbind())
                } else {
                    let list = PyList::empty(py);
                    for eid in self.effective_ids(&dh) {
                        list.append(set_for(py, &eid)?)?;
                    }
                    Ok(list.into_any().unbind())
                }
            }
        }
    }

    /// The ids in this view, as a set (XGI's `IDView.ids`).
    #[getter]
    fn ids(&self, py: Python<'_>) -> PyResult<Py<pyo3::types::PySet>> {
        let dh = self.dh.borrow(py);
        let s = pyo3::types::PySet::empty(py)?;
        for c in self.effective_ids(&dh) {
            if let Some(o) = dh.edge_ids.get_obj(py, &c) {
                s.add(o)?;
            }
        }
        Ok(s.unbind())
    }

    /// `DH.edges.multi(names)`: several stats side by side, a `MultiDiEdgeStat`.
    fn multi<'py>(
        slf: &Bound<'py, Self>,
        names: &Bound<'py, PyAny>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let net = slf.borrow().dh.clone_ref(slf.py()).into_any();
        crate::views::dispatch_many_stats(slf.as_any(), "diedge", &net, names)
    }

    /// A stat registered with `diedgestat_func`, looked up by name.
    fn __getattr__<'py>(slf: &Bound<'py, Self>, name: &str) -> PyResult<Bound<'py, PyAny>> {
        let net = slf.borrow().dh.clone_ref(slf.py()).into_any();
        crate::views::stat_getattr(slf.as_any(), "diedge", &net, name)
    }

    /// `DH.edges.attrs`: each edge's attribute dict; `DH.edges.attrs("color")` one attribute.
    /// The stats are `hypergraph_rs.stats.diedgestats`.
    #[getter]
    fn attrs<'py>(slf: &Bound<'py, Self>) -> PyResult<Bound<'py, PyAny>> {
        Self::stat(slf, "attrs")
    }

    #[getter]
    fn size<'py>(slf: &Bound<'py, Self>) -> PyResult<Bound<'py, PyAny>> {
        Self::stat(slf, "size")
    }

    #[getter]
    fn order<'py>(slf: &Bound<'py, Self>) -> PyResult<Bound<'py, PyAny>> {
        Self::stat(slf, "order")
    }

    #[getter]
    fn tail_size<'py>(slf: &Bound<'py, Self>) -> PyResult<Bound<'py, PyAny>> {
        Self::stat(slf, "tail_size")
    }

    #[getter]
    fn tail_order<'py>(slf: &Bound<'py, Self>) -> PyResult<Bound<'py, PyAny>> {
        Self::stat(slf, "tail_order")
    }

    #[getter]
    fn head_size<'py>(slf: &Bound<'py, Self>) -> PyResult<Bound<'py, PyAny>> {
        Self::stat(slf, "head_size")
    }

    #[getter]
    fn head_order<'py>(slf: &Bound<'py, Self>) -> PyResult<Bound<'py, PyAny>> {
        Self::stat(slf, "head_order")
    }

    /// `DH.edges.filterby(stat, val, mode="eq")`; see `NodeView.filterby`.
    #[pyo3(signature = (stat, val, mode=None), text_signature = "($self, stat, val, mode='eq')")]
    fn filterby<'py>(
        slf: &Bound<'py, Self>,
        stat: &Bound<'py, PyAny>,
        val: &Bound<'py, PyAny>,
        mode: Option<Bound<'py, PyAny>>,
    ) -> PyResult<PyDiEdgeView> {
        let ids = Self::id_pairs(slf);
        let kept = crate::views::filter_by_stat(slf.as_any(), ids, stat, val, mode, false)?;
        Ok(slf.borrow().sub(slf.py(), kept))
    }

    /// `DH.edges.filterby_attr(attr, val, mode="eq", missing=None)`; see
    /// `NodeView.filterby_attr`.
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
    ) -> PyResult<PyDiEdgeView> {
        let ids = Self::id_pairs(slf);
        let kept = crate::views::filter_by_attr(slf.as_any(), ids, attr, val, mode, missing)?;
        Ok(slf.borrow().sub(slf.py(), kept))
    }
}

pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyDiHypergraph>()?;
    m.add_class::<PyDiNodeView>()?;
    m.add_class::<PyDiEdgeView>()?;
    let func = pyo3::wrap_pyfunction!(reconstruct_dihypergraph, m)?;
    func.setattr("__module__", "hypergraph_rs")?;
    m.add_function(func)?;
    Ok(())
}
