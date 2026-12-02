# Register changes from the 2026-12-02 internal-dicts pass

A pass that followed the register review, which left D27 to a pass of its own. It makes a network's internal
mappings, `_node`, `_edge`, `_node_attr` and `_edge_attr`, live mappings over the network, and reads XGI's
`add_edges_from` formats as XGI does. It rewords D27 and adds D96 and D97.

## What was wrong

- **Each internal mapping was rebuilt on every access.** `H._edge` built a dict of every edge's members, so
  `H._edge[e]`, the fastest way to an edge in XGI and common in code written against it, cost the whole
  network: 3.4 ms per lookup on a network of 4,000 edges, where XGI's takes 0.08 µs. A loop over the edges
  that reads each one was quadratic.
- **A write to them was lost.** `H._edge[2] = set()` changed a throwaway dict, `del H._node["test"]` raised
  nothing, and `H._edge[None] = ...` was not refused. XGI's `test_iddict` and `test_cleanup_empties` were
  excluded for it.
- **`add_edges_from` read some first items differently from XGI.** A second element that is not hashable is
  attributes in XGI, which may be a list of pairs (`((1, 2), [("w", 1)])`); the library read it as an id. The
  attributes of formats 3 and 4 had to be a dict, where XGI takes anything `dict.update` takes, with Python's
  error for anything else. A first item with a str first member and no format raised `"Invalid ebunch format"`
  where XGI raises `"Members cannot be specified as a string"`. The same held for `DiHypergraph.add_edges_from`
  and `SimplicialComplex.add_simplices_from`.

## What changed

The four getters return mappings over the network (`hypergraph_rs.core._netdicts`, a `MutableMapping`).
A lookup reads one node or edge from the core and raises `IDDict`'s errors; iteration and length follow
`H.nodes` and `H.edges`; `copy()`, `items()`, `values()` and comparison build the whole mapping in one call into
Rust. A write goes through the network's methods: `_edge[e] = members` adds the edge `e`, or adds and removes
members of the edge `e` in place, keeping its position and attributes; `_node[n] = edges` sets `n`'s
memberships; `del` removes the node (its edges stay) or the edge; `_node_attr[n] = d` makes `d` the node's
attribute dict. A `SimplicialComplex` refuses a write that would change a simplex's members, which would leave
it open. `None` and unhashable ids get `IDDict`'s errors. The constructors, `add_edges_from`,
`add_simplices_from`, `to_hypergraph`, `to_dihypergraph` and `to_simplicial_complex` read an internal mapping
as the dict it is in XGI, and `dual_dict` takes any mapping, as XGI's `.items()` does.

`add_edges_from` (all three classes) now tells formats 2 and 3 apart by `isinstance(second, Hashable)`, as
XGI does, reads an edge's attributes with `dict.update`, before the edge is added, and raises XGI's error for
a str first member with no format.

## Measured

In the repository's `.venv` (Python 3.14.6, `xgi==1.1`), against the library built with
`maturin develop --release`. `tests/ported/test_internal_dicts_differential.py`:

- On 20 random networks of each class (int, str and tuple ids, node and edge attributes), each of the four
  mappings holds XGI's keys in XGI's order and XGI's values, sets, frozensets or `{"in", "out"}` records;
  the attribute dicts are plain dicts where XGI's are `IDDict`s (D96).
- A missing id raises `IDNotFound("ID missing not found")`, an unhashable one Python's error, on all four
  mappings of all three classes, as in XGI. A write of `None` raises `XGIError("None cannot be a node or
  edge")`, of an unhashable id `TypeError("ID [0, 1, 2] not a valid type")`.
- After `H._edge[2] = set(); H._edge[0] = {1, 5}; H._edge[7] = {4, 9}` on `Hypergraph([[1, 2, 3], [3, 4]])`,
  `H._edge` equals XGI's; the library's `H._node` is the dual of it, where XGI's still lists node 2 in edge 0
  and has no node 5 or 9.
- XGI's `utils/test_utilities.py::test_iddict` and `core/test_hypergraph.py::test_cleanup_empties` pass;
  their exclusions are removed.
- On 12 first items, `add_edges_from` and `add_simplices_from` give XGI's network, attributes or error; on
  the 3 that fit no format XGI fails on a variable it never set or an index past the item (D97).
- On a network of 4,000 edges of 4 nodes, `H._edge[e]` takes 1.6 µs and `H._node_attr[n]` 1.0 µs (XGI: 0.08
  and 0.09 µs); `H._edge.copy()` takes 3.6 ms (XGI: 0.08 ms). Before this pass each lookup took 3.4 ms.

### Ready-to-paste TOML

```toml
[[divergence]]
id = "D27"
api = "Hypergraph._node / _edge / _node_attr / _edge_attr, and the same on DiHypergraph and SimplicialComplex"
ours = "Live mappings over the network (a collections.abc.MutableMapping, not a dict). A lookup reads one id and raises IDDict's errors; iteration follows H.nodes or H.edges. A write goes through the network's methods, so the network stays consistent: H._edge[e] = members adds the edge e or changes its members in place, H._node[n] = edges sets the edges n belongs to, del removes the node (its edges stay) or the edge, and H._node_attr[n] = d makes d the node's attribute dict; deleting an attribute dict raises TypeError, and a SimplicialComplex refuses a write that changes a simplex's members. A member set read is a new set, so H._edge[e].add(9) changes nothing. isinstance(H._edge, dict) and H._edge is H._edge are False; a copy is a plain dict, and the constructors and the bulk adds read a mapping as the dict it is in XGI."
xgi = "The network's own IDDicts: a write changes that dict and nothing else, so H._edge[7] = {4, 9} leaves 4 and 9 out of H._node, del H._node[n] leaves n in its edges, and H._edge[e].add(9) adds 9 to the edge e alone, 9 being no node."
class = "divergence"
reason = "The network lives in the Rust core, and a dict beside it would be a second copy to keep in step. A mapping over the core reads one id in about 1.6 microseconds (XGI's dict about 0.08), where the library rebuilt the whole dict on each access before the 2026-12-02 internal-dicts pass (3.4 ms per lookup on 4,000 edges), and its writes keep every member a node. XGI's own test_iddict and test_cleanup_empties pass."

[[divergence]]
id = "D96"
api = "The attribute dicts: H.nodes[n], H.edges[e], H._node_attr[n] and H._edge_attr[e] on all three classes"
ours = "Plain dicts: a missing attribute raises KeyError('color'), and any hashable, None among them, can name an attribute."
xgi = "IDDicts, XGI's dict of node and edge ids: a missing attribute raises IDNotFound('ID color not found'), which is a KeyError, and H.nodes[n][None] = 1 raises XGIError('None cannot be a node or edge')."
class = "upstream-bug"
reason = "An attribute name is not an id. IDDict's checks are for the ids of nodes and edges, and XGI uses the class as its attribute dict factory, so a missing attribute is reported as a missing id. except KeyError catches both. Found by the 2026-12-02 internal-dicts pass, which compared the mappings' value types."

[[divergence]]
id = "D97"
api = "Hypergraph.add_edges_from, DiHypergraph.add_edges_from, SimplicialComplex.add_simplices_from and the constructors, when the first item fits none of XGI's formats"
ours = "'Invalid ebunch format': XGIError for a Hypergraph, ValueError for a DiHypergraph and a SimplicialComplex, as each class refuses other bunches. Hypergraph().add_edges_from([[(1,), 2, 3, 4]]) and DiHypergraph().add_edges_from([(([1], [2]),)]) raise it. DiHypergraph({0: {'in': {1}, 'out': {2}}}) raises TypeError('Directed edge must be a list or tuple!')."
xgi = "No format flag is set and the loop reads a variable it never assigned: UnboundLocalError(\"cannot access local variable 'idx' where it is not associated with a value\"), with 'members' for a SimplicialComplex. A DiHypergraph's first item of one element raises IndexError('list index out of range'), and a dict of its own {'in': ..., 'out': ...} records KeyError(0)."
class = "upstream-bug"
reason = "An UnboundLocalError, an IndexError or a KeyError(0) names XGI's internals, not what is wrong with the input. Found by the 2026-12-02 internal-dicts pass, which made every other first item read as XGI reads it."
```

## Verdicts

68 entries ship: D27 reworded; D96 and D97 added.
