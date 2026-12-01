# Register changes from the 2026-12-01 layout pass

A pass that followed the module-paths pass. It binds the six layouts that were deferred
(`barycenter_spring_layout`, `weighted_barycenter_spring_layout`, `barycenter_kamada_kawai_layout`,
`pca_transform`, `spiral_layout`, `edge_positions_from_barycenters`), retires D21, rewords D37 and adds D87.

## What was wrong

Four layouts were bound from Rust and six were deferred stubs. The four bound ones were not XGI's:

- `random_layout` drew from the core's random number generator, not `numpy.random.default_rng(seed)`, and
  returned tuples of Python floats where XGI returns `float32` arrays.
- `pairwise_spring_layout` ran the core's Fruchterman-Reingold for 50 iterations, not networkx's
  `spring_layout`, and refused XGI's `k` and `**kwargs` (four signature gaps).
- `bipartite_spring_layout` was the core's two-column placement and ignored the seed (D21).
- `circular_layout` computed `i / n * 2 * pi` where XGI computes `linspace(0, 1, n + 1)[:-1] * 2 * pi`,
  which can differ in the last place, and returned tuples where XGI returns arrays (part of D37).

A layout has no single correct answer, so the only meaningful parity is XGI's algorithm: the same seed must
give the same positions.

## What changed

`hypergraph_rs/drawing/layout.py` is now XGI's `xgi/drawing/layout.py`, over the library's networks. The
force-directed layouts call networkx's `spring_layout` and `kamada_kawai_layout` as XGI does. networkx stays an
optional dependency (`hypergraph-rs[networkx]`, which `to_graph` already needs); those layouts raise `XGIError`
naming it when it is missing. `random_layout` replicates networkx's `_process_params` (the distinct nodes in
order and the check of `center`), so it, `circular_layout`, `spiral_layout`, `pca_transform` and
`edge_positions_from_barycenters` need numpy only. The four Rust bindings are removed from the extension; the
core's own layouts (`hypergraph_rs::layout`) stay for Rust callers.

One change from XGI's code, D87: `_augmented_projection` numbers the phantom nodes from one past the largest
`int` node id, or from 0 when no node id is an `int`. A node id that is equal to an `int` without being one
(`numpy.int64(0)`, `0.0`, or `2.0` above int ids `0` and `1`) then is a phantom node too. In
`Hypergraph([[np.int64(0), np.int64(1), np.int64(2)], [np.int64(1), np.int64(3)]])` XGI's projection has 4
nodes and 2 self-loops instead of 6 nodes: nodes 0 and 1 are relabelled `bipartite="hyperedge"`, and each is
tied to its own edge's members as their barycenter. Here a phantom id equal to a node id is skipped (the ids
only increase, so the loop is bounded by the number of nodes), and the projection has the 4 nodes and 2 phantom
nodes 4 and 5. Without a collision the skip never fires, and the projection is XGI's.

## Measured

In the repository's `.venv` (Python 3.14.6, `xgi==1.1`, networkx 3.7, numpy 2.5.5), against the library built
with `maturin develop --release`. `tests/ported/test_layout_differential.py` (392 cases) runs every layout on
both libraries over five networks (int ids, str ids, edge ids, isolated nodes, a simplicial complex), with an int
seed, another int seed and a `numpy.random.Generator`, and with networkx keyword arguments (`k`, `iterations`,
`scale`, `center`, `weight`). Keys and their order, value types, dtypes and values agree exactly, the
Generators end in the same state, and the barycenter layouts' phantom graphs are equal node for node and edge
for edge. D87's collision is checked for numpy int, float and above-int float ids. XGI's own
`drawing/test_layout.py` now runs whole (13 tests; 8 were excluded).

### Ready-to-paste TOML

```toml
[[divergence]]
id = "D37"
api = "katz_centrality / intersection_profile return containers"
ours = "centralities are Python float; intersection_profile is csr_array."
xgi = "numpy.float64 centralities; csc_array."
class = "divergence"
reason = "Same family as D24/D25 — the value is right, the container or scalar type is not. Enumerated sites verified individually; other members of this family may exist and should be swept before T1 closes. circular_layout left the family in the 2026-12-01 layout pass, which ported XGI's layouts."
[[divergence]]
id = "D87"
api = "barycenter_spring_layout / weighted_barycenter_spring_layout / barycenter_kamada_kawai_layout when a node id equals an int without being one (numpy.int64(0), 0.0, or 2.0 above int ids 0 and 1)"
ours = "The phantom nodes skip every id equal to a node's, so the projection has one node per node and one per edge of two or more nodes: Hypergraph([[np.int64(0), np.int64(1), np.int64(2)], [np.int64(1), np.int64(3)]]) projects to 6 nodes (phantoms 4 and 5) and 5 edges, no self-loop. Without such an id the projection and the positions are XGI's."
xgi = "Phantom ids start one past the largest int node id, or at 0, and take no account of other node ids: the same hypergraph projects to 4 nodes, nodes 0 and 1 relabelled bipartite='hyperedge', with 2 self-loops, so each of those nodes is laid out as its edge's barycenter."
class = "upstream-bug"
reason = "The phantom nodes stand for the edges and are meant to be new nodes; a node that is also a phantom node is a different graph from the one the layout describes. Found by the 2026-12-01 layout pass."
```

## Verdicts

66 entries ship: D21 retired, D37 reworded, D87 new.
