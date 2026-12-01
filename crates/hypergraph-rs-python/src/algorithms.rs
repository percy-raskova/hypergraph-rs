//! `algorithms` bindings — the non-tensor subset Phase 3 built (plan Task 9).
//!
//! `tests/algorithms/` (centrality, clustering, shortest_path, connected, assortativity,
//! properties, simpliciality). Node-keyed dict results translate keys back to original Python
//! ids via the `PyHypergraph::node_ids` bimap. Deferred (Phase 3 "Deferred", `make_deferred`
//! Python-side stubs — see `python/hypergraph_rs/algorithms/__init__.py`):
//! `h_eigenvector_centrality`, `z_eigenvector_centrality`, `uniform_h_eigenvector_centrality`,
//! `node_edge_centrality`, `line_vector_centrality`.
//!
//! **Deviations (documented):**
//! - `degree_assortativity(H, kind="uniform", exact=False, ...)`: the core only implements the
//!   exact (deterministic) path (`degree_assortativity_exact`) — the random-sampling path awaits
//!   the Phase-4 `rand_pcg` pin (`assortativity.rs` module doc). `exact=False` raises
//!   `NotImplementedError` instead of silently sampling.
//! - `clique_eigenvector_centrality(H, tol=1e-6)`: XGI has no `max_iter` (uses scipy `eigsh`'s
//!   unbounded default); the core's hand-rolled power iteration (deviation #5) needs a bound
//!   (Power-of-10 rule 2), so `max_iter` is accepted as an extra keyword, default `1000`.
//! - `equal(H1, H2, compare_edge_ids=True, compare_attrs=True)` independently honors both flags
//!   via core accessors (`node_ids`/`edge_ids`/`members`/`*_attrs`), not the core's derived
//!   `PartialEq` (`properties.py:22-88` parity; Task 17 execution note).
//! - `connected_components` returns a materialized `list[set]`, not XGI's generator of sets.
//! - `density`/`incidence_density` precondition checks (`ValueError`/`XGIError`) are duplicated
//!   here (mirroring the Task 8 `multiorder_laplacian` pattern) so violations raise catchable
//!   Python exceptions instead of an uncatchable `PanicException` from the core's `assert!`s.

use pyo3::exceptions::PyNotImplementedError;
use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;
use pyo3::types::{PyBool, PyDict, PyList, PySet};
use serde_json::Value;

use hypergraph_rs::algorithms::assortativity::AssortKind;

use crate::errors::{id_not_found, xgi_error};
use crate::hypergraph::PyHypergraph;
use crate::pyid::PyIdMap;

/// Translate a core `IndexMap<String, f64>` (node-keyed) to a `{orig_id: value}` `PyDict`.
pub(crate) fn node_f64_dict<'py>(
    py: Python<'py>,
    map: indexmap::IndexMap<String, f64>,
    ids: &PyIdMap,
) -> PyResult<Py<PyDict>> {
    let d = PyDict::new(py);
    for (core, val) in map {
        if let Some(o) = ids.get_obj(py, &core) {
            d.set_item(o, val)?;
        }
    }
    Ok(d.unbind())
}

/// [`node_f64_dict`], except that a node for which `int_zero` holds maps to the `int` 0, as
/// XGI's code gives it there (its value is 0 in any case).
fn node_dict_int_zero_when(
    py: Python<'_>,
    map: indexmap::IndexMap<String, f64>,
    ids: &PyIdMap,
    int_zero: impl Fn(&str) -> bool,
) -> PyResult<Py<PyDict>> {
    let d = PyDict::new(py);
    for (core, val) in map {
        if let Some(o) = ids.get_obj(py, &core) {
            if int_zero(&core) {
                d.set_item(o, 0)?;
            } else {
                d.set_item(o, val)?;
            }
        }
    }
    Ok(d.unbind())
}

/// Translate a `Vec<String>` of core node ids to a `PySet` of original Python ids.
fn node_set<'py>(py: Python<'py>, ids: &[String], map: &PyIdMap) -> PyResult<Bound<'py, PySet>> {
    let s = PySet::empty(py)?;
    for cid in ids {
        if let Some(o) = map.get_obj(py, cid) {
            s.add(o)?;
        }
    }
    Ok(s)
}

fn resolve_node(h: &PyHypergraph, n: &Bound<'_, PyAny>) -> PyResult<String> {
    let repr = n.repr().map(|r| r.to_string()).unwrap_or_default();
    h.node_ids.get_key(n)?.ok_or_else(|| id_not_found(&repr))
}

fn parse_assort_kind(kind: &str) -> PyResult<AssortKind> {
    match kind {
        "uniform" => Ok(AssortKind::Uniform),
        "top-2" => Ok(AssortKind::Top2),
        "top-bottom" => Ok(AssortKind::TopBottom),
        _ => Err(PyValueError::new_err(
            "Invalid type of degree assortativity!",
        )),
    }
}

/// `xgi.dynamical_assortativity(H)`.
#[pyfunction]
#[allow(non_snake_case)]
fn dynamical_assortativity(H: PyRef<'_, PyHypergraph>) -> PyResult<f64> {
    hypergraph_rs::algorithms::assortativity::dynamical_assortativity(&H.inner)
        .map_err(|e| xgi_error(e.to_string()))
}

/// `xgi.degree_assortativity(H, kind="uniform", exact=False, num_samples=1000, seed=None)`.
#[pyfunction]
#[allow(non_snake_case)]
#[pyo3(signature = (H, kind="uniform", exact=false, num_samples=1000, seed=None))]
fn degree_assortativity(
    H: PyRef<'_, PyHypergraph>,
    kind: &str,
    exact: bool,
    num_samples: usize,
    seed: Option<Bound<'_, PyAny>>,
) -> PyResult<f64> {
    let _ = num_samples; // only the exact path is ported (see module doc)
                         // Neither path draws today (the sampling path is not ported): the seed is checked, and a Generator
                         // is left as it was. XGI's exact path never draws either (`default_rng(gen)` hands the same
                         // Generator back and nothing uses it).
    crate::seed::check_seed(seed.as_ref())?;
    if !exact {
        return Err(PyNotImplementedError::new_err(
            "degree_assortativity(exact=False) (random sampling) is not ported; call with exact=True",
        ));
    }
    let k = parse_assort_kind(kind)?;
    hypergraph_rs::algorithms::assortativity::degree_assortativity_exact(&H.inner, k)
        .map_err(|e| xgi_error(e.to_string()))
}

/// `xgi.clique_eigenvector_centrality(H, tol=1e-6, max_iter=1000)` (`max_iter` extra; see module doc).
#[pyfunction]
#[allow(non_snake_case)]
#[pyo3(signature = (H, tol=1e-6, max_iter=1000))]
fn clique_eigenvector_centrality(
    py: Python<'_>,
    H: PyRef<'_, PyHypergraph>,
    tol: f64,
    max_iter: usize,
) -> PyResult<Py<PyDict>> {
    let m = hypergraph_rs::algorithms::centrality::clique_eigenvector_centrality(
        &H.inner, tol, max_iter,
    );
    node_f64_dict(py, m, &H.node_ids)
}

/// `xgi.katz_centrality(H, cutoff=100)`.
#[pyfunction]
#[allow(non_snake_case)]
#[pyo3(signature = (H, cutoff=100))]
fn katz_centrality(
    py: Python<'_>,
    H: PyRef<'_, PyHypergraph>,
    cutoff: usize,
) -> PyResult<Py<PyDict>> {
    if H.inner.num_nodes() == 0 {
        return Err(xgi_error(
            "The Katz-centrality of an empty hypergraph is not defined.",
        ));
    }
    let m = hypergraph_rs::algorithms::centrality::katz_centrality(&H.inner, cutoff);
    node_f64_dict(py, m, &H.node_ids)
}

/// `xgi.clustering_coefficient(H)`.
#[pyfunction]
#[allow(non_snake_case)]
fn clustering_coefficient(py: Python<'_>, H: PyRef<'_, PyHypergraph>) -> PyResult<Py<PyDict>> {
    let m = hypergraph_rs::algorithms::clustering::clustering_coefficient(&H.inner);
    // XGI gives the `int` 0 for every node of a network without edges (it has no adjacency
    // matrix to index), and a `float` otherwise.
    let no_edges = H.inner.num_edges() == 0;
    node_dict_int_zero_when(py, m, &H.node_ids, |_| no_edges)
}

/// `xgi.local_clustering_coefficient(H)`.
#[pyfunction]
#[allow(non_snake_case)]
fn local_clustering_coefficient(
    py: Python<'_>,
    H: PyRef<'_, PyHypergraph>,
) -> PyResult<Py<PyDict>> {
    let m = hypergraph_rs::algorithms::clustering::local_clustering_coefficient(&H.inner);
    // XGI gives the `int` 0 for a node in at most one edge, and a `float` otherwise.
    node_dict_int_zero_when(py, m, &H.node_ids, |n| {
        H.inner.node_degree(n, None).unwrap_or(0) <= 1
    })
}

/// `xgi.two_node_clustering_coefficient(H, kind="union")`.
#[pyfunction]
#[allow(non_snake_case)]
#[pyo3(signature = (H, kind="union"))]
fn two_node_clustering_coefficient(
    py: Python<'_>,
    H: PyRef<'_, PyHypergraph>,
    kind: &str,
) -> PyResult<Py<PyDict>> {
    if !matches!(kind, "union" | "min" | "max") {
        return Err(xgi_error(format!("invalid kind of clustering: {kind}")));
    }
    let m = hypergraph_rs::algorithms::clustering::two_node_clustering_coefficient(&H.inner, kind);
    node_f64_dict(py, m, &H.node_ids)
}

/// `xgi.is_connected(H)`.
#[pyfunction]
#[allow(non_snake_case)]
fn is_connected(H: PyRef<'_, PyHypergraph>) -> bool {
    hypergraph_rs::algorithms::connected::is_connected(&H.inner)
}

/// `xgi.connected_components(H)` — materialized `list[set]` (deviation: XGI yields a generator).
#[pyfunction]
#[allow(non_snake_case)]
fn connected_components(py: Python<'_>, H: PyRef<'_, PyHypergraph>) -> PyResult<Py<PyList>> {
    let comps = hypergraph_rs::algorithms::connected::connected_components(&H.inner);
    let out = PyList::empty(py);
    for c in comps {
        out.append(node_set(py, &c, &H.node_ids)?)?;
    }
    Ok(out.unbind())
}

/// `xgi.largest_connected_component(H)`.
#[pyfunction]
#[allow(non_snake_case)]
fn largest_connected_component<'py>(
    py: Python<'py>,
    H: PyRef<'_, PyHypergraph>,
) -> PyResult<Bound<'py, PySet>> {
    let c = hypergraph_rs::algorithms::connected::largest_connected_component(&H.inner);
    node_set(py, &c, &H.node_ids)
}

/// `xgi.largest_connected_hypergraph(H, in_place=False)`. In place, the nodes outside the largest
/// component go through `H.remove_nodes_from`, as in XGI, so a `SimplicialComplex` removes every
/// simplex holding one. Otherwise the result is a new, mutable network of `H`'s class, the
/// sub-hypergraph induced on the component with its ids and attributes (XGI copies
/// `subhypergraph(H, nodes=...)`). A network without nodes raises the `ValueError` of XGI's
/// `max()` over no component.
#[pyfunction]
#[allow(non_snake_case)]
#[pyo3(signature = (H, in_place=false))]
fn largest_connected_hypergraph<'py>(
    H: &Bound<'py, PyHypergraph>,
    in_place: bool,
) -> PyResult<Option<Bound<'py, PyAny>>> {
    let py = H.py();
    if H.borrow().inner.num_nodes() == 0 {
        return Err(pyo3::exceptions::PyValueError::new_err(
            "max() iterable argument is empty",
        ));
    }
    if in_place {
        let outside = {
            let h = H.borrow();
            let keep: std::collections::HashSet<String> =
                hypergraph_rs::algorithms::connected::largest_connected_component(&h.inner)
                    .into_iter()
                    .collect();
            let outside = PyList::empty(py);
            for n in h.inner.node_ids() {
                if !keep.contains(&n) {
                    if let Some(o) = h.node_ids.get_obj(py, &n) {
                        outside.append(o)?;
                    }
                }
            }
            outside
        };
        H.call_method1("remove_nodes_from", (outside,))?;
        return Ok(None);
    }
    let data = {
        let h = H.borrow();
        let inner = hypergraph_rs::algorithms::connected::largest_connected_hypergraph(&h.inner);
        let mut node_ids = crate::pyid::PyIdMap::new();
        for n in inner.node_ids() {
            if let Some(o) = h.node_ids.get_obj(py, &n) {
                node_ids.bind(&o, n)?;
            }
        }
        let mut edge_ids = crate::pyid::PyIdMap::new();
        for e in inner.edge_ids() {
            if let Some(o) = h.edge_ids.get_obj(py, &e) {
                edge_ids.bind(&o, e)?;
            }
        }
        PyHypergraph {
            inner,
            node_ids,
            edge_ids,
            net_attr: h.net_attr.clone(),
        }
    };
    Ok(Some(crate::hypergraph::new_of_class(H, data)?))
}

/// `xgi.number_connected_components(H)`.
#[pyfunction]
#[allow(non_snake_case)]
fn number_connected_components(H: PyRef<'_, PyHypergraph>) -> usize {
    hypergraph_rs::algorithms::connected::number_connected_components(&H.inner)
}

/// `xgi.node_connected_component(H, n)`. XGI raises `XGIError` for a missing node.
#[pyfunction]
#[allow(non_snake_case)]
fn node_connected_component<'py>(
    py: Python<'py>,
    H: PyRef<'_, PyHypergraph>,
    n: &Bound<'_, PyAny>,
) -> PyResult<Bound<'py, PySet>> {
    let core =
        resolve_node(&H, n).map_err(|_| xgi_error("Specified node is not in the hypergraph!"))?;
    let comp = hypergraph_rs::algorithms::connected::node_connected_component(&H.inner, &core)
        .ok_or_else(|| xgi_error("Specified node is not in the hypergraph!"))?;
    node_set(py, &comp, &H.node_ids)
}

/// `xgi.equal(H1, H2, compare_edge_ids=True, compare_attrs=True)` (flags not independently
/// honored — see module doc).
#[pyfunction]
#[allow(non_snake_case)]
#[pyo3(signature = (H1, H2, compare_edge_ids=true, compare_attrs=true))]
/// `xgi.equal(H1, H2, compare_edge_ids=True, compare_attrs=True)` — XGI parity
/// (`algorithms/properties.py:22-88`). Node/edge identity across the two hypergraphs is
/// compared via the core `String` keys, which are deterministic for hashable-primitive
/// (int/str/bool) Python ids — the case exercised by the oracle tests.
fn equal(
    H1: PyRef<'_, PyHypergraph>,
    H2: PyRef<'_, PyHypergraph>,
    compare_edge_ids: bool,
    compare_attrs: bool,
) -> bool {
    use std::collections::{BTreeMap, BTreeSet};

    let a = &H1.inner;
    let b = &H2.inner;

    let members_of =
        |h: &hypergraph_rs::Hypergraph<Value, Value, Value>, e: &str| -> BTreeSet<String> {
            h.members(e).unwrap_or_default().into_iter().collect()
        };

    if compare_edge_ids {
        let ea: BTreeMap<String, BTreeSet<String>> = a
            .edge_ids()
            .into_iter()
            .map(|e| {
                let m = members_of(a, &e);
                (e, m)
            })
            .collect();
        let eb: BTreeMap<String, BTreeSet<String>> = b
            .edge_ids()
            .into_iter()
            .map(|e| {
                let m = members_of(b, &e);
                (e, m)
            })
            .collect();
        if ea != eb {
            return false;
        }
    } else {
        let count = |h: &hypergraph_rs::Hypergraph<Value, Value, Value>| {
            let mut m: BTreeMap<BTreeSet<String>, usize> = BTreeMap::new();
            for e in h.edge_ids() {
                *m.entry(members_of(h, &e)).or_insert(0) += 1;
            }
            m
        };
        if count(a) != count(b) {
            return false;
        }
    }

    if compare_attrs {
        if H1.net_attr != H2.net_attr {
            return false;
        }
        let node_attrs = |h: &hypergraph_rs::Hypergraph<Value, Value, Value>| {
            h.node_ids()
                .into_iter()
                .map(|n| {
                    let v = h.node_attrs(&n).cloned().unwrap_or(Value::Null);
                    (n, v)
                })
                .collect::<BTreeMap<String, Value>>()
        };
        if node_attrs(a) != node_attrs(b) {
            return false;
        }
        if compare_edge_ids {
            let edge_attrs = |h: &hypergraph_rs::Hypergraph<Value, Value, Value>| {
                h.edge_ids()
                    .into_iter()
                    .map(|e| {
                        let v = h.edge_attrs(&e).cloned().unwrap_or(Value::Null);
                        (e, v)
                    })
                    .collect::<BTreeMap<String, Value>>()
            };
            if edge_attrs(a) != edge_attrs(b) {
                return false;
            }
        } else {
            let grouped = |h: &hypergraph_rs::Hypergraph<Value, Value, Value>| {
                let mut m: BTreeMap<BTreeSet<String>, Vec<String>> = BTreeMap::new();
                for e in h.edge_ids() {
                    let attrs = h.edge_attrs(&e).cloned().unwrap_or(Value::Null);
                    m.entry(members_of(h, &e))
                        .or_default()
                        .push(attrs.to_string());
                }
                for v in m.values_mut() {
                    v.sort();
                }
                m
            };
            if grouped(a) != grouped(b) {
                return false;
            }
        }
    }

    true
}

/// `xgi.num_edges_order(H, d=None)`: `H` a `Hypergraph`, a `SimplicialComplex` among them.
#[pyfunction]
#[allow(non_snake_case)]
#[pyo3(signature = (H, d=None))]
fn num_edges_order(H: PyRef<'_, PyHypergraph>, d: Option<usize>) -> usize {
    hypergraph_rs::algorithms::properties::num_edges_order(&H.inner, d)
}

/// `xgi.max_edge_order(H)`.
#[pyfunction]
#[allow(non_snake_case)]
fn max_edge_order(H: PyRef<'_, PyHypergraph>) -> Option<usize> {
    hypergraph_rs::algorithms::properties::max_edge_order(&H.inner)
}

/// `xgi.is_uniform(H)`. XGI returns the order `int` when uniform, else the literal `False`
/// (`properties.py:164-197`) — the oracle tests assert `is False` (identity), so `None` does
/// not suffice; return the exact Python object.
#[pyfunction]
#[allow(non_snake_case)]
fn is_uniform(py: Python<'_>, H: PyRef<'_, PyHypergraph>) -> Py<PyAny> {
    match hypergraph_rs::algorithms::properties::is_uniform(&H.inner) {
        Some(d) => d.into_pyobject(py).unwrap().into_any().unbind(),
        None => PyBool::new(py, false).to_owned().into_any().unbind(),
    }
}

/// `xgi.is_possible_order(H, d)`. `d` accepts negative ints (XGI: `(d >= 0) and (d <= d_max)`,
/// `properties.py:159-160` — a negative `d` is simply `False`, not an error).
#[pyfunction]
#[allow(non_snake_case)]
fn is_possible_order(H: PyRef<'_, PyHypergraph>, d: i64) -> bool {
    if d < 0 {
        return false;
    }
    hypergraph_rs::algorithms::properties::is_possible_order(&H.inner, d as usize)
}

/// `xgi.edge_neighborhood(H, n, include_self=False)`.
#[pyfunction]
#[allow(non_snake_case)]
#[pyo3(signature = (H, n, include_self=false))]
fn edge_neighborhood<'py>(
    py: Python<'py>,
    H: PyRef<'_, PyHypergraph>,
    n: &Bound<'_, PyAny>,
    include_self: bool,
) -> PyResult<Bound<'py, PyList>> {
    let core = resolve_node(&H, n)?;
    let sets =
        hypergraph_rs::algorithms::properties::edge_neighborhood(&H.inner, &core, include_self);
    let out = PyList::empty(py);
    for s in sets {
        out.append(node_set(py, &s, &H.node_ids)?)?;
    }
    Ok(out)
}

/// `xgi.degree_counts(H, order=None)`.
#[pyfunction]
#[allow(non_snake_case)]
#[pyo3(signature = (H, order=None))]
fn degree_counts(H: PyRef<'_, PyHypergraph>, order: Option<usize>) -> Vec<usize> {
    hypergraph_rs::algorithms::properties::degree_counts(&H.inner, order)
}

/// `xgi.degree_histogram(H)` → `(degrees, heights)`.
#[pyfunction]
#[allow(non_snake_case)]
fn degree_histogram(H: PyRef<'_, PyHypergraph>) -> (Vec<usize>, Vec<usize>) {
    hypergraph_rs::algorithms::properties::degree_histogram(&H.inner)
}

/// `xgi.unique_edge_sizes(H)`.
#[pyfunction]
#[allow(non_snake_case)]
fn unique_edge_sizes(H: PyRef<'_, PyHypergraph>) -> Vec<usize> {
    hypergraph_rs::algorithms::properties::unique_edge_sizes(&H.inner)
}

/// `xgi.density(H, order=None, max_order=None, ignore_singletons=False)`.
#[pyfunction]
#[allow(non_snake_case)]
#[pyo3(signature = (H, order=None, max_order=None, ignore_singletons=false))]
fn density(
    H: PyRef<'_, PyHypergraph>,
    order: Option<usize>,
    max_order: Option<usize>,
    ignore_singletons: bool,
) -> PyResult<f64> {
    let n = H.inner.num_nodes();
    if n < 1 {
        return Err(xgi_error("Density not defined for empty hypergraph"));
    }
    // XGI parity: the zero-edges short-circuit (`return 0.0`) comes BEFORE the order/max_order
    // range checks (`properties.py:387-389`), so an out-of-range order on an edgeless
    // hypergraph never raises.
    if H.inner.num_edges() >= 1 {
        if let Some(mo) = max_order {
            if order.is_none() && mo >= n {
                return Err(PyValueError::new_err(
                    "max_order must be smaller than the number of nodes",
                ));
            }
        }
        if let Some(o) = order {
            if o >= n {
                return Err(PyValueError::new_err(
                    "order must be smaller than the number of nodes",
                ));
            }
        }
    }
    Ok(hypergraph_rs::algorithms::properties::density(
        &H.inner,
        order,
        max_order,
        ignore_singletons,
    ))
}

/// `xgi.incidence_density(H, order=None, max_order=None, ignore_singletons=False)`.
#[pyfunction]
#[allow(non_snake_case)]
#[pyo3(signature = (H, order=None, max_order=None, ignore_singletons=false))]
fn incidence_density(
    H: PyRef<'_, PyHypergraph>,
    order: Option<usize>,
    max_order: Option<usize>,
    ignore_singletons: bool,
) -> PyResult<f64> {
    let n = H.inner.num_nodes();
    if n < 1 {
        return Err(xgi_error("Density not defined for empty hypergraph"));
    }
    // XGI parity: same zero-edges-before-range-check ordering as `density` (`properties.py:478-480`).
    if H.inner.num_edges() >= 1 {
        if let Some(mo) = max_order {
            if order.is_none() && mo >= n {
                return Err(PyValueError::new_err(
                    "max_order must be smaller than the number of nodes",
                ));
            }
        }
        if let Some(o) = order {
            if o >= n {
                return Err(PyValueError::new_err(
                    "order must be smaller than the number of nodes",
                ));
            }
        }
    }
    Ok(hypergraph_rs::algorithms::properties::incidence_density(
        &H.inner,
        order,
        max_order,
        ignore_singletons,
    ))
}

/// `xgi.single_source_shortest_path_length(H, source)`. XGI raises for a missing source.
#[pyfunction]
#[allow(non_snake_case)]
fn single_source_shortest_path_length<'py>(
    py: Python<'py>,
    H: PyRef<'_, PyHypergraph>,
    source: &Bound<'_, PyAny>,
) -> PyResult<Py<PyDict>> {
    let core = resolve_node(&H, source)?;
    let dist = hypergraph_rs::algorithms::shortest_path::single_source_shortest_path_length(
        &H.inner, &core,
    )
    .ok_or_else(|| id_not_found(&core))?;
    node_f64_dict(py, dist, &H.node_ids)
}

/// `xgi.shortest_path_length(H)` → `{source: {target: dist}}`.
#[pyfunction]
#[allow(non_snake_case)]
fn shortest_path_length(py: Python<'_>, H: PyRef<'_, PyHypergraph>) -> PyResult<Py<PyList>> {
    // XGI parity: "a generator of tuples (source, dists)" (shortest_path.py:82-96), not a dict
    // keyed by source — iterating `for source, dists in shortest_path_length(H)` unpacks tuples.
    let all = hypergraph_rs::algorithms::shortest_path::shortest_path_length(&H.inner);
    let out = PyList::empty(py);
    for (src, dist) in all {
        if let Some(o) = H.node_ids.get_obj(py, &src) {
            let dists = node_f64_dict(py, dist, &H.node_ids)?;
            out.append((o, dists))?;
        }
    }
    Ok(out.unbind())
}

/// `xgi.edit_simpliciality(H, min_size=2, exclude_min_size=True)`.
#[pyfunction]
#[allow(non_snake_case)]
#[pyo3(signature = (H, min_size=2, exclude_min_size=true))]
fn edit_simpliciality(H: PyRef<'_, PyHypergraph>, min_size: usize, exclude_min_size: bool) -> f64 {
    hypergraph_rs::algorithms::simpliciality::edit_simpliciality(
        &H.inner,
        min_size,
        exclude_min_size,
    )
}

/// `xgi.simplicial_edit_distance(H, min_size=2, exclude_min_size=True, normalize=True)`.
#[pyfunction]
#[allow(non_snake_case)]
#[pyo3(signature = (H, min_size=2, exclude_min_size=true, normalize=true))]
fn simplicial_edit_distance(
    H: PyRef<'_, PyHypergraph>,
    min_size: usize,
    exclude_min_size: bool,
    normalize: bool,
) -> f64 {
    hypergraph_rs::algorithms::simpliciality::simplicial_edit_distance(
        &H.inner,
        min_size,
        exclude_min_size,
        normalize,
    )
}

/// `xgi.face_edit_simpliciality(H, min_size=2, exclude_min_size=True)`.
#[pyfunction]
#[allow(non_snake_case)]
#[pyo3(signature = (H, min_size=2, exclude_min_size=true))]
fn face_edit_simpliciality(
    H: PyRef<'_, PyHypergraph>,
    min_size: usize,
    exclude_min_size: bool,
) -> f64 {
    hypergraph_rs::algorithms::simpliciality::face_edit_simpliciality(
        &H.inner,
        min_size,
        exclude_min_size,
    )
}

/// `xgi.mean_face_edit_distance(H, min_size=2, exclude_min_size=True, normalize=True)`.
#[pyfunction]
#[allow(non_snake_case)]
#[pyo3(signature = (H, min_size=2, exclude_min_size=true, normalize=true))]
fn mean_face_edit_distance(
    H: PyRef<'_, PyHypergraph>,
    min_size: usize,
    exclude_min_size: bool,
    normalize: bool,
) -> f64 {
    hypergraph_rs::algorithms::simpliciality::mean_face_edit_distance(
        &H.inner,
        min_size,
        exclude_min_size,
        normalize,
    )
}

/// `xgi.simplicial_fraction(H, min_size=2, exclude_min_size=True)`.
#[pyfunction]
#[allow(non_snake_case)]
#[pyo3(signature = (H, min_size=2, exclude_min_size=true))]
fn simplicial_fraction(H: PyRef<'_, PyHypergraph>, min_size: usize, exclude_min_size: bool) -> f64 {
    hypergraph_rs::algorithms::simpliciality::simplicial_fraction(
        &H.inner,
        min_size,
        exclude_min_size,
    )
}

pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_function(pyo3::wrap_pyfunction!(dynamical_assortativity, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(degree_assortativity, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(clique_eigenvector_centrality, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(katz_centrality, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(clustering_coefficient, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(local_clustering_coefficient, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(two_node_clustering_coefficient, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(is_connected, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(connected_components, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(largest_connected_component, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(largest_connected_hypergraph, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(number_connected_components, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(node_connected_component, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(equal, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(num_edges_order, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(max_edge_order, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(is_uniform, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(is_possible_order, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(edge_neighborhood, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(degree_counts, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(degree_histogram, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(unique_edge_sizes, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(density, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(incidence_density, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(
        single_source_shortest_path_length,
        m
    )?)?;
    m.add_function(pyo3::wrap_pyfunction!(shortest_path_length, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(edit_simpliciality, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(simplicial_edit_distance, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(face_edit_simpliciality, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(mean_face_edit_distance, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(simplicial_fraction, m)?)?;
    Ok(())
}
