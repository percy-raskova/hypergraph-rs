---
name: hypergraph-rs
description: Use this skill when reading, writing, or modifying Python code that uses hypergraph_rs, the Rust implementation of the XGI library for higher-order networks (hypergraphs, simplicial complexes, directed hypergraphs). It covers the basics, the stats interface, idiomatic patterns, where the library differs from XGI, and the mistakes AI agents commonly make. Activate it whenever `import hypergraph_rs` appears or is about to appear, or when code written for XGI is to run on hypergraph_rs.
version: 0.1.0
---

# hypergraph_rs skill for AI coding agents

hypergraph_rs is XGI 1.1 implemented in Rust, with XGI's Python API on top.
Code written for XGI runs on it unchanged after one import:

```python
import hypergraph_rs as xgi
```

Every example below uses that import, so it reads as XGI code. This skill
follows XGI's own agent skill (`xgi/skill/SKILL.md`, BSD-3-Clause, by the
XGI developers) and adds what is particular to hypergraph_rs.

The most common failure of AI agents with XGI is using only its container
classes, as if it were NetworkX, and missing the stats, generators,
algorithms, drawing and I/O that make it worth using. If you are about to
write hypergraph_rs code, read this whole file.

## When this skill does NOT apply

- Code that imports `networkx`, `igraph`, `graph-tool`, or `hypergraphx`
  (an unrelated library, distinct from XGI; the APIs differ).
- Code that uses the Rust crate `hypergraph-rs` directly. Its API is Rust's,
  documented on docs.rs; this skill covers the Python package.
- Generic Python / numpy / scipy / matplotlib code that does not touch the
  library.

---

## Basics

Three core classes:

```python
import hypergraph_rs as xgi

H  = xgi.Hypergraph([[1, 2, 3], [2, 3, 4]])    # undirected, multiedges allowed
DH = xgi.DiHypergraph([([1, 2], [3, 4])])      # directed; edges are (tail, head) pairs
SC = xgi.SimplicialComplex([[1, 2, 3]])        # closure under faces enforced
```

Other ways to build:

```python
xgi.Hypergraph({"e1": [1, 2, 3]})              # from a dict of edges
xgi.random_hypergraph(50, [0.1, 0.01], seed=1) # from a generator
xgi.write_hif(H, "example.hif")
xgi.read_hif("example.hif")                    # from HIF JSON
```

```python network
xgi.load_xgi_data("congress-bills")            # from the xgi-data repository (needs the network)
```

Inspecting:

```python
node_id = 2
H.num_nodes, H.num_edges
H.nodes, H.edges                # NodeView, EdgeView
H.edges.members(0)              # {1, 2, 3}: the nodes in edge 0
H.nodes.memberships(node_id)    # {0, 1}: the edges that hold the node
list(H.nodes), list(H.edges)    # iterate the ids
```

Important: `H.edges[0]` does NOT give the members. It gives the edge's
attribute dict. See "Gotchas" below.

## Where each capability lives

| If you need... | Look in... |
|---|---|
| Per-node / per-edge quantities and filtering | `H.nodes.<stat>`, `H.edges.<stat>` (see "The stats interface") |
| Centralities, clustering, connectivity, simpliciality | `xgi.algorithms` |
| Random and structured generators | `xgi.generators` |
| Drawing with matplotlib | `xgi.draw`, `xgi.drawing.*` (needs the `mpl` extra) |
| Reading and writing HIF and other formats | `xgi.read_hif`, `xgi.write_hif`, `xgi.readwrite.*` |
| Conversions and projections | `xgi.to_*`, `xgi.from_*` (graphs need the `networkx` extra, DataFrames `pandas`) |
| Matrix representations | `xgi.adjacency_matrix`, `xgi.laplacian`, and the rest of `xgi.linalg` |
| Datasets from xgi-data | `xgi.load_xgi_data(name)` (needs the `online` extra) |

The functions are XGI's, with XGI's names, arguments and docstrings, so
XGI's [online documentation](https://xgi.readthedocs.io/en/stable/api_reference.html)
describes them. Introspect at runtime with `dir(xgi)` and `help(xgi.foo)`.

---

## The stats interface

The stats interface is the most valuable and most missed part of XGI. If
you are treating the library like NetworkX, this is the section that fixes
that.

### What stats are

A stat maps each node (or edge) to a value: degree, clustering coefficient,
eigenvector centrality, an attribute, or a function of your own.

Reach them through the view, not the network:

```python
H.nodes.degree            # NodeStat object
H.edges.size              # EdgeStat object
H.nodes.attrs("color")    # NodeStat over an attribute
```

A `NodeStat` / `EdgeStat` is callable (to set its arguments) and has many
output methods. It holds no values until you ask for them.

### Output formats

```python
H.nodes.degree.asdict()    # {id: value}
H.nodes.degree.aslist()    # [value, ...] in id order
H.nodes.degree.asnumpy()   # numpy ndarray
H.nodes.degree.aspandas()  # pandas Series (needs pandas)
H.nodes.degree[node_id]    # one value
```

### Summary statistics

```python
H.nodes.degree.max()
H.nodes.degree.min()
H.nodes.degree.mean()
H.nodes.degree.median()
H.nodes.degree.mode()
H.nodes.degree.std()
H.nodes.degree.var()
H.nodes.degree.sum()
H.nodes.degree.argmax()         # id of the max
H.nodes.degree.argmin()
H.nodes.degree.argsort(reverse=True)
H.nodes.degree.unique(return_counts=True)
H.nodes.degree.moment(order=2, center=True)
H.nodes.degree.ashist(bins=10, density=False)   # pandas DataFrame
```

### Stats with arguments

Some stats take arguments. Call the stat to set them:

```python
H.nodes.degree(order=2)              # count only the edges of order 2
H.nodes.degree(weight="w")           # weighted by the edge attribute "w"
H.edges.order(degree=3)              # count only the members of degree 3
```

Calling does NOT compute anything. Ask for the values with `.asdict()` or
another output method:

```python
H.nodes.degree(order=2).asdict()
```

### Filtering nodes or edges by a stat

```python
H.nodes.filterby("degree", 5)                       # degree == 5
H.nodes.filterby("degree", 5, mode="gt")            # > 5
H.nodes.filterby("degree", (2, 5), mode="between")  # 2 <= degree <= 5
H.edges.filterby("size", 4, mode="leq")             # size <= 4
```

Modes: `eq` (default), `neq`, `lt`, `gt`, `leq`, `geq`, `between`.

For node attributes:

```python
H.nodes.filterby_attr("color", "red")
H.nodes.filterby_attr("age", 18, mode="geq")
```

### Several stats at once

```python
H.nodes.multi(["degree", "clustering_coefficient"]).aspandas()
```

A DataFrame with one column per stat.

### Stats of your own, through a decorator

```python
@xgi.nodestat_func
def my_stat(net, bunch):
    return {n: net.degree(n) ** 2 for n in bunch}

H.nodes.my_stat.asdict()                          # works
H.nodes.my_stat.max()                             # works
H.nodes.filterby("my_stat", 100, mode="gt")       # works
```

The same with `edgestat_func`, `dinodestat_func` and `diedgestat_func`.

### Stats in drawing

Pass a stat to `xgi.draw` as it is; the colormap scaling is handled for
you:

```python
xgi.draw(H, node_fc=H.nodes.degree, node_size=H.nodes.clustering_coefficient)
```

Do not compute `.asdict()` first.

### Finding the stats there are

```python
[s for s in dir(H.nodes) if not s.startswith("_")]
[s for s in dir(H.edges) if not s.startswith("_")]
```

---

## Gotchas

Things that look as if they should work and do not, or that work otherwise
than a NetworkX-like library leads you to expect.

### `H.edges[idx]` returns attributes, not members

```python
H = xgi.Hypergraph([[1, 2, 3], [3, 4]])
H.edges[0]              # {}: the (empty) attribute dict, NOT the members
H.edges.members(0)      # {1, 2, 3}: the members of edge 0
```

The same for `H.nodes[n]`: it is the node's attribute dict, not the edges
that hold the node. Those are `H.nodes.memberships(n)`.

### Stats live on the view, not the network

```python
node = 3
H.degree              # a function (reached through __getattr__)
H.degree()            # dict, the same as H.nodes.degree.asdict()
H.degree(node)        # int: that node's degree
H.nodes.degree        # NodeStat object: the idiomatic form
H.nodes.degree.asdict()  # dict (the most common)
H.nodes.degree[node]  # int: one node, through __getitem__
```

**Prefer `H.nodes.<stat>` and `H.edges.<stat>`** to `H.<stat>()`. The
view gives you the whole stats interface.

### Only stats go through the network

`H.<name>` raises `AttributeError` for a view method that is not a stat, so
`H.filterby(...)`, `H.neighbors(...)`, `H.memberships(...)` and
`H.isolates(...)` do not work. Go through the view: `H.nodes.filterby(...)`,
`H.nodes.neighbors(...)`.

### The shape of what a view method returns

A view method that gives "the thing for one id, or for every id" follows one
rule:

- Called with no id, it returns `dict[id, T]`.
- Called with an id, it returns `T`.

| API | Without an id | With an id |
|---|---|---|
| `H.edges.members(e=None)` | `dict[edge_id, set]` | set |
| `H.nodes.memberships(n=None)` | `dict[node_id, set]` | set |
| `DH.edges.dimembers(e=None)` | `dict[edge_id, (set, set)]` | `(set, set)` |
| `DH.edges.head(e=None)` / `.tail(e=None)` | `dict[edge_id, set]` | set |
| `H.nodes.neighbors(id)` | none (the id is needed) | set |
| `H.degree(node=None)` (through the network) | `dict[node_id, int]` | int |
| `H.size(edge=None)` (through the network) | `dict[edge_id, int]` | int |

`members`, `dimembers`, `head`, `tail`, `memberships` and `dimemberships`
also take `dtype=list` for the values without the ids
(`for e in H.edges.members(dtype=list)`).

### Random number generators

`seed` takes an `int`, a `numpy.random.Generator`, or `None`:

- The same `int` in two calls gives the same result.
- The same `Generator` in two calls gives **different** results (its state
  moves on).
- `seed=None` draws fresh entropy, so two calls differ.

Read the register entry D43 (see "Where hypergraph_rs differs from XGI")
before you expect a seed to give the network XGI gives for it.

### Drawing: positions kept as a `pos` node attribute

```python
pos = xgi.barycenter_spring_layout(H, seed=1)
xgi.draw(H, pos=pos)                              # the usual pattern

# With pos kept as a node attribute:
H.set_node_attributes(pos, name="pos")
xgi.draw(H, pos=H.nodes.pos.asdict())             # through the pos stat
```

### Reading and writing

```python
xgi.write_hif(SC, "out.hif")   # use these
xgi.read_hif("out.hif")
# xgi.readwrite.json.read_json is internal; do not call it directly
```

HIF is JSON, so every attribute must be a JSON value. A layout's positions
are numpy arrays, which are not: `write_hif` raises `TypeError` for them.
Store lists instead:

```python
H.set_node_attributes({n: list(p) for n, p in pos.items()}, name="pos")
xgi.write_hif(H, "out.hif")
```

### How the classes differ

- `Hypergraph` allows multiedges and empty edges.
- `SimplicialComplex` stays closed under faces (they are added for you) and
  holds no multi-simplices. It has no `add_edge` / `remove_edge`; use
  `add_simplex`, `remove_simplex_id` and the rest. The wrong method raises
  `XGIError` with a hint.
- `DiHypergraph` edges are `(tail, head)` pairs, given as a tuple or a list.
  An edge given as a set raises `TypeError`.

### Building one class from another

```python
other_hypergraph, di_hypergraph, simplicial_complex = H, DH, SC
xgi.Hypergraph(other_hypergraph)      # copy
xgi.Hypergraph(di_hypergraph)         # each edge is its tail and head together
xgi.Hypergraph(simplicial_complex)    # every simplex an edge
```

### Exceptions

- `xgi.exception.XGIError`: the network refuses the call (a frozen network,
  a duplicate id, a `None` id, and so on).
- `xgi.exception.IDNotFound`: a node or edge id the network does not hold.
  It subclasses `xgi.exception.XGIException` and `KeyError`.
- `TypeError`: an argument of the wrong type; `ValueError`: the right type
  with a wrong value.

Do not catch `XGIError` to mean "any problem with the library"; many
failures raise a plain `TypeError` or `ValueError`. The exception classes
are the library's own, so `except xgi.exception.XGIError` works and an
`except` naming the real XGI's class does not (register entry D35).

---

## Idiomatic patterns

### Build, compute, draw

```python
import hypergraph_rs as xgi
import matplotlib.pyplot as plt

# Build
H = xgi.random_hypergraph(50, [0.1, 0.01], seed=1)

# Compute
print("Mean degree:", H.nodes.degree.mean())
print("Top 5 nodes by degree:", H.nodes.degree.argsort()[-5:][::-1])
top_nodes = H.nodes.filterby("degree", 10, mode="geq")

# Draw, encoding the stats directly
pos = xgi.barycenter_spring_layout(H, seed=1)
xgi.draw(H, pos=pos, node_fc=H.nodes.degree, node_size=H.nodes.degree)
plt.show()
```

### Keeping and reusing a layout

```python
pos = xgi.barycenter_spring_layout(H, seed=1)
H.set_node_attributes(pos, name="pos")

# Later, through the pos stat
xgi.draw(H, pos=H.nodes.pos.asdict())
```

Generators such as `xgi.ring_lattice(..., with_positions=True)` store `pos`
for you.

### Conversions

```python
data = [[1, 2, 3], [3, 4]]
xgi.to_hypergraph(data)              # from a list, dict, DataFrame, matrix, ...
xgi.to_dihypergraph([([1, 2], [3])])
xgi.to_simplicial_complex(data)

# Pairwise projections (networkx)
G = xgi.to_graph(H)                  # the clique projection
LG = xgi.to_line_graph(H)
B = xgi.to_bipartite_graph(H)

# I/O
H = xgi.Hypergraph(data)
xgi.write_hif(H, "out.hif")
H = xgi.read_hif("out.hif")
```

### Reproducibility from one Generator

```python
import numpy as np
rng = np.random.default_rng(42)

H = xgi.random_hypergraph(50, [0.1, 0.01], seed=rng)
pos = xgi.barycenter_spring_layout(H, seed=rng)
# The whole pipeline follows from the one seed.
```

The Generator's state moves on between calls (see "Gotchas").

### Algorithms (functions of a network)

```python
xgi.is_connected(H)
xgi.connected_components(H)
xgi.largest_connected_hypergraph(H)
xgi.clustering_coefficient(H)        # also H.nodes.clustering_coefficient
xgi.katz_centrality(H)               # also H.nodes.katz_centrality
xgi.h_eigenvector_centrality(H)
xgi.simplicial_fraction(H)
xgi.shortest_path_length(H)
```

The connected functions also take a `DiHypergraph`, whose components are
then the weakly connected ones (register entry D92).

Most algorithms with a value per node also have a stat, so they appear in
`dir(H.nodes)`. Use the stat to filter, aggregate or combine stats, and the
function when you just want the values.

### Linear algebra

```python
A = xgi.adjacency_matrix(H)
I = xgi.incidence_matrix(H)
L = xgi.laplacian(H)
W = xgi.clique_motif_matrix(H)
```

All take `index=True` to return the maps from ids to rows as well.

### Inspecting and cleaning a network

```python
other_H = H.copy()
H.num_nodes, H.num_edges
H.cleanup(isolates=False, singletons=False, empties=False, multiedges=False,
          connected=True, relabel=True)
H.copy()
H == other_H
```

`cleanup()` by default removes isolated nodes, singleton edges, empty
edges and multiedges, keeps the largest connected component, and relabels
the nodes with consecutive integers. Pass `True` for a flag to keep that
thing.

---

## Where hypergraph_rs differs from XGI

The library does what XGI 1.1 does, measured call by call against XGI
itself. Where it does not, the difference is deliberate and written down in
a register of divergences, each with an id (D7, D43, ...), what the library
does, what XGI does, and why. Most are XGI bugs the library does not copy,
such as an error that leaves a network half changed. The register ships
with the package:

```python
import json
from importlib.resources import files

manifest = json.loads(files("hypergraph_rs").joinpath("compat/manifest.json").read_text())
register = {d["id"]: d for d in manifest["divergences"]}
register["D7"]["ours"]       # what the library does
register["D7"]["xgi"]        # what XGI does
register["D7"]["class"]      # "upstream-bug": XGI's behaviour is a bug
manifest["xgi_target"]       # the XGI version it matches: "1.1"
```

Before you rely on an XGI quirk, look it up there. The ones agents meet
most:

- A copy of a frozen network stays frozen (D13).
- An edge refused for one of its members is not added at all; XGI keeps
  part of it (D7).
- The order of an edge's members in the files the library writes, and of
  the records of a HIF file, does not depend on Python's hash seed (D45,
  D61).

The network is held in Rust, so the private dicts XGI's code reaches into
(`H._node`, `H._edge`, `H._node_attr`, `H._edge_attr`) are live mappings over
it rather than dicts: `H._edge[e]` reads one edge, a write goes through the
network's methods and keeps it consistent, a copy (`.copy()`, `dict(...)`)
is a plain dict, and `isinstance(H._edge, dict)` is False (D27).
