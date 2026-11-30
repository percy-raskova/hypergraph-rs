# Register changes from the 2026-11-30 stats pass

The parity audit's third batch: the stats machinery. The library had native `NodeStat`/`EdgeStat`/`DiStat`
classes that captured their ids when made, returned `float64` from every `asnumpy()`, gave `None` for NaN, turned
integral floats into ints, had no `max`/`min`/`mean`/`median`/`mode`/`std`/`var`/`moment`/`argmin`/`argmax`/
`argsort`/`unique`/`aspandas`/`ashist`, no multi-stats and no user-defined stats (`nodestat_func` and its siblings
were deferred). `filterby("x", ...)` on a name that is not a degree read a node attribute `x`. XGI's own
`stats/test_core_stats_functions.py` was excluded as a file; with the exclusion lifted, 47 of its 57 tests failed.

The stats package is now a port of XGI 1.1's `xgi/stats/` (`python/hypergraph_rs/stats/`, attributed in
`python/hypergraph_rs/LICENSE-XGI.md`): XGI's `IDStat`, `NodeStat`, `EdgeStat`, `DiNodeStat`, `DiEdgeStat`, the
multi-stats, `dispatch_stat`, `dispatch_many_stats`, the four `*stat_func` decorators and the four stat modules,
with XGI's signatures and docstrings. The stat functions that XGI computes inline from the network's dicts call
Rust kernels (`crates/hypergraph-rs-python/src/stats.rs`): attributes, degree, in- and out-degree, size, order,
tail and head size and order, average neighbor degree and the three local simpliciality measures. The rest call
the bound top-level algorithms, as XGI's do. Views reach a stat through `__getattr__` and properties, networks
through `__getattr__`, as in XGI.

Measured in the repository's `.venv` (Python 3.14.6, `xgi==1.1`) against the library built with
`maturin develop --release`, each probe run on both libraries side by side. `tests/ported/test_stats_differential.py`
repeats the comparisons on random hypergraphs and directed hypergraphs (639 cases): values and their Python
types, `aslist`, `asnumpy` (dtype included), every reduction, names, reprs, sub-views, multi-stats, `filterby`
in every mode, `filterby_attr`, the network proxies and their errors.

## Fixes with no register entry

Each of these now agrees with XGI.

- **Stats are lazy.** A stat evaluates `func(net, view.ids)` each time, so a node added after
  `d = H.nodes.degree` is in `d.asdict()` (D26 retired).
- **Docstrings forward.** `H.nodes.degree.__doc__` is the stat function's docstring (D29 retired).
- **Arguments bind at evaluation.** `H.nodes.degree(1, 2, 3)` is `NodeStat('degree', args=(1, 2, 3))`, and
  `.asdict()` raises the `TypeError` XGI raises, with the same message (D49 retired, within the unreleased 0.4.0
  that added it).
- **Value types.** `asnumpy()` is `np.array(aslist())`, so its dtype follows the values (int64 for degrees);
  NaN stays NaN; `2.0` stays a float. `local_clustering_coefficient` gives the `int` 0 for a node in at most one
  edge and `clustering_coefficient` the `int` 0 for every node of a network without edges, as XGI does; both
  were always `float`.
- **Reductions and conversions**: `max`, `min`, `sum`, `mean`, `median`, `mode`, `std`, `var`,
  `moment(order, center)`, `argmin`, `argmax`, `argsort`, `unique`, `aspandas`, `ashist` (with `plot`), and
  `xgi.hist`, which was deferred.
- **Multi-stats**: `H.nodes.multi([...])` and its `asdict`/`aslist` (`inner`, `transpose`), `asnumpy`,
  `aspandas`, `ashist`, on all four views.
- **User-defined stats**: `nodestat_func`, `edgestat_func`, `dinodestat_func`, `diedgestat_func`; a registered
  function is reachable from the view, the network and `filterby`.
- **`filterby`** takes a stat or a stat name; an unknown name raises
  `AttributeError('Statistic with name "x" not found')` (it read the node attribute `x`), and an unknown mode
  raises XGI's `ValueError`. `filterby_attr` goes through `attrs(attr, missing)` and skips `None`, as XGI does.
- **Network proxies.** `H.<stat>` and `DH.<stat>` are XGI's `func(node=None, *args, **kwargs)` with its
  docstring; any other name raises XGI's `AttributeError` message. The fixed methods `H.degree`, `H.size`,
  `DH.in_degree` (which raised `NotImplementedError`) and the rest are gone in favour of the proxy. `H.degree(n)`
  and the other stats with a Rust kernel compute the value at `n` only.
- **Directed views** gain `attrs`, `ids`, `multi`, `filterby` on any stat and `filterby_attr`.
- **`katz_centrality` of an empty network** raises XGI's `XGIError("The Katz-centrality of an empty hypergraph is
  not defined.")`; the binding returned `{}`.
- **`DiHypergraph.set_node_attributes` / `set_edge_attributes` keep the order of edges.** Setting an edge
  attribute removed and re-added the edge, moving it to the end of `DH.edges`. The core `DiHypergraph` gains
  `node_attrs_mut` and `edge_attrs_mut`, as `Hypergraph` has.
- **Removing a node removes the ids of the edges it takes with it.** `remove_node(n, strong=True)` (and
  `remove_empty=True` for an edge left empty) dropped the edges in the core but kept their Python ids, which the
  views' new constant-time membership test would have reported as present.

## Verdicts

43 entries ship: 4 new (D50 to D53), 1 reworded (D28), 3 retired (D26, D29, D49).

- **D28**, reworded. `H.nodes.degree is H.nodes.degree` is still `False`; `dict(H.nodes.degree)` now gives the
  mapping in both, so that part of the reason is gone.
- **D50**, new. A weighted degree with float weights is correctly rounded (`math.fsum`). XGI adds with `sum` over
  a set: weights `1.0`, `2**-53`, `2**-106` give XGI `1.0`, the library `1.0000000000000002`; the exact total is
  above the midpoint, so the second is the correctly rounded one.
- **D51**, new, upstream-bug. `katz_centrality` of a network whose edges are all singletons: XGI `nan` for every
  node (it divides the zero vector by its zero norm), the library `0.0`, as both give for a network without edges.
- **D52**, new. A view's `__getattr__` resolves only callables of the stat modules and no dunder names. XGI:
  `H.nodes.np` is `NodeStat('numpy')`, `H.nodes.xgi` is `NodeStat('xgi')`, `hasattr(H.nodes, '__file__')` is
  `True` and `H.__name__` is a function. The library: `AttributeError`.
- **D53**, new, upstream-bug. `degree(weight='')`, `weight=0` or `weight=False`: XGI's if-chain returns `None`, so
  evaluating raises `TypeError: 'NoneType' object is not subscriptable`; the library reads the weight as an
  attribute name, `{1: 2, 2: 1, 3: 1}` for `Hypergraph([[1, 2], [1, 3]])`.

### Ready-to-paste TOML

The reworded and new entries, exactly as `compat/divergences.toml` carries them.

```toml
[[divergence]]
id = "D28"
api = "H.nodes.degree object identity"
ours = "`H.nodes.degree is H.nodes.degree` -> False: H.nodes builds a new view on each access, and the view a new stat."
xgi = "-> True; each network keeps one NodeView, which caches a stat in its __dict__ on first access."
class = "binding-gap"
reason = "Already in exclusions.toml (core/test_views.py::test_stat_caching). Values agree: a stat is lazy in both, so a new one reads the network as it is. Since the 2026-11-30 stats pass dict(H.nodes.degree) gives the mapping in both."

[[divergence]]
id = "D50"
api = "Weighted degree with float weights: H.degree(weight=w), H.nodes.degree(weight=w), and DiHypergraph's degree, in_degree and out_degree"
ours = "The correctly rounded total (math.fsum), whatever the order of the edges: weights 1.0, 2**-53 and 2**-106 on a node's three edges give 1.0000000000000002."
xgi = "Python's sum over the node's edge set, in the set's iteration order (compensated from Python 3.12, plain addition before): the same weights give 1.0."
class = "divergence"
reason = "The exact total, 1 + 2**-53 + 2**-106, lies above the midpoint of 1.0 and 1.0000000000000002, so only the second is correctly rounded. A total of int weights is an exact int in both and agrees. Found by the 2026-11-30 stats pass."

[[divergence]]
id = "D51"
api = "katz_centrality(H) and H.nodes.katz_centrality when H has edges but no two nodes share one (every edge a singleton)"
ours = "0.0 for every node: Hypergraph([[1], [2], [3]]) gives {1: 0.0, 2: 0.0, 3: 0.0}, as a network without edges does in both."
xgi = "NaN for every node, with a RuntimeWarning: the zero score vector is divided by its zero L1 norm. A network without edges skips that division and gives zeros."
class = "upstream-bug"
reason = "Both networks have the same zero clique-motif matrix and so the same scores; XGI divides by zero on one path only. The core's doc comment called the case unreachable; the differential stats test found it. Found by the 2026-11-30 stats pass."

[[divergence]]
id = "D52"
api = "A stat name that is not a stat function: H.nodes.np, H.nodes.xgi, H.nodes.__file__, H.__name__"
ours = "AttributeError: a view looks up only callables of its stat module and no dunder names (Stat 'np' not defined), and a network only its views' stats."
xgi = "Any attribute of the stat module is a stat: H.nodes.np is NodeStat('numpy'), H.nodes.xgi is NodeStat('xgi'), hasattr(H.nodes, '__file__') is True and H.__name__ is a function."
class = "divergence"
reason = "Those names are the stat modules' imports and module attributes, not statistics, and evaluating such a stat fails. Protocol probes (hasattr, copy, pickle) get a plain AttributeError. A function registered with nodestat_func or its siblings resolves in both. Found by the 2026-11-30 stats pass."

[[divergence]]
id = "D53"
api = "degree / in_degree / out_degree with a weight that is falsy but not None (weight='', weight=0, weight=False)"
ours = "The weight names an edge attribute like any other, and an edge without it weighs 1: Hypergraph([[1, 2], [1, 3]]).degree(weight='') gives {1: 2, 2: 1, 3: 1}."
xgi = "The stat function tests weight for truth, falls through its if-chain and returns None, so evaluating the stat raises TypeError: 'NoneType' object is not subscriptable."
class = "upstream-bug"
reason = "XGI's chain treats weight as an attribute name whenever it is not None, except for the falsy values it drops; the library treats every non-None weight alike. Found by the 2026-11-30 stats pass."
```

## Left for later batches

Found while measuring, not changed here:

- `SimplicialComplex` views have no stats at all (`S.nodes.degree` is an `AttributeError`); the
  SimplicialComplex batch builds them. `stats/test_core_stats_functions.py::test_sc_filterby_wrong_stat` stays
  excluded for it.
- Stat caching (D28) needs each network to hold its views.
- `h_eigenvector_centrality`, `z_eigenvector_centrality` and `node_edge_centrality` are not stats here, since the
  top-level functions are deferred; their method gaps stay registered.
- `two_node_clustering_coefficient` and `local_face_edit_simpliciality` agree with XGI to about 1e-15, not bit for
  bit (another order of addition; float parity, as in the algorithms' own tests).
- Performance: a stat's ids go through a Python `set`, and the local simpliciality kernels build a
  subhypergraph of the whole network per node.
