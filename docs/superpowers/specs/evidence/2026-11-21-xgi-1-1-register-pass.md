# The register pass for XGI 1.1 (the 0.3.0 close)

Task 21 of `plans/2026-11-21-xgi-1-1-raise.md`. Every entry of `compat/divergences.toml` was re-measured on
2026-11-30 against XGI 1.1 (`xgi==1.1` from PyPI in the repository's `.venv`, Python 3.14) and the library built
from `feat/xgi-1-1` with `maturin develop`. The measuring script ran each probe against both libraries and printed
both results side by side; it is not committed (the plan asks for a short script, not a tool), and every probe
is restated in the table below so it can be re-run by hand.

The previous measurement, against XGI 0.10.2, is `2026-07-30-divergence-register-measurement.md`. Its
ready-to-paste block still holds the text of every entry this pass keeps; this document's block holds the text
of every entry it rewords or adds. `tests/test_divergence_register.py` checks the register against both.

## Verdicts

37 entries ship: 36 before the pass, 3 retired (D11, D14, D17), 4 new (D40 to D43). 5 are reworded (D7, D9,
D30, D34, D36). The plan predicted the retirement of D11 and D17 and the rewording of D30 and D36; D14's retirement,
D7's narrower scope and the rewording of D9 and D34 (line numbers that moved in XGI's source) were found by the
measurement.

- **D1-ripple**, kept. `normalized_hypergraph_laplacian(H, sparse=False)` with an empty edge: ours finite, XGI all-NaN.
- **D2**, kept. `remove_node_from_edge('x', 1)`: ours `Edge 'x' not in the hypergraph`, XGI `Edge x not in the
  hypergraph`.
- **D3**, kept. `add_edge(m, idx='5')` then an auto id: ours `['5', 6]`, XGI `['5', 0]`.
- **D4**, kept. `idx=5.0` then an auto id: ours `[5.0, 0]`, XGI `[5.0, 6]`; `idx=True`: ours `[True, 0]`, XGI `[True,
  2]`.
- **D5**, kept. `to_bipartite_edgelist(DiHypergraph)` under hash seeds 0, 1, 42, 7: ours 1 distinct output, XGI 4.
- **D7**, reworded. A `None` id on 10 entry points (`add_node`, `add_nodes_from`, `add_edge`, `add_edges_from` of
  `Hypergraph` and `DiHypergraph`; `add_node`, `add_simplex`, `add_simplices_from` of `SimplicialComplex`): ours
  accepts it on 9, XGI raises `XGIError`; `add_simplex([None, 1])` raises `ValueError` on both, so the entry no longer
  names it.
- **D9**, reworded. Strong removal of the middle node of `1 -> 2 -> 3`: ours degrees `{1: 0, 3: 0}`, XGI `{1: 1, 3: 1}`;
  a second strong removal (node 1): ours succeeds, XGI `IDNotFound`. Only the line numbers moved
  (`dihypergraph.py:476-479`).
- **D11**, retired. `add_node_to_edge(5, 1)` then an auto `add_edge`: `[5, 6]` on both. XGI 1.x's `update_uid_counter`
  now runs here.
- **D12**, kept. Frozen `clear_edges`: ours `XGIError`, XGI empties the frozen network. Frozen directed
  `add_node_to_edge(0, 3, 'out')` and `remove_node_from_edge(0, 2, 'out')`: ours `XGIError`, XGI succeeds.
- **D13**, kept. `copy()` of a frozen `Hypergraph`: ours frozen, XGI not.
- **D14**, retired. `DiHypergraph.add_edge` with `'ab'`, `b'ab'`, `'a'`, `''`: `TypeError: Directed edge must be a list
  or tuple!` on both; `[[1]]`: `IndexError` on both. The binding now checks the shape as XGI does, and XGI 1.x raises
  `TypeError` instead of `XGIError`.
- **D17**, retired. `add_simplex([1, 2], idx=5)`, then `idx=0`, then `idx=''`: ids `[5, 0, '']` on both. XGI 1.x honours
  a falsy `idx`.
- **REV-1**, kept. `is_uniform` of a hypergraph whose only edge is empty: ours `False`, XGI `-1`.
- **REV-2**, kept. `max_edge_order` of the same: ours `None`, XGI `-1`.
- **D18**, kept. `sunflower(3, 2, 2)` in a subprocess with an 8 s timeout: ours exits 0, XGI times out (`simple.py:114`
  unchanged).
- **D19**, kept. `complete_hypergraph(4, max_order=0)`: ours 4 nodes and 0 edges, XGI `AssertionError` (`classic.py:264`
  unchanged).
- **D20**, kept. `cleanup(relabel=True, in_place=False)`: ours attrs `{}`, XGI `{'label': <old id>}` on nodes and edges.
- **D21**, kept. `bipartite_spring_layout` with seeds 0 and 1: ours identical positions, XGI different.
- **D22**, kept. `DiHypergraph.set_edge_attributes({'e0': {...}})` over `e0, e1, e2`: ours `['e1', 'e2', 'e0']`, XGI
  `['e0', 'e1', 'e2']`.
- **D23**, kept. A tuple attribute: ours a list, XGI a tuple; keys: ours sorted, XGI insertion order; a set value: ours
  `TypeError`, XGI stores it.
- **D24**, kept. `powerset`: ours `list`, XGI `chain`.
- **D25**, kept. `connected_components`: ours `list`, XGI `generator`.
- **D26**, kept. A node added after taking `H.nodes.degree`: missing from ours' `asdict()`, present in XGI's.
- **D27**, kept. `H._net_attr['x'] = 1` then reading: ours `{}`, XGI `{'x': 1}`.
- **D28**, kept. `H.nodes.degree is H.nodes.degree`: ours `False`, XGI `True`.
- **D29**, kept. `H.nodes.degree.__doc__`: ours `None`, XGI a docstring.
- **D30**, reworded. `uniform_configuration_model({i: 3 for i in range(12)}, 3, seed=42)`: ours 11 edges, degrees `[1,
  2, 3 x 10]`; XGI 12 edges, `[3 x 12]`. Only the name changed.
- **D31**, kept. `merge_duplicate_edges(merge_rule='union')`: ours `list`, XGI `set`.
- **D32**, kept. `add_edges_from([[], ['a', 'b']])`: ours 2 edges, XGI `IndexError`.
- **D33**, kept. `H.edges[0]['k'] = 1`: ours discarded, XGI kept.
- **D34**, reworded. `cleanup()` and `cleanup(in_place=True)`: ours `None`, XGI a `Hypergraph`; `in_place=False` agrees.
  XGI's `return _H` is now at `hypergraph.py:1602`.
- **D35**, kept. `hypergraph_rs.exception.XGIError is xgi.exception.XGIError`: `False`, and not a subclass.
- **D36**, reworded. Unweighted adjacency, incidence, degree and clique-motif matrices: ours `float64`, XGI `int64`.
  `adjacency_matrix(weighted=True)`: ours `float64`, XGI `int64`. `incidence_matrix(weight=f)`: XGI takes `f`'s dtype,
  so float weights agree (`float64` on both) and int weights do not.
- **D37**, kept. `circular_layout` positions: ours `tuple`, XGI `ndarray`; `katz_centrality` values: `float` vs
  `numpy.float64`; `intersection_profile`: `csr_array` vs `csc_array`.
- **D38**, kept. Subclassing `Hypergraph`: ours `TypeError`, XGI works.
- **D39**, kept. `draw(H)` returns: ours `Axes`, XGI a tuple.
- **D40**, new. `DiHypergraph.nodes.duplicate_groups` and `.edges.duplicate_groups`: absent in ours, present (and wrong)
  in XGI 1.1.
- **D41**, new. `H._edge_uid = 7`: ours `AttributeError` (read-only), XGI sets it.
- **D42**, new. Rust `pseudofractal_simplicial_complex(2, 2)` and `apollonian_complex(2, 2)`: XGI's counts under other
  labels. The Python functions equal XGI id for id.
- **D43**, new. Every seeded generator: the library's seed gives its own result, not XGI's; the statistics are compared
  in `tests/test_generator_statistics.py`.

## What this pass did not do

It re-measured the register and added the differences that the raise itself introduced or recorded elsewhere
(`compat/method_gaps.toml`, the plan's decisions). It did not sweep the whole surface for differences no entry
names: as the register's header says, an absent symbol is unmeasured, not verified equal.

### Ready-to-paste TOML

The reworded and new entries, exactly as `compat/divergences.toml` carries them.

```toml
[[divergence]]
id = "D7"
api = "Hypergraph/DiHypergraph add_node, add_nodes_from, add_edge, add_edges_from; SimplicialComplex add_node, add_simplices_from — a None id"
ours = "None is stringified to the core key \"None\" and silently accepted as a node."
xgi = "IDDict.__setitem__ raises XGIError('None cannot be a node or edge'). SimplicialComplex.add_simplex raises ValueError on both sides."
class = "divergence"
reason = "Missing shape validation at the binding boundary (the Phase-7 obligation D7 assigns to the binding). Re-measured 2026-11-30 against XGI 1.1 on 10 entry points: 9 diverge as above; SimplicialComplex.add_simplex agrees (ValueError on both). idx=None correctly means auto-assign on both."
[[divergence]]
id = "D9"
api = "DiHypergraph.remove_node(n, strong=True) / remove_nodes_from(..., strong=True)"
ours = "Deletes incident edges AND cleans surviving nodes' reverse index: degree 0, isolates reported, a second removal succeeds."
xgi = "dihypergraph.py:476-479 (XGI 1.1) deletes _edge without reverse-index cleanup: surviving nodes keep dangling refs, degree/memberships/dimemberships/isolates disagree, and a second removal raises IDNotFound."
class = "upstream-bug"
reason = "Undirected remove_node is fully conformant across the 2x2 flag matrix; only the directed strong path diverges. Re-measured 2026-11-30 against XGI 1.1: unchanged, only the line numbers moved."
[[divergence]]
id = "D30"
api = "uniform_configuration_model(k, m, seed)"
ours = "Remainder stubs dropped and within-edge picks deduplicated for bounded termination, so both the EDGE COUNT and the realised degree sequence differ: k={i:3 for i in range(12)}, m=3, seed 42 gives 11 edges with degrees [1,2,3x10]."
xgi = "Stub-matching that warns when k is unrealizable; the same input gives 12 edges with degrees [3]x12, hitting k exactly and emitting no warning."
class = "divergence"
reason = "Documented core deviation (uniform.rs); exact parity is unattainable under the bounded-loop policy. XGI 1.0 renamed uniform_hypergraph_configuration_model to uniform_configuration_model, and the library follows with no alias (Rust and Python). Re-measured 2026-11-30 against XGI 1.1: same numbers."
[[divergence]]
id = "D34"
api = "Hypergraph.cleanup() and Hypergraph.cleanup(in_place=True) — the DEFAULT path"
ours = "Returns None on the default and in_place=True paths. in_place=False returns a Hypergraph and AGREES with xgi."
xgi = "Returns the cleaned Hypergraph on all three paths (hypergraph.py:1602 `return _H` in XGI 1.1)."
class = "divergence"
reason = "Opposite direction from D8 (where dropping the return value is the conformant choice). `x = H.cleanup()` binds None and the next attribute access raises. ARITY CORRECTED 2026-07-30: the first draft named in_place=False, which is the one path that agrees; the divergence is on the default path everyone calls. Re-measured 2026-11-30 against XGI 1.1: unchanged, only the line number moved."
[[divergence]]
id = "D36"
api = "adjacency_matrix / degree_matrix / incidence_matrix / clique_motif_matrix"
ours = "dtype float64 on every path, weighted or not."
xgi = "dtype int64 for the unweighted matrices and for adjacency_matrix(weighted=True); incidence_matrix(weight=f) takes the dtype of f's values (int64 for int weights, float64 for float weights)."
class = "divergence"
reason = "Silent: values agree, dtype does not. Breaks integer-indexing and exact-equality downstream. Re-measured 2026-11-30 against XGI 1.1: incidence_matrix with float weights now agrees (float64 on both); every other path still differs."
[[divergence]]
id = "D40"
api = "DiHypergraph.nodes.duplicate_groups / DiHypergraph.edges.duplicate_groups"
ours = "Absent: AttributeError. The undirected and simplicial views have duplicate_groups and agree with XGI."
xgi = "Inherited from IDView: it groups by the keys of each {in, out} dict, so every node or edge of a non-empty directed network lands in one group."
class = "upstream-bug"
reason = "XGI 1.1 added duplicate_groups on IDView; on the directed views it reads the {in, out} dict instead of the members, so its answer is wrong. The library leaves the method out rather than mirror a wrong answer (compat/method_gaps.toml records both gaps)."
[[divergence]]
id = "D41"
api = "Hypergraph._edge_uid / DiHypergraph._edge_uid / SimplicialComplex._edge_uid"
ours = "Read-only: assigning raises AttributeError (\"attribute '_edge_uid' ... is not writable\"). Reading gives the next auto id, as in XGI, and it survives copy, pickle and removal."
xgi = "A plain int attribute: H._edge_uid = 7 succeeds and the next auto id is 7. utils.update_uid_counter writes it."
class = "binding-gap"
reason = "The counter lives in the Rust core and only rises (update_uid_counter); a binding setter that can lower it would let an auto id collide with an existing one. utils.update_uid_counter stays a deferred stub for the same reason."
[[divergence]]
id = "D42"
api = "Rust crate: generators::pseudofractal_simplicial_complex / generators::apollonian_complex"
ours = "The (order-1)-faces of each step are visited in the complex's own id order: counts and structure are XGI's, but simplex ids, and from n_iter = 2 on node labels, differ (e.g. order 2, n_iter 2 has XGI's 13 triangles under other labels)."
xgi = "Missing faces are added by iterating a Python set of tuples of ints, so ids and labels follow CPython's set order."
class = "divergence"
reason = "No Rust order reproduces CPython's set order. Rust-only: the Python functions (hypergraph_rs.pseudofractal_simplicial_complex, apollonian_complex) port XGI's code step for step and equal XGI id for id, which tests/test_generator_statistics.py checks for orders 2 and 3, n_iter 0 to 3."
[[divergence]]
id = "D43"
api = "Every seeded random generator (watts_strogatz_hypergraph, network_geometry_flavor, simplicial_chung_lu_hypergraph, random_nested_hypergraph, and the rest)"
ours = "The same seed gives the same result in the library, but not XGI's result: the draws come from a PCG64 stream, not numpy's. seed=None is deterministic too (seed 0), except energy_distribution callables in network_geometry_flavor, which get numpy's fresh entropy as in XGI."
xgi = "numpy.random.default_rng(seed): seed=None draws fresh entropy, so two unseeded calls differ."
class = "divergence"
reason = "Seeded parity with numpy's streams is not a goal: the library promises the same statistical properties, which tests/test_generator_statistics.py checks against XGI 1.1 over 200 seeds per parameter set. Rust and Python users of 0.3.0 also get other hypergraphs than 0.2.0 gave for watts_strogatz_hypergraph."
```
