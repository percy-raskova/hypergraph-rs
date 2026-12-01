# Register changes from the 2026-12-01 convert pass

The parity audit's sixth batch: the rest of XGI's `convert` module, the class constructors that go through it,
the two empty constructors XGI writes in Python, and the views' dict-like methods. Before it,
`to_hypergraph`, `to_dihypergraph`, `to_simplicial_complex`, `from_incidence_matrix`, `to_incidence_matrix`,
`to_line_graph`, `to_encapsulation_dag`, `empirical_subsets_filter`, `from_simplex_dict`, `from_max_simplices`,
`k_skeleton`, the pandas pair, `empty_dihypergraph` and `empty_simplicial_complex` were deferred stubs. The
constructors read lists, dicts and networks of their own kind, and refused anything else with
`XGIError("could not interpret data as a hypergraph")`. The views had none of `keys`, `items`, `values`, `get`
or `isdisjoint`, and their `==` and set operators were the library's own.

Now the conversions are XGI 1.1's Python, ported in `hypergraph_rs/convert/` over the library's network
classes and its Rust bindings, and the constructors hand them whatever they cannot read themselves. pandas and
networkx stay optional: the core install is numpy and scipy, as before, with the extras `pandas` and
`networkx`.

Measured in the repository's `.venv` (Python 3.14.6, `xgi==1.1`, numpy 2.5.5, scipy 1.18.1, pandas 3.1.1,
networkx 3.7) against the library built with `maturin develop --release`, each probe run on both libraries
side by side. `tests/ported/test_convert_differential.py` repeats the comparisons on random hypergraphs,
simplicial complexes and directed hypergraphs, with integer and string ids, attributes and isolated nodes, and
on every input type and `create_using` form (1,074 cases), under `PYTHONHASHSEED` 0, 1, 42 and random. XGI's
own tests of the module (`tests/ported/convert/`, the constructor tests and the empty-constructor tests) are no
longer excluded, and all 114 pass.

## Fixes with no register entry

Each of these now agrees with XGI.

- **The views are a `Mapping` and a `Set`, as XGI's `IDView` is.** `keys`, `items`, `values`, `get`,
  `isdisjoint`, the comparisons `<=`, `<`, `>=`, `>` and the operators `&`, `|`, `-`, `^` (each side any
  iterable) are the standard library's own methods, set on the Rust view classes with XGI's `_from_iterable`,
  so a result is a view of the network over the ids it gives, in the network's order, and a foreign id raises
  `IDNotFound("IDs {'x'} not in the hypergraph")`. `==` compares ids and attributes (`Mapping.__eq__`), so
  `H.nodes == {1: {}, 2: {}}` holds; a view is unhashable. The classes are registered as `Mapping` and `Set`.
  30 entries of `compat/method_gaps.toml` are closed.
- **A view's sets iterate in XGI's order.** XGI's `members` and `memberships` hand out a copy of the stored set,
  and a copy is built at once, so for string ids its iteration order can differ from the stored set's. The
  library built its sets one member at a time and handed them out as they were: for an edge of more than four
  string members the two orders could differ, and so did the face ids of `SimplicialComplex(H)`, which numbers
  faces in that order (the SimplicialComplex pass compared edges of up to four members). The views now copy
  too, and the order matched XGI's under every hash seed tried, for edges built by the constructor,
  `add_edge`, `add_edges_from` (lists and dicts) and `add_node_to_edge`.
- **The constructors read what `to_hypergraph` and the others read.** `Hypergraph(D)` for a `DiHypergraph`
  (each edge the union of its tail and head, network attributes kept), `Hypergraph(I)` for an incidence matrix
  in any of XGI's ten array types, and `Hypergraph(df)` and `SimplicialComplex(df)` for a DataFrame. Anything
  else raises XGI's `XGIError("Input data has unsupported type.")`, and `SimplicialComplex(I)` XGI's
  `"Not implemented: construction of a SimplicialComplex from incidence matrix"`. XGI imports pandas before it
  refuses a type; the library does not, so `Hypergraph(1)` raises `XGIError` without pandas installed.
- **`cut_to_order` is XGI's code.** The bound Rust version returned a `Hypergraph` for a `SimplicialComplex`, so
  `k_skeleton` did too, and said `"order 5 exceeds the maximum edge order 2"` where XGI says `"The order must be
  less than or equal to 2"`. It keeps the class now. As in XGI, an empty network fails with `TypeError`, since
  its `max_edge_order` is None; it raised `XGIError` before.
- **`empty_dihypergraph` and `empty_simplicial_complex`** are XGI's, over XGI's `_empty_network`, which clears
  an instance and calls a class. XGI tells the two apart by `hasattr(create_using, "_node")`; the library's
  `_node` is a property, which a class has too, so the port asks for an instance first.
- **`to_line_graph`, `to_encapsulation_dag`, `empirical_subsets_filter`, `from_simplex_dict`,
  `from_max_simplices`, `k_skeleton` and `to_incidence_matrix`** give XGI's results, in XGI's order, including
  the line graph's weights for every `s` and the three encapsulation subset types. `to_line_graph` reads
  `H._edge` and `H._node` once each, since each read copies the network's sets.
- **Optional dependencies.** Without pandas, `to_bipartite_pandas_dataframe` raises `XGIError` saying pandas is
  needed; without networkx, so do `to_line_graph` and `to_encapsulation_dag`, as `to_graph` and the bipartite
  graph pair already did.

## Verdicts

55 entries ship: 4 new (D66 to D69), 4 reworded (D5, D47, D55, D64).

- **D5**, reworded. `to_bipartite_pandas_dataframe` lists each node's edges in the network's edge order, as
  `to_bipartite_edgelist` lists members; XGI follows the membership set.
- **D47**, reworded, upstream-bug. `from_incidence_matrix` and the constructors read the matrix as
  `read_incidence_matrix` already did: by value, row i as node i and column j as edge j. A row of zeros is an
  isolated node, a zero entry is no incidence whether stored or not, and every storage format of one matrix
  gives one network. XGI walks the stored entries: it drops isolated nodes, counts a stored zero (and duplicate
  entries that cancel) as an incidence, and orders nodes and edges by the format.
- **D55**, reworded. `to_simplicial_complex(H)` keeps H's network attributes, as `SimplicialComplex(H)` does.
- **D64**, reworded. `from_hyperedge_dict`, and a dict given to `Hypergraph` or `to_hypergraph`, go through
  `add_edges_from` with `(members, id)` pairs, so their counter follows D64.
- **D66**, new, upstream-bug. `to_hypergraph`, `to_dihypergraph` and `to_simplicial_complex` return the network
  they fill; XGI returns None for an incidence matrix and whenever `create_using` is an instance of the class.
- **D67**, new, upstream-bug. A `SimplicialComplex` filled from a DataFrame keeps the edge column's ids; XGI
  numbers the simplices from 0 on that path only.
- **D68**, new, upstream-bug. `to_dihypergraph` reads a list or a dict into a `DiHypergraph`; XGI builds an
  undirected `Hypergraph` from it.
- **D69**, new, upstream-bug. `max_edge_order` and `cut_to_order` refuse a `DiHypergraph`; XGI's answer reads
  each edge's `{in, out}` record as a two-member edge.

Found and left for a later batch: `DiHypergraph(data)` for a list that is not of `(tail, head)` pairs raises
`XGIError` (`[[1, 2, 3]]`) or `TypeError("object of type 'int' has no len()")` (`[1]`) where XGI raises
`ValueError("Invalid ebunch format")` and `TypeError("'int' object is not iterable")`; `add_edges_from` with an
unhashable member words its `TypeError` differently from XGI (`"unhashable type: 'list'"` against `"object is not
iterable"`); and the directed views still build their sets their own way.

### Ready-to-paste TOML

```toml
[[divergence]]
id = "D5"
api = "to_bipartite_edgelist(H) for a Hypergraph, SimplicialComplex or DiHypergraph, and to_bipartite_pandas_dataframe(H)"
ours = "Each edge's members in the order the network holds them: Hypergraph([[3, 1, 2]]) gives [(3, 0), (1, 0), (2, 0)]. For a network built from lists (the constructor, add_edges_from) that is the order given, the same at every PYTHONHASHSEED. to_bipartite_pandas_dataframe goes node by node in H.nodes order, each node's edges in H.edges order: Hypergraph({'x': [1, 2], 'y': [2, 3], 'z': [1, 2, 3]}) starts with the rows [1, 'x'], [1, 'z']."
xgi = "Each edge's members in the iteration order of its member set: [(1, 0), (2, 0), (3, 0)]. For str ids that order changes with PYTHONHASHSEED. to_bipartite_pandas_dataframe goes node by node, each node's edges in the order of its membership set: the same hypergraph starts with [1, 'z'], [1, 'x'] under PYTHONHASHSEED=2 and with [1, 'x'], [1, 'z'] under PYTHONHASHSEED=0."
class = "divergence"
reason = "As D45: the incidences are a set, so both lists describe the same network, and the library's comes out the same from run to run for a network built from lists. to_hif_dict's incidences follow it (D61). The first measurement saw the difference for a DiHypergraph only; the 2026-12-01 HIF pass found it in 4 of 15 random hypergraphs and 13 of 15 random simplicial complexes, and the 2026-12-01 convert pass ported to_bipartite_pandas_dataframe, which follows it."

[[divergence]]
id = "D47"
api = "from_incidence_matrix(I), Hypergraph(I) and to_hypergraph(I) for an incidence matrix I, and read_incidence_matrix: rows of zeros, zero entries, and the order of the nodes and edges"
ours = "The matrix is read by value in index order: row i is node i and column j is edge j, an all-zero row is an isolated node, and an entry equal to zero is no incidence, stored or not (an explicit zero in a sparse matrix, or duplicate entries that sum to zero). Every storage format of one matrix gives one network, and incidence_matrix(from_incidence_matrix(I)) is I for a 0/1 matrix with at least one column and no column of zeros. A hypergraph with nodes [0, 1, 2, 3] (3 isolated) written by write_incidence_matrix reads back with nodes [0, 1, 2, 3]; the matrix [[0, 1], [1, 0]] gives edges [0, 1]."
xgi = "from_incidence_matrix adds node-edge pairs in the stored order of the matrix's entries (scipy coo_array), so an all-zero row gives no node, a stored zero is an incidence, and the order follows the format: the same file reads back with nodes [0, 1, 2]; [[0, 1], [1, 0]] gives edges [1, 0]; [[0, 1, 1], [1, 1, 0], [1, 0, 0], [0, 0, 1]] gives nodes [1, 2, 0, 3] as a CSC matrix and [0, 1, 2, 3] as a CSR one; a CSR matrix that stores a 0 at (1, 0) puts node 1 in edge 0."
class = "upstream-bug"
reason = "XGI's docstring says the rows specify nodes and the columns edges, and its own incidence_matrix writes an isolated node as a row of zeros, so from_incidence_matrix(incidence_matrix(H)) loses isolated nodes and can reorder the edges; a zero entry is not an incidence. The memberships of every nonzero entry agree. Since the 2026-11-30 signature-parity pass the library also raises ValueError for a cell that is not a number or a ragged row, as numpy.loadtxt does; it used to read such a cell as 0. The 2026-12-01 convert pass ported from_incidence_matrix and extended the entry to it and to the constructors."

[[divergence]]
id = "D55"
api = "SimplicialComplex(H) and to_simplicial_complex(H) for a Hypergraph H with network attributes"
ours = "The complex gets H's network attributes, as Hypergraph(H), Hypergraph(S), DiHypergraph(D) and SimplicialComplex(S) get theirs in both libraries: SimplicialComplex(Hypergraph([[1, 2]], name='h'))['name'] and to_simplicial_complex(Hypergraph([[1, 2]], name='h'))['name'] are 'h'."
xgi = "No network attribute: to_simplicial_complex copies _net_attr from another complex but not from a hypergraph, so the same lookups raise XGIError('This attribute has not been set.')."
class = "divergence"
reason = "The one conversion of the five that leaves the attributes behind; the library keeps them in all five. A keyword attribute wins over a copied one in both. Found by the 2026-12-01 SimplicialComplex pass; the 2026-12-01 convert pass ported to_simplicial_complex, which follows it."

[[divergence]]
id = "D64"
api = "add_edges_from with ids (formats 2 and 4), and what goes through it: dual(), update(edges=...), from_hyperedge_dict, and a dict given to Hypergraph or to_hypergraph"
ours = "Every integer id advances the counter past it: add_edges_from([([0], 0), ([3], 3), ([2, 3], 2), ([1, 2], 1)]) leaves _edge_uid at 4, and the next add_edge([9]) gets id 4. Hypergraph({'e': [1, 2], 7: [2, 3], 'f': ['x']}) leaves it at 8."
xgi = "update_uid_counter is called once, with the last id: the same call leaves _edge_uid at 2, and add_edge([9]) gets id 2, which exists. add_edge does not check an automatic id, so edge 2's members become {9} while nodes 2 and 3 still list edge 2. The dict leaves it at 0, its last id being a str."
class = "upstream-bug"
reason = "XGI calls update_uid_counter in the StopIteration branch of its loop, after the last edge, so only the last id counts. The counter exists so that an automatic id is new; the library keeps it past every id, as XGI's add_edge and add_node_to_edge do. Found by the 2026-12-01 HIF pass; the 2026-12-01 convert pass found it in from_hyperedge_dict, which hands add_edges_from (members, id) pairs."

[[divergence]]
id = "D66"
api = "to_hypergraph, to_dihypergraph and to_simplicial_complex: the return value"
ours = "Each returns the network it fills: to_hypergraph(numpy.array([[1, 0], [1, 1]])) is a Hypergraph with 2 nodes and 2 edges, and to_hypergraph([[1, 2]], create_using=H) returns H."
xgi = "Some branches fill the network and return None: to_hypergraph for every incidence matrix, and for a list, a dict or a DataFrame when create_using is a Hypergraph instance; to_dihypergraph for a DiHypergraph, a list or a dict when create_using is a DiHypergraph instance; to_simplicial_complex for a list, a dict or a DataFrame when create_using is a SimplicialComplex instance. The class constructors, which pass themselves as create_using, ignore the return value."
class = "upstream-bug"
reason = "Each function documents the network it returns; the missing returns are fall-throughs of XGI's if/elif chains. Code that ignores the return value sees no difference. Found by the 2026-12-01 convert pass."

[[divergence]]
id = "D67"
api = "from_bipartite_pandas_dataframe(df, create_using) with a SimplicialComplex, and SimplicialComplex(df) and to_simplicial_complex(df, create_using) for a DataFrame df"
ours = "Each simplex keeps its id from the edge column, as an edge of a Hypergraph does, and the complex is the one from_simplex_dict builds from {edge id: members}: SimplicialComplex(pandas.DataFrame([[1, 'a'], [2, 'a'], [2, 'b'], [3, 'b']])) has the simplices 'a' and 'b'."
xgi = "The simplices are numbered from 0 in the order of the edge column, the column's ids dropped: the same complex has the simplices 0 and 1. to_simplicial_complex(df) without create_using reads df into a Hypergraph first, and keeps them."
class = "upstream-bug"
reason = "The edge column names the edges. XGI keeps the names when it reads the DataFrame into a Hypergraph and when to_simplicial_complex(df) converts that hypergraph, so one DataFrame gave two complexes depending on the path. Found by the 2026-12-01 convert pass."

[[divergence]]
id = "D68"
api = "to_dihypergraph(data) for a list or a dict, without create_using"
ours = "A DiHypergraph, as with create_using=DiHypergraph: to_dihypergraph([([1, 2], [3])]) has the edge 0 with tail {1, 2} and head {3}."
xgi = "from_hyperedge_list or from_hyperedge_dict with create_using=None, which builds an undirected Hypergraph: to_dihypergraph([([1, 2], [3])]) raises TypeError('object is not iterable'), to_dihypergraph({'e': ([1], [2])}) raises XGIError('Invalid ebunch format'), and to_dihypergraph([[1, 2], [3]]) returns a Hypergraph with the edges {1, 2} and {3}."
class = "upstream-bug"
reason = "to_dihypergraph is documented to make a dihypergraph, and XGI hands create_using=None to functions whose default is Hypergraph. The DiHypergraph constructor passes itself as create_using and is not affected. Found by the 2026-12-01 convert pass."

[[divergence]]
id = "D69"
api = "max_edge_order(D) and cut_to_order(D, order) for a DiHypergraph D"
ours = "TypeError(\"'DiHypergraph' object is not an instance of 'Hypergraph'\"): both take a Hypergraph or a SimplicialComplex."
xgi = "max_edge_order reads each edge's {'in': ..., 'out': ...} record as a two-member edge, so it is 1 for any DiHypergraph with an edge: for DiHypergraph([([1], [2, 3]), ([1], [2])]), whose edge orders are 2 and 1, it is 1, and cut_to_order(D, 1) keeps both edges."
class = "upstream-bug"
reason = "The order of a directed edge is the size of its tail and head together, less one, as XGI's own D.edges.order gives it; a wrong maximum lets cut_to_order keep edges above the order asked for. A refusal is better than a wrong answer until directed versions are written. Found by the 2026-12-01 convert pass."
```
