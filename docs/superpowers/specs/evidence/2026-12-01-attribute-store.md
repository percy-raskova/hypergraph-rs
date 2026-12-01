# Register changes from the 2026-12-01 attribute-store pass

Until this pass the Python binding kept every node, edge and network attribute as JSON. The core is generic
over its attribute types (`Hypergraph<N, E, M>`), but the binding instantiated it with `serde_json::Value`. The
consequences were in the register:

- Values were changed on the way in: a tuple came back as a list, `nan` and `inf` as `None`, an `int` key as a
  `str`, keys sorted, and a set or any other object raised `TypeError` (D23).
- `merge_duplicate_edges(merge_rule="union")` stored a list where XGI stores a set (D31).
- `H.nodes[n]`, `H.edges[e]`, `H._net_attr`, `H._node_attr` and `H._edge_attr` were copies built on each
  access. So `H.nodes[n]["c"] = "red"` was silently lost (D33), and a delete through `_net_attr` was too (D27).
- `cleanup(relabel=True)` relabelled with a private copy of `convert_labels_to_integers` that stamped no
  `"label"` attribute (D20).
- Setting an attribute on a `DiHypergraph` edge removed and re-added the edge (D22). The stats pass had already
  stopped the move; the entry was not retired then.

The binding now instantiates the core with `Attrs`, a handle to a Python `dict` (`crates/hypergraph-rs-python/
src/attrs.rs`), for nodes and edges. The network attributes are a `dict` too. `H.nodes[n]` is the stored dict,
so a write to it is a write to the network, as in XGI. A new core method, `try_map_attrs`, copies a network
into new attribute types while keeping the slots, the id order, the edge counter and the frozen state. With it,
every way of copying a network copies the dicts as XGI does:

- `copy`, `dual` and pickling take deep copies.
- `subhypergraph` takes shallow copies.
- A converted network (`Hypergraph(H)`, `SimplicialComplex(H)`, `DiHypergraph(D)`) takes shallow copies of the
  nodes' dicts, deep copies of the edges' and a deep copy of the network attributes.
- `H << H2` makes new node and edge dicts, with deep copies of the network attributes.

The core functions that read only the structure (`spectral_clustering`, the converters, `complement`,
`write_incidence_matrix`) became generic over the attribute types. The weighted normalized Laplacian reads each
weight with Python's `float(d.get("weight", 1))`. `render` and the raster ingest read a JSON copy of the
attributes, because their outputs are JSON by format.

Three functions were rewritten from XGI's own code, so that they act on the network's methods and compare
Python objects:

- `equal` (`algorithms/properties.py`).
- `convert_labels_to_integers` (`utils`), which now covers `SimplicialComplex` and `DiHypergraph` too.
- `cleanup`, on both classes.

Measured in the repository's `.venv` (Python 3.14.6, `xgi==1.1`) against the library built with
`maturin develop --release`. `tests/ported/test_attributes_differential.py` (44 cases) runs each case on both
libraries and compares the results, the errors and the warnings, with values compared by type as well as by
value. It covers:

- every way XGI sets an attribute;
- random attribute values;
- live dicts;
- each kind of copy, for both classes;
- the errors and warnings of `set_node_attributes` and `set_edge_attributes`;
- `merge_duplicate_edges` for every `rename` and `merge_rule`;
- `cleanup` and `convert_labels_to_integers` on all three classes;
- `equal`;
- the HIF dict.

Five ported XGI tests that were excluded now pass:

- `test_equal`;
- `test_merge_duplicate_edges` (D31);
- `test_pos_stat` (D23);
- `test_node_swap` (D33);
- `test_convert_labels_to_integers`, whose `SimplicialComplex` and `DiHypergraph` halves were missing.

## Fixes with no register entry

Each of these now agrees with XGI.

- **`H.nodes(bunch)[n]` for a node outside `bunch`** returned the node's attributes. It is now
  `IDNotFound("The ID n is not in this view")`, as for an id the network does not have. The same holds for edges
  and for `DiHypergraph` views.
- **A keyword attribute whose name is not a `str`** (`H.add_node(1, **{2: "x"})`) was stored. Python refuses it
  for XGI's methods, which are written in Python, with `TypeError("keywords must be strings")`. The library
  refuses it too, in every method and constructor that takes `**attr`.
- **The dict form of `add_edges_from` applied the keyword attributes** to each edge, in `Hypergraph` and
  `DiHypergraph`. XGI gives each edge of that form an empty dict.
- **`set_edge_attributes(values, name)` read `values` as a mapping only when it was a `dict`.** XGI reads any
  object with `items()` as a mapping for edges (nodes need a `dict`). Without a `name`, only a `values` with no
  `items()` is XGI's `XGIError` for edges; any other error passes through.
- **`H[key]` with a key that is not set** raised `XGIError("key is not a network attribute")`. XGI 1.1 raises
  `XGIError("This attribute has not been set.")`. A non-`str` key now reads or writes the network attribute of
  that key.
- **`str(H)` of a network whose `name` is not a `str`** used `str()`. XGI's f-string uses `format()`.
- **`H == H2` compared core keys.** For ids that are not `int` or `str` (a tuple, say), two networks could compare
  equal or unequal by their key strings. It is now XGI's `equal`, over the Python objects.
- **`cleanup(in_place=False)` of a frozen network raised `PanicException`.** It cleans an unfrozen deep copy.
  Under D13 the network's own `copy()` stays frozen.
- **A network in a reference cycle was never freed.** With attributes stored as Python objects, `H["self"] = H`,
  a node attribute holding `H`, `H["v"] = H.nodes` or a stat kept `H` alive forever (and a node id that referred
  back to `H` already did in 0.3.0). The networks and the four views now report what they hold to the cycle
  collector (`__traverse__`), and a network breaks a cycle by letting go of its nodes, edges, ids and dicts
  (`__clear__`) without emptying a dict still held elsewhere. Checked against XGI for all three classes, a
  Python subclass, and each kind of cycle.

## Verdicts

66 entries ship: 2 reworded, 5 retired.

- **D20**, retired. `cleanup(relabel=True)` calls `convert_labels_to_integers` in place, which stamps the old
  ids under `"label"`.
- **D22**, retired. A `DiHypergraph` edge keeps its position when its attributes change. It was already so
  since the stats pass; the dicts are now written in place.
- **D23**, retired. Attribute values and keys are the Python objects given, in insertion order. `to_hif_dict`
  gives `nan` where XGI does.
- **D27**, reworded, binding-gap. `_net_attr` and each node's and edge's dict are live. The outer dicts
  `_node`, `_edge`, `_node_attr` and `_edge_attr` are still built on each access.
- **D31**, retired. `merge_rule="union"` stores a set.
- **D33**, retired. `H.nodes[n][key] = value` and `H.edges[e][key] = value` persist.
- **D50**, reworded. The total is the correctly rounded `float` as before. The rewording says that it is a
  Python `float`, where XGI's `sum` gives `np.float64` for numpy weights. Equal values compare equal.

### Ready-to-paste TOML

```toml
[[divergence]]
id = "D27"
api = "Hypergraph._node / _edge / _node_attr / _edge_attr and the same on DiHypergraph (the outer dicts)"
ours = "Built on each access: `del H._node['test']` leaves the node in place, `H._edge[None] = {1}` is not refused, and `H._edge_attr[e] = {...}` does not replace e's dict. Each node's and edge's dict inside them, and `H._net_attr`, are the network's own, so `H._node_attr[n]['k'] = v` and `del H._net_attr['k']` take effect."
xgi = "These are the network's own IDDicts: `del H._node['test']` removes the entry (leaving the network inconsistent), `H._edge[None] = ...` raises XGIError, and assigning an entry replaces it."
class = "binding-gap"
reason = "The structure lives in the core, which the outer dicts are read from; a write to them would need a mapping proxy over the core. Already recorded in exclusions.toml (utils/test_utilities.py::test_iddict, core/test_hypergraph.py::test_cleanup_empties). The 2026-12-01 attribute-store pass made `_net_attr` and the inner dicts live."
[[divergence]]
id = "D50"
api = "Weighted degree with float weights: H.degree(weight=w), H.nodes.degree(weight=w), and DiHypergraph's degree, in_degree and out_degree"
ours = "The correctly rounded total (math.fsum), whatever the order of the edges, as a Python float: weights 1.0, 2**-53 and 2**-106 on a node's three edges give 1.0000000000000002; numpy float weights give a float, not an np.float64."
xgi = "Python's sum over the node's edge set, in the set's iteration order (compensated from Python 3.12, plain addition before): the same weights give 1.0, and numpy float weights give an np.float64."
class = "divergence"
reason = "The exact total, 1 + 2**-53 + 2**-106, lies above the midpoint of 1.0 and 1.0000000000000002, so only the second is correctly rounded. A total of int weights (bool and numpy ints included) is summed by sum in both and agrees in value and type. Found by the 2026-11-30 stats pass; the type by the 2026-12-01 attribute-store pass."
```
