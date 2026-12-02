# Register changes from the 2026-12-02 view-queries pass

A pass that followed the online-loaders pass. It measures every query of the node and edge views against XGI
1.1, filtered views included, gives the directed views the four queries they lacked, rewords D40 and adds D91.
No entry is retired.

## What was wrong

The views' queries (`neighbors`, `lookup`, `duplicate_groups`, `duplicates`, `maximal`, `isolates`,
`singletons`, `empty`) had been compared with XGI on whole networks with small integer ids. A sweep of 846
calls over seven networks (integer, string and mixed ids, ids above 9, a simplicial complex) and six views (the
two root views and four filtered ones) found 121 that differed, all in the undirected views:

- `duplicates()` kept the first id of each group by the order of the core's string keys, where XGI keeps the
  first by Python's `sorted` of the ids (and the order they were added when they do not compare): for edges 10
  and 9 with the same members XGI's answer is `EdgeView((10,))` and the library's was `EdgeView((9,))`; for
  string and integer ids in one group XGI keeps the first added.
- On a filtered view, `duplicates()`, `lookup()`, `maximal()` and `isolates(ignore_singletons=True)` answered
  for the view's ids only. XGI's read the whole network whatever the view filters (`duplicate_groups()`
  already did so in both): `H.edges.filterby("order", 1).duplicates()` is `EdgeView((2, 4, 6))` in XGI for
  the first network below, and was `EdgeView((2,))`.
- `lookup()` of an unhashable member raised `TypeError("unhashable type: 'list'")`; XGI builds
  `set(neighbors)` first and raises Python's own message for it.
- `maximal()` on a network with an empty edge answers; XGI raises `TypeError` (D91, below).

The directed views had no `neighbors`, `lookup`, `duplicate_groups` or `duplicates` (`compat/method_gaps.toml`
listed the eight names; D40 recorded the two `duplicate_groups`). XGI's are the undirected ones, inherited
from `IDView`: they read each id's `{"in": ..., "out": ...}` record where the undirected views read a set of
ids, so `neighbors` raises `IDNotFound("ID in not found")` for every id, `lookup` finds nothing,
`duplicate_groups` puts every node or edge of a non-empty network in one group, and `duplicates` returns every
id but the smallest.

## What changed

The undirected views answer as XGI's do. `duplicates()` is XGI's code over the network's duplicate groups: each
group through Python's `sorted`, kept in the order added when it raises `TypeError`, all but the first, in
network order. `lookup()` builds `set(neighbors)` before reading the network and reads all of it; `maximal()`
and `isolates(ignore_singletons=True)` read the whole network; `isolates()`, `singletons()` and `empty()`
stay the view's, as XGI writes them with `filterby`. `neighbors()` builds its set as XGI's comprehension does
(the stored sets walked in the order they were built, and `set.difference` at the end), so the two sets
iterate alike, and are no longer in the order of a Rust `HashMap`, which changed from run to run.

The directed views have the four queries, with the directed answers (D40, reworded):

- `neighbors(idx, s=1)` and `lookup(neighbors)` read a node's edges and an edge's nodes tail and head
  together, as `memberships` and `members` give them, and as XGI's own `edge_neighborhood` reads a
  DiHypergraph.
- `duplicate_groups()` groups edges by tail and head, and nodes by in-edges and out-edges: two ids are
  duplicates only when swapping them leaves every edge's tail and head as they were, so `([1, 2], [3])` and
  `([3], [1, 2])` are not duplicates. `duplicates()` is XGI's code over those groups.
- Each reads the whole network whatever the view filters, as the undirected ones do.

In the Rust crate, `DiHypergraph` gains `node_neighbors`, `edge_neighbors`, `node_lookup`, `edge_lookup`,
`node_duplicate_groups` and `edge_duplicate_groups`. `EdgeView::duplicates` keeps the first edge added of each
group (the rule XGI's docstring states), where it kept the first by string order. `EdgeView::maximal` checks
each edge against the edges holding its rarest member instead of against every edge, and keeps its answers:
`maximal_agrees_with_the_pairwise_definition` compares it with the pairwise definition on 200 random networks.

## Measured

In the repository's `.venv` (Python 3.14.6, `xgi==1.1`), against the library built with
`maturin develop --release`. `tests/ported/test_view_queries_differential.py` makes 1,239 calls over eight
networks (the seven above and one with an empty edge) and the six views, and compares each result's `repr`
(the error's type and message when it raises) with XGI's; all agree, under `PYTHONHASHSEED` 0 to 3, but
`maximal()` on the network with an empty edge (D91), which is tested on its own. The directed answers are
pinned there with XGI's, as D40 gives them. The Rust tests are `crates/hypergraph-rs/tests/test_views.rs` and
`test_dihypergraph.rs`.

For `DiHypergraph([([1, 2], [3]), ([3], [1, 2]), ([2, 1], [3])])`: the library's `D.nodes.neighbors(1)` is
`{2, 3}`, `D.edges.neighbors(0)` is `{1, 2}`, `D.edges.lookup([1, 2, 3])` is `DiEdgeView((0, 1, 2))`,
`D.edges.duplicate_groups()` is `[DiEdgeView((0, 2))]`, `D.edges.duplicates()` is `DiEdgeView((2,))` and
`D.nodes.duplicates()` is `DiNodeView((2,))`. XGI's raise `IDNotFound("ID in not found")`, give
`DiEdgeView(())`, `[DiEdgeView((0, 1, 2))]`, `DiEdgeView((1, 2))` and `DiNodeView((2, 3))`.

### Ready-to-paste TOML

```toml
[[divergence]]
id = "D40"
api = "DiHypergraph.nodes and DiHypergraph.edges: neighbors(idx, s=1), lookup(neighbors), duplicate_groups() and duplicates()"
ours = "Directed answers. neighbors and lookup read a node's edges and an edge's nodes tail and head together, as memberships and members give them; duplicate_groups groups edges by tail and head, and nodes by in-edges and out-edges, and duplicates is XGI's code over those groups. For D = DiHypergraph([([1, 2], [3]), ([3], [1, 2]), ([2, 1], [3])]): D.nodes.neighbors(1) is {2, 3}, D.edges.neighbors(0) is {1, 2}, D.edges.lookup([1, 2, 3]) is DiEdgeView((0, 1, 2)), D.edges.duplicate_groups() is [DiEdgeView((0, 2))], D.edges.duplicates() is DiEdgeView((2,)) and D.nodes.duplicates() is DiNodeView((2,)). Each reads the whole network whatever the view filters, as XGI's undirected views do."
xgi = "Inherited from IDView, which reads each id's {'in': ..., 'out': ...} record as its members: neighbors raises IDNotFound('ID in not found') for every id, lookup finds nothing, duplicate_groups puts every node or edge of a non-empty network in one group, and duplicates gives every id but the smallest (for the same D: DiEdgeView(()), [DiEdgeView((0, 1, 2))], DiEdgeView((1, 2)) and DiNodeView((2, 3)))."
class = "upstream-bug"
reason = "The queries are XGI's IDView's, which DiNodeView and DiEdgeView inherit, and they read the stored {'in', 'out'} record where the undirected views read a set of ids, so on a directed network every answer is wrong. neighbors and lookup take the undirected incidence that D.nodes.memberships, D.edges.members and XGI's own edge_neighborhood take; two ids are duplicates only when swapping them leaves every edge's tail and head as they were, so ([1, 2], [3]) and ([3], [1, 2]) are not. Found by the 2026-11-21 XGI 1.1 pass (duplicate_groups, then left out); reworded by the 2026-12-02 view-queries pass, which wrote the directed versions."
[[divergence]]
id = "D91"
api = "H.edges.maximal(strict=False) for a Hypergraph or SimplicialComplex H with an empty edge"
ours = "The empty edge is held by every edge: it is maximal only when every other edge is empty (strict=False) or when it is the only edge (strict=True), and the other edges are judged as without it. Hypergraph([[1, 2], [2, 3, 4], [1, 2], [5], [2, 3, 4], [1, 2, 3, 4], [5], []]).edges.maximal() is EdgeView((3, 5, 6)) and maximal(strict=True) is EdgeView((5,))."
xgi = "Raises TypeError('reduce() of empty iterable with no initial value'), with either strict: the edges holding an edge are found by intersecting its members' memberships, and the empty edge has no members to intersect."
class = "upstream-bug"
reason = "The empty set is a subset of every edge, so whether an empty edge is maximal is defined, and it does not change which other edges are; an exception for every network that has one leaves maximal unusable there. A SimplicialComplex can hold one (add_simplex([])). Found by the 2026-12-02 view-queries pass."
```

## Verdicts

65 entries ship: D40 reworded, D91 added.
