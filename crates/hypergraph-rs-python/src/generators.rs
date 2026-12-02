//! `generators` bindings (plan Task 10) — seeded, integer node ids.
//!
//! `tests/generators/`. XGI generators take `seed=` and produce **integer** node ids
//! (`xgi.random_hypergraph(10, [0.2], seed=1)`). Every generator that assigns its own node
//! set (classic/lattice/simple/random/uniform-Erdos-Renyi/simplicial) returns a fresh
//! `PyHypergraph`/`PySimplicialComplex` built via `from_core_with_int_ids` (node keys
//! `"0".."n-1"` -> Python ints). `complement` reuses the input hypergraph's existing node
//! id map (same node set, XGI parity) and mints fresh int ids only for the new edges.
//! `chung_lu_hypergraph` / `uniform_configuration_model` take arbitrary-hashable
//! node-id-keyed `dict`s (XGI parity) — those user ids are interned directly, not remapped
//! to ints.
//!
//! **Deferred stubs** (no Phase 0-6 core support): `empty_simplicial_complex`,
//! `empty_dihypergraph`, `node_swap`, `shuffle_hyperedges`, `flag_complex`, `flag_complex_d2`,
//! `random_flag_complex`, `random_flag_complex_d2`, `dcsbm_hypergraph`, `uniform_HSBM`,
//! `uniform_HPPM` — left unbound; the Python skeleton (`python/hypergraph_rs/generators/__init__.py`)
//! already falls back to `make_deferred` for any symbol this module does not register.

use indexmap::IndexMap;
use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;
use pyo3::types::{PyDict, PyList};

use hypergraph_rs::generators as gen;
use hypergraph_rs::generators::uniform::PType;

use crate::hypergraph::{int_or_str_pyobj, warn_user, PyHypergraph};
use crate::network::empty_network;
use crate::pyid::PyIdMap;
use crate::simplicial::PySimplicialComplex;

fn parse_p_type(p_type: &str) -> PyResult<PType> {
    match p_type {
        "prob" => Ok(PType::Prob),
        "degree" => Ok(PType::Degree),
        _ => Err(PyValueError::new_err(format!(
            "invalid p_type {p_type:?}; must be \"prob\" or \"degree\""
        ))),
    }
}

#[doc = include_str!("../xgi-docs/empty_hypergraph.txt")]
// `xgi.empty_hypergraph(create_using=None, default=None)`: `create_using` is a network to clear
// and reuse or a constructor to call, `default` the constructor used when it is `None` (else
// `Hypergraph`), as XGI's `_empty_network` reads them.
#[pyfunction]
#[pyo3(signature = (create_using=None, default=None))]
fn empty_hypergraph(
    py: Python<'_>,
    create_using: Option<&Bound<'_, PyAny>>,
    default: Option<&Bound<'_, PyAny>>,
) -> PyResult<Py<PyAny>> {
    empty_network(py, create_using, default)?.finish(
        py,
        || PyHypergraph::from_core_with_int_ids(py, gen::empty_hypergraph()),
        |_| Ok(()),
    )
}

#[doc = include_str!("../xgi-docs/trivial_hypergraph.txt")]
// `xgi.trivial_hypergraph(n=1, create_using=None, default=None)`: `n` nodes `0..n`, no edges.
#[pyfunction]
#[pyo3(signature = (n=1, create_using=None, default=None))]
fn trivial_hypergraph(
    py: Python<'_>,
    n: usize,
    create_using: Option<&Bound<'_, PyAny>>,
    default: Option<&Bound<'_, PyAny>>,
) -> PyResult<Py<PyAny>> {
    empty_network(py, create_using, default)?.finish(
        py,
        || PyHypergraph::from_core_with_int_ids(py, gen::trivial_hypergraph(n)),
        |h| {
            h.call_method1(
                "add_nodes_from",
                (pyo3::types::PyRange::new(py, 0, n as isize)?,),
            )?;
            Ok(())
        },
    )
}

#[doc = include_str!("../xgi-docs/complete_hypergraph.txt")]
// `xgi.complete_hypergraph(N, order=None, max_order=None, include_singletons=False)`. XGI's
// own parameter is literally `N` (capitalized) — `generators/classic.py`'s
// `complete_hypergraph(N, order=None, ...)` — so the oracle tests call it as a keyword
// (`complete_hypergraph(N=N, order=1)`); the Rust arg name matches for parity.
#[pyfunction]
#[pyo3(signature = (N, order=None, max_order=None, include_singletons=false))]
#[allow(non_snake_case)]
fn complete_hypergraph(
    py: Python<'_>,
    N: usize,
    order: Option<usize>,
    max_order: Option<usize>,
    include_singletons: bool,
) -> PyResult<PyHypergraph> {
    let core = gen::complete_hypergraph(N, order, max_order, include_singletons)
        .map_err(|e| PyValueError::new_err(e.to_string()))?;
    PyHypergraph::from_core_with_int_ids(py, core)
}

#[doc = include_str!("../xgi-docs/complement.txt")]
// `xgi.complement(H)` — same node set as `H` (XGI parity), fresh int edge ids.
#[pyfunction]
#[allow(non_snake_case)]
fn complement(py: Python<'_>, H: &PyHypergraph) -> PyResult<PyHypergraph> {
    let core = gen::complement(&H.inner);
    let mut edge_ids = PyIdMap::new();
    for eid in core.edge_ids() {
        edge_ids.intern(&int_or_str_pyobj(py, &eid)?)?;
    }
    Ok(PyHypergraph {
        views: Default::default(),
        inner: crate::attrs::from_json_network(py, &core)?,
        node_ids: H.node_ids.clone_via_py(py),
        edge_ids,
        net_attr: PyDict::new(py).unbind(),
    })
}

#[doc = include_str!("../xgi-docs/ring_lattice.txt")]
// `xgi.ring_lattice(n, d, k, l, with_positions=False)`. XGI parity (`generators/lattice.py:15-54`): `k < 0` raises
// `ValueError`; `k < 2` warns "This creates a completely disconnected hypergraph!" (and the
// core's `k / 2 == 0` loop naturally produces zero edges); XGI additionally warns for odd `k`
// (not evenly splittable into left/right neighbors) — reproduced here since the core has no
// warnings concept.
#[pyfunction]
#[pyo3(signature = (n, d, k, l, with_positions=false))]
fn ring_lattice(
    py: Python<'_>,
    n: usize,
    d: usize,
    k: i64,
    l: usize,
    with_positions: bool,
) -> PyResult<PyHypergraph> {
    if k < 0 {
        return Err(PyValueError::new_err("Invalid k value!"));
    }
    let k = k as usize;
    if k < 2 {
        py.import("warnings")?.call_method1(
            "warn",
            ("This creates a completely disconnected hypergraph!",),
        )?;
    } else if !k.is_multiple_of(2) {
        py.import("warnings")?
            .call_method1("warn", ("k should be a multiple of 2.",))?;
    }
    let core = gen::ring_lattice(n, d, k, l, with_positions)
        .map_err(|e| PyValueError::new_err(e.to_string()))?;
    PyHypergraph::from_core_with_int_ids(py, core)
}

/// `xgi.generators.lattice._ring_lattice_edges(n, d, k, l)`: the lattice's edges as lists of
/// node numbers, in edge-id order. Like XGI's comprehension, `n == 0` gives an empty list (the
/// loop over `range(0)` never reaches `% n`).
#[pyfunction]
fn _ring_lattice_edges(n: usize, d: usize, k: usize, l: usize) -> Vec<Vec<usize>> {
    gen::ring_lattice_edges(n, d, k, l)
}

#[doc = include_str!("../xgi-docs/star_clique.txt")]
// `xgi.star_clique(n_star, n_clique, d_max)`. XGI parity (`generators/simple.py:50-57`):
// negative inputs raise `ValueError` (not a Rust-level `usize` overflow) — `i64` params so a
// negative Python `int` converts cleanly instead of erroring in argument extraction.
#[pyfunction]
fn star_clique(py: Python<'_>, n_star: i64, n_clique: i64, d_max: i64) -> PyResult<PyHypergraph> {
    if n_star <= 0 {
        return Err(PyValueError::new_err("n_star must be an integer > 0."));
    }
    if n_clique <= 0 {
        return Err(PyValueError::new_err("n_clique must be an integer > 0."));
    }
    if d_max < 0 {
        return Err(PyValueError::new_err("d_max must be an integer >= 0."));
    }
    if d_max > n_clique - 1 {
        return Err(PyValueError::new_err("d_max must be <= n_clique - 1."));
    }
    let core = gen::star_clique(n_star as usize, n_clique as usize, d_max as usize)
        .map_err(|e| PyValueError::new_err(e.to_string()))?;
    PyHypergraph::from_core_with_int_ids(py, core)
}

#[doc = include_str!("../xgi-docs/sunflower.txt")]
// `xgi.sunflower(l, c, m)`. XGI parity: `generators/simple.py:107-108` (`m < c` -> `ValueError`).
#[pyfunction]
fn sunflower(py: Python<'_>, l: usize, c: usize, m: usize) -> PyResult<PyHypergraph> {
    let core = gen::sunflower(l, c, m).map_err(|e| PyValueError::new_err(e.to_string()))?;
    PyHypergraph::from_core_with_int_ids(py, core)
}

/// `ps` accepts a list OR a bare float (XGI parity: `ps : list of float, or float`,
/// `random.py:112-117`) — a bare float means "generate a uniform hypergraph", valid only
/// paired with a scalar `order`.
fn parse_ps_arg(ps: &Bound<'_, PyAny>) -> PyResult<(Vec<f64>, bool)> {
    if let Ok(v) = ps.extract::<Vec<f64>>() {
        return Ok((v, false));
    }
    let scalar: f64 = ps
        .extract()
        .map_err(|_| PyValueError::new_err("ps must be a list of float, or a float"))?;
    Ok((vec![scalar], true))
}

/// XGI parity: `generators/random.py::_check_input_args`. `order=None` requires `ps` to be a
/// list; a bare int `order` requires a bare-float `ps` (`"If order is an int, ps must be a
/// float"`); a sequence `order` must match `ps`'s length (`"The length ps must match the
/// length of order"`).
fn parse_order_arg(
    order: Option<&Bound<'_, PyAny>>,
    ps_len: usize,
    ps_is_scalar: bool,
) -> PyResult<Option<Vec<usize>>> {
    let Some(o) = order else {
        if ps_is_scalar {
            return Err(PyValueError::new_err(
                "If order is not specified, ps must be a list or numpy array!",
            ));
        }
        return Ok(None);
    };
    if let Ok(scalar) = o.extract::<usize>() {
        if !ps_is_scalar {
            return Err(PyValueError::new_err(
                "If order is an int, ps must be a float",
            ));
        }
        return Ok(Some(vec![scalar]));
    }
    if ps_is_scalar {
        return Err(PyValueError::new_err("Invalid entries!"));
    }
    let v: Vec<usize> = o
        .extract()
        .map_err(|_| PyValueError::new_err("Invalid entries!"))?;
    if v.len() != ps_len {
        return Err(PyValueError::new_err(
            "The length ps must match the length of order",
        ));
    }
    Ok(Some(v))
}

#[doc = include_str!("../xgi-docs/fast_random_hypergraph.txt")]
// `xgi.fast_random_hypergraph(n, ps, order=None, seed=None)`.
#[pyfunction]
#[pyo3(signature = (n, ps, order=None, seed=None))]
fn fast_random_hypergraph(
    py: Python<'_>,
    n: usize,
    ps: &Bound<'_, PyAny>,
    order: Option<&Bound<'_, PyAny>>,
    seed: Option<&Bound<'_, PyAny>>,
) -> PyResult<PyHypergraph> {
    let seed = crate::seed::extract_seed(seed)?;
    let (ps, ps_scalar) = parse_ps_arg(ps)?;
    let order = parse_order_arg(order, ps.len(), ps_scalar)?;
    let core = gen::fast_random_hypergraph(n, &ps, order.as_deref(), seed)
        .map_err(|e| PyValueError::new_err(e.to_string()))?;
    PyHypergraph::from_core_with_int_ids(py, core)
}

#[doc = include_str!("../xgi-docs/random_hypergraph.txt")]
// `xgi.random_hypergraph(n, ps, order=None, seed=None)`.
#[pyfunction]
#[pyo3(signature = (n, ps, order=None, seed=None))]
fn random_hypergraph(
    py: Python<'_>,
    n: usize,
    ps: &Bound<'_, PyAny>,
    order: Option<&Bound<'_, PyAny>>,
    seed: Option<&Bound<'_, PyAny>>,
) -> PyResult<PyHypergraph> {
    let seed = crate::seed::extract_seed(seed)?;
    let (ps, ps_scalar) = parse_ps_arg(ps)?;
    let order = parse_order_arg(order, ps.len(), ps_scalar)?;
    let core = gen::random_hypergraph(n, &ps, order.as_deref(), seed)
        .map_err(|e| PyValueError::new_err(e.to_string()))?;
    PyHypergraph::from_core_with_int_ids(py, core)
}

#[doc = include_str!("../xgi-docs/chung_lu_hypergraph.txt")]
// `xgi.chung_lu_hypergraph(k1, k2, seed=None)` — `k1`/`k2` are `{node/edge_id: value}`
// dicts with arbitrary hashable keys (XGI parity); those ids are interned directly.
#[pyfunction]
#[pyo3(signature = (k1, k2, seed=None))]
fn chung_lu_hypergraph(
    py: Python<'_>,
    k1: &Bound<'_, PyDict>,
    k2: &Bound<'_, PyDict>,
    seed: Option<&Bound<'_, PyAny>>,
) -> PyResult<PyHypergraph> {
    let seed = crate::seed::extract_seed(seed)?;
    let mut node_ids = PyIdMap::new();
    let mut k1_map: IndexMap<String, f64> = IndexMap::new();
    for (k, v) in k1.iter() {
        let core_id = node_ids.intern(&k)?;
        k1_map.insert(core_id, v.extract::<f64>()?);
    }
    let mut tmp_edge_ids = PyIdMap::new();
    let mut k2_map: IndexMap<String, f64> = IndexMap::new();
    for (k, v) in k2.iter() {
        let core_id = tmp_edge_ids.intern(&k)?;
        k2_map.insert(core_id, v.extract::<f64>()?);
    }
    // XGI parity: `generators/random.py:254-257` warns when the degree/size sequence sums
    // disagree (the algorithm still runs — the core has no warnings concept, so it's raised
    // binding-side before delegating).
    let sum1: f64 = k1_map.values().sum();
    let sum2: f64 = k2_map.values().sum();
    if (sum1 - sum2).abs() > f64::EPSILON {
        py.import("warnings")?.call_method1(
            "warn",
            ("The sum of the degree sequence does not match the sum of the size sequence",),
        )?;
    }
    let core = gen::chung_lu_hypergraph(&k1_map, &k2_map, seed)
        .map_err(|e| PyValueError::new_err(e.to_string()))?;
    // Only the k2 entries that actually gained a member became real edges.
    let mut edge_ids = PyIdMap::new();
    for eid in core.edge_ids() {
        if let Some(obj) = tmp_edge_ids.get_obj(py, &eid) {
            edge_ids.intern(&obj)?;
        }
    }
    Ok(PyHypergraph {
        views: Default::default(),
        inner: crate::attrs::from_json_network(py, &core)?,
        node_ids,
        edge_ids,
        net_attr: PyDict::new(py).unbind(),
    })
}

#[doc = include_str!("../xgi-docs/watts_strogatz_hypergraph.txt")]
// `xgi.watts_strogatz_hypergraph(n, d, k, l, p, seed=None)`.
#[pyfunction]
#[pyo3(signature = (n, d, k, l, p, seed=None))]
fn watts_strogatz_hypergraph(
    py: Python<'_>,
    n: usize,
    d: usize,
    k: usize,
    l: usize,
    p: f64,
    seed: Option<&Bound<'_, PyAny>>,
) -> PyResult<PyHypergraph> {
    let seed = crate::seed::extract_seed(seed)?;
    let core = gen::watts_strogatz_hypergraph(n, d, k, l, p, seed)
        .map_err(|e| PyValueError::new_err(e.to_string()))?;
    PyHypergraph::from_core_with_int_ids(py, core)
}

#[doc = include_str!("../xgi-docs/uniform_erdos_renyi_model.txt")]
// `xgi.uniform_erdos_renyi_model(n, m, p, p_type="prob", multiedges=False, seed=None)` (XGI 1.x name).
#[pyfunction]
#[pyo3(signature = (n, m, p, p_type="prob".to_string(), multiedges=false, seed=None))]
fn uniform_erdos_renyi_model(
    py: Python<'_>,
    n: usize,
    m: usize,
    p: f64,
    p_type: String,
    multiedges: bool,
    seed: Option<&Bound<'_, PyAny>>,
) -> PyResult<PyHypergraph> {
    let seed = crate::seed::extract_seed(seed)?;
    let p_type = parse_p_type(&p_type)?;
    let core = gen::uniform_erdos_renyi_model(n, m, p, p_type, multiedges, seed)
        .map_err(|e| PyValueError::new_err(e.to_string()))?;
    PyHypergraph::from_core_with_int_ids(py, core)
}

/// A degree of `uniform_configuration_model`: an int, or a float with an integral value, at least 0.
fn config_degree(val: &Bound<'_, PyAny>) -> PyResult<usize> {
    let integral = match val.extract::<f64>() {
        Ok(f) if val.extract::<i64>().is_err() => (f.fract() == 0.0).then_some(f as i64),
        _ => val.extract::<i64>().ok(),
    };
    integral
        .and_then(|d| usize::try_from(d).ok())
        .ok_or_else(|| {
            PyValueError::new_err(format!(
                "A degree must be a non-negative integer, not {}",
                val.repr().map(|r| r.to_string()).unwrap_or_default()
            ))
        })
}

#[doc = include_str!("../xgi-docs/uniform_configuration_model.txt")]
// `xgi.uniform_configuration_model(k, m, seed=None)` (XGI 1.x name) — `k` is a `{node_id: degree}` dict with arbitrary
// hashable keys (XGI parity); edges are freshly auto-id'd (Python ints). The degrees raised to make
// their sum a multiple of `m` are raised in the network, not in `k`, which XGI changes (D95).
#[pyfunction]
#[pyo3(signature = (k, m, seed=None))]
fn uniform_configuration_model(
    py: Python<'_>,
    k: &Bound<'_, PyDict>,
    m: &Bound<'_, PyAny>,
    seed: Option<&Bound<'_, PyAny>>,
) -> PyResult<PyHypergraph> {
    let seed = crate::seed::extract_seed(seed)?;
    let mut node_ids = PyIdMap::new();
    let mut k_map: IndexMap<String, usize> = IndexMap::new();
    for (key, val) in k.iter() {
        let core_id = node_ids.intern(&key)?;
        k_map.insert(core_id, config_degree(&val)?);
    }
    // XGI's `sum(k.values()) % m`, by Python, so `m = 0` raises Python's own ZeroDivisionError; a
    // remainder warns as XGI does before the degrees are raised.
    let total = py
        .import("builtins")?
        .getattr("sum")?
        .call1((k.values(),))?;
    let remainder = py.import("operator")?.getattr("mod")?.call1((&total, m))?;
    if remainder.is_truthy()? {
        warn_user(
            py,
            "This degree sequence is not realizable. Increasing the degree of random nodes so that it is.",
        )?;
    }
    // XGI's numpy draw of `m` stubs refuses a negative size with this ValueError.
    let m: usize = match m.extract::<i64>()? {
        m if m < 0 => {
            return Err(PyValueError::new_err("negative dimensions are not allowed"));
        }
        m => m as usize,
    };
    let core = gen::uniform_configuration_model(&k_map, m, seed).map_err(|e| match e {
        gen::GeneratorError::InvalidParameter(msg) => PyValueError::new_err(msg),
    })?;
    let mut edge_ids = PyIdMap::new();
    for eid in core.edge_ids() {
        edge_ids.intern(&int_or_str_pyobj(py, &eid)?)?;
    }
    Ok(PyHypergraph {
        views: Default::default(),
        inner: crate::attrs::from_json_network(py, &core)?,
        node_ids,
        edge_ids,
        net_attr: PyDict::new(py).unbind(),
    })
}

#[doc = include_str!("../xgi-docs/random_simplicial_complex.txt")]
// `xgi.random_simplicial_complex(N, ps, seed=None)`.
#[pyfunction]
#[allow(non_snake_case)]
#[pyo3(signature = (N, ps, seed=None))]
fn random_simplicial_complex(
    py: Python<'_>,
    N: usize,
    ps: Vec<f64>,
    seed: Option<&Bound<'_, PyAny>>,
) -> PyResult<Py<PySimplicialComplex>> {
    let seed = crate::seed::extract_seed(seed)?;
    let core = gen::random_simplicial_complex(N, &ps, seed)
        .map_err(|e| PyValueError::new_err(e.to_string()))?;
    PySimplicialComplex::from_core_with_int_ids(py, core)
}

/// `_hypergraph_rs_core._extract_seed(seed)`: the one seed rule, for the generators written in Python.
#[pyfunction]
#[pyo3(signature = (seed=None))]
fn _extract_seed(seed: Option<&Bound<'_, PyAny>>) -> PyResult<Option<u64>> {
    crate::seed::extract_seed(seed)
}

/// `_hypergraph_rs_core._network_geometry_flavor(order, s, beta, n_iter, energies, seed)`: the core of
/// `hypergraph_rs.network_geometry_flavor` (in `generators/growth.py`, which computes the energies). `seed` is
/// an int or `None`, already read by `_extract_seed`.
#[pyfunction]
#[pyo3(signature = (order, s, beta, n_iter, energies=None, seed=None))]
fn _network_geometry_flavor(
    py: Python<'_>,
    order: usize,
    s: i64,
    beta: f64,
    n_iter: usize,
    energies: Option<Vec<f64>>,
    seed: Option<u64>,
) -> PyResult<Py<PySimplicialComplex>> {
    let s = i8::try_from(s).map_err(|_| PyValueError::new_err("s must be -1, 0, or 1."))?;
    let core = gen::network_geometry_flavor(order, s, beta, n_iter, energies.as_deref(), seed)
        .map_err(|e| PyValueError::new_err(e.to_string()))?;
    PySimplicialComplex::from_core_with_int_ids(py, core)
}

#[doc = include_str!("../xgi-docs/simplicial_chung_lu_hypergraph.txt")]
// `xgi.simplicial_chung_lu_hypergraph(k1, k2, p, seed=None)`: `k1` maps node ids (any hashable) to
// degrees, `k2` edge labels to sizes. Warns as XGI does when the two sums differ.
#[pyfunction]
#[pyo3(signature = (k1, k2, p, seed=None))]
fn simplicial_chung_lu_hypergraph(
    py: Python<'_>,
    k1: &Bound<'_, PyDict>,
    k2: &Bound<'_, PyDict>,
    p: f64,
    seed: Option<&Bound<'_, PyAny>>,
) -> PyResult<PyHypergraph> {
    if !(0.0..=1.0).contains(&p) {
        return Err(PyValueError::new_err("p must be between 0 and 1."));
    }
    let seed = crate::seed::extract_seed(seed)?;
    let mut node_ids = PyIdMap::new();
    let mut k1_map: IndexMap<String, usize> = IndexMap::new();
    for (key, val) in k1.iter() {
        k1_map.insert(node_ids.intern(&key)?, val.extract::<usize>()?);
    }
    let mut k2_map: IndexMap<String, usize> = IndexMap::new();
    for (i, val) in k2.values().iter().enumerate() {
        k2_map.insert(i.to_string(), val.extract::<usize>()?);
    }
    if k1_map.values().sum::<usize>() != k2_map.values().sum::<usize>() {
        let warnings = py.import("warnings")?;
        warnings.call_method1(
            "warn",
            ("The sum of the degree sequence does not match the sum of the size sequence",),
        )?;
    }
    let core = gen::simplicial_chung_lu_hypergraph(&k1_map, &k2_map, p, seed)
        .map_err(|e| PyValueError::new_err(e.to_string()))?;
    let mut edge_ids = PyIdMap::new();
    for eid in core.edge_ids() {
        edge_ids.intern(&int_or_str_pyobj(py, &eid)?)?;
    }
    Ok(PyHypergraph {
        views: Default::default(),
        inner: crate::attrs::from_json_network(py, &core)?,
        node_ids,
        edge_ids,
        net_attr: PyDict::new(py).unbind(),
    })
}

#[doc = include_str!("../xgi-docs/random_nested_hypergraph.txt")]
// `xgi.random_nested_hypergraph(n, m, d, epsilon, seed=None)`: `epsilon` a number (every size) or a list
// (one value per size from 2 to `d - 1`).
#[pyfunction]
#[pyo3(signature = (n, m, d, epsilon, seed=None))]
fn random_nested_hypergraph(
    py: Python<'_>,
    n: usize,
    m: usize,
    d: usize,
    epsilon: &Bound<'_, PyAny>,
    seed: Option<&Bound<'_, PyAny>>,
) -> PyResult<PyHypergraph> {
    let seed = crate::seed::extract_seed(seed)?;
    let epsilon =
        if epsilon.is_instance_of::<PyList>() || epsilon.is_instance_of::<pyo3::types::PyTuple>() {
            gen::NestedEpsilon::PerSize(epsilon.extract::<Vec<f64>>()?)
        } else {
            gen::NestedEpsilon::Scalar(epsilon.extract::<f64>()?)
        };
    let core = gen::random_nested_hypergraph(n, m, d, &epsilon, seed)
        .map_err(|e| PyValueError::new_err(e.to_string()))?;
    PyHypergraph::from_core_with_int_ids(py, core)
}

pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_function(pyo3::wrap_pyfunction!(empty_hypergraph, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(trivial_hypergraph, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(complete_hypergraph, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(complement, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(ring_lattice, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(_ring_lattice_edges, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(star_clique, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(sunflower, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(fast_random_hypergraph, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(random_hypergraph, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(chung_lu_hypergraph, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(watts_strogatz_hypergraph, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(uniform_erdos_renyi_model, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(uniform_configuration_model, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(random_simplicial_complex, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(_extract_seed, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(_network_geometry_flavor, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(simplicial_chung_lu_hypergraph, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(random_nested_hypergraph, m)?)?;
    Ok(())
}
