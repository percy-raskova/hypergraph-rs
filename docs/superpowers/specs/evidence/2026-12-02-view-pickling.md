# Register changes from the 2026-12-02 view-pickling pass

A pass over the view classes as objects: their constructor, and pickling and copying a view or a stat. The
2026-12-01 stat-caching pass left pickling unchanged because it failed in both libraries. It adds D98.

## What was wrong

- **The view classes could not be called.** XGI's `NodeView(H, bunch=None)`, `EdgeView`, `DiNodeView` and
  `DiEdgeView` (`xgi.core.views`) make a view of `H`, or of the ids in `bunch`, in the bunch's order; XGI's own
  `SimplicialComplex` and `DiHypergraph` make their views this way. The library's raised
  `TypeError("cannot create 'hypergraph_rs.NodeView' instances")`.
- **A view or a stat could not be pickled or copied.** XGI means its views to pickle (`IDView.__getstate__`
  and `__setstate__`), but `__setstate__` reads `_id_kind`, which `__getstate__` never writes:
  `pickle.loads(pickle.dumps(H.nodes))`, `copy.copy(H.nodes)` and `copy.deepcopy(H.nodes)` raise
  `KeyError('_id_kind')`, and so do pickling and deep-copying a stat, which holds its view (`copy.copy` of a
  stat works, sharing the view). The library raised `TypeError("cannot pickle 'hypergraph_rs.NodeView'
  object")` for all of these.

## What changed

The four classes take `(H, bunch=None)`, as XGI's do, and live in `hypergraph_rs.core.views`, as XGI's live in
`xgi.core.views`, so pickle finds them there. `H` must be of the class the view reads (a `Hypergraph` or a
`SimplicialComplex` for `NodeView` and `EdgeView`, a `DiHypergraph` for the directed ones). The bunch is read
once, in its order; an id the network does not hold raises `IDNotFound("IDs {...} not in the hypergraph")`, as
`H.nodes(bunch)` does, and a repeated id is held once.

A network's own view pickles as `getattr(network, "nodes")` (or `"edges"`), so a view pickled or deep-copied
with its network is the copy's own view, and `copy.copy(H.nodes) is H.nodes`. Any other view pickles as its
class called with its network and its ids, in its order. A stat pickles through its view.

A view made with the class can hold its ids in an order other than the network's. XGI's `filterby`,
`filterby_attr` and the set operations build their result with `from_view`, which lists the ids in the
network's order; the library's filters now do the same for every view, where they kept the order of the view
filtered (the two agreed while every view was in the network's order).

## Measured

In the repository's `.venv` (Python 3.14.6, `xgi==1.1`), against the library built with
`maturin develop --release`. `tests/ported/test_view_pickling_differential.py`, 75 cases:

- The four constructors' signatures equal XGI's: `(H, bunch=None)`.
- On a `Hypergraph`, a `SimplicialComplex` and a `DiHypergraph` with int and str ids and node and edge
  attributes, `NodeView(H)`, `NodeView(H, None)` and `NodeView(H, bunch)` for six bunches of distinct ids (the
  reverse of the network's order, one id, none, every other id, a tuple, an iterator) hold XGI's ids in XGI's
  order and XGI's attribute dicts, and so do the edge and directed views. The `attrs`, `degree` or `order`
  stats, `filterby` and `filterby_attr` of such a view give XGI's values and ids.
- `NodeView(H, [n, "missing"])` raises `IDNotFound("IDs {'missing'} not in the hypergraph")`; XGI's view holds
  `"missing"` and raises `KeyError` when it reads its attributes. `NodeView(H, [n, n])` holds `n` once; XGI's
  has length 2. `NodeView(D)` for a `DiHypergraph`, `NodeView(None)` and `NodeView([1, 2])` raise `TypeError`.
- Each network's own view, a view filtered by `H.nodes(ids)` and a view made with the class, of each class and
  kind, comes back from `pickle`, `copy.copy` and `copy.deepcopy` with the same class, ids, attributes and
  `attrs` stat; XGI's raise `KeyError('_id_kind')` for all three. A shallow copy reads the same network, a deep
  copy and a pickle read a copy of it. `pickle` and `deepcopy` of `[H, H.nodes, H.nodes(ids)]` give the copy's
  own `H2.nodes`, and a view over `H2`.
- `degree` (or `order`), `attrs("w")`, the `attrs` stat of a filtered view and a `multi` stat come back from
  all three with the same values, which are XGI's; XGI's raise `KeyError('_id_kind')` for `pickle` and
  `deepcopy`, and copy shallowly.
- A filtered view after `H.remove_node(1)` pickles to the ids it still shows.

### Ready-to-paste TOML

```toml
[[divergence]]
id = "D98"
api = "hypergraph_rs.core.views.NodeView, EdgeView, DiNodeView and DiEdgeView: the constructor, and pickling or copying a view or a stat"
ours = "NodeView(H, bunch=None) and its siblings make XGI's view, the bunch read once and in its order. An id H does not hold raises IDNotFound('IDs {...} not in the hypergraph'), as H.nodes(bunch) does, a repeated id is held once, and an H of another class raises TypeError. A view or a stat pickles, copies and deep-copies; a network's own view comes back as the copy's own view (copy.copy(H.nodes) is H.nodes), any other as a view of the copied network over the same ids. Python names the classes by their module in its own errors: 'hypergraph_rs.core.views.NodeView' object is not reversible."
xgi = "The constructor keeps the bunch as given, so NodeView(H, ['missing']) holds an id that fails when read and NodeView(H, [1, 1]) has length 2. pickle.loads(pickle.dumps(H.nodes)), copy.copy(H.nodes) and copy.deepcopy(H.nodes) raise KeyError('_id_kind'), as do pickling and deep-copying a stat: IDView.__setstate__ reads _id_kind, which __getstate__ never writes."
class = "upstream-bug"
reason = "A view is a set of ids of its network, so an id the network does not hold and a repeated id make no view; IDView's docstring says it raises for ids that are not the network's. XGI writes __getstate__ and __setstate__ so that a view pickles, and only the missing key stops it. Found by the 2026-12-02 view-pickling pass."
```

## Verdicts

69 entries ship: D98 added.
