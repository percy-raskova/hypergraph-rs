# Register changes from the 2026-12-01 SimplicialComplex pass

The parity audit's fourth batch: `SimplicialComplex`. In XGI 1.1 it is a subclass of `Hypergraph`; in the
library it was a separate class with its own `SCNodeView` and `SCEdgeView`, which had no stats, no `attrs`, no
`filterby`, no `__eq__`, and no `remove_node`, `cleanup`, `set_node_attributes` or 40-odd other inherited
methods (62 registered method gaps). Its face ids came out in another order than XGI's, and 12 of XGI's own
tests on it were excluded. The library's classes could be subclassed (`#[pyclass(subclass)]`) since the stats
pass, but the usual subclass, whose `__init__` calls `super().__init__(data, **attr)`, raised `TypeError`.

Now `SimplicialComplex` extends `Hypergraph` (`#[pyclass(extends = PyHypergraph, subclass)]`): it holds a
plain hypergraph and inherits the views, the stats, the attribute methods and every function that takes a
hypergraph, and adds XGI's own methods over the core's new free functions
(`hypergraph_rs::core::simplicialcomplex::{add_simplex, add_simplex_without_faces, add_faces, subfaces,
faces_up_to, close, remove_simplex_id, remove_simplex_ids_from, has_simplex}`), which report the ids they add
or remove so the Python id maps follow them. The three network classes build themselves in `__init__`, as
XGI's do.

Measured in the repository's `.venv` (Python 3.14.6, `xgi==1.1`) against the library built with
`maturin develop --release`, each probe run on both libraries side by side.
`tests/ported/test_simplicial_differential.py` repeats the comparisons on random complexes, with integer and
string nodes, through every way of building one (233 cases), under `PYTHONHASHSEED` 0, 1, 42 and random.

## Fixes with no register entry

Each of these now agrees with XGI.

- **Simplex and face ids.** `add_simplices_from` (and the constructor, which goes through it) numbers every
  simplex of its input before any face, and adds the faces after its loop in the order of XGI's own Python set
  of them; `add_simplex` and `close` follow XGI's order too. For integer nodes that order is the same in every
  run; for strings it follows `PYTHONHASHSEED`, in both libraries alike. The library added each simplex's faces
  right after it, in its own order: `SimplicialComplex([[1, 2, 3], [3, 4]])` gave `{3, 4}` the id 4, XGI 1.
  Nodes come in XGI's order as well (`add_simplex` reads its members through a frozenset).
- **`SimplicialComplex(H)` from a hypergraph** keeps H's edge ids, edge attributes, node attributes and isolated
  nodes (XGI: `add_nodes_from`, then `add_simplices_from((members, id, attrs))`). The library renumbered the
  edges and dropped the attributes and the isolated nodes.
- **An empty simplex in `add_simplices_from`** is skipped, as XGI skips it; the library added an empty simplex.
- **A present simplex given with a taken id** is skipped silently, as in XGI (it checks `has_simplex` first);
  the library warned. The warning for a taken id shows the members as given (`[3, 4].`, XGI), not as a set.
- **Inherited behaviour.** `S.nodes.degree`, `S.edges.attrs`, `filterby`, `==`, `remove_node` (strong, as XGI's),
  `remove_nodes_from` (with XGI's warning for a missing node), `cleanup`, `set_*_attributes`, `clear`,
  `clear_edges`, `random_edge_shuffle` and the rest come from `Hypergraph`; `S.edges.members(e)` is a frozenset.
  `merge_duplicate_edges` raises XGI's refusal of `remove_edges_from`, which XGI's inherited version always
  reaches. `copy`, `copy.copy` and `copy.deepcopy` keep the class.
- **`largest_connected_hypergraph`** is bound (it was deferred): `in_place=False` gives a network of H's class
  with H's network attributes, unfrozen. `largest_connected_component` broke a tie between components of the
  same size toward the last one; XGI's `max` keeps the first.
- **`convert_labels_to_integers(H)`** gives a network of H's class with H's network attributes; it gave a plain
  `Hypergraph` without them.
- **Subclassing (D38 retired).** `__new__` takes any arguments and makes an empty network, `__init__` fills it,
  so `class Mine(Hypergraph)` may define `__init__(self, data, extra, **attr)` and call
  `super().__init__(data, **attr)`. `copy`, `dual`, `subhypergraph`, `largest_connected_hypergraph` and
  `convert_labels_to_integers` give the subclass, as XGI's `H.__class__()` does, and pickling keeps the class and
  the network's data, not the subclass's own attributes, as XGI's `__getstate__` does.
- **Network attributes on conversion.** `Hypergraph(H)`, `Hypergraph(S)` and `DiHypergraph(D)` copy the source's
  network attributes, and a keyword attribute wins over a copied one; the library dropped them.
- **`H.dual()` keeps an isolated node** as an empty edge, so the dual of the dual is the hypergraph again. The
  core skipped it (deviation #8, written when an edge could not be empty).

## Verdicts

49 entries ship: 7 new (D54 to D60), 1 retired (D38).

- **D38**, retired. Subclassing `Hypergraph`, `DiHypergraph` and `SimplicialComplex` works as in XGI (above).
- **D54**, new, upstream-bug. A bunch that raises part-way: XGI leaves the simplices read so far without their
  faces, so the complex is not closed; the library adds their faces, then raises the same error.
- **D55**, new. `SimplicialComplex(H)` copies H's network attributes; XGI copies them in every other conversion
  but this one.
- **D56**, new, upstream-bug. `remove_node_from_edge` and `double_edge_swap` on a complex: XGI's inherited
  versions fail with `AttributeError` (a frozenset has no `remove`) and change nothing; the library refuses them
  with `XGIError`, as XGI refuses `add_node_to_edge`.
- **D57**, new, upstream-bug. `dual`, `subhypergraph` and `largest_connected_hypergraph(in_place=False)` of a
  complex: XGI fails (`S.__class__()` filled by the refused `add_edges_from`); the library gives a `Hypergraph`
  for the first two and a `SimplicialComplex` for the third.
- **D58**, new, upstream-bug. `remove_simplex_ids_from` with a missing id: the library raises `IDNotFound`, as
  XGI's docstring says, and removes nothing; XGI's code removes the ids before it and raises `XGIError`.
- **D59**, new, upstream-bug. A repeated node in a simplex given to `add_simplices_from`: XGI adds a singleton
  face.
- **D60**, new, upstream-bug. An empty first simplex: XGI's format sniffing raises `IndexError`; the library
  skips it, as both skip one anywhere else (D32's counterpart).

### Ready-to-paste TOML

The new entries, exactly as `compat/divergences.toml` carries them.

```toml
[[divergence]]
id = "D54"
api = "SimplicialComplex.add_simplices_from / add_weighted_simplices_from (and the constructor) when a simplex of the bunch raises part-way"
ours = "The simplices read before the bad one are added with their faces, then the error is raised: add_weighted_simplices_from([(0, 1, 2, 0.1), (3, 4, 0.2), ()]) leaves {0, 1, 2}, {3, 4}, {0, 1}, {0, 2}, {1, 2}, _edge_uid 5."
xgi = "The same simplices without their faces, since XGI adds the faces after its loop: {0, 1, 2} and {3, 4} only, _edge_uid 2, a complex that is not closed under faces."
class = "upstream-bug"
reason = "A simplicial complex holds the faces of its simplices; XGI's partial result is not one. Both raise the same error and keep the simplices read so far. Found by the 2026-12-01 SimplicialComplex pass."

[[divergence]]
id = "D55"
api = "SimplicialComplex(H) for a Hypergraph H with network attributes"
ours = "The complex gets H's network attributes, as Hypergraph(H), Hypergraph(S), DiHypergraph(D) and SimplicialComplex(S) get theirs in both libraries: SimplicialComplex(Hypergraph([[1, 2]], name='h'))['name'] is 'h'."
xgi = "No network attribute: to_simplicial_complex copies _net_attr from another complex but not from a hypergraph, so the same lookup raises XGIError('This attribute has not been set.')."
class = "divergence"
reason = "The one conversion of the five that leaves the attributes behind; the library keeps them in all five. A keyword attribute wins over a copied one in both. Found by the 2026-12-01 SimplicialComplex pass."

[[divergence]]
id = "D56"
api = "SimplicialComplex.remove_node_from_edge and SimplicialComplex.double_edge_swap"
ours = "XGIError before any argument is read: 'remove_node_from_edge is not implemented in SimplicialComplex.' and 'double_edge_swap is not implemented in SimplicialComplex.', as XGI refuses add_node_to_edge."
xgi = "The methods inherited from Hypergraph fail with AttributeError: 'frozenset' object has no attribute 'remove', after their own checks."
class = "upstream-bug"
reason = "Both would break the complex: a simplex less one node is a face it already holds, and swapped simplices lack faces. XGI refuses them by accident, the library on purpose; neither changes the complex. Found by the 2026-12-01 SimplicialComplex pass."

[[divergence]]
id = "D57"
api = "S.dual(), subhypergraph(S, ...) and largest_connected_hypergraph(S, in_place=False) for a SimplicialComplex S"
ours = "dual and subhypergraph give a plain Hypergraph (subhypergraph frozen, as for any network); largest_connected_hypergraph gives a SimplicialComplex, the largest component, which is closed under faces."
xgi = "XGIError('add_edges_from is not available for SimplicialComplex. Use add_simplices_from instead.'): all three build S.__class__() and fill it with add_edges_from, which the complex refuses."
class = "upstream-bug"
reason = "The dual of a complex is not a complex in general, and a sub-hypergraph chosen by edges need not be one, so the library gives them as hypergraphs. For any other subclass the three keep the class, as in XGI. Found by the 2026-12-01 SimplicialComplex pass."

[[divergence]]
id = "D58"
api = "SimplicialComplex.remove_simplex_ids_from(ebunch) with an id not in the complex"
ours = "IDNotFound, as XGI's docstring says, and nothing removed, since every id is checked first: on SimplicialComplex([[1, 2, 3], [3, 4]]), remove_simplex_ids_from([1, 99]) leaves simplex 1 in place."
xgi = "XGIError('Simplex 99 is not in the Simplicialcomplex') from remove_simplex_id, after simplex 1 is removed."
class = "upstream-bug"
reason = "XGI's docstring (Raises: xgi.exception.IDNotFound) and its code disagree; the library follows the docstring and does not leave the request half done. remove_simplex_id(99) raises XGI's XGIError in both. Found by the 2026-12-01 SimplicialComplex pass."

[[divergence]]
id = "D59"
api = "SimplicialComplex.add_simplices_from with a node repeated in a simplex, e.g. [[1, 1, 2]]"
ours = "The simplex {1, 2} alone, _edge_uid 1: a repeated node counts once."
xgi = "{1, 2} and the singleton {1} as a face, _edge_uid 2: _subfaces runs on the list with the repeat, and the pair (1, 1) becomes frozenset({1})."
class = "upstream-bug"
reason = "The faces a complex holds for a simplex are its subsets of two or more nodes; XGI's add_simplex, which casts the members to a frozenset first, agrees with the library on [1, 1, 2]. Found by the 2026-12-01 SimplicialComplex pass."

[[divergence]]
id = "D60"
api = "SimplicialComplex.add_simplices_from and SimplicialComplex(list) with an empty simplex in FIRST position"
ours = "Skipped, as both libraries skip an empty simplex in any other position: add_simplices_from([[], [1, 2]]) adds {1, 2} with the id 0."
xgi = "IndexError from format sniffing (list(first_edge)[0] on an empty list)."
class = "upstream-bug"
reason = "Position-dependent in XGI: with the empty simplex second both skip it. The SimplicialComplex counterpart of D32. Found by the 2026-12-01 SimplicialComplex pass."
```

## Left for later batches

Found while measuring, not changed here:

- `NodeView` and `EdgeView` have no XGI `__repr__` (`NodeView((1, 2, 3))`); this shows in every view, a
  complex's included.
- `Hypergraph.update` is not bound (registered method gap); on a complex XGI's raises the `add_edges_from`
  refusal, which the library must keep when it binds it.
- An id that is not in the network raises `IDNotFound` with the message `'77 is not in the network'`; XGI's
  messages differ by method (`'ID 77 not found'`, `'The ID 77 is not in this view'`).
- `dual()` adds the dual's nodes in the order of the edge ids; XGI adds them in the order of each node's
  membership set, which can differ.
