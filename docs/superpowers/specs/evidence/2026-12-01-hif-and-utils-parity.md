# Register changes from the 2026-12-01 HIF and utilities pass

The parity audit's fifth batch: HIF, the utilities that were still deferred, and the details a differential
test turns up around them. Before it, `to_hif_dict`, `from_hif_dict`, `write_hif_collection` and
`read_hif_collection` were deferred stubs, and `write_hif` and `read_hif` were Rust functions that took only a
`Hypergraph`: a `DiHypergraph` raised `TypeError`, a `SimplicialComplex` was written as `"undirected"`, and a
`str` id that looked like an integer came back as an `int`. `geometric`, `Hypergraph.update` and
`update_uid_counter` were deferred. The views had Python's default `repr`.

Now the HIF functions are ported from XGI 1.1 in Python (`hypergraph_rs/convert/hif_dict.py`,
`hypergraph_rs/readwrite/hif.py`) over the library's network classes, and read and write files through
xopen's handling in Rust (`_read_text`, `_write_text`). Ids keep their JSON types.

Measured in the repository's `.venv` (Python 3.14.6, `xgi==1.1`) against the library built with
`maturin develop --release`, each probe run on both libraries side by side.
`tests/ported/test_hif_and_utils_differential.py` repeats the comparisons on random hypergraphs, simplicial
complexes and directed hypergraphs, with integer and string ids, attributes (NaN and nested dicts among them),
isolated nodes and empty edges (483 cases), under `PYTHONHASHSEED` 0, 1, 42 and random.

## Fixes with no register entry

Each of these now agrees with XGI.

- **HIF for all three classes.** `to_hif_dict` and `write_hif` write a `SimplicialComplex` as `"asc"` and a
  `DiHypergraph` as `"directed"` (head and tail); `from_hif_dict` and `read_hif` read all three types, cast ids
  through `nodetype` and `edgetype` as XGI does (a `ValueError` becomes XGI's `TypeError`), and keep the network
  attributes. `write_hif_collection` and `read_hif_collection` take a list or a dict, as XGI's do. The records
  are XGI's, `"attrs"` before the id and no `"attrs"` key without attributes; their order is D61.
- **`Hypergraph.update(edges=None, nodes=None)`**, `utils.update_uid_counter(H, idx)` and `utils.geometric` are
  bound (D41, D62). `utils.IDDict` is XGI's.
- **View `repr` and `str`.** `repr(H.nodes)` is `NodeView((1, 2, 'a'))` and `str(H.nodes)` is `[1, 2, 'a']`,
  for every node and edge view of the three classes, filtered views included.
- **`H.dual()` orders its nodes as XGI.** XGI adds the dual's nodes, and each dual edge's members, by walking
  each node's memberships as a Python set; the library walked them in edge order, so for integer edge ids at or
  above the set's table size (`{0, 11, 4, 7}`) the order differed. The binding now gives the core the set's
  order (`Hypergraph::dual_by`); in Rust, `Hypergraph::dual` orders the memberships by edge position.
- **Missing-id messages (D2 retired).** A missing id is worded as the XGI code path that meets it words it,
  with the id as `str()` prints it: `IDNotFound("ID x not found")` for `remove_node`, `remove_edge`,
  `memberships` and `neighbors`; `"The ID x is not in this view"` for `H.nodes[x]` and `H.edges[x]`;
  `'ID "x" not in this view'` for `members`, `dimembers`, `head`, `tail` and the stats;
  `"IDs {'x'} not in the hypergraph"` for `H.nodes(bunch)`. `remove_node_from_edge`, `remove_edges_from` and
  `remove_nodes_from` quoted a `str` id with `repr()`. `double_edge_swap` with a node outside its edge raises
  XGI's `IDNotFound("One of the nodes specified doesn't belong to the specified edge.")`.
- **Edge ids and the automatic ids after them (D3 and D4 retired).** An edge id advances the counter exactly
  when XGI's `update_uid_counter` advances it: an id equal to an integer does (an `int`, a `bool`, a NumPy
  integer, an integral `float`), a `str` never does. The binding gave a `bool`, a NumPy integer or an integral
  `float` a core key of its own, so the next automatic id could equal it and be hidden behind it:
  `H.add_edge([1], idx=np.int64(0)); H.add_edge([2])` listed one edge and counted two. A numeric `str` (`"5"`,
  `"05"`, `"+5"`) advanced the counter. `PyIdMap::canonical` now gives an id equal to the integer `k` the key
  `k`, and a numeric `str` a key that does not parse as one.
- **An id that is not equal to itself** (a NaN) is found again: the id map checks identity before equality, as
  a dict lookup does.
- **The edgelist and bipartite readers build what XGI builds from the cast ids.** Two file ids cast to one id
  (`"1"` and `"01"` through `int`) gave two nodes with the same id; they are one node, and two edges cast to one
  id are one edge holding the members of both. `read_bipartite_edgelist` without `edgetype` (`str` edge ids)
  left `_edge_uid` past the largest numeric one; XGI leaves it at 0. `read_edgelist` adds each line's new nodes in
  the order of the line's Python set, as XGI's `H.add_edge(line)` does; it added them in file order. A failed cast
  raises XGI's message (`"Failed to convert nodes to type <class 'int'>."`, `"Failed to convert the node with ID
  x to type ..."`).

## Verdicts

51 entries ship: 5 new (D61 to D65), 3 reworded (D5, D23, D41), 3 retired (D2, D3, D4).

- **D2**, retired. Missing-id messages print the id with `str()`, as XGI's f-strings do (above).
- **D3** and **D4**, retired. Edge ids advance the counter as in XGI (above).
- **D5**, reworded. `to_bipartite_edgelist` lists each edge's members in the order the network holds them for
  all three classes, not only for a `DiHypergraph`: the pass found the undirected difference in 4 of 15 random
  hypergraphs and 13 of 15 random complexes.
- **D23**, reworded. NaN and infinity are stored as `None`, so `to_hif_dict(H, convert_nans=False)` gives `None`
  where XGI gives `nan`.
- **D41**, reworded. `update_uid_counter` is bound; it only raises the counter. An id past 2**64 - 1 leaves the
  counter where it is.
- **D61**, new. HIF node and edge records come in the network's order; XGI's come in the order of a Python set.
- **D62**, new, upstream-bug. `geometric` refuses a p outside [0, 1], is exact for a tiny p, and draws again on
  r = 0.
- **D63**, new, upstream-bug. An unknown `network-type` raises `XGIError`; XGI fails with `UnboundLocalError`.
- **D64**, new, upstream-bug. `add_edges_from` with ids (and `dual`, `update`) advances the counter past every
  integer id; XGI advances it from the last id only, so its next automatic id can land on an existing edge and
  overwrite its members while the old members still list the edge.
- **D65**, new, upstream-bug. An edge id `float()` refuses (a frozenset, a complex number, an object) or that
  does not compare with an `int` (`bytes`): the library accepts it; XGI adds the edge, then raises `TypeError`.

### Ready-to-paste TOML

```toml
[[divergence]]
id = "D5"
api = "to_bipartite_edgelist(H) for a Hypergraph, SimplicialComplex or DiHypergraph"
ours = "Each edge's members in the order the network holds them: Hypergraph([[3, 1, 2]]) gives [(3, 0), (1, 0), (2, 0)]. For a network built from lists (the constructor, add_edges_from) that is the order given, the same at every PYTHONHASHSEED."
xgi = "Each edge's members in the iteration order of its member set: [(1, 0), (2, 0), (3, 0)]. For str ids that order changes with PYTHONHASHSEED."
class = "divergence"
reason = "As D45: the incidences are a set, so both lists describe the same network, and the library's comes out the same from run to run for a network built from lists. to_hif_dict's incidences follow it (D61). The first measurement saw the difference for a DiHypergraph only; the 2026-12-01 HIF pass found it in 4 of 15 random hypergraphs and 13 of 15 random simplicial complexes."

[[divergence]]
id = "D23"
api = "attribute VALUE and KEY channel on add_node / add_edge / set_node_attributes / set_edge_attributes (all classes)"
ours = "serde_json-typed: a set or custom object raises TypeError('... is not JSON-serializable'); a tuple round-trips as a list; NaN, inf and -inf come back as None; a non-str key is coerced to str (1 -> '1'); keys come back sorted (BTreeMap)."
xgi = "Stores arbitrary Python objects verbatim; tuple stays tuple; NaN and inf stay floats; int keys stay int; insertion order preserved."
class = "divergence"
reason = "Declared deviation (pyid.rs, py_any_to_json). Root cause shared with D31; reachable from every ordinary attribute entry point, not just merge_duplicate_edges. JSON has no NaN or infinity, so to_hif_dict(H, convert_nans=False) gives None where XGI gives nan; with convert_nans=True, as write_hif writes, both give None. NaN and infinity added by the 2026-12-01 HIF pass."

[[divergence]]
id = "D41"
api = "Hypergraph._edge_uid / DiHypergraph._edge_uid / SimplicialComplex._edge_uid"
ours = "Read-only: assigning raises AttributeError (\"attribute '_edge_uid' ... is not writable\"). Reading gives the next auto id, as in XGI, and it survives copy, pickle and removal. utils.update_uid_counter(H, idx) raises it as XGI's does; an idx past 2**64 - 1 raises OverflowError, and an edge id past 2**64 - 1 leaves the counter where it is."
xgi = "A plain int attribute: H._edge_uid = 7 succeeds and the next auto id is 7. utils.update_uid_counter writes it, to any int: after add_edge([1], idx=10**20) it is 10**20 + 1."
class = "binding-gap"
reason = "The counter lives in the Rust core as a u64 and only rises; a binding setter that can lower it would let an auto id collide with an existing one. update_uid_counter only raises it, so the 2026-12-01 HIF pass bound it."

[[divergence]]
id = "D61"
api = "to_hif_dict / write_hif / write_hif_collection: the order of the node and edge records"
ours = "The node records (isolated nodes and nodes with attributes) in H.nodes order and the edge records (empty edges and edges with attributes) in H.edges order: the same file for the same network in every run. The incidences come as to_bipartite_edgelist gives them (D5)."
xgi = "The node and edge records in the order of a Python set (isolates.union(nodes_with_attrs)), which for str ids changes with PYTHONHASHSEED."
class = "divergence"
reason = "The records are the same, and each library reads either file into the network the other reads it into. Following the network's order makes the file reproducible, as D45 does for edgelists. Found by the 2026-12-01 HIF pass."

[[divergence]]
id = "D62"
api = "utils.geometric(p, rng)"
ours = "A p outside [0, 1], or NaN, raises ValueError('p must be in [0, 1], got 1.5.'). The denominator is log1p(-p), exact for a small p: geometric(1e-18) is a finite count. A draw of r = 0, which has no logarithm, is drawn again. Otherwise the draws are XGI's."
xgi = "ceil(log(r) / log(1 - p)) with ValueError read as p = 1 and ZeroDivisionError as p = 0: p = 1.5 and p = NaN give 1, p = -0.5 a count below 1; log(1 - p) is 0 below p = 1.1e-16, so a tiny p gives inf; r = 0 gives 1."
class = "upstream-bug"
reason = "XGI's docstring asks for p in [0, 1] and returns the number of trials up to the first success, which is at least 1 and finite for p > 0. Found by the 2026-12-01 HIF pass."

[[divergence]]
id = "D63"
api = "from_hif_dict / read_hif with a network-type other than 'undirected', 'directed' and 'asc'"
ours = "XGIError(\"Unknown network-type 'hyper': it must be one of 'undirected', 'directed', 'asc'.\")"
xgi = "UnboundLocalError(\"cannot access local variable 'H' where it is not associated with a value\"): no branch creates the network."
class = "upstream-bug"
reason = "XGI's if/elif has no else, so the error names a local variable instead of the bad value. Found by the 2026-12-01 HIF pass."

[[divergence]]
id = "D64"
api = "add_edges_from with ids (formats 2 and 4), and dual() and update(edges=...), which go through it"
ours = "Every integer id advances the counter past it: add_edges_from([([0], 0), ([3], 3), ([2, 3], 2), ([1, 2], 1)]) leaves _edge_uid at 4, and the next add_edge([9]) gets id 4."
xgi = "update_uid_counter is called once, with the last id: the same call leaves _edge_uid at 2, and add_edge([9]) gets id 2, which exists. add_edge does not check an automatic id, so edge 2's members become {9} while nodes 2 and 3 still list edge 2."
class = "upstream-bug"
reason = "XGI calls update_uid_counter in the StopIteration branch of its loop, after the last edge, so only the last id counts. The counter exists so that an automatic id is new; the library keeps it past every id, as XGI's add_edge and add_node_to_edge do. Found by the 2026-12-01 HIF pass."

[[divergence]]
id = "D65"
api = "An edge id that float() refuses (a frozenset, a complex number, an object) or that cannot be compared with an int (bytes), given to add_edge, add_edges_from, add_node_to_edge, DiHypergraph.add_edge or SimplicialComplex.add_simplex"
ours = "Accepted like any hashable id: H.add_edge([1], idx=frozenset({1})) adds the edge and leaves _edge_uid at 0."
xgi = "update_uid_counter raises TypeError (\"float() argument must be a string or a real number, not 'frozenset'\"; \"'<=' not supported between instances of 'int' and 'bytes'\") after the edge is added, so the call fails and the edge is there. In add_edges_from only the last id is checked (D64)."
class = "upstream-bug"
reason = "XGI documents an edge id as any hashable, and update_uid_counter skips the ids that cannot be integers by type (str, tuple) but not these. Found by the 2026-12-01 HIF pass."
```
