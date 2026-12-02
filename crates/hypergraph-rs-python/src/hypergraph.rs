//! PyO3 binding for the core `Hypergraph`. Deviation shims (spec §3.1) live here.

use hypergraph_rs::core::error::EdgeError;
use hypergraph_rs::layout::{BipartiteAlign, LayoutStrategy};
use hypergraph_rs::{MembershipError, SwapError};
use pyo3::exceptions::PyValueError;
use pyo3::gc::PyVisit;
use pyo3::prelude::*;
use pyo3::types::{PyDict, PyList, PySet, PyString, PyTuple};
use pyo3::PyTraverseError;
use serde_json::Value;

use crate::attrs::{self, Attrs, CoreHypergraph};
use crate::errors::{id_not_found, xgi_error};
use crate::pyid::{json_to_py, node_items, split_node_item, PyIdMap};

#[pyclass(name = "Hypergraph", module = "hypergraph_rs", subclass, weakref)]
pub struct PyHypergraph {
    /// The network, each node's and edge's attributes the Python dict itself (`attrs`).
    pub inner: CoreHypergraph,
    pub node_ids: PyIdMap,
    pub edge_ids: PyIdMap,
    /// XGI's `_net_attr`: the dict itself, which `H["name"]` reads and writes.
    pub net_attr: Py<PyDict>,
    /// `H.nodes` and `H.edges`, kept once made.
    pub views: crate::views::ViewCache<crate::views::PyNodeView, crate::views::PyEdgeView>,
}

pub(crate) fn warn_user(py: Python<'_>, msg: &str) -> PyResult<()> {
    py.import("warnings")?.call_method1(
        "warn",
        (msg, py.get_type::<pyo3::exceptions::PyUserWarning>()),
    )?;
    Ok(())
}

#[pymethods]
impl PyHypergraph {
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

    /// XGI builds a network in `__init__`, and so does this class: `__new__` takes any arguments
    /// and makes an empty network, and `__init__` fills it. A subclass's own `__init__` can then
    /// take other arguments and call `super().__init__(data, **attr)`, as with XGI's classes.
    #[new]
    #[pyo3(signature = (*_args, **_kwargs), text_signature = "(incoming_data=None, **attr)")]
    fn new(
        py: Python<'_>,
        _args: &Bound<'_, PyTuple>,
        _kwargs: Option<&Bound<'_, PyDict>>,
    ) -> Self {
        Self::empty(py)
    }

    /// `Hypergraph(incoming_data=None, **attr)`. XGI 1.1 (`hypergraph.py` `__init__`): start
    /// empty, read the data, then set the keyword attributes, which win over any the data brings.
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
            self.ingest(py, &plain_mapping(data)?)?;
        }
        if let Some(a) = attr {
            self.net_attr.bind(py).update(a.as_mapping())?;
        }
        Ok(())
    }

    /// `iter(H)` — XGI parity: `Hypergraph.__iter__` = `iter(self._node)` (node ids, insertion
    /// order). Without this, Python falls back to the legacy `__getitem__(0), __getitem__(1), …`
    /// iteration protocol, which would instead call the network-attr `__getitem__` below with
    /// integer indices — a `TypeError`, not node iteration.
    fn __iter__(&self, py: Python<'_>) -> PyResult<Py<pyo3::types::PyIterator>> {
        let list = PyList::empty(py);
        for nid in self.inner.node_ids() {
            if let Some(obj) = self.node_ids.get_obj(py, &nid) {
                list.append(obj)?;
            }
        }
        Ok(list.into_any().try_iter()?.unbind())
    }

    /// `H[attr]`: a network attribute. XGI 1.1 (`hypergraph.py:237`): a missing one is
    /// `XGIError("This attribute has not been set.")`.
    fn __getitem__(&self, py: Python<'_>, key: &Bound<'_, PyAny>) -> PyResult<Py<PyAny>> {
        net_attr_item(self.net_attr.bind(py), key)
    }

    /// `H[attr] = value`: writes a network attribute.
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

    fn __str__(slf: &Bound<'_, Self>) -> PyResult<String> {
        let py = slf.py();
        let cls = slf.get_type().name()?;
        let this = slf.borrow();
        match this.net_attr.bind(py).get_item("name")? {
            Some(v) => {
                let s = py
                    .import("builtins")?
                    .getattr("format")?
                    .call1((v,))?
                    .to_string();
                Ok(format!(
                    "{cls} named {s} with {} nodes and {} hyperedges",
                    this.inner.num_nodes(),
                    this.inner.num_edges()
                ))
            }
            None => Ok(format!(
                "Unnamed {cls} with {} nodes and {} hyperedges",
                this.inner.num_nodes(),
                this.inner.num_edges()
            )),
        }
    }

    fn __repr__(slf: &Bound<'_, Self>) -> PyResult<String> {
        let py = slf.py();
        let edges = crate::views::PyEdgeView {
            hg: slf.clone().unbind(),
            ids: None,
        };
        let members = edges.members(py, None, None)?;
        Ok(format!(
            "{}({})",
            slf.get_type().name()?,
            members.bind(py).repr()?
        ))
    }

    /// `H1 == H2`. XGI 1.1 (`hypergraph.py:216`): `algorithms.equal(self, H)`, which compares
    /// the edges by id and the network's, nodes' and edges' attribute dicts with `==`.
    fn __eq__(slf: &Bound<'_, Self>, other: &Bound<'_, PyAny>) -> PyResult<bool> {
        slf.py()
            .import("hypergraph_rs.algorithms")?
            .getattr("equal")?
            .call1((slf, other))?
            .is_truthy()
    }

    /// `H1 << H2` — union into a fresh hypergraph; H2's node/edge attrs take precedence,
    /// edges are relabeled sequentially. XGI parity: `Hypergraph.__lshift__` (hypergraph.py:268-331):
    /// `add_nodes_from` of `(node, attrs)` pairs, so a node's dict is a new one holding both
    /// networks' items; each edge a new dict of its items; the network attributes deep copies.
    fn __lshift__(&self, py: Python<'_>, other: &Bound<'_, PyAny>) -> PyResult<Py<PyHypergraph>> {
        let h2 = other.extract::<PyRef<PyHypergraph>>()?;
        let mut result = PyHypergraph::empty(py);
        for src in [self, &*h2] {
            for nid in src.inner.node_ids() {
                let Some(obj) = src.node_ids.get_obj(py, &nid) else {
                    continue;
                };
                let d = src.inner.node_attrs(&nid).map(|a| a.dict(py).clone());
                result.put_node(py, &obj, d.as_ref())?;
            }
        }
        for src in [self, &*h2] {
            for eid in src.inner.edge_ids() {
                let member_objs: Vec<Bound<PyAny>> = src
                    .inner
                    .members(&eid)
                    .unwrap_or_default()
                    .iter()
                    .filter_map(|nid| src.node_ids.get_obj(py, nid))
                    .collect();
                let members_list = PyList::new(py, &member_objs)?;
                let d = src.inner.edge_attrs(&eid).map(|a| a.dict(py).clone());
                let attrs = Attrs::of(py, &[d.as_ref()])?;
                result.try_add_one_edge(py, members_list.as_any(), None, attrs, false, false)?;
            }
        }
        let net = result.net_attr.bind(py);
        net.update(
            attrs::deepcopy(py, self.net_attr.bind(py))?
                .bind(py)
                .as_mapping(),
        )?;
        net.update(
            attrs::deepcopy(py, h2.net_attr.bind(py))?
                .bind(py)
                .as_mapping(),
        )?;
        Py::new(py, result)
    }

    #[getter]
    fn num_nodes(&self) -> usize {
        self.inner.num_nodes()
    }
    #[getter]
    fn num_edges(&self) -> usize {
        self.inner.num_edges()
    }

    /// `H._net_attr`: the network attributes' dict itself, as in XGI.
    #[getter]
    fn _net_attr(&self, py: Python<'_>) -> Py<PyDict> {
        self.net_attr.clone_ref(py)
    }

    /// `H._net_attr = d`, as XGI's converters assign it: the network attributes become `d`
    /// itself.
    #[setter(_net_attr)]
    fn set_net_attr(&mut self, d: Bound<'_, PyDict>) {
        self.net_attr = d.unbind();
    }

    /// `H._edge`: `{edge: members}`, XGI's internal `IDDict` of each edge's members (sets, or
    /// frozensets in a `SimplicialComplex`), as a live mapping over the network: a lookup reads one
    /// edge, and a write goes through the network's own methods (D27).
    #[getter]
    fn _edge(slf: &Bound<'_, Self>) -> PyResult<Py<PyAny>> {
        network_dict(slf.as_any(), "EdgeDict")
    }

    /// `H._node`: `{node: edges}`, each node's memberships, as `_edge`.
    #[getter]
    fn _node(slf: &Bound<'_, Self>) -> PyResult<Py<PyAny>> {
        network_dict(slf.as_any(), "NodeDict")
    }

    /// `H._node_attr`: `{node: attrs}`, each `attrs` the node's dict itself, as `_edge`.
    #[getter]
    fn _node_attr(slf: &Bound<'_, Self>) -> PyResult<Py<PyAny>> {
        network_dict(slf.as_any(), "NodeAttrDict")
    }

    /// `H._edge_attr`: `{edge: attrs}`, as `_node_attr`.
    #[getter]
    fn _edge_attr(slf: &Bound<'_, Self>) -> PyResult<Py<PyAny>> {
        network_dict(slf.as_any(), "EdgeAttrDict")
    }

    /// `H._edge[e]`: `e`'s members as `_edge` holds them. A missing id raises XGI's
    /// `IDNotFound("ID e not found")`, an unhashable one Python's error for a dict key.
    fn _edge_item<'py>(
        slf: &Bound<'py, Self>,
        e: &Bound<'py, PyAny>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let frozen = is_complex(slf.as_any());
        let this = slf.borrow();
        let core = this
            .edge_ids
            .get_key(e)?
            .ok_or_else(|| id_not_found(&crate::errors::id_str(e)))?;
        this.member_set(slf.py(), &core, frozen)
    }

    /// `H._node[n]`: the edges `n` belongs to, a set, as `_edge_item`.
    fn _node_item<'py>(
        &self,
        py: Python<'py>,
        n: &Bound<'py, PyAny>,
    ) -> PyResult<Bound<'py, PySet>> {
        let core = self
            .node_ids
            .get_key(n)?
            .ok_or_else(|| id_not_found(&crate::errors::id_str(n)))?;
        let set = PySet::empty(py)?;
        for eid in self.inner.memberships(&core).unwrap_or_default() {
            if let Some(o) = self.edge_ids.get_obj(py, &eid) {
                set.add(o)?;
            }
        }
        Ok(set)
    }

    /// `H._node_attr[n]`: `n`'s attribute dict itself, as `_edge_item`.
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

    /// `H._edge_attr[e]`, as `_node_attr_item`.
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

    /// `H._node_attr[n] = d`: `d` itself becomes `n`'s attribute dict, as in XGI.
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

    /// `H._edge_attr[e] = d`, as `_set_node_attr_item`.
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

    /// The whole of `H._edge` at once, as a new dict, for the mapping's `copy()`, `items()`
    /// and `values()`: `{edge_id: {member_ids...}}`, mirroring XGI's internal `_edge` IDDict: sets,
    /// or frozensets in a `SimplicialComplex`.
    fn _edge_dict(slf: &Bound<'_, Self>) -> PyResult<Py<PyDict>> {
        let py = slf.py();
        let frozen = is_complex(slf.as_any());
        let this = slf.borrow();
        let d = PyDict::new(py);
        for eid in this.inner.edge_ids() {
            let Some(obj) = this.edge_ids.get_obj(py, &eid) else {
                continue;
            };
            d.set_item(obj, this.member_set(py, &eid, frozen)?)?;
        }
        Ok(d.unbind())
    }

    /// The whole of `H._node` at once, as `_edge_dict`: `{node_id: {edge_ids...}}`.
    fn _node_dict(&self, py: Python<'_>) -> PyResult<Py<PyDict>> {
        let d = PyDict::new(py);
        for nid in self.inner.node_ids() {
            let Some(obj) = self.node_ids.get_obj(py, &nid) else {
                continue;
            };
            let set = PySet::empty(py)?;
            for eid in self.inner.memberships(&nid).unwrap_or_default() {
                if let Some(o) = self.edge_ids.get_obj(py, &eid) {
                    set.add(o)?;
                }
            }
            d.set_item(obj, set)?;
        }
        Ok(d.unbind())
    }

    /// The whole of `H._node_attr` at once, as `_edge_dict`: `{node: attrs}`, each `attrs` the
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

    /// The whole of `H._edge_attr` at once, as `_edge_dict`: `{edge: attrs}`, as `_node_attr`.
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

    /// `H._edge_uid` — the id the next edge added without an id will get (read-only here).
    #[getter]
    fn _edge_uid(&self) -> u64 {
        self.inner.next_edge_id()
    }

    #[getter]
    fn is_frozen(&self) -> bool {
        self.inner.is_frozen()
    }

    #[doc = include_str!("../xgi-docs/Hypergraph.freeze.txt")]
    fn freeze(&mut self) {
        self.inner.freeze();
    }

    #[doc = include_str!("../xgi-docs/Hypergraph.add_edge.txt")]
    // `H.add_edge(members, idx=None, **attr)`.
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
        self.try_add_one_edge(py, &members, idx.as_ref(), e_attrs, false, true)
    }

    #[doc = include_str!("../xgi-docs/Hypergraph.add_weighted_edges_from.txt")]
    // `H.add_weighted_edges_from(ebunch, weight="weight", **attr)`: every `edge` is
    // `(*members, weight_value)`; goes through `add_edges_from` with `{weight: value}` as the edge's
    // attributes.
    #[pyo3(
        signature = (ebunch, weight=None, **attr),
        text_signature = "($self, ebunch, weight='weight', **attr)"
    )]
    fn add_weighted_edges_from(
        slf: &Bound<'_, Self>,
        ebunch: Bound<'_, PyAny>,
        weight: Option<Bound<'_, PyAny>>,
        attr: Option<Bound<'_, PyDict>>,
    ) -> PyResult<()> {
        crate::attrs::check_keywords(attr.as_ref())?;
        let py = slf.py();
        let weight = match weight {
            Some(w) => w,
            None => pyo3::types::PyString::new(py, "weight").into_any(),
        };
        // XGI's frozen network replaces the method itself: the refusal comes before the bunch is read.
        slf.borrow().frozen_check()?;
        let (bunch, stopped) =
            weighted_bunch(py, &ebunch, &weight, "Empty or invalid edges specified.")?;
        // XGI feeds a generator to `add_edges_from`: every edge before the bad entry is added, then
        // the error is raised (an error of an earlier add comes first).
        slf.call_method("add_edges_from", (bunch,), attr.as_ref())
            .map_err(|e| index_key_to_value_error(py, e, "Empty or invalid edges specified."))?;
        match stopped {
            Some(e) => Err(e),
            None => Ok(()),
        }
    }

    #[doc = include_str!("../xgi-docs/Hypergraph.add_edges_from.txt")]
    // `H.add_edges_from(ebunch_to_add, **attr)` — Formats 1-5 (hypergraph.py:633-819).
    #[pyo3(signature = (ebunch_to_add, **attr))]
    pub(crate) fn add_edges_from(
        &mut self,
        py: Python<'_>,
        ebunch_to_add: Bound<'_, PyAny>,
        attr: Option<Bound<'_, PyDict>>,
    ) -> PyResult<()> {
        crate::attrs::check_keywords(attr.as_ref())?;
        self.frozen_check()?;
        let ebunch_to_add = plain_mapping(ebunch_to_add)?;

        // Format 5: dict of {idx: members}. XGI gives each edge an empty dict: the keyword
        // attributes are not applied in this format (`hypergraph.py:807-825`).
        if let Ok(dict) = ebunch_to_add.cast::<PyDict>() {
            for (idx, members) in dict.iter() {
                self.try_add_one_edge(py, &members, Some(&idx), Attrs::new(py), true, false)?;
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
        let elem_is_str = elem
            .as_ref()
            .map(|e| e.cast::<PyString>().is_ok())
            .unwrap_or(false);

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
                if it?.cast::<PyString>().is_err() {
                    all_str = false;
                    break;
                }
            }
            if all_str {
                Fmt::One
            } else {
                let len = first.len()?;
                if len == 2 {
                    // XGI: `issubclass(type(first_edge[1]), Hashable)` reads an id, anything
                    // else (a dict, a list of pairs) attributes.
                    let hashable = py.import("collections.abc")?.getattr("Hashable")?;
                    if first.get_item(1)?.is_instance(&hashable)? {
                        Fmt::Two
                    } else {
                        Fmt::Three
                    }
                } else if len == 3 {
                    Fmt::Four
                } else if elem_is_str {
                    return Err(xgi_error("Members cannot be specified as a string"));
                } else {
                    // XGI matches no format and fails on a variable it never set (D97).
                    return Err(xgi_error("Invalid ebunch format"));
                }
            }
        } else {
            Fmt::One
        };

        if (fmt == Fmt::One && first.cast::<PyString>().is_ok()) || (fmt != Fmt::One && elem_is_str)
        {
            return Err(xgi_error("Members cannot be specified as a string"));
        }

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
                    Some(edge_attr_items(&current.get_item(1)?)?),
                ),
                Fmt::Four => (
                    current.get_item(0)?,
                    Some(current.get_item(1)?),
                    Some(edge_attr_items(&current.get_item(2)?)?),
                ),
            };
            // XGI: `factory()`, then `update(attr)`, then `update(eattr)`.
            let merged = Attrs::of(py, &[attr.as_ref(), extra_attrs.as_ref()])?;
            self.try_add_one_edge(py, &members, idx.as_ref(), merged, true, false)?;

            match iter.next() {
                Some(r) => current = r?,
                None => break,
            }
        }
        Ok(())
    }

    /// `n in H` — unhashable objects return False, not error (XGI test_contains,
    /// tests/core/test_hypergraph.py:70).
    fn __contains__(&self, n: &Bound<'_, PyAny>) -> bool {
        matches!(self.node_ids.get_key(n), Ok(Some(_)))
    }

    fn has_node(&self, n: &Bound<'_, PyAny>) -> bool {
        self.__contains__(n)
    }

    fn has_edge(&self, e: &Bound<'_, PyAny>) -> bool {
        matches!(self.edge_ids.get_key(e), Ok(Some(_)))
    }

    #[doc = include_str!("../xgi-docs/Hypergraph.add_node.txt")]
    // `H.add_node(n, **attr)`. XGI 1.1 (`hypergraph.py:410-414`): a new node gets a new dict,
    // and the node's dict is then updated in place with `attr`.
    #[pyo3(signature = (node, **attr))]
    fn add_node(
        &mut self,
        py: Python<'_>,
        node: &Bound<'_, PyAny>,
        attr: Option<Bound<'_, PyDict>>,
    ) -> PyResult<()> {
        crate::attrs::check_keywords(attr.as_ref())?;
        self.frozen_check()?;
        self.put_node(py, node, attr.as_ref())
    }

    #[doc = include_str!("../xgi-docs/Hypergraph.add_nodes_from.txt")]
    // `H.add_nodes_from(nodes_for_adding, **attr)` — each item is either a plain hashable
    // id or a `(id, attr_dict)` pair (XGI parity).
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
            // XGI 1.1 (`hypergraph.py:486-504`): `newdict = attr.copy(); newdict.update(ndict)`
            // for a pair, `attr` itself for a bare id, then the node's dict is updated with it.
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

    #[doc = include_str!("../xgi-docs/Hypergraph.remove_node.txt")]
    // `H.remove_node(n, strong=False, remove_empty=True)`.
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

    #[doc = include_str!("../xgi-docs/Hypergraph.remove_nodes_from.txt")]
    // `H.remove_nodes_from(nodes, strong=False, remove_empty=True)` — warns and continues
    // on a missing id (hypergraph.py:480-500).
    //
    // Takes `slf: Py<Self>` (not `&mut self`): `nodes` may itself be a `NodeView` aliasing this
    // same hypergraph (e.g. `H.remove_nodes_from(H.nodes.isolates())`) — holding a live `&mut
    // self` borrow across the call into `nodes.__iter__` (which immutably borrows the same
    // `PyRefCell`) panics with `PyBorrowError`. Materializing `nodes` into owned Python objects
    // FIRST, with no live borrow of `slf` held, then resolving/mutating per item avoids that.
    #[pyo3(signature = (nodes, strong=false, remove_empty=true))]
    fn remove_nodes_from(
        slf: Py<Self>,
        py: Python<'_>,
        nodes: &Bound<'_, PyAny>,
        strong: bool,
        remove_empty: bool,
    ) -> PyResult<()> {
        {
            let hg = slf.borrow(py);
            hg.frozen_check()?;
        }
        let mut items: Vec<Py<PyAny>> = Vec::new();
        for n in nodes.try_iter()? {
            items.push(n?.unbind());
        }
        for item in items {
            let n = item.bind(py);
            let core = {
                let hg = slf.borrow(py);
                hg.node_ids.get_key(n)?
            };
            match core {
                None => {
                    warn_user(py, &format!("Node {} not in hypergraph", n.str()?))?;
                }
                Some(core) => {
                    let mut hg = slf.borrow_mut(py);
                    let edges = hg.inner.memberships(&core).unwrap_or_default();
                    hg.inner
                        .remove_node(&core, strong, remove_empty)
                        .map_err(|_| id_not_found(&core))?;
                    hg.node_ids.forget(&core);
                    hg.forget_removed_edges(&edges);
                }
            }
        }
        Ok(())
    }

    #[doc = include_str!("../xgi-docs/Hypergraph.remove_edge.txt")]
    // `H.remove_edge(e)`.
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

    #[doc = include_str!("../xgi-docs/Hypergraph.remove_edges_from.txt")]
    // `H.remove_edges_from(ebunch)` — raises on the first missing id (partial effects
    // preserved), matching XGI's `remove_edge`-in-a-loop semantics (hypergraph.py:1142-1165).
    //
    // Takes `slf: Py<Self>` (not `&mut self`) for the same aliasing reason as
    // `remove_nodes_from` — `ebunch` is routinely `H.edges.singletons()` etc., a view over this
    // same hypergraph.
    fn remove_edges_from(slf: Py<Self>, py: Python<'_>, ebunch: &Bound<'_, PyAny>) -> PyResult<()> {
        {
            let hg = slf.borrow(py);
            hg.frozen_check()?;
        }
        let mut items: Vec<Py<PyAny>> = Vec::new();
        for e in ebunch.try_iter()? {
            items.push(e?.unbind());
        }
        for item in items {
            let e = item.bind(py);
            let repr = crate::errors::id_str(e);
            let core = {
                let hg = slf.borrow(py);
                hg.edge_ids.get_key(e)?
            }
            .ok_or_else(|| id_not_found(&repr))?;
            let mut hg = slf.borrow_mut(py);
            hg.inner
                .remove_edge(&core)
                .map_err(|_| id_not_found(&core))?;
            hg.edge_ids.forget(&core);
        }
        Ok(())
    }

    #[doc = include_str!("../xgi-docs/Hypergraph.add_node_to_edge.txt")]
    // `H.add_node_to_edge(edge, node)` — auto-creates both if missing.
    fn add_node_to_edge(
        &mut self,
        edge: &Bound<'_, PyAny>,
        node: &Bound<'_, PyAny>,
    ) -> PyResult<()> {
        self.frozen_check()?;
        // Both ids are checked before either is stored: XGI stores a new edge before it refuses
        // a `None` node, and leaves the edge behind empty (D7).
        PyIdMap::admit(node)?;
        let ecore = self.edge_ids.intern(edge)?;
        let ncore = self.node_ids.intern(node)?;
        self.inner
            .add_node_to_edge(&ecore, &ncore)
            .map_err(|e| xgi_error(format!("{e:?}")))
    }

    #[doc = include_str!("../xgi-docs/Hypergraph.remove_node_from_edge.txt")]
    // `H.remove_node_from_edge(edge, node, remove_empty=True)`.
    #[pyo3(signature = (edge, node, remove_empty=true))]
    fn remove_node_from_edge(
        &mut self,
        edge: &Bound<'_, PyAny>,
        node: &Bound<'_, PyAny>,
        remove_empty: bool,
    ) -> PyResult<()> {
        self.frozen_check()?;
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
            .remove_node_from_edge(&ecore, &ncore, remove_empty)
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
                "Edge {edge_repr} does not contain node {node_repr}"
            ))),
        }
    }

    #[doc = include_str!("../xgi-docs/Hypergraph.update.txt")]
    // `H.update(*, edges=None, nodes=None)`: `add_nodes_from(nodes)` when `nodes` is truthy, then
    // `add_edges_from(edges)` when `edges` is. Both go through the methods of the network's own
    // class, so a `SimplicialComplex` refuses edges as XGI's does. XGI parity:
    // `Hypergraph.update` (`hypergraph.py:1288-1307`).
    #[pyo3(signature = (*, edges=None, nodes=None))]
    fn update(
        slf: &Bound<'_, Self>,
        edges: Option<Bound<'_, PyAny>>,
        nodes: Option<Bound<'_, PyAny>>,
    ) -> PyResult<()> {
        if let Some(nodes) = nodes {
            if nodes.is_truthy()? {
                slf.call_method1("add_nodes_from", (nodes,))?;
            }
        }
        if let Some(edges) = edges {
            if edges.is_truthy()? {
                slf.call_method1("add_edges_from", (edges,))?;
            }
        }
        Ok(())
    }

    #[doc = include_str!("../xgi-docs/Hypergraph.clear.txt")]
    // `H.clear(remove_net_attr=True)`: removes every node and edge with their attributes, and the
    // network attributes unless `remove_net_attr` is false. XGI parity (`hypergraph.py:1309`): the
    // edge-id counter is not reset, so the next auto-assigned id continues from the old count.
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

    #[doc = include_str!("../xgi-docs/Hypergraph.clear_edges.txt")]
    // `H.clear_edges()`.
    fn clear_edges(&mut self) -> PyResult<()> {
        self.frozen_check()?;
        for eid in self.inner.edge_ids() {
            self.edge_ids.forget(&eid);
        }
        self.inner.clear_edges();
        Ok(())
    }

    /// `H.degree()`, `H.degree(n)`, `H.order(order=...)`, `H.my_stat()`, ...: a stat of `H.nodes`
    /// or `H.edges` as a function, `f(node=None, *args, **kwargs)`, giving the stat's dict, or its
    /// value at `node` (XGI's `Hypergraph.__getattr__`). Only stats are reached this way.
    fn __getattr__<'py>(slf: &Bound<'py, Self>, name: &str) -> PyResult<Bound<'py, PyAny>> {
        crate::views::network_getattr(
            slf.as_any(),
            name,
            "Hypergraph",
            "NodeStat",
            "EdgeStat",
            "H",
        )
    }

    #[doc = include_str!("../xgi-docs/Hypergraph.dual.txt")]
    // `H.dual()`.
    fn dual<'py>(slf: &Bound<'py, Self>) -> PyResult<Bound<'py, PyAny>> {
        let py = slf.py();
        let this = slf.borrow();
        let mut node_ids = PyIdMap::new();
        for eid in this.inner.edge_ids() {
            if let Some(obj) = this.edge_ids.get_obj(py, &eid) {
                node_ids.bind(&obj, eid.clone())?;
            }
        }
        // Every node becomes an edge, an isolated one an empty edge.
        let mut edge_ids = PyIdMap::new();
        for nid in this.inner.node_ids() {
            if let Some(obj) = this.node_ids.get_obj(py, &nid) {
                edge_ids.bind(&obj, nid.clone())?;
            }
        }
        // XGI walks each node's memberships as a Python set: the dual's nodes, and each dual
        // edge's members, come in that set's order.
        let mut set_order: std::collections::HashMap<String, Vec<String>> =
            std::collections::HashMap::new();
        for nid in this.inner.node_ids() {
            let memberships = this.inner.memberships(&nid).unwrap_or_default();
            let objs: Vec<Bound<'py, PyAny>> = memberships
                .iter()
                .filter_map(|e| this.edge_ids.get_obj(py, e))
                .collect();
            let mut ordered = Vec::with_capacity(objs.len());
            for obj in PySet::new(py, &objs)?.iter() {
                if let Some(core) = this.edge_ids.get_key(&obj)? {
                    ordered.push(core);
                }
            }
            set_order.insert(nid, ordered);
        }
        let data = PyHypergraph {
            views: Default::default(),
            inner: this.dual_core(py, set_order)?,
            node_ids,
            edge_ids,
            net_attr: attrs::deepcopy(py, this.net_attr.bind(py))?,
        };
        drop(this);
        of_class_unless_complex(slf, data)
    }

    #[doc = include_str!("../xgi-docs/Hypergraph.copy.txt")]
    // `H.copy()` — an independent deep copy, of the same class (hypergraph.py:1496-1522:
    // `self.__class__()`, filled).
    fn copy<'py>(slf: &Bound<'py, Self>) -> PyResult<Bound<'py, PyAny>> {
        copy_into_new(slf)
    }

    /// XGI: `return self.copy()`, so a subclass's own `copy` answers.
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

    #[doc = include_str!("../xgi-docs/Hypergraph.double_edge_swap.txt")]
    // `H.double_edge_swap(n1, n2, e1, e2)`.
    fn double_edge_swap(
        &mut self,
        n_id1: &Bound<'_, PyAny>,
        n_id2: &Bound<'_, PyAny>,
        e_id1: &Bound<'_, PyAny>,
        e_id2: &Bound<'_, PyAny>,
    ) -> PyResult<()> {
        self.frozen_check()?;
        let n1c = self.node_ids.get_key(n_id1)?;
        let n2c = self.node_ids.get_key(n_id2)?;
        let e1c = self.edge_ids.get_key(e_id1)?;
        let e2c = self.edge_ids.get_key(e_id2)?;
        // XGI raises this one `IDNotFound` for any `KeyError` on the way: a missing id, or a
        // node that is not in its edge (`hypergraph.py:1051-1055`).
        let not_in_edge = || {
            crate::errors::IDNotFound::new_err(
                "One of the nodes specified doesn't belong to the specified edge.",
            )
        };
        let (Some(n1c), Some(n2c), Some(e1c), Some(e2c)) = (n1c, n2c, e1c, e2c) else {
            return Err(not_in_edge());
        };
        self.inner
            .double_edge_swap(&n1c, &n2c, &e1c, &e2c)
            .map_err(|e| match e {
                SwapError::IdNotFound { .. } => not_in_edge(),
                SwapError::SizeNotPreserved => xgi_error("This swap does not preserve edge sizes."),
            })
    }

    #[doc = include_str!("../xgi-docs/Hypergraph.random_edge_shuffle.txt")]
    // `H.random_edge_shuffle(e_id1=None, e_id2=None, seed=None)`.
    #[pyo3(signature = (e_id1=None, e_id2=None, seed=None))]
    fn random_edge_shuffle(
        &mut self,
        e_id1: Option<&Bound<'_, PyAny>>,
        e_id2: Option<&Bound<'_, PyAny>>,
        seed: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<()> {
        // Frozen first: a refused call must not advance the caller's Generator.
        self.frozen_check()?;
        let seed = crate::seed::extract_seed(seed)?;
        let e1c = match e_id1 {
            Some(o) => Some(
                self.edge_ids
                    .get_key(o)?
                    .ok_or_else(|| id_not_found(&crate::errors::id_str(o)))?,
            ),
            None => None,
        };
        let e2c = match e_id2 {
            Some(o) => Some(
                self.edge_ids
                    .get_key(o)?
                    .ok_or_else(|| id_not_found(&crate::errors::id_str(o)))?,
            ),
            None => None,
        };
        // `extract_seed` draws a fresh seed from `os.urandom` for `None`, so it always gives one.
        let seed = seed.unwrap_or_default();
        self.inner
            .random_edge_shuffle(e1c.as_deref(), e2c.as_deref(), seed)
            .map_err(|e| match e {
                EdgeError::TooFewEdges => {
                    PyValueError::new_err("Hypergraph must have at least two edges.")
                }
                EdgeError::NotFound { edge_id } => id_not_found(&edge_id),
                other => xgi_error(format!("{other:?}")),
            })
    }

    #[doc = include_str!("../xgi-docs/Hypergraph.set_node_attributes.txt")]
    // `H.set_node_attributes(values, name=None)` (hypergraph.py:503-561).
    #[pyo3(signature = (values, name=None))]
    fn set_node_attributes(
        &self,
        py: Python<'_>,
        values: Bound<'_, PyAny>,
        name: Option<Bound<'_, PyAny>>,
    ) -> PyResult<()> {
        self.set_attrs_impl(py, true, values, name.as_ref())
    }

    #[doc = include_str!("../xgi-docs/Hypergraph.set_edge_attributes.txt")]
    // `H.set_edge_attributes(values, name=None)`.
    #[pyo3(signature = (values, name=None))]
    fn set_edge_attributes(
        &self,
        py: Python<'_>,
        values: Bound<'_, PyAny>,
        name: Option<Bound<'_, PyAny>>,
    ) -> PyResult<()> {
        self.set_attrs_impl(py, false, values, name.as_ref())
    }

    #[doc = include_str!("../xgi-docs/Hypergraph.merge_duplicate_edges.txt")]
    // `H.merge_duplicate_edges(rename="first", merge_rule="first", multiplicity=None)`
    // (hypergraph.py:1257-1419). Implemented entirely at the binding level (not delegating to
    // core's narrower `merge_duplicate_edges`, which only covers `rename` first/new and
    // `merge_rule` first/union/intersection with JSON-array union output) so `rename="tuple"`
    // (a Python tuple edge id) is reachable without adding a core enum variant.
    #[pyo3(signature = (rename="first".to_string(), merge_rule="first".to_string(), multiplicity=None))]
    fn merge_duplicate_edges(
        &mut self,
        py: Python<'_>,
        rename: String,
        merge_rule: String,
        multiplicity: Option<Bound<'_, PyAny>>,
    ) -> PyResult<()> {
        self.frozen_check()?;
        self.merge_duplicate_edges_impl(py, &rename, &merge_rule, multiplicity.as_ref())
    }

    #[doc = include_str!("../xgi-docs/Hypergraph.cleanup.txt")]
    // `H.cleanup(isolates=False, singletons=False, empties=False, multiedges=False,
    // connected=True, relabel=True, in_place=True)` (XGI 1.1: `empties` sits before `multiedges`).
    // XGI's steps over the network's own methods (`hypergraph.py:1547-1600`): on the network
    // itself, or on `copy()`; `merge_duplicate_edges()`, the removals, `largest_connected_hypergraph`
    // in place, and `convert_labels_to_integers` in place, which stamps each node and edge with
    // its old id under `"label"`. The cleaned network is returned either way.
    #[pyo3(signature = (isolates=false, singletons=false, empties=false, multiedges=false, connected=true, relabel=true, in_place=true))]
    #[allow(clippy::too_many_arguments)]
    fn cleanup<'py>(
        slf: &Bound<'py, Self>,
        isolates: bool,
        singletons: bool,
        empties: bool,
        multiedges: bool,
        connected: bool,
        relabel: bool,
        in_place: bool,
    ) -> PyResult<Bound<'py, PyAny>> {
        let h = if in_place {
            // Refused before anything changes; XGI refuses at its first frozen method.
            slf.borrow().frozen_check()?;
            slf.clone().into_any()
        } else if slf.borrow().inner.is_frozen() {
            // XGI's copy of a frozen network can be cleaned; the library's stays frozen (D13), so
            // the cleaned copy starts from an unfrozen one.
            let data = slf.borrow().unfrozen_copy(slf.py())?;
            new_of_class(slf, data)?
        } else {
            slf.call_method0("copy")?
        };
        cleanup_steps(
            &h, isolates, singletons, empties, multiedges, connected, relabel,
        )?;
        Ok(h)
    }

    /// `H.nodes`: the network's `NodeView`, made on first access and kept, as XGI's `_nodeview`.
    #[getter]
    fn nodes(slf: &Bound<'_, Self>) -> PyResult<Py<crate::views::PyNodeView>> {
        crate::views::kept_view(
            slf,
            |n| &n.views.nodes,
            |n, v| n.views.nodes = Some(v),
            |hg| crate::views::PyNodeView { hg, ids: None },
        )
    }

    /// `H.edges`: the network's `EdgeView`, made on first access and kept, as XGI's `_edgeview`.
    #[getter]
    fn edges(slf: &Bound<'_, Self>) -> PyResult<Py<crate::views::PyEdgeView>> {
        crate::views::kept_view(
            slf,
            |n| &n.views.edges,
            |n, v| n.views.edges = Some(v),
            |hg| crate::views::PyEdgeView { hg, ids: None },
        )
    }

    /// `H.render(strategy)` — the matplotlib-free scene-graph (spec §5.3/§6.3, Task 13). `strategy`
    /// is one of `"spring"`, `"bipartite"`, `"hyperedge_aware"` (default), `"radial"`; returns the
    /// `SceneGraph` (`nodes`, `hyperedges`, `bounding_box`, `metadata`) as a JSON-shaped dict. Node
    /// and hyperedge glyph `id`s stay core `String`s (opaque render coordinates), not translated back
    /// through `PyIdMap` — the scene-graph is a rendering artifact, not an XGI-parity surface.
    #[pyo3(signature = (strategy=None))]
    fn render(&self, py: Python<'_>, strategy: Option<&str>) -> PyResult<Py<PyDict>> {
        let strategy = parse_layout_strategy(strategy.unwrap_or("hyperedge_aware"))?;
        let scene = attrs::json_network(py, &self.inner).render(strategy);
        let value = serde_json::to_value(&scene)
            .map_err(|e| xgi_error(format!("scene-graph serialization failed: {e}")))?;
        Ok(json_to_py(py, &value)?.cast_into::<PyDict>()?.unbind())
    }

    /// Pickle support (OQ-4, orchestrator ruling 2026-07-19 — implement, not exclude). The
    /// network's data and its class, as XGI pickles it (`__getstate__` holds the data only, so a
    /// subclass's own attributes are not kept).
    fn __reduce__<'py>(slf: &Bound<'py, Self>) -> PyResult<Bound<'py, PyTuple>> {
        let py = slf.py();
        let base = py.get_type::<PyHypergraph>();
        reduce_with_class(
            slf.as_any(),
            slf.borrow().pickle_state(py)?,
            "_reconstruct_hypergraph",
            &base,
        )
    }
}

/// `set_node_attributes`/`set_edge_attributes` of any network, XGI 1.1
/// (`hypergraph.py:563-632`, `933-993`; the same in `dihypergraph.py`). `attrs_of(id)` is the
/// dict of node or edge `id` (`None` when there is none), `ids()` the ids in order. The two
/// methods differ in XGI and here alike:
///
/// - with a `name`, nodes read `values` as a mapping when it is a `dict`, edges when it has
///   `items()`; otherwise `values` itself is set on every node or edge;
/// - without a `name`, `values` maps ids to dicts each node's or edge's dict is updated with.
///   For nodes, a `TypeError`, `ValueError` or `AttributeError` on the way is
///   `XGIError("Must pass a dictionary of dictionaries")`; for edges, only a `values` with no
///   `items()` is an `XGIError`, and other errors pass through.
///
/// An id the network does not have warns `"Node {n} does not exist!"` (or `Edge`) and is
/// skipped.
pub(crate) fn set_attributes<'py>(
    py: Python<'py>,
    is_node: bool,
    values: &Bound<'py, PyAny>,
    name: Option<&Bound<'py, PyAny>>,
    attrs_of: impl Fn(&Bound<'py, PyAny>) -> PyResult<Option<Bound<'py, PyDict>>>,
    ids: impl Fn() -> Vec<Bound<'py, PyAny>>,
) -> PyResult<()> {
    let kind = if is_node { "Node" } else { "Edge" };
    let missing = |id: &Bound<'py, PyAny>| -> PyResult<()> {
        warn_user(py, &format!("{kind} {} does not exist!", id.str()?))
    };
    if let Some(name) = name {
        let items = if is_node {
            if values.is_instance_of::<PyDict>() {
                Some(values.call_method0("items")?)
            } else {
                None
            }
        } else {
            match values.getattr("items") {
                Ok(f) => Some(f.call0()?),
                Err(e) if e.is_instance_of::<pyo3::exceptions::PyAttributeError>(py) => None,
                Err(e) => return Err(e),
            }
        };
        match items {
            Some(items) => {
                for item in items.try_iter()? {
                    let (id, value): (Bound<'py, PyAny>, Bound<'py, PyAny>) = item?.extract()?;
                    match attrs_of(&id)? {
                        Some(d) => d.set_item(name, value)?,
                        None => missing(&id)?,
                    }
                }
            }
            None => {
                for id in ids() {
                    if let Some(d) = attrs_of(&id)? {
                        d.set_item(name, values)?;
                    }
                }
            }
        }
        return Ok(());
    }
    let run = || -> PyResult<()> {
        for item in values.call_method0("items")?.try_iter()? {
            let (id, d): (Bound<'py, PyAny>, Bound<'py, PyAny>) = item?.extract()?;
            match attrs_of(&id)? {
                Some(attrs) => {
                    attrs.call_method1("update", (d,))?;
                }
                None => missing(&id)?,
            }
        }
        Ok(())
    };
    match run() {
        Ok(()) => Ok(()),
        Err(e)
            if is_node
                && (e.is_instance_of::<pyo3::exceptions::PyTypeError>(py)
                    || e.is_instance_of::<pyo3::exceptions::PyValueError>(py)
                    || e.is_instance_of::<pyo3::exceptions::PyAttributeError>(py)) =>
        {
            Err(xgi_error("Must pass a dictionary of dictionaries"))
        }
        Err(e)
            if !is_node
                && e.is_instance_of::<pyo3::exceptions::PyAttributeError>(py)
                && values.getattr("items").is_err() =>
        {
            Err(xgi_error(
                "name property has not been set and a dict-of-dicts has not been provided.",
            ))
        }
        Err(e) => Err(e),
    }
}

/// XGI's `H[attr]` (`hypergraph.py:237-242`): `_net_attr[attr]`, or
/// `XGIError("This attribute has not been set.")`. An unhashable `attr` is a `TypeError`.
pub(crate) fn net_attr_item(
    net: &Bound<'_, PyDict>,
    key: &Bound<'_, PyAny>,
) -> PyResult<Py<PyAny>> {
    match net.get_item(key)? {
        Some(v) => Ok(v.unbind()),
        None => Err(xgi_error("This attribute has not been set.")),
    }
}

/// `(reconstruct, (state,))` for an object of `base` itself, `(reconstruct, (state, cls))` for
/// one of a subclass.
pub(crate) fn reduce_with_class<'py>(
    obj: &Bound<'py, PyAny>,
    state: Bound<'py, PyDict>,
    reconstruct: &str,
    base: &Bound<'py, pyo3::types::PyType>,
) -> PyResult<Bound<'py, PyTuple>> {
    let py = obj.py();
    let func = py.import("hypergraph_rs")?.getattr(reconstruct)?;
    let cls = obj.get_type();
    let args = if cls.is(base) {
        PyTuple::new(py, [state.into_any()])?
    } else {
        PyTuple::new(py, [state.into_any(), cls.into_any()])?
    };
    PyTuple::new(py, [func, args.into_any()])
}

/// An object of `cls`, a subclass of `base`, holding `data`: made by `cls.__new__(cls)`, which
/// runs no `__init__`, as unpickling does.
pub(crate) fn unpickled_instance<'py, T>(
    cls: &Bound<'py, pyo3::types::PyType>,
    data: T,
) -> PyResult<Bound<'py, PyAny>>
where
    T: pyo3::PyClass<Frozen = pyo3::pyclass::boolean_struct::False>,
{
    if !cls.is_subclass_of::<T>()? {
        return Err(pyo3::exceptions::PyTypeError::new_err(format!(
            "{} is not a subclass of {}",
            cls.name()?,
            T::NAME
        )));
    }
    let obj = cls.call_method1("__new__", (cls,))?;
    *obj.cast::<T>()?.borrow_mut() = data;
    Ok(obj)
}

impl PyHypergraph {
    /// The state `__reduce__` pickles: `{"nodes": {obj: attrs}, "edges": [(idx, members, attrs),
    /// ...] in id order, "net_attr": {...}, "edge_uid": int}`.
    pub(crate) fn pickle_state<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        let nodes = PyDict::new(py);
        for nid in self.inner.node_ids() {
            let Some(obj) = self.node_ids.get_obj(py, &nid) else {
                continue;
            };
            match self.inner.node_attrs(&nid) {
                Some(a) => nodes.set_item(obj, a.dict(py))?,
                None => nodes.set_item(obj, PyDict::new(py))?,
            }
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
            let attrs = match self.inner.edge_attrs(&eid) {
                Some(a) => a.dict(py).clone(),
                None => PyDict::new(py),
            };
            edges.append(PyTuple::new(
                py,
                [obj, members_list.into_any(), attrs.into_any()],
            )?)?;
        }
        let state = PyDict::new(py);
        state.set_item("nodes", nodes)?;
        state.set_item("edges", edges)?;
        state.set_item("net_attr", self.net_attr.bind(py))?;
        state.set_item("edge_uid", self.inner.next_edge_id())?;
        Ok(state)
    }

    /// The members of edge `eid` as XGI stores them: a `set`, or a `frozenset` when `frozen` (a
    /// `SimplicialComplex`, whose `_edge` holds frozensets). Empty for an unknown edge.
    pub(crate) fn member_set<'py>(
        &self,
        py: Python<'py>,
        eid: &str,
        frozen: bool,
    ) -> PyResult<Bound<'py, PyAny>> {
        let objs: Vec<Bound<'py, PyAny>> = self
            .inner
            .members(eid)
            .unwrap_or_default()
            .iter()
            .filter_map(|n| self.node_ids.get_obj(py, n))
            .collect();
        Ok(if frozen {
            pyo3::types::PyFrozenSet::new(py, &objs)?.into_any()
        } else {
            PySet::new(py, &objs)?.into_any()
        })
    }

    /// An independent deep copy of the data, under the GIL: XGI's `copy()` deep-copies every
    /// node's, edge's and the network's attributes.
    pub(crate) fn clone_data(&self, py: Python<'_>) -> PyResult<PyHypergraph> {
        Ok(PyHypergraph {
            views: Default::default(),
            inner: attrs::deep_copy_network(py, &self.inner)?,
            node_ids: self.node_ids.clone_via_py(py),
            edge_ids: self.edge_ids.clone_via_py(py),
            net_attr: attrs::deepcopy(py, self.net_attr.bind(py))?,
        })
    }

    /// The dual's network. XGI 1.1 (`hypergraph.py:1525-1545`): each node becomes an edge of
    /// its memberships, walked in `set_order`, with a deep copy of the node's attributes, and
    /// each edge a node with a deep copy of the edge's; a node is created when an edge first
    /// names it, and an edge no node is in becomes a node last.
    fn dual_core(
        &self,
        py: Python<'_>,
        mut set_order: std::collections::HashMap<String, Vec<String>>,
    ) -> PyResult<CoreHypergraph> {
        let deep_edge_attrs = |eid: &str| -> PyResult<Attrs> {
            match self.inner.edge_attrs(eid) {
                Some(a) => a.deep_copy(py),
                None => Ok(Attrs::new(py)),
            }
        };
        let mut d = CoreHypergraph::new();
        for nid in self.inner.node_ids() {
            let memberships = match set_order.remove(&nid) {
                Some(m) => m,
                None => self.inner.memberships(&nid).unwrap_or_default(),
            };
            for eid in &memberships {
                if !d.has_node(eid) {
                    d.add_node(eid, deep_edge_attrs(eid)?);
                }
            }
            let attrs = match self.inner.node_attrs(&nid) {
                Some(a) => a.deep_copy(py)?,
                None => Attrs::new(py),
            };
            d.add_edge(memberships, Some(nid.clone()), attrs)
                .map_err(|e| xgi_error(format!("{e:?}")))?;
        }
        for eid in self.inner.edge_ids() {
            if !d.has_node(&eid) {
                d.add_node(&eid, deep_edge_attrs(&eid)?);
            }
        }
        Ok(d)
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
}

/// Whether `net` is a `SimplicialComplex` (or a subclass of one).
/// `data` as a network of `net`'s class, as XGI's `H.__class__()`: for `dual` and
/// `subhypergraph`, whose result is not closed under faces, a `SimplicialComplex` (or a subclass
/// of it) gives a plain `Hypergraph` instead; XGI fails there (D57).
pub(crate) fn of_class_unless_complex<'py>(
    net: &Bound<'py, PyHypergraph>,
    data: PyHypergraph,
) -> PyResult<Bound<'py, PyAny>> {
    if is_complex(net.as_any()) {
        return Ok(Bound::new(net.py(), data)?.into_any());
    }
    new_of_class(net, data)
}

/// An edge's attributes given in `add_edges_from`, read as XGI's `dict.update(eattr)` reads them:
/// a mapping or an iterable of pairs, with Python's own error for anything else. Read before the
/// edge is added, so an edge whose attributes are refused is not added (XGI adds it first, D7).
pub(crate) fn edge_attr_items<'py>(eattr: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyDict>> {
    let d = PyDict::new(eattr.py());
    d.call_method1(pyo3::intern!(eattr.py(), "update"), (eattr,))?;
    Ok(d)
}

/// `obj` as XGI sees it where it asks `isinstance(obj, dict)`: a network's internal mapping
/// (`H._edge` and its siblings, dicts in XGI) as a plain dict, anything else as it is.
pub(crate) fn plain_mapping<'py>(obj: Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>> {
    let py = obj.py();
    let base = py
        .import(pyo3::intern!(py, "hypergraph_rs.core._netdicts"))?
        .getattr(pyo3::intern!(py, "NetworkDict"))?;
    if obj.is_instance(&base)? {
        Ok(PyDict::from_sequence(&obj.call_method0(pyo3::intern!(py, "items"))?)?.into_any())
    } else {
        Ok(obj)
    }
}

/// One of a network's live internal mappings (`_node`, `_edge`, `_node_attr`, `_edge_attr`): the
/// class `name` of `hypergraph_rs.core._netdicts`, over `net`.
pub(crate) fn network_dict(net: &Bound<'_, PyAny>, name: &str) -> PyResult<Py<PyAny>> {
    let py = net.py();
    Ok(py
        .import(pyo3::intern!(py, "hypergraph_rs.core._netdicts"))?
        .getattr(name)?
        .call1((net,))?
        .unbind())
}

pub(crate) fn is_complex(net: &Bound<'_, PyAny>) -> bool {
    net.is_instance_of::<crate::simplicial::PySimplicialComplex>()
}

/// A deep copy of `net` of its own class: a plain `Hypergraph` is built in Rust; a subclass
/// (`SimplicialComplex`, or one written in Python) is made by calling the class with no
/// argument, as XGI's `self.__class__()`, and its hypergraph is then replaced by the copy.
pub(crate) fn copy_into_new<'py>(net: &Bound<'py, PyHypergraph>) -> PyResult<Bound<'py, PyAny>> {
    let data = net.borrow().clone_data(net.py())?;
    new_of_class(net, data)
}

/// A new network of `net`'s class holding `data` (see [`copy_into_new`]).
pub(crate) fn new_of_class<'py>(
    net: &Bound<'py, PyHypergraph>,
    data: PyHypergraph,
) -> PyResult<Bound<'py, PyAny>> {
    let py = net.py();
    let cls = net.get_type();
    if cls.is(py.get_type::<PyHypergraph>()) {
        return Ok(Bound::new(py, data)?.into_any());
    }
    let new = cls.call0()?;
    *new.cast::<PyHypergraph>()?.borrow_mut() = data;
    Ok(new)
}

/// Parse `H.render(strategy=...)`'s strategy name into a `LayoutStrategy` (spec §5.2 defaults).
fn parse_layout_strategy(name: &str) -> PyResult<LayoutStrategy> {
    match name {
        "spring" => Ok(LayoutStrategy::Spring {
            iterations: 50,
            seed: None,
        }),
        "bipartite" => Ok(LayoutStrategy::Bipartite {
            align: BipartiteAlign::Vertical,
        }),
        "hyperedge_aware" => Ok(LayoutStrategy::HyperedgeAware {
            iterations: 50,
            halo_padding: 0.05,
        }),
        "radial" => Ok(LayoutStrategy::Radial { rings: 4 }),
        other => Err(xgi_error(format!(
            "unknown render strategy {other:?}; expected one of \"spring\", \"bipartite\", \"hyperedge_aware\", \"radial\""
        ))),
    }
}

impl PyHypergraph {
    pub(crate) fn frozen_check(&self) -> PyResult<()> {
        if self.inner.is_frozen() {
            Err(xgi_error("Frozen higher-order network can't be modified"))
        } else {
            Ok(())
        }
    }

    /// Drop the Python ids of the edges among `edges` that the network no longer has: removing
    /// a node removes its edges with `strong=True`, and the edges it leaves empty with
    /// `remove_empty=True`.
    pub(crate) fn forget_removed_edges(&mut self, edges: &[String]) {
        for e in edges {
            if !self.inner.has_edge(e) {
                self.edge_ids.forget(e);
            }
        }
    }

    /// Build a `PyHypergraph` from a core graph whose String node/edge keys are
    /// decimal integers (as produced by the `generators` — Task 10) — registers them
    /// as Python `int`s (XGI generator ids are ints), preserving insertion order.
    pub fn from_core_with_int_ids(
        py: Python<'_>,
        core: hypergraph_rs::Hypergraph<Value, Value, Value>,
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
            inner: attrs::from_json_network(py, &core)?,
            node_ids,
            edge_ids,
            net_attr: PyDict::new(py).unbind(),
            views: Default::default(),
        })
    }

    /// An empty hypergraph with no network attributes.
    pub(crate) fn empty(py: Python<'_>) -> Self {
        Self {
            inner: CoreHypergraph::new(),
            node_ids: PyIdMap::new(),
            edge_ids: PyIdMap::new(),
            net_attr: PyDict::new(py).unbind(),
            views: Default::default(),
        }
    }

    fn ingest(&mut self, py: Python<'_>, data: &Bound<'_, PyAny>) -> PyResult<()> {
        // XGI parity: `to_hypergraph` hands a list to `from_hyperedge_list` and a dict to
        // `from_hyperedge_dict`, both of which call `add_edges_from`, so every format it reads
        // (`[members, ...]`, `[(members, attr), ...]`, `[(members, id, attr), ...]`, ...) works.
        if data.is_instance_of::<PyList>() || data.is_instance_of::<PyDict>() {
            return self.add_edges_from(py, data.clone(), None);
        }
        // XGI 1.1 `to_hypergraph` copies another hypergraph (a simplicial complex too) with its
        // network attributes (`convert/higher_order_network.py:58-81`): `add_nodes_from` of
        // `(node, attrs)` pairs, which copies each node's dict; each edge with a deep copy of its
        // dict; a deep copy of the network attributes.
        if let Ok(other) = data.extract::<PyRef<PyHypergraph>>() {
            self.inner = other
                .inner
                .try_map_attrs(|a| a.shallow_copy(py), |a| a.deep_copy(py))?;
            self.node_ids = other.node_ids.clone_via_py(py);
            self.edge_ids = other.edge_ids.clone_via_py(py);
            self.net_attr = attrs::deepcopy(py, other.net_attr.bind(py))?;
            return Ok(());
        }
        // Anything else goes to XGI's `to_hypergraph`, ported in Python
        // (`convert/higher_order_network.py`): a `DiHypergraph` (each edge the union of its tail and
        // head), a pandas DataFrame, an incidence matrix, or XGI's
        // `XGIError("Input data has unsupported type.")`. XGI hands it this network to fill; here
        // `__init__` holds this network mutably, so it fills a fresh one, whose contents move here.
        let fresh = py
            .import("hypergraph_rs.convert.higher_order_network")?
            .getattr("to_hypergraph")?
            .call1((data,))?;
        let mut fresh = fresh.cast::<PyHypergraph>()?.try_borrow_mut()?;
        *self = std::mem::replace(&mut *fresh, Self::empty(py));
        Ok(())
    }

    /// Attempt to add ONE edge, replicating XGI's per-edge `add_edge`/`add_edges_from` duplicate-id
    /// warning (hypergraph.py:566-632, 633-819). `warn_with_period` selects the exact message XGI
    /// uses (`add_edge` omits the trailing period; `add_edges_from` includes it).
    ///
    /// `set_order`: real XGI's single-edge `add_edge` reassigns `members = set(members)` BEFORE
    /// scanning for new nodes, so newly-seen-node insertion order follows CPython's hash-set
    /// iteration order (verified: `hypergraph.py` source of `Hypergraph.add_edge`). Its bulk
    /// `add_edges_from` (all formats, incl. the dict format) stores `_edge[idx] = set(members)` for
    /// the edge's member set but scans `for n in members:` — the ORIGINAL iterable — for node
    /// discovery, so bulk paths (and the `Hypergraph(data)` constructor, `__lshift__`, pickle
    /// reconstruction, all of which delegate to bulk semantics) keep list order. Callers pass
    /// `true` only from the single-edge `add_edge` method.
    fn try_add_one_edge(
        &mut self,
        py: Python<'_>,
        members_obj: &Bound<'_, PyAny>,
        idx_obj: Option<&Bound<'_, PyAny>>,
        attrs: Attrs,
        warn_with_period: bool,
        set_order: bool,
    ) -> PyResult<()> {
        let mut member_pyobjs: Vec<Bound<PyAny>> = Vec::new();
        match members_obj.try_iter() {
            Ok(it) => {
                for m in it {
                    member_pyobjs.push(m?);
                }
            }
            Err(_) => return Err(xgi_error("Invalid ebunch format")),
        }
        if set_order {
            let member_set = PySet::new(py, &member_pyobjs)?;
            member_pyobjs = member_set.try_iter()?.collect::<PyResult<Vec<_>>>()?;
        }

        if let Some(idx) = idx_obj {
            if self.edge_ids.get_key(idx)?.is_some() {
                // XGI's `add_edge` prints `set(members)`; its `add_edges_from` prints the members
                // as given, and ends with a period.
                let msg = if warn_with_period {
                    format!(
                        "uid {} already exists, cannot add edge {}.",
                        idx.str()?,
                        members_obj.str()?
                    )
                } else {
                    format!(
                        "uid {} already exists, cannot add edge {}",
                        idx.str()?,
                        PySet::new(py, &member_pyobjs)?.str()?
                    )
                };
                warn_user(py, &msg)?;
                return Ok(());
            }
        }

        // The edge is added whole or not at all: its members and id are checked before any is
        // stored. XGI stores the edge before it refuses a `None` member, and leaves it behind
        // with the members before that one (D7). An unhashable member is XGI's
        // `XGIError("Invalid ebunch format")` in `add_edges_from` (the bulk forms, which warn with
        // a period); `add_edge` raised `set(members)`'s own error above.
        let keys = PyIdMap::admit_all(&member_pyobjs).map_err(|e| {
            if warn_with_period && e.is_instance_of::<pyo3::exceptions::PyTypeError>(py) {
                xgi_error("Invalid ebunch format")
            } else {
                e
            }
        })?;
        if let Some(idx) = idx_obj {
            PyIdMap::admit(idx)?;
        }
        let core_members = self.node_ids.intern_admitted(keys, &member_pyobjs);
        let requested_core = match idx_obj {
            Some(o) => Some(self.edge_ids.intern(o)?),
            None => None,
        };
        match self
            .inner
            .add_edge(core_members, requested_core.clone(), attrs)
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

    /// The attribute dict of node (`is_node`) or edge `id`, or `None` when there is no such
    /// node or edge (XGI's `IDNotFound`). An unhashable `id` is a `TypeError`.
    pub(crate) fn attrs_of<'py>(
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

    /// `set_node_attributes`/`set_edge_attributes`: see [`set_attributes`].
    fn set_attrs_impl(
        &self,
        py: Python<'_>,
        is_node: bool,
        values: Bound<'_, PyAny>,
        name: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<()> {
        set_attributes(
            py,
            is_node,
            &values,
            name,
            |id| self.attrs_of(py, is_node, id),
            || self.ids_of(py, is_node),
        )
    }

    /// `H.merge_duplicate_edges(...)` core algorithm, implemented at the binding level (see the
    /// `#[pymethods]` doc comment above for why).
    fn merge_duplicate_edges_impl(
        &mut self,
        py: Python<'_>,
        rename: &str,
        merge_rule: &str,
        multiplicity: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<()> {
        let mut groups: indexmap::IndexMap<Vec<String>, Vec<String>> = indexmap::IndexMap::new();
        for eid in self.inner.edge_ids() {
            let mut mem = self.inner.members(&eid).unwrap_or_default();
            mem.sort();
            groups.entry(mem).or_default().push(eid);
        }

        struct NewEdge {
            members: Vec<String>,
            id_obj: Py<PyAny>,
            attrs: Attrs,
        }
        let mut dups_to_remove: Vec<String> = Vec::new();
        let mut new_edges: Vec<NewEdge> = Vec::new();
        fn edge_dict<'py>(inner: &CoreHypergraph, py: Python<'py>, id: &str) -> Bound<'py, PyDict> {
            match inner.edge_attrs(id) {
                Some(a) => a.dict(py).clone(),
                None => PyDict::new(py),
            }
        }

        // XGI 1.1 (`hypergraph.py:1445-1491`): the scheme and the rule are checked at the first
        // group of duplicates, so with none an unknown one is not an error.
        for (members, dup_ids) in groups.iter() {
            if dup_ids.len() <= 1 {
                continue;
            }
            dups_to_remove.extend(dup_ids.iter().cloned());

            let dup_objs: Vec<Bound<PyAny>> = dup_ids
                .iter()
                .filter_map(|c| self.edge_ids.get_obj(py, c))
                .collect();
            let sort_list = PyList::new(py, &dup_objs)?;
            sort_list.sort()?;
            let sorted_objs: Vec<Bound<PyAny>> = sort_list.iter().collect();
            let sorted_core: Vec<String> = sorted_objs
                .iter()
                .filter_map(|o| self.edge_ids.get_key(o).ok().flatten())
                .collect();

            let id_obj: Bound<PyAny> = match rename {
                "first" => sorted_objs[0].clone(),
                "tuple" => PyTuple::new(py, &sorted_objs)?.into_any(),
                "new" => {
                    let placeholder = self.inner.add_empty_edge(None, Attrs::new(py));
                    let _ = self.inner.remove_edge(&placeholder);
                    int_or_str_pyobj(py, &placeholder)?
                }
                _ => return Err(xgi_error("Invalid ID renaming scheme!")),
            };

            // `min(dup_ids)` is the first of the sorted ids.
            let new_attrs = match merge_rule {
                "first" => edge_dict(&self.inner, py, &sorted_core[0]),
                "union" | "intersection" => {
                    // `{field for idx in dup_ids for field in self._edge_attr[idx]}`, then per
                    // field the set of the values (`None` where an edge lacks it): a Python set,
                    // so an unhashable value is a `TypeError` as in XGI.
                    let fields = PySet::empty(py)?;
                    for id in dup_ids {
                        for k in edge_dict(&self.inner, py, id).keys() {
                            fields.add(k)?;
                        }
                    }
                    let out = PyDict::new(py);
                    for field in fields.iter() {
                        let vals = PySet::empty(py)?;
                        for id in dup_ids {
                            match edge_dict(&self.inner, py, id).get_item(&field)? {
                                Some(v) => vals.add(v)?,
                                None => vals.add(py.None())?,
                            }
                        }
                        if merge_rule == "union" {
                            out.set_item(field, vals)?;
                        } else if let (1, Some(only)) = (vals.len(), vals.iter().next()) {
                            out.set_item(field, only)?;
                        } else {
                            out.set_item(field, py.None())?;
                        }
                    }
                    out
                }
                _ => return Err(xgi_error("Invalid merge rule!")),
            };
            let new_attrs = if merge_rule == "first" {
                attrs::deepcopy(py, &new_attrs)?.into_bound(py)
            } else {
                new_attrs
            };
            if let Some(mkey) = multiplicity {
                new_attrs.set_item(mkey, dup_ids.len())?;
            }
            new_edges.push(NewEdge {
                members: members.clone(),
                id_obj: id_obj.unbind(),
                attrs: Attrs::adopt(&new_attrs),
            });
        }

        for eid in &dups_to_remove {
            let _ = self.inner.remove_edge(eid);
            self.edge_ids.forget(eid);
        }
        for ne in new_edges {
            let obj = ne.id_obj.bind(py);
            let core_id = self.edge_ids.intern(obj)?;
            let _ = self.inner.add_edge(ne.members, Some(core_id), ne.attrs);
        }

        if merge_rule == "union" {
            warn_user(
                py,
                "You will not be able to color/draw by merged attributes with xgi.draw()!",
            )?;
        }
        Ok(())
    }

    /// A deep copy that is not frozen, for `cleanup(in_place=False)` of a frozen network: the
    /// nodes, then the edges, re-added in order with deep copies of their dicts, and the
    /// edge-id counter restored.
    fn unfrozen_copy(&self, py: Python<'_>) -> PyResult<PyHypergraph> {
        let mut inner = CoreHypergraph::new();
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
            let members = self.inner.members(&eid).unwrap_or_default();
            inner
                .add_edge(members, Some(eid.clone()), attrs)
                .map_err(|e| xgi_error(format!("{e:?}")))?;
        }
        if let Some(last) = self.inner.next_edge_id().checked_sub(1) {
            inner.update_uid_counter(last);
        }
        Ok(PyHypergraph {
            views: Default::default(),
            inner,
            node_ids: self.node_ids.clone_via_py(py),
            edge_ids: self.edge_ids.clone_via_py(py),
            net_attr: attrs::deepcopy(py, self.net_attr.bind(py))?,
        })
    }
}

/// XGI's `cleanup` steps on the network `h`, in place (`hypergraph.py:1585-1600`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn cleanup_steps(
    h: &Bound<'_, PyAny>,
    isolates: bool,
    singletons: bool,
    empties: bool,
    multiedges: bool,
    connected: bool,
    relabel: bool,
) -> PyResult<()> {
    let py = h.py();
    let in_place = PyDict::new(py);
    in_place.set_item("in_place", true)?;
    if !multiedges {
        h.call_method0("merge_duplicate_edges")?;
    }
    if !singletons {
        let s = h.getattr("edges")?.call_method0("singletons")?;
        h.call_method1("remove_edges_from", (s,))?;
    }
    if !empties {
        let e = h.getattr("edges")?.call_method0("empty")?;
        h.call_method1("remove_edges_from", (e,))?;
    }
    if !isolates {
        let i = h.getattr("nodes")?.call_method0("isolates")?;
        h.call_method1("remove_nodes_from", (i,))?;
    }
    if connected {
        py.import("hypergraph_rs.algorithms")?
            .getattr("largest_connected_hypergraph")?
            .call((h,), Some(&in_place))?;
    }
    if relabel {
        py.import("hypergraph_rs.utils")?
            .getattr("convert_labels_to_integers")?
            .call((h,), Some(&in_place))?;
    }
    Ok(())
}

/// Auto-assigned core ids are numeric strings ("0", "1", …) — register them as Python `int`
/// (XGI auto-ids are ints), falling back to `str` for the (unreachable in practice) non-numeric case.
/// A minted id past `i64::MAX` (the counter is a `u64`) is an `int` too: as a `str` it would get
/// another core key (`PyIdMap::canonical`) and hide the edge.
pub(crate) fn int_or_str_pyobj<'py>(py: Python<'py>, core_id: &str) -> PyResult<Bound<'py, PyAny>> {
    if let Ok(n) = core_id.parse::<i64>() {
        return Ok(n.into_pyobject(py)?.into_any());
    }
    if let Ok(n) = core_id.parse::<u64>() {
        return Ok(n.into_pyobject(py)?.into_any());
    }
    Ok(core_id.into_pyobject(py)?.into_any())
}

/// Put the pickled edge-id counter back: `raise(edge_uid - 1)` when `edge_uid > 0`, where `raise` is the
/// core type's `update_uid_counter`. A state without `edge_uid` (pickled by an older version) keeps the
/// counter the re-adds left. One helper serves the three classes.
pub(crate) fn restore_edge_uid(state: &Bound<'_, PyDict>, raise: impl FnOnce(u64)) -> PyResult<()> {
    if let Some(v) = state.get_item("edge_uid")? {
        let edge_uid: u64 = v
            .extract()
            .map_err(|_| xgi_error("'edge_uid' must be a non-negative int"))?;
        if edge_uid > 0 {
            raise(edge_uid - 1);
        }
    }
    Ok(())
}

/// `hypergraph_rs._reconstruct_hypergraph(state)` — the pickle `__reduce__` reconstruction hook.
/// `state` is `{"nodes": {obj: attrs}, "edges": [(idx, members, attrs), ...], "net_attr": {...}}`.
/// `cls`, given for a subclass, is the class the network is rebuilt as.
#[pyfunction(name = "_reconstruct_hypergraph")]
#[pyo3(signature = (state, cls=None))]
fn reconstruct_hypergraph<'py>(
    py: Python<'py>,
    state: Bound<'py, PyDict>,
    cls: Option<Bound<'py, pyo3::types::PyType>>,
) -> PyResult<Bound<'py, PyAny>> {
    let hg = reconstruct_hypergraph_data(py, state)?;
    match cls {
        Some(cls) => unpickled_instance(&cls, hg),
        None => Ok(Bound::new(py, hg)?.into_any()),
    }
}

fn reconstruct_hypergraph_data(py: Python<'_>, state: Bound<'_, PyDict>) -> PyResult<PyHypergraph> {
    let mut hg = PyHypergraph::empty(py);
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
        let core_id = hg.node_ids.intern(&k)?;
        hg.inner.add_node(&core_id, Attrs::adopt(&attrd));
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
        let members = t.get_item(1)?;
        let attrd: Bound<PyDict> = t
            .get_item(2)?
            .cast_into()
            .map_err(|_| xgi_error("edge attrs must be a dict"))?;
        hg.try_add_one_edge(py, &members, Some(&idx), Attrs::adopt(&attrd), false, false)?;
    }
    let net: Bound<PyDict> = state
        .get_item("net_attr")?
        .ok_or_else(|| xgi_error("missing 'net_attr' in pickled state"))?
        .cast_into()
        .map_err(|_| xgi_error("'net_attr' must be a dict"))?;
    hg.net_attr = net.unbind();
    restore_edge_uid(&state, |i| hg.inner.update_uid_counter(i))?;
    Ok(hg)
}

pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyHypergraph>()?;
    let func = pyo3::wrap_pyfunction!(reconstruct_hypergraph, m)?;
    func.setattr("__module__", "hypergraph_rs")?;
    m.add_function(func)?;
    Ok(())
}

/// XGI wraps its weighted adds in `except (IndexError, KeyError)`: both become `ValueError(message)`.
pub(crate) fn index_key_to_value_error(py: Python<'_>, e: PyErr, message: &str) -> PyErr {
    if e.is_instance_of::<pyo3::exceptions::PyIndexError>(py)
        || e.is_instance_of::<pyo3::exceptions::PyKeyError>(py)
    {
        pyo3::exceptions::PyValueError::new_err(message.to_owned())
    } else {
        e
    }
}

/// Splits each `edge` of a weighted bunch into `(edge[:-1], {weight: edge[-1]})`, as XGI's
/// `add_weighted_edges_from` does. XGI makes that a generator, so the entries before a bad one are
/// still added: this returns the entries read before the first error, and that error (an
/// `IndexError` or `KeyError` already turned into `ValueError(message)`) for the caller to raise
/// once the good prefix is added.
pub(crate) fn weighted_bunch<'py>(
    py: Python<'py>,
    ebunch: &Bound<'py, PyAny>,
    weight: &Bound<'py, PyAny>,
    message: &str,
) -> PyResult<(Bound<'py, pyo3::types::PyList>, Option<PyErr>)> {
    let invalid = |e: PyErr| index_key_to_value_error(py, e, message);
    let out = pyo3::types::PyList::empty(py);
    let head = pyo3::types::PySlice::new(py, 0, -1, 1);
    for edge in ebunch.try_iter()? {
        let split = (|| -> PyResult<(Bound<'py, PyAny>, Bound<'py, PyDict>)> {
            let edge = edge?;
            let members = edge.get_item(&head)?;
            let value = edge.get_item(-1)?;
            let attrs = PyDict::new(py);
            attrs.set_item(weight, value)?;
            Ok((members, attrs))
        })();
        match split {
            Ok(pair) => out.append(pair)?,
            Err(e) => return Ok((out, Some(invalid(e)))),
        }
    }
    Ok((out, None))
}
