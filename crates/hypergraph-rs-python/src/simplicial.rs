//! PyO3 binding of `SimplicialComplex` + the `subhypergraph` global view.
//!
//! XGI parity: `xgi.SimplicialComplex` (simplicialcomplex.py) is a subclass of `Hypergraph`, and
//! so is this one (`extends = PyHypergraph`): it holds its data in the `Hypergraph` it extends and
//! inherits the views, the stats, the attribute methods and every function that takes a
//! hypergraph. It adds what XGI's class adds: `add_simplex`, `add_simplices_from`,
//! `add_weighted_simplices_from`, `close`, `remove_simplex_id(s_from)` and `has_simplex`, which
//! keep the hypergraph closed under faces through the core's free functions
//! (`hypergraph_rs::core::simplicialcomplex`); `remove_node` and `remove_nodes_from`, which remove
//! every simplex holding the node; its own `copy`, `cleanup` and `__str__`; the six methods XGI
//! refuses with `XGIError` (`add_edge`, `add_edges_from`, `add_weighted_edges_from`,
//! `remove_edge`, `remove_edges_from`, `add_node_to_edge`), and `merge_duplicate_edges`, which
//! XGI's inherited version always fails with `remove_edges_from`'s refusal. It also refuses
//! `remove_node_from_edge` and `double_edge_swap`, which would break the complex; XGI's inherited
//! versions fail with `AttributeError` (D56). `xgi.subhypergraph` (globalviews.py:19) wraps
//! `core::globalviews::subhypergraph`.
//!
//! The core functions return the ids they add or remove, so the Python id maps follow them
//! exactly: an auto-assigned face id is registered as a Python `int`, and a removed id is
//! forgotten.

use pyo3::exceptions::{PyTypeError, PyValueError};
use pyo3::prelude::*;
use pyo3::types::{PyDict, PyList, PySet, PyTuple};
use pyo3::PyClassInitializer;
use serde_json::Value;

use hypergraph_rs::core::simplicialcomplex as closure;
use hypergraph_rs::SimplicialComplex as CoreSC;

use crate::attrs::Attrs;
use crate::errors::{id_not_found, xgi_error};
use crate::hypergraph::{int_or_str_pyobj, PyHypergraph};
use crate::pyid::PyIdMap;

/// The `XGIError` XGI's `SimplicialComplex` raises for a `Hypergraph` method it refuses.
fn not_available(method: &str, instead: &str) -> PyErr {
    xgi_error(format!(
        "{method} is not available for SimplicialComplex. Use {instead} instead."
    ))
}

#[pyclass(name = "SimplicialComplex", module = "hypergraph_rs", extends = PyHypergraph, subclass)]
pub struct PySimplicialComplex {}

#[pymethods]
impl PySimplicialComplex {
    /// As `Hypergraph`: `__new__` takes any arguments and makes an empty complex, `__init__`
    /// fills it, so a subclass's own `__init__` can call `super().__init__(data, **attr)`.
    #[new]
    #[pyo3(signature = (*_args, **_kwargs), text_signature = "(incoming_data=None, **attr)")]
    fn new(
        py: Python<'_>,
        _args: &Bound<'_, PyTuple>,
        _kwargs: Option<&Bound<'_, PyDict>>,
    ) -> PyClassInitializer<Self> {
        PyClassInitializer::from(PyHypergraph::empty(py)).add_subclass(PySimplicialComplex {})
    }

    /// `SimplicialComplex(incoming_data=None, **attr)`. XGI fills the complex from
    /// `incoming_data` first and sets the network attributes after, so a keyword attribute wins
    /// over one the data brings.
    #[pyo3(signature = (incoming_data=None, **attr))]
    fn __init__(
        mut slf: PyRefMut<'_, Self>,
        py: Python<'_>,
        incoming_data: Option<Bound<'_, PyAny>>,
        attr: Option<Bound<'_, PyDict>>,
    ) -> PyResult<()> {
        crate::attrs::check_keywords(attr.as_ref())?;
        let base = slf.as_super();
        **base = PyHypergraph::empty(py);
        if let Some(data) = incoming_data {
            base.sc_ingest(py, &crate::hypergraph::plain_mapping(data)?)?;
        }
        if let Some(a) = attr {
            base.net_attr.bind(py).update(a.as_mapping())?;
        }
        Ok(())
    }

    fn __str__(slf: &Bound<'_, Self>) -> PyResult<String> {
        let cls = slf.get_type().name()?;
        let base = slf.as_super().borrow();
        let (n, m) = (base.inner.num_nodes(), base.inner.num_edges());
        match base.net_attr.bind(slf.py()).get_item("name")? {
            Some(v) => {
                let s = slf
                    .py()
                    .import("builtins")?
                    .getattr("format")?
                    .call1((v,))?
                    .to_string();
                Ok(format!(
                    "{cls} named '{s}' with {n} nodes and {m} simplices"
                ))
            }
            None => Ok(format!("Unnamed {cls} with {n} nodes and {m} simplices")),
        }
    }

    #[pyo3(signature = (*_args, **_kwargs))]
    fn add_edge(
        &self,
        _args: &Bound<'_, PyTuple>,
        _kwargs: Option<&Bound<'_, PyDict>>,
    ) -> PyResult<()> {
        Err(not_available("add_edge", "add_simplex"))
    }

    #[pyo3(signature = (*_args, **_kwargs))]
    fn add_edges_from(
        &self,
        _args: &Bound<'_, PyTuple>,
        _kwargs: Option<&Bound<'_, PyDict>>,
    ) -> PyResult<()> {
        Err(not_available("add_edges_from", "add_simplices_from"))
    }

    #[pyo3(signature = (*_args, **_kwargs))]
    fn add_weighted_edges_from(
        &self,
        _args: &Bound<'_, PyTuple>,
        _kwargs: Option<&Bound<'_, PyDict>>,
    ) -> PyResult<()> {
        Err(not_available(
            "add_weighted_edges_from",
            "add_weighted_simplices_from",
        ))
    }

    #[pyo3(signature = (*_args, **_kwargs))]
    fn remove_edge(
        &self,
        _args: &Bound<'_, PyTuple>,
        _kwargs: Option<&Bound<'_, PyDict>>,
    ) -> PyResult<()> {
        Err(not_available("remove_edge", "remove_simplex_id"))
    }

    #[pyo3(signature = (*_args, **_kwargs))]
    fn remove_edges_from(
        &self,
        _args: &Bound<'_, PyTuple>,
        _kwargs: Option<&Bound<'_, PyDict>>,
    ) -> PyResult<()> {
        Err(not_available(
            "remove_edges_from",
            "remove_simplex_ids_from",
        ))
    }

    #[doc = include_str!("../xgi-docs/SimplicialComplex.add_node_to_edge.txt")]
    // `add_node_to_edge is not implemented in SimplicialComplex.`
    fn add_node_to_edge(&self, edge: &Bound<'_, PyAny>, node: &Bound<'_, PyAny>) -> PyResult<()> {
        let _ = (edge, node);
        Err(xgi_error(
            "add_node_to_edge is not implemented in SimplicialComplex.",
        ))
    }

    #[doc = include_str!("../xgi-docs/SimplicialComplex.remove_node_from_edge.txt")]
    // Refused, as `add_node_to_edge` is: a simplex without one of its nodes is one of its own
    // faces, which the complex already holds, so it would hold that face twice. XGI inherits the
    // method, which fails with `AttributeError` (a frozenset has no `remove`) and changes
    // nothing (D56).
    #[pyo3(signature = (edge, node, remove_empty=true))]
    fn remove_node_from_edge(
        &self,
        edge: &Bound<'_, PyAny>,
        node: &Bound<'_, PyAny>,
        remove_empty: bool,
    ) -> PyResult<()> {
        let _ = (edge, node, remove_empty);
        Err(xgi_error(
            "remove_node_from_edge is not implemented in SimplicialComplex.",
        ))
    }

    #[doc = include_str!("../xgi-docs/SimplicialComplex.double_edge_swap.txt")]
    // Refused: swapping nodes between two simplices gives simplices whose faces the complex
    // lacks. XGI inherits the method, which fails with `AttributeError` and changes nothing
    // (D56).
    fn double_edge_swap(
        &self,
        n_id1: &Bound<'_, PyAny>,
        n_id2: &Bound<'_, PyAny>,
        e_id1: &Bound<'_, PyAny>,
        e_id2: &Bound<'_, PyAny>,
    ) -> PyResult<()> {
        let _ = (n_id1, n_id2, e_id1, e_id2);
        Err(xgi_error(
            "double_edge_swap is not implemented in SimplicialComplex.",
        ))
    }

    #[doc = include_str!("../xgi-docs/SimplicialComplex.merge_duplicate_edges.txt")]
    // XGI 1.1 inherits `merge_duplicate_edges`, which ends by calling `remove_edges_from`, so on a
    // complex it always raises that method's refusal. A complex holds no two simplices with the
    // same members, so there is never anything to merge.
    #[pyo3(signature = (rename="first".to_string(), merge_rule="first".to_string(), multiplicity=None))]
    fn merge_duplicate_edges(
        &self,
        rename: String,
        merge_rule: String,
        multiplicity: Option<String>,
    ) -> PyResult<()> {
        let _ = (rename, merge_rule, multiplicity);
        Err(not_available(
            "remove_edges_from",
            "remove_simplex_ids_from",
        ))
    }

    #[doc = include_str!("../xgi-docs/SimplicialComplex.remove_node.txt")]
    // `S.remove_node(n)`: removes the node and every simplex that holds it, which keeps the
    // complex closed. XGI's `del self._node[n]` raises `KeyError` for a node not in the complex;
    // `IDNotFound` is a `KeyError`.
    fn remove_node(mut slf: PyRefMut<'_, Self>, n: &Bound<'_, PyAny>) -> PyResult<()> {
        slf.as_super().sc_remove_node(n)
    }

    #[doc = include_str!("../xgi-docs/SimplicialComplex.remove_nodes_from.txt")]
    // `S.remove_nodes_from(nodes)`: warns `Node {n} not in simplicial complex` for a node not in
    // it and goes on. `nodes` may be a view of this complex, so it is read whole first.
    fn remove_nodes_from(slf: &Bound<'_, Self>, nodes: &Bound<'_, PyAny>) -> PyResult<()> {
        let py = slf.py();
        let base = slf.as_super();
        base.borrow().frozen_check()?;
        let items: Vec<Bound<'_, PyAny>> = nodes.try_iter()?.collect::<PyResult<_>>()?;
        for n in items {
            let present = base.borrow().node_ids.get_key(&n)?.is_some();
            if present {
                base.borrow_mut().sc_remove_node(&n)?;
            } else {
                crate::hypergraph::warn_user(
                    py,
                    &format!("Node {} not in simplicial complex", n.str()?),
                )?;
            }
        }
        Ok(())
    }

    #[doc = include_str!("../xgi-docs/SimplicialComplex.remove_simplex_id.txt")]
    // `S.remove_simplex_id(idx)`: removes the simplex and every simplex that contains it.
    fn remove_simplex_id(mut slf: PyRefMut<'_, Self>, idx: &Bound<'_, PyAny>) -> PyResult<()> {
        let base = slf.as_super();
        base.frozen_check()?;
        let repr = crate::errors::id_str(idx);
        let core = base
            .edge_ids
            .get_key(idx)?
            .ok_or_else(|| xgi_error(format!("Simplex {repr} is not in the Simplicialcomplex")))?;
        let removed = closure::remove_simplex_id(&mut base.inner, &core)
            .map_err(|_| xgi_error(format!("Simplex {repr} is not in the Simplicialcomplex")))?;
        base.forget_removed_edges(&removed);
        Ok(())
    }

    #[doc = include_str!("../xgi-docs/SimplicialComplex.remove_simplex_ids_from.txt")]
    // `S.remove_simplex_ids_from(ebunch)`. Every id is checked before anything is removed, and
    // one not in the complex raises `IDNotFound`, as XGI's docstring says; XGI's code removes the
    // ids before it and raises `XGIError` from `remove_simplex_id` (D58).
    fn remove_simplex_ids_from(slf: &Bound<'_, Self>, ebunch: &Bound<'_, PyAny>) -> PyResult<()> {
        let base = slf.as_super();
        base.borrow().frozen_check()?;
        let items: Vec<Bound<'_, PyAny>> = ebunch.try_iter()?.collect::<PyResult<_>>()?;
        let mut base = base.borrow_mut();
        let mut cores = Vec::with_capacity(items.len());
        for id in &items {
            let repr = crate::errors::id_str(id);
            cores.push(
                base.edge_ids
                    .get_key(id)?
                    .ok_or_else(|| id_not_found(&repr))?,
            );
        }
        let removed = closure::remove_simplex_ids_from(&mut base.inner, &cores);
        base.forget_removed_edges(&removed);
        Ok(())
    }

    #[doc = include_str!("../xgi-docs/SimplicialComplex.has_simplex.txt")]
    // `S.has_simplex(simplex)`: unknown members cannot match, so this never interns.
    fn has_simplex(slf: PyRef<'_, Self>, simplex: Bound<'_, PyAny>) -> PyResult<bool> {
        let base = slf.as_super();
        let mut core_members = Vec::new();
        for m in simplex.try_iter()? {
            match base.node_ids.get_key(&m?)? {
                Some(c) => core_members.push(c),
                None => return Ok(false),
            }
        }
        Ok(closure::has_simplex(&base.inner, &core_members))
    }

    #[doc = include_str!("../xgi-docs/SimplicialComplex.add_simplex.txt")]
    // `S.add_simplex(members, idx=None, **attr)`: adds the simplex and its missing faces.
    #[pyo3(signature = (members, idx=None, **attr))]
    fn add_simplex(
        mut slf: PyRefMut<'_, Self>,
        py: Python<'_>,
        members: Bound<'_, PyAny>,
        idx: Option<Bound<'_, PyAny>>,
        attr: Option<Bound<'_, PyDict>>,
    ) -> PyResult<()> {
        crate::attrs::check_keywords(attr.as_ref())?;
        slf.as_super()
            .sc_add_simplex(py, &members, idx.as_ref(), attr.as_ref())
    }

    #[doc = include_str!("../xgi-docs/SimplicialComplex.add_weighted_simplices_from.txt")]
    // `S.add_weighted_simplices_from(ebunch_to_add, max_order=None, weight="weight", **attr)`:
    // every simplex is `(*members, weight_value)`; goes through `add_simplices_from`, `max_order`
    // included.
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
        crate::attrs::check_keywords(attr.as_ref())?;
        let py = slf.py();
        let base = slf.as_super();
        let max_order = max_order_arg(max_order)?;
        let weight = match weight {
            Some(w) => w,
            None => pyo3::types::PyString::new(py, "weight").into_any(),
        };
        // XGI's frozen complex replaces the method itself: the refusal comes before the bunch is read.
        base.borrow().frozen_check()?;
        let msg = "Empty or invalid simplices specified.";
        let (bunch, stopped) = crate::hypergraph::weighted_bunch(py, &ebunch_to_add, &weight, msg)?;
        // XGI feeds a generator to `add_simplices_from`, so a bad simplex stops it part-way. The
        // simplices read before it are added with their faces, then the error is raised (D54).
        base.borrow_mut()
            .sc_add_simplices(py, bunch.as_any(), attr.as_ref(), max_order)
            .map_err(|e| crate::hypergraph::index_key_to_value_error(py, e, msg))?;
        match stopped {
            None => Ok(()),
            Some(err) => Err(err),
        }
    }

    #[doc = include_str!("../xgi-docs/SimplicialComplex.add_simplices_from.txt")]
    // `S.add_simplices_from(ebunch, max_order=None, **attr)` — Formats 1-5, mirroring
    // `Hypergraph.add_edges_from`'s format detection (a simplex's `members` are a flat node set,
    // same shape as an undirected edge's). A simplex larger than `max_order` is replaced by its
    // faces up to `max_order` (D44, compat/divergences.toml).
    #[pyo3(signature = (ebunch_to_add, max_order=None, **attr))]
    fn add_simplices_from(
        mut slf: PyRefMut<'_, Self>,
        py: Python<'_>,
        ebunch_to_add: Bound<'_, PyAny>,
        max_order: Option<Bound<'_, PyAny>>,
        attr: Option<Bound<'_, PyDict>>,
    ) -> PyResult<()> {
        crate::attrs::check_keywords(attr.as_ref())?;
        let max_order = max_order_arg(max_order)?;
        let ebunch_to_add = crate::hypergraph::plain_mapping(ebunch_to_add)?;
        slf.as_super()
            .sc_add_simplices(py, &ebunch_to_add, attr.as_ref(), max_order)
    }

    #[doc = include_str!("../xgi-docs/SimplicialComplex.close.txt")]
    // `S.close()` — adds every missing subface of every existing simplex. XGI goes through the
    // simplices in id order and adds each one's `_subfaces` in order, its members in the order
    // of its frozenset, and so does this.
    fn close(mut slf: PyRefMut<'_, Self>, py: Python<'_>) -> PyResult<()> {
        let base = slf.as_super();
        base.frozen_check()?;
        let mut faces = Vec::new();
        for eid in base.inner.edge_ids() {
            let mut keys = Vec::new();
            for n in base.member_set(py, &eid, true)?.try_iter()? {
                if let Some(k) = base.node_ids.get_key(&n?)? {
                    keys.push(k);
                }
            }
            faces.extend(closure::subfaces(&keys));
        }
        let added = closure::add_faces(&mut base.inner, faces);
        base.sc_register(py, &added)
    }

    #[doc = include_str!("../xgi-docs/SimplicialComplex.copy.txt")]
    // `S.copy()`: a deep copy of the same class (XGI: `self.__class__()`, filled).
    fn copy<'py>(slf: &Bound<'py, Self>) -> PyResult<Bound<'py, PyAny>> {
        crate::hypergraph::copy_into_new(slf.as_super())
    }

    /// `S.cleanup(isolates=False, empties=False, connected=True, relabel=True, in_place=True)`,
    /// XGI's own steps through the complex's own methods: drop the empty simplices, then the
    /// isolated nodes, keep the largest connected part, relabel with integers.
    #[pyo3(signature = (isolates=false, empties=false, connected=true, relabel=true, in_place=true))]
    fn cleanup<'py>(
        slf: &Bound<'py, Self>,
        isolates: bool,
        empties: bool,
        connected: bool,
        relabel: bool,
        in_place: bool,
    ) -> PyResult<Bound<'py, PyAny>> {
        let py = slf.py();
        let s = if in_place {
            slf.clone().into_any()
        } else {
            slf.call_method0("copy")?
        };
        if !empties {
            let empty = s.getattr("edges")?.call_method0("empty")?;
            s.call_method1("remove_simplex_ids_from", (empty,))?;
        }
        if !isolates {
            let lonely = s.getattr("nodes")?.call_method0("isolates")?;
            s.call_method1("remove_nodes_from", (lonely,))?;
        }
        let xgi = py.import("hypergraph_rs")?;
        let kwargs = PyDict::new(py);
        kwargs.set_item("in_place", true)?;
        if connected {
            xgi.getattr("largest_connected_hypergraph")?
                .call((&s,), Some(&kwargs))?;
        }
        if relabel {
            xgi.getattr("convert_labels_to_integers")?
                .call((&s,), Some(&kwargs))?;
        }
        Ok(s)
    }

    /// Pickle support: nodes, simplices in id order (faces included, so the rebuild adds none),
    /// network attributes and the edge-id counter, rebuilt by `_reconstruct_simplicial_complex`.
    fn __reduce__<'py>(slf: &Bound<'py, Self>) -> PyResult<Bound<'py, PyTuple>> {
        let state = slf.as_super().borrow().pickle_state(slf.py())?;
        crate::hypergraph::reduce_with_class(
            slf.as_any(),
            state,
            "_reconstruct_simplicial_complex",
            &slf.py().get_type::<PySimplicialComplex>(),
        )
    }
}

impl PySimplicialComplex {
    /// A new complex around the hypergraph of a core complex whose node and simplex ids are
    /// decimal integers (as `random_simplicial_complex` makes them): registers them as Python
    /// `int`s, in order.
    pub fn from_core_with_int_ids(
        py: Python<'_>,
        core: CoreSC<Value, Value, Value>,
    ) -> PyResult<Py<PySimplicialComplex>> {
        let mut base = PyHypergraph::empty(py);
        let inner = crate::attrs::from_json_network(py, &core.into_hypergraph())?;
        for nid in inner.node_ids() {
            base.node_ids
                .bind(&int_or_str_pyobj(py, &nid)?, nid.clone())?;
        }
        for eid in inner.edge_ids() {
            base.edge_ids
                .bind(&int_or_str_pyobj(py, &eid)?, eid.clone())?;
        }
        base.inner = inner;
        Py::new(
            py,
            PyClassInitializer::from(base).add_subclass(PySimplicialComplex {}),
        )
    }
}

/// The complex's operations on the hypergraph a `SimplicialComplex` extends.
impl PyHypergraph {
    /// Accepts a simplex list, a `{idx: members}` dict, another `SimplicialComplex`, a
    /// `Hypergraph` (each of the hypergraph's edges becomes a simplex, closing under faces) or a
    /// pandas DataFrame — XGI parity: `convert.to_simplicial_complex`.
    fn sc_ingest(&mut self, py: Python<'_>, data: &Bound<'_, PyAny>) -> PyResult<()> {
        // XGI 1.1 `to_simplicial_complex`: a list is handed whole to `add_simplices_from` (format detection
        // included); a dict is handed over as the pairs `(members, uid)`, the pair form of the list path
        // (`from_simplex_dict`), not the dict form.
        if let Ok(list) = data.cast::<PyList>() {
            return self.sc_add_simplices(py, list.as_any(), None, None);
        }
        if let Ok(dict) = data.cast::<PyDict>() {
            let pairs = PyList::empty(py);
            for (idx, members) in dict.iter() {
                pairs.append(PyTuple::new(py, [members, idx])?)?;
            }
            return self.sc_add_simplices(py, pairs.as_any(), None, None);
        }
        if data.is_instance_of::<PySimplicialComplex>() {
            // XGI 1.1 (`convert/simplicial_complex.py:187-195`): `add_nodes_from` of
            // `(node, attrs)` pairs copies each node's dict; each simplex gets a deep copy of its
            // dict; the network attributes a deep copy.
            let other = data.cast::<PyHypergraph>()?.borrow();
            self.inner = other
                .inner
                .try_map_attrs(|a| a.shallow_copy(py), |a| a.deep_copy(py))?;
            self.node_ids = other.node_ids.clone_via_py(py);
            self.edge_ids = other.edge_ids.clone_via_py(py);
            self.net_attr = crate::attrs::deepcopy(py, other.net_attr.bind(py))?;
            return Ok(());
        }
        if let Ok(hg) = data.extract::<PyRef<PyHypergraph>>() {
            // XGI 1.1 `to_simplicial_complex`: the nodes with their attributes first, then
            // `add_simplices_from((members, id, attrs) for each edge)`, so the edges keep their ids
            // and attributes and are numbered before any face they lack.
            for nid in hg.inner.node_ids() {
                let Some(obj) = hg.node_ids.get_obj(py, &nid) else {
                    continue;
                };
                let d = hg.inner.node_attrs(&nid).map(|a| a.dict(py).clone());
                self.put_node(py, &obj, d.as_ref())?;
            }
            let bunch = PyList::empty(py);
            for eid in hg.inner.edge_ids() {
                let member_objs: Vec<Bound<PyAny>> = hg
                    .inner
                    .members(&eid)
                    .unwrap_or_default()
                    .iter()
                    .filter_map(|nid| hg.node_ids.get_obj(py, nid))
                    .collect();
                let Some(id_obj) = hg.edge_ids.get_obj(py, &eid) else {
                    continue;
                };
                let attrs = match hg.inner.edge_attrs(&eid) {
                    Some(a) => a.deep_copy(py)?.dict(py).clone().into_any(),
                    None => PyDict::new(py).into_any(),
                };
                // XGI hands over `ee.members(e)`, a copy of the stored set: its order is the one
                // the faces follow (`views.rs::xgi_view_copy`).
                let members = PySet::new(py, &member_objs)?.call_method0("copy")?;
                bunch.append(PyTuple::new(py, [members, id_obj, attrs])?)?;
            }
            self.sc_add_simplices(py, bunch.as_any(), None, None)?;
            // XGI copies the network attributes of another complex but not of a hypergraph; here
            // both are copied, as `Hypergraph(H)` copies them (D55).
            self.net_attr = crate::attrs::deepcopy(py, hg.net_attr.bind(py))?;
            return Ok(());
        }
        // Anything else goes to XGI's `to_simplicial_complex`, ported in Python
        // (`convert/higher_order_network.py`): a pandas DataFrame, or XGI's `XGIError` for an
        // incidence matrix ("Not implemented: ...") and for any other type ("Input data has
        // unsupported type."). As in `PyHypergraph::ingest`, it fills a fresh complex, whose
        // contents move here.
        let fresh = py
            .import("hypergraph_rs.convert.higher_order_network")?
            .getattr("to_simplicial_complex")?
            .call1((data,))?;
        let mut fresh = fresh.cast::<PyHypergraph>()?.try_borrow_mut()?;
        *self = std::mem::replace(&mut *fresh, PyHypergraph::empty(py));
        Ok(())
    }

    /// XGI's `SimplicialComplex.remove_node`: the node and every simplex that holds it.
    fn sc_remove_node(&mut self, n: &Bound<'_, PyAny>) -> PyResult<()> {
        self.frozen_check()?;
        let repr = crate::errors::id_str(n);
        let core = self
            .node_ids
            .get_key(n)?
            .ok_or_else(|| id_not_found(&repr))?;
        let edges = self.inner.memberships(&core).unwrap_or_default();
        self.inner
            .remove_node(&core, true, true)
            .map_err(|_| id_not_found(&repr))?;
        self.node_ids.forget(&core);
        self.forget_removed_edges(&edges);
        Ok(())
    }

    /// Register the ids a core function added: an auto-assigned id as a Python `int` bound to
    /// exactly that core id; an id the caller interned before the call is already known.
    fn sc_register(&mut self, py: Python<'_>, added: &[String]) -> PyResult<()> {
        for eid in added {
            if self.edge_ids.get_obj(py, eid).is_none() {
                self.edge_ids
                    .bind(&int_or_str_pyobj(py, eid)?, eid.clone())?;
            }
        }
        Ok(())
    }

    /// `add_simplex`, as XGI 1.1 writes it: the members become a frozenset first, whose order
    /// the new nodes are added in; then the simplex, then its missing faces in XGI's order.
    fn sc_add_simplex(
        &mut self,
        py: Python<'_>,
        members: &Bound<'_, PyAny>,
        idx: Option<&Bound<'_, PyAny>>,
        attr: Option<&Bound<'_, PyDict>>,
    ) -> PyResult<()> {
        self.frozen_check()?;
        let fs = py
            .import("builtins")?
            .getattr("frozenset")?
            .call1((members,))
            .map_err(|_| PyTypeError::new_err("The simplex cannot be cast to a frozenset."))?;
        let objs: Vec<Bound<PyAny>> = fs.try_iter()?.collect::<PyResult<_>>()?;
        let e_attrs = Attrs::of(py, &[attr])?;
        if self.sc_add_top(py, &objs, &fs, idx, e_attrs, false, true)? {
            let faces = PyList::empty(py);
            push_subfaces(py, &faces, &objs)?;
            self.sc_add_collected_faces(py, &faces, None)?;
        }
        Ok(())
    }

    /// Add one simplex, `objs` (in the order its new nodes are added), without its faces.
    /// Returns whether it was added. In XGI's order: a simplex already in the complex is skipped
    /// silently; a taken `idx` warns, `shown` giving the members as the warning prints them (the
    /// period at its end is `add_simplices_from`'s, `add_simplex` has none); `none_check` refuses
    /// `None` with XGI's `_add_simplex` error (`add_simplex` and the dict form of
    /// `add_simplices_from`); the list forms refuse it with XGI's `IDDict` error.
    #[allow(clippy::too_many_arguments)]
    fn sc_add_top(
        &mut self,
        py: Python<'_>,
        objs: &[Bound<'_, PyAny>],
        shown: &Bound<'_, PyAny>,
        idx: Option<&Bound<'_, PyAny>>,
        e_attrs: Attrs,
        with_period: bool,
        none_check: bool,
    ) -> PyResult<bool> {
        self.frozen_check()?;
        let mut known = Vec::with_capacity(objs.len());
        for o in objs {
            match self.node_ids.get_key(o)? {
                Some(k) => known.push(k),
                None => break,
            }
        }
        if known.len() == objs.len() && closure::has_simplex(&self.inner, &known) {
            return Ok(false);
        }
        if let Some(o) = idx {
            if self.edge_ids.get_key(o)?.is_some() {
                // XGI parity: duplicate simplex uid -> warn + no-op
                // (simplicialcomplex.py:314: "uid {idx} already exists, cannot add simplex {members}").
                let dot = if with_period { "." } else { "" };
                let msg = format!(
                    "uid {} already exists, cannot add simplex {}{dot}",
                    o.str()?,
                    shown.str()?
                );
                let warnings = py.import("warnings")?;
                warnings.call_method1(
                    "warn",
                    (msg, py.get_type::<pyo3::exceptions::PyUserWarning>()),
                )?;
                return Ok(false);
            }
        }

        // XGI's `_add_simplex` raises when None is a member, after the duplicate checks; the list
        // forms of `add_simplices_from` refuse it as XGI's `IDDict` does, through `intern_all`.
        // XGI leaves an edge id with an empty set behind; here nothing is added (D7).
        if none_check && objs.iter().any(|m| m.is_none()) {
            return Err(PyValueError::new_err("None cannot be a node"));
        }
        // The simplex is added whole or not at all: its members and id are checked before any is
        // stored. XGI stores the simplex before it refuses a `None` member (D7).
        if let Some(o) = idx {
            PyIdMap::admit(o)?;
        }
        let core_members = self.node_ids.intern_all(objs)?;
        let requested_core = match idx {
            Some(o) => Some(self.edge_ids.intern(o)?),
            None => None,
        };
        let added = closure::add_simplex_without_faces(
            &mut self.inner,
            core_members,
            requested_core.clone(),
            e_attrs,
        );
        // Not added after all: the id interned for it above names nothing.
        if let Some(id) = requested_core {
            if !self.inner.has_edge(&id) {
                self.edge_ids.forget(&id);
            }
        }
        if added.is_empty() {
            return Ok(false);
        }
        self.sc_register(py, &added)?;
        Ok(true)
    }

    /// Add the faces XGI collected in `faces` (a list of tuples of nodes), as XGI does after its
    /// loop: through a Python `set`, in that set's order, each one not yet in the complex with the
    /// next free id. That order follows the hashes of the faces: for integer nodes it is the same
    /// in every run; for strings it depends on `PYTHONHASHSEED`, as in XGI. Two departures: a
    /// face with fewer than two distinct nodes (from a simplex given with a repeated node) is not
    /// added (D59), and with `max_size` (`max_order + 1`) a larger face is not added (D44).
    fn sc_add_collected_faces(
        &mut self,
        py: Python<'_>,
        faces: &Bound<'_, PyList>,
        max_size: Option<usize>,
    ) -> PyResult<()> {
        if faces.is_empty() {
            return Ok(());
        }
        let unique = py.import("builtins")?.getattr("set")?.call1((faces,))?;
        let mut kept: Vec<Vec<Bound<PyAny>>> = Vec::new();
        for face in unique.try_iter()? {
            let face = face?;
            let distinct = PySet::new(py, face.try_iter()?.collect::<PyResult<Vec<_>>>()?)?.len();
            if distinct < 2 || max_size.is_some_and(|m| distinct > m) {
                continue;
            }
            kept.push(face.try_iter()?.collect::<PyResult<_>>()?);
        }
        // The faces are added together, so every node of every face is checked before any is
        // stored (a face of a simplex dropped by `max_order` may hold a `None`, D7).
        for node in kept.iter().flatten() {
            PyIdMap::admit(node)?;
        }
        let ordered = kept
            .iter()
            .map(|face| self.node_ids.intern_all(face))
            .collect::<PyResult<Vec<_>>>()?;
        let added = closure::add_faces(&mut self.inner, ordered);
        self.sc_register(py, &added)
    }

    /// The body of `add_simplices_from`. XGI adds every simplex of the bunch first, collecting
    /// their faces, and adds the faces after its loop, so the simplices given are numbered before
    /// any face. When the bunch stops part-way with an error, the faces of the simplices added so
    /// far are still added before it is raised, so the complex stays closed; XGI leaves them out
    /// (D54).
    fn sc_add_simplices(
        &mut self,
        py: Python<'_>,
        ebunch_to_add: &Bound<'_, PyAny>,
        attr: Option<&Bound<'_, PyDict>>,
        max_order: Option<i64>,
    ) -> PyResult<()> {
        let faces = PyList::empty(py);
        let read = self.sc_read_simplices(py, ebunch_to_add, attr, max_order, &faces);
        let max_size = max_order.map(|k| k.saturating_add(1).max(0) as usize);
        self.sc_add_collected_faces(py, &faces, max_size)?;
        read
    }

    /// `add_simplices_from`'s loop: adds each simplex without its faces and appends the faces XGI
    /// collects for it to `faces`.
    fn sc_read_simplices(
        &mut self,
        py: Python<'_>,
        ebunch_to_add: &Bound<'_, PyAny>,
        attr: Option<&Bound<'_, PyDict>>,
        max_order: Option<i64>,
        faces: &Bound<'_, PyList>,
    ) -> PyResult<()> {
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
                    && self.sc_add_truncated(py, &members, max_order, false, faces)?
                {
                    continue;
                }
                // XGI's `has_simplex(members)` comes first and casts the members to a set, so
                // members that are not iterable, or hold an unhashable node, raise CPython's own
                // TypeError here.
                let fs = py
                    .import("builtins")?
                    .getattr("frozenset")?
                    .call1((&members,))?;
                let objs: Vec<Bound<PyAny>> = fs.try_iter()?.collect::<PyResult<_>>()?;
                // XGI's dict form calls `_add_simplex(frozenset(members), idx)` with no keyword
                // attributes (`add_simplices_from({'a': [1, 2]}, color='red')` sets no colour on 'a'),
                // and collects `_subfaces(members)`, in the order of the members as given.
                if self.sc_add_top(py, &objs, &members, Some(&idx), Attrs::new(py), true, true)? {
                    let given: Vec<Bound<PyAny>> = members.try_iter()?.collect::<PyResult<_>>()?;
                    push_subfaces(py, faces, &given)?;
                }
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
                    // XGI: `issubclass(type(first_edge[1]), Hashable)` reads an id, anything
                    // else attributes.
                    let hashable = py.import("collections.abc")?.getattr("Hashable")?;
                    if first.get_item(1)?.is_instance(&hashable)? {
                        Fmt::Two
                    } else {
                        Fmt::Three
                    }
                } else if len == 3 {
                    Fmt::Four
                } else if elem
                    .as_ref()
                    .is_some_and(|e| e.cast::<pyo3::types::PyString>().is_ok())
                {
                    return Err(PyTypeError::new_err(
                        "Members cannot be specified as a string",
                    ));
                } else {
                    // XGI matches no format and fails on a variable it never set (D97); its
                    // other refusals of an ebunch in this class are ValueErrors.
                    return Err(PyValueError::new_err("Invalid ebunch format"));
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
            // XGI checks that the members are iterable, then skips an empty simplex, which spends
            // no id. XGI cannot reach an empty FIRST simplex: its format sniffing raises
            // IndexError on it (D60); here it is skipped as any other is.
            if members.try_iter().is_err() {
                return Err(PyValueError::new_err("Invalid ebunch format"));
            }
            if !members.is_truthy()? {
                match iter.next() {
                    Some(r) => current = r?,
                    None => break,
                }
                continue;
            }
            // XGI's `has_simplex(members)` comes next and casts the members to a frozenset, so an
            // unhashable member raises CPython's own TypeError for a set element here.
            py.import("builtins")?
                .getattr("frozenset")?
                .call1((&members,))?;
            // XGI spends an auto id on the dropped simplex in formats 1 and 3.
            let spend_id = matches!(fmt, Fmt::One | Fmt::Three);
            if self.sc_add_truncated(py, &members, max_order, spend_id, faces)? {
                match iter.next() {
                    Some(r) => current = r?,
                    None => break,
                }
                continue;
            }
            // XGI: `factory()`, then `update(attr)`, then `update(eattr)`.
            let merged = Attrs::of(py, &[attr, extra_attrs.as_ref()])?;
            let objs: Vec<Bound<PyAny>> = members.try_iter()?.collect::<PyResult<_>>()?;
            if self.sc_add_top(py, &objs, &members, idx.as_ref(), merged, true, false)? {
                push_subfaces(py, faces, &objs)?;
            }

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
    /// Otherwise the simplex itself is dropped and, as in XGI, its proper faces of size >= 2 go
    /// onto `faces`; after the loop only those of order at most `max_order` are added (D44), and
    /// with `max_order < 1` only its nodes are added, at once. `spend_id` gives the dropped
    /// simplex the next auto id first.
    fn sc_add_truncated(
        &mut self,
        py: Python<'_>,
        members: &Bound<'_, PyAny>,
        max_order: Option<i64>,
        spend_id: bool,
        faces: &Bound<'_, PyList>,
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
        if keys.len() == objs.len() && closure::has_simplex(&self.inner, &keys) {
            return Ok(false);
        }
        self.frozen_check()?;
        if spend_id {
            let next = self.inner.next_edge_id();
            self.inner.update_uid_counter(next);
        }
        if k < 1 {
            for o in &objs {
                let key = self.node_ids.intern(o)?;
                if !self.inner.has_node(&key) {
                    self.inner.add_node(&key, Attrs::new(py));
                }
            }
            return Ok(true);
        }
        // XGI: `faces += list(powerset(members, include_singletons=False))`, sizes 2 to len - 1.
        let combinations = py.import("itertools")?.getattr("combinations")?;
        let tuple = PyTuple::new(py, &objs)?;
        for size in 2..objs.len() {
            for face in combinations.call1((&tuple, size))?.try_iter()? {
                faces.append(face?)?;
            }
        }
        Ok(true)
    }
}

/// XGI's `_subfaces(simplex)`, appended to `faces`: the tuples of `objs` of sizes `len - 1` down
/// to 2, each size in `itertools.combinations` order.
fn push_subfaces(
    py: Python<'_>,
    faces: &Bound<'_, PyList>,
    objs: &[Bound<'_, PyAny>],
) -> PyResult<()> {
    let combinations = py.import("itertools")?.getattr("combinations")?;
    let tuple = PyTuple::new(py, objs)?;
    let mut size = objs.len().saturating_sub(1);
    while size >= 2 {
        for face in combinations.call1((&tuple, size))?.try_iter()? {
            faces.append(face?)?;
        }
        size -= 1;
    }
    Ok(())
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
fn subhypergraph<'py>(
    py: Python<'py>,
    H: &Bound<'py, PyHypergraph>,
    nodes: Option<Bound<'py, PyAny>>,
    edges: Option<Bound<'py, PyAny>>,
    keep_isolates: bool,
) -> PyResult<Bound<'py, PyAny>> {
    let net = H;
    let H = H.borrow();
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

    // XGI's `add_nodes_from((uid, attr))` and `add_edges_from((members, uid, attr))` give each
    // node and edge a copy of its dict; the view is frozen.
    let mut new_inner = crate::attrs::induced_sub(
        &H.inner,
        node_core.as_deref(),
        edge_core.as_deref(),
        keep_isolates,
        |a| a.shallow_copy(py),
    )?;
    new_inner.freeze();

    // Rebuild id maps over the retained ids only, reusing the parent's Python objects
    // (so `nodes`/`edges` on the sub-hypergraph still yield the original ints/strings/tuples).
    let mut node_ids = PyIdMap::new();
    for nid in new_inner.node_ids() {
        if let Some(obj) = H.node_ids.get_obj(py, &nid) {
            node_ids.bind(&obj, nid.clone())?;
        }
    }
    let mut edge_ids = PyIdMap::new();
    for eid in new_inner.edge_ids() {
        if let Some(obj) = H.edge_ids.get_obj(py, &eid) {
            edge_ids.bind(&obj, eid.clone())?;
        }
    }

    // XGI's `new._net_attr = H._net_attr.copy()`.
    let data = PyHypergraph {
        views: Default::default(),
        inner: new_inner,
        node_ids,
        edge_ids,
        net_attr: H.net_attr.bind(py).copy()?.unbind(),
    };
    drop(H);
    // XGI: `H.__class__()`, filled and frozen.
    crate::hypergraph::of_class_unless_complex(net, data)
}

/// `hypergraph_rs._reconstruct_simplicial_complex(state)` — the pickle `__reduce__` reconstruction
/// hook. `state` is `{"nodes": {obj: attrs}, "edges": [(idx, members, attrs), ...] in id order,
/// "net_attr": {...}, "edge_uid": int}`; every face of each simplex must be in the list.
/// `cls`, given for a subclass, is the class the complex is rebuilt as.
#[pyfunction(name = "_reconstruct_simplicial_complex")]
#[pyo3(signature = (state, cls=None))]
fn reconstruct_simplicial_complex<'py>(
    py: Python<'py>,
    state: Bound<'py, PyDict>,
    cls: Option<Bound<'py, pyo3::types::PyType>>,
) -> PyResult<Bound<'py, PyAny>> {
    if let Some(c) = &cls {
        if !c.is_subclass_of::<PySimplicialComplex>()? {
            return Err(PyTypeError::new_err(format!(
                "{} is not a subclass of SimplicialComplex",
                c.name()?
            )));
        }
    }
    let mut base = PyHypergraph::empty(py);
    let nodes: Bound<PyDict> = state
        .get_item("nodes")?
        .ok_or_else(|| xgi_error("missing 'nodes' in pickled state"))?
        .cast_into()
        .map_err(|_| xgi_error("'nodes' must be a dict"))?;
    let mut core_nodes: Vec<(String, Attrs)> = Vec::new();
    for (k, v) in nodes.iter() {
        let attrd: Bound<PyDict> = v
            .cast_into()
            .map_err(|_| xgi_error("node attrs must be a dict"))?;
        core_nodes.push((base.node_ids.intern(&k)?, Attrs::adopt(&attrd)));
    }
    let edges: Bound<PyList> = state
        .get_item("edges")?
        .ok_or_else(|| xgi_error("missing 'edges' in pickled state"))?
        .cast_into()
        .map_err(|_| xgi_error("'edges' must be a list"))?;
    let mut core_edges: Vec<(String, Vec<String>, Attrs)> = Vec::new();
    for item in edges.iter() {
        let t: Bound<PyTuple> = item
            .cast_into()
            .map_err(|_| xgi_error("edge entry must be a tuple"))?;
        let idx = base.edge_ids.intern(&t.get_item(0)?)?;
        let mut members = Vec::new();
        for m in t.get_item(1)?.try_iter()? {
            members.push(base.node_ids.intern(&m?)?);
        }
        let attrd: Bound<PyDict> = t
            .get_item(2)?
            .cast_into()
            .map_err(|_| xgi_error("edge attrs must be a dict"))?;
        core_edges.push((idx, members, Attrs::adopt(&attrd)));
    }
    base.inner = CoreSC::from_closed_simplices(core_nodes, core_edges)
        .map_err(|e| xgi_error(format!("cannot rebuild the simplicial complex: {e}")))?
        .into_hypergraph();
    let net: Bound<PyDict> = state
        .get_item("net_attr")?
        .ok_or_else(|| xgi_error("missing 'net_attr' in pickled state"))?
        .cast_into()
        .map_err(|_| xgi_error("'net_attr' must be a dict"))?;
    base.net_attr = net.unbind();
    crate::hypergraph::restore_edge_uid(&state, |i| base.inner.update_uid_counter(i))?;
    match cls {
        Some(cls) => crate::hypergraph::unpickled_instance(&cls, base),
        None => Ok(Bound::new(
            py,
            PyClassInitializer::from(base).add_subclass(PySimplicialComplex {}),
        )?
        .into_any()),
    }
}

pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PySimplicialComplex>()?;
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
