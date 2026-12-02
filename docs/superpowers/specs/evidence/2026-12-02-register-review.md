# Register changes from the 2026-12-02 register review

A pass that followed the documentation-examples pass. It goes through every register entry not classed as an
upstream bug, and either changes the library to XGI's behaviour or shows that XGI's behaviour is the bug. It
retires D30, REV-1 and REV-2, reclassifies D19, D41, D52, D55, D75 and D84 as upstream bugs, and adds D94
and D95, both found while measuring the others.

## Entries reviewed

Twenty entries were not upstream bugs: D5, REV-1, REV-2, D19, D27, D30, D35, D41, D42, D43, D45, D48, D50,
D52, D55, D61, D75, D84, and the two binding gaps among them, D27 and D41.

- **Changed to XGI's behaviour.** REV-1 and REV-2: `is_uniform` and `max_edge_order` gave `False` and `None`
  where XGI gives -1, the order of an empty edge, which `H.edges.order` already gave. The Rust core keeps
  `None`, since a `usize` order cannot hold -1; the binding gives -1. D30: `uniform_configuration_model`
  dropped the remainder stubs, where XGI warns and raises random degrees; it now runs XGI's algorithm (raise random
  degrees to a multiple of `m`, draw `m` stubs at a time, keep the draw as an edge when its nodes are distinct),
  with XGI's warning and errors. Its draws come from the library's own stream (D43).
- **XGI's behaviour is the bug** (reclassified, the library unchanged). D19: XGI checks `max_order` with an
  `assert`, so under `python -O` it returns the same empty network the library does, and without `-O` it raises
  a bare `AssertionError`. D41: XGI's `add_edge` checks the id it is given but not the automatic one, so a
  lowered `_edge_uid` overwrites an edge and leaves its old members pointing at it; the library's counter
  cannot be lowered. D52: XGI takes any attribute of a stat module, its imports included, as a stat. D55: one
  conversion of five leaves the network attributes behind. D75: XGI returns an empty node index for a tensor with
  a row per node, and the dtype ignores `normalized`. D84: XGI documents `m : int > 0` and does not check it.
- **Kept, with the reasons the register gives.** D5, D45 and D61 (the library's orders are reproducible from run
  to run, XGI's follow the hash seed), D48 (integer cells read back exactly), D50 (the correctly rounded sum),
  D35 (an exception class cannot be XGI's without importing XGI), D42 (Rust only; the Python functions equal
  XGI's), D43 (the maintainer's decision of 2026-12-02).
- **Left to a later pass.** D27: `_node` and `_edge` are built on each access; making them live views of the
  network is a change of its own.

## Found while measuring

- **D94.** `is_possible_order(H, d)` on a network with no nodes compares `d` with `None` in XGI and raises
  `TypeError`; the library returns `False`.
- **D95.** XGI's `uniform_configuration_model` raises the degrees in the caller's dict `k`. It also takes a
  degree as `int(k[n])` for the stubs but sums the raw values for the remainder, so a degree of 2.5 or -1 gives
  stubs that do not add up, and an `m` below 0 with no stubs returns a network. The library leaves `k` as it
  was, refuses a degree that is not a non-negative integer and a negative `m`, and reserves the stubs before
  building them, so a degree sequence too large for memory is a `ValueError`, not an abort.

## Measured

In the repository's `.venv` (Python 3.14.6, `xgi==1.1`), against the library built with
`maturin develop --release`. `tests/ported/test_register_review_differential.py`:

- On 14 edge-size fixtures, each with and without an extra node (28 networks), `max_edge_order`, `is_uniform`
  and `is_possible_order(H, d)` for d from -1 to 2 agree with XGI in value and type; on the empty network
  `is_possible_order` is `False` where XGI raises `TypeError` for d from 0 to 2 (D94).
- `complete_hypergraph(4, max_order=0, include_singletons=False)` has 4 nodes and no edges, as XGI's under
  `python -O`.
- After `H = xgi.Hypergraph([[1, 2], [3, 4]]); H._edge_uid = 0; H.add_edge([5, 6])`, XGI's `H._edge` is
  `{0: {5, 6}, 1: {3, 4}}` while nodes 1 and 2 still list edge 0. Assigning `_edge_uid` raises
  `AttributeError` on all three of the library's classes.
- `uniform_erdos_renyi_model(10, 0, 0.5)` raises `ValueError` for both `p_type`s; XGI gives `{0: set()}` for
  `"prob"` and `ValueError("Probability not in [0, 1].")` for `"degree"`.
- `uniform_configuration_model` on 11 argument sets (realizable, not realizable, more stubs to add than nodes,
  `m` of 0, -1 and -2, float and bool degrees) gives XGI's warnings, errors and nodes, and edges of `m` nodes;
  the number of edges and the degrees over 200 seeds each match XGI's distributions for `m` = 3 and 4
  (`tests/test_generator_statistics.py`).

### Ready-to-paste TOML

```toml
[[divergence]]
id = "D19"
api = "complete_hypergraph(n, max_order=0, include_singletons=False)"
ours = "n nodes and no edges: no edge size lies from 2 to max_order + 1 = 1."
xgi = "classic.py checks `assert end >= start`, so it raises a bare AssertionError, with no message; under `python -O` the assert is dropped and it returns n nodes and no edges, as the library does."
class = "upstream-bug"
reason = "An argument check written as an assert depends on the interpreter's -O flag and carries no message. The network asked for, every edge of 2 to 1 nodes on n nodes, is the empty edge set, which is what XGI itself returns under -O. Reclassified by the 2026-12-02 register review: the entry said the library returned a wrong result, but the result is XGI's own."

[[divergence]]
id = "D41"
api = "Hypergraph._edge_uid / DiHypergraph._edge_uid / SimplicialComplex._edge_uid"
ours = "Read-only: assigning raises AttributeError (\"attribute '_edge_uid' ... is not writable\"). Reading gives the next auto id, as in XGI, and it survives copy, pickle and removal. utils.update_uid_counter(H, idx) raises it as XGI's does; an idx past 2**64 - 1 raises OverflowError, and an edge id past 2**64 - 1 leaves the counter where it is."
xgi = "A plain int attribute: H._edge_uid = 7 succeeds and the next auto id is 7. utils.update_uid_counter writes it, to any int: after add_edge([1], idx=10**20) it is 10**20 + 1. A lowered counter makes add_edge overwrite an edge: after H = Hypergraph([[1, 2], [3, 4]]); H._edge_uid = 0; H.add_edge([5, 6]), H._edge is {0: {5, 6}, 1: {3, 4}} and nodes 1 and 2 still list edge 0."
class = "upstream-bug"
reason = "XGI's add_edge checks the id it is given against the edges but not the automatic one, so a counter set below an edge id breaks the network. The library's counter lives in the core as a u64 and only rises, so an automatic id never meets an existing one; update_uid_counter only raises it, so the 2026-12-01 HIF pass bound it. Reclassified from binding-gap by the 2026-12-02 register review."

[[divergence]]
id = "D52"
api = "A stat name that is not a stat function: H.nodes.np, H.nodes.xgi, H.nodes.__file__, H.__name__"
ours = "AttributeError: a view looks up only callables of its stat module and no dunder names (Stat 'np' not defined), and a network only its views' stats."
xgi = "Any attribute of the stat module is a stat: H.nodes.np is NodeStat('numpy'), H.nodes.xgi is NodeStat('xgi'), hasattr(H.nodes, '__file__') is True and H.__name__ is a function."
class = "upstream-bug"
reason = "Those names are the stat modules' imports and module attributes, not statistics, and evaluating such a stat fails. Protocol probes (hasattr, copy, pickle) get a plain AttributeError. A function registered with nodestat_func or its siblings resolves in both. Found by the 2026-11-30 stats pass; reclassified by the 2026-12-02 register review, since XGI's views dispatch any module attribute, an import included."

[[divergence]]
id = "D55"
api = "SimplicialComplex(H) and to_simplicial_complex(H) for a Hypergraph H with network attributes"
ours = "The complex gets H's network attributes, as Hypergraph(H), Hypergraph(S), DiHypergraph(D) and SimplicialComplex(S) get theirs in both libraries: SimplicialComplex(Hypergraph([[1, 2]], name='h'))['name'] and to_simplicial_complex(Hypergraph([[1, 2]], name='h'))['name'] are 'h'."
xgi = "No network attribute: to_simplicial_complex copies _net_attr from another complex but not from a hypergraph, so the same lookups raise XGIError('This attribute has not been set.')."
class = "upstream-bug"
reason = "The one conversion of the five that leaves the attributes behind; the library keeps them in all five. A keyword attribute wins over a copied one in both. Found by the 2026-12-01 SimplicialComplex pass; the 2026-12-01 convert pass ported to_simplicial_complex, which follows it. Reclassified by the 2026-12-02 register review: an omission in one branch of XGI's converter, not a design."

[[divergence]]
id = "D75"
api = "adjacency_tensor(H, order, normalized, index) when H has no edge of order + 1 nodes"
ours = "Zeros of the tensor's shape, float when normalized and int otherwise, as when there are edges; with index=True the node index {0: n0, 1: n1, ...}."
xgi = "Integer zeros whatever normalized is, and an empty dict for the index."
class = "upstream-bug"
reason = "The tensor has a row for every node, so its index cannot be empty, and the dtype and the index follow the arguments and the network, not whether an edge of that order exists; code that indexes the tensor by node needs no special case. Found by the 2026-12-01 linalg and centrality pass; reclassified by the 2026-12-02 register review."

[[divergence]]
id = "D84"
api = "uniform_erdos_renyi_model(n, 0, p)"
ours = "ValueError('invalid parameter: the edge size m must be at least 1')."
xgi = "Its docstring documents `m : int > 0` and the code does not check it. With p_type='prob', the n nodes and, with probability p, one empty edge: uniform_erdos_renyi_model(10, 0, 0.5, seed=1) gives {0: set()}. With p_type='degree', a RuntimeWarning for the division by 0 and ValueError('Probability not in [0, 1].')."
class = "upstream-bug"
reason = "The library enforces the domain XGI documents. An m-uniform hypergraph's edges have m nodes, and the degree reading divides by m. Before the 2026-12-01 generators pass the library computed m - 1 in an unsigned integer, which panicked in debug builds. Reclassified by the 2026-12-02 register review."

[[divergence]]
id = "D94"
api = "is_possible_order(H, d) for a network with no nodes"
ours = "False for every d."
xgi = "max_edge_order(H) is None, which XGI compares d with: TypeError(\"'<=' not supported between instances of 'int' and 'NoneType'\") for d >= 0, and False for d < 0."
class = "upstream-bug"
reason = "A network with no nodes has no edge of any order, so no order is possible. Found by the 2026-12-02 register review, which measured the network with no nodes alongside REV-1 and REV-2."

[[divergence]]
id = "D95"
api = "uniform_configuration_model(k, m, seed)"
ours = "k is left as given. A degree that is not a non-negative integer (an int, or a float with an integral value) raises ValueError('A degree must be a non-negative integer, not 2.5'), m < 0 raises ValueError('negative dimensions are not allowed'), and degrees whose stubs do not fit in memory raise ValueError('the degrees sum to ... stubs, more than memory holds')."
xgi = "Raises the degrees in the caller's dict: after k = {0: 1, 1: 1}; uniform_configuration_model(k, 3), sum(k.values()) is 3. A degree becomes int(k[n]) stubs while the remainder sums the raw values, so {'a': 2.5, 'b': 0.5} and {'a': -1, 'b': 4} pass the remainder check and fail later with numpy's ValueError('Cannot take a larger sample than population when replace is False'). With m < 0 the same ValueError('negative dimensions are not allowed') as the library when there are stubs, and a network with no edges when there are none."
class = "upstream-bug"
reason = "A generator that changes its argument changes the caller's degree sequence, so a second call with the same k samples another model. A degree is a count of stubs, and the remainder check is only correct when it counts the stubs built. Found by the 2026-12-02 register review, while porting XGI's algorithm (D30 retired)."
```

## Verdicts

66 entries ship: D30, REV-1 and REV-2 retired; D19, D41, D52, D55, D75 and D84 reworded; D94 and D95 added.
