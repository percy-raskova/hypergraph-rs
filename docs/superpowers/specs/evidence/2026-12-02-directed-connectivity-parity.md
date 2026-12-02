# Register changes from the 2026-12-02 directed-connectivity pass

A pass that followed the view-queries pass. It lets a DiHypergraph be iterated, searched for its components and
cut down by `subhypergraph`, makes the connected functions raise XGI's errors on a network without nodes, and
adds D92 and D93. No entry is reworded or retired.

## What was wrong

- **`iter(D)` raised `XGIError("This attribute has not been set.")`** for a DiHypergraph. The class had no
  `__iter__`, so Python fell back to `D[0]`, `D[1]`, ..., which read network attributes. XGI's iterates the
  node ids. Every `for v in D` failed, XGI's own code over a DiHypergraph included.
- **The connected functions refused a DiHypergraph** (`TypeError`: not an instance of `Hypergraph`), and
  `connected_components(D)` raised the `XGIError` above. XGI's run its search over `H.nodes.neighbors`, which
  raises `IDNotFound("ID in not found")` for every node of a directed network (D40), so XGI has no answer.
- **`subhypergraph(D, ...)` refused a DiHypergraph** (`TypeError`). XGI's adds each kept edge by its members,
  which `DiHypergraph.add_edges_from` refuses with `ValueError("Invalid ebunch format")`.
- **A network without nodes**: `is_connected` returned `False` and `largest_connected_component` an empty set,
  where XGI's code raises `IndexError("list index out of range")` (`list(H.nodes)[0]`) and
  `ValueError("max() iterable argument is empty")`.
- **`reversed(view)`** raised `TypeError("... is not a sequence")`. XGI's views are `Mapping`s, whose
  `__reversed__` is `None`, so Python raises `TypeError("... object is not reversible")`.

## What changed

`DiHypergraph.__iter__` yields the node ids in the order added. The views get `Mapping.__reversed__` (`None`)
with XGI's other `Mapping` methods; the message names the type as Python spells it, `hypergraph_rs.NodeView`
here and `NodeView` in XGI.

`algorithms/connected.py` is XGI's code. A Hypergraph or SimplicialComplex is searched in the Rust core as
before, after raising XGI's error for a network without nodes; a DiHypergraph runs XGI's breadth-first search
over `D.nodes.neighbors`, which reads an edge's tail and head together (D40), so its components are the weakly
connected ones (D92). `largest_connected_hypergraph(D)` gives the DiHypergraph induced on the largest one, not
frozen, as XGI's `.copy()` of its subhypergraph intends (a copy of a frozen network stays frozen here, D13).

`core/globalviews.py` holds XGI's `subhypergraph`. A Hypergraph or SimplicialComplex goes to the Rust core as
before; a DiHypergraph runs XGI's code with each kept edge added by its tail and head (D93).

## Measured

In the repository's `.venv` (Python 3.14.6, `xgi==1.1`), against the library built with
`maturin develop --release`. `tests/ported/test_directed_connectivity_differential.py` (130 cases):

- `list(D)` equals XGI's on 40 random DiHypergraphs (one-sided and empty edges, isolated nodes).
- On the same 40, `is_connected`, `number_connected_components`, `largest_connected_component`,
  `connected_components` and `node_connected_component` (members and a missing node) give XGI's answers for
  the Hypergraph with the same nodes, in the same order, whose edges are the directed edges' members, and
  XGI's raise `IDNotFound` on the DiHypergraph itself. `largest_connected_hypergraph` gives the induced
  DiHypergraph, edges by tail and head, not frozen, and `in_place=True` leaves the same nodes.
- `subhypergraph` of a DiHypergraph keeps edges by tail and head, with attributes, network attributes and a
  frozen result; XGI's raises `ValueError("Invalid ebunch format")` whenever an edge is kept, and where none
  is, the two agree.
- The connected functions on a Hypergraph, SimplicialComplex and DiHypergraph without nodes raise XGI's errors.
- `reversed()` of each view of the three classes raises `TypeError(... object is not reversible)`.

### Ready-to-paste TOML

```toml
[[divergence]]
id = "D92"
api = "is_connected, connected_components, number_connected_components, largest_connected_component, node_connected_component and largest_connected_hypergraph for a DiHypergraph D"
ours = "XGI's code over D.nodes.neighbors (D40), which reads an edge's tail and head together, so the components are the weakly connected ones: DiHypergraph([([1, 2], [3]), ([3], [4]), ([5], [6])]) with node 9 added has the components {1, 2, 3, 4}, {5, 6} and {9}, and is_connected is False. largest_connected_hypergraph gives the DiHypergraph induced on the largest component, each edge by its tail and head, not frozen. With no nodes they raise as XGI's code does."
xgi = "For a DiHypergraph with a node, each raises IDNotFound('ID in not found'), from D.nodes.neighbors (D40)."
class = "upstream-bug"
reason = "XGI's connected functions are written for any network and search H.nodes.neighbors; over neighbors that read a directed edge's tail and head together, XGI's own code finds the weakly connected components, the components of a directed network when the direction of its edges is not followed. Found by the 2026-12-02 directed-connectivity pass."
[[divergence]]
id = "D93"
api = "subhypergraph(D, nodes=None, edges=None, keep_isolates=True) for a DiHypergraph D"
ours = "XGI's code, with each kept edge added by its tail and head (D.edges.dimembers): an edge in edges whose tail and head lie in nodes is kept with its id and attributes, and the result is a frozen DiHypergraph with D's network attributes. For D = DiHypergraph([([1, 2], [3]), ([3], [4])]), subhypergraph(D, nodes=[1, 2, 3]) has the one edge 0, ({1, 2}, {3})."
xgi = "Each kept edge is added by its members (D.edges.members), which DiHypergraph.add_edges_from refuses: ValueError('Invalid ebunch format') whenever an edge is kept. It works only when none is."
class = "upstream-bug"
reason = "A part of a directed network is a directed network: its edges keep their tails and heads, which XGI's own DiHypergraph.add_edges_from takes as a (tail, head) pair. Found by the 2026-12-02 directed-connectivity pass."
```

## Verdicts

67 entries ship: D92 and D93 added.
