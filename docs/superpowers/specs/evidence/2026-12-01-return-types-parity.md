# Register changes from the 2026-12-01 return-types pass

A pass that followed the layout pass. It makes the matrices, the Laplacians, the spectral clustering, the
assortativities, the Katz centrality, the shortest paths, `connected_components` and `powerset` XGI's code or
XGI's types; retires D24, D25, D36 and D37; rewords D1-ripple; and adds D88.

## What was wrong

A sweep of every public function's result type against XGI 1.1 found these, all with the right values or
close to them:

- `incidence_matrix`, `adjacency_matrix`, `degree_matrix` and `clique_motif_matrix` gave `float64` where XGI
  gives `int64` (D36), and `intersection_profile` a `csr_array` where XGI gives a `csc_array` (D37). The
  Laplacians were computed in Rust from dense matrices, so their entries could differ from XGI's in the last
  place.
- `katz_centrality` gave Python floats where XGI gives `numpy.float64` (D37), and so did
  `dynamical_assortativity`.
- `single_source_shortest_path_length` gave float distances where XGI gives `int` (and `numpy.inf` for a node
  not reached); `shortest_path_length` and `connected_components` gave lists where XGI gives generators (D25);
  `powerset` a list where XGI gives an `itertools.chain` (D24), and it refused `max_size=-1`, which XGI
  documents as "no subset".
- `degree_assortativity(exact=False)`, XGI's default, raised `NotImplementedError`, and
  `assortativity._choose_degrees` was a stub.
- `spectral_clustering` ran the core's own power iteration and k-means: no result, label type or error was
  XGI's (`k=0` gave every node 0 where XGI raises `ValueError`; the labels were `int`, XGI's are `numpy.int64`),
  and `communities.spectral._kmeans` did not exist.

## What changed

`hypergraph_rs/linalg/hypergraph_matrix.py` and `laplacian_matrix.py` are XGI's files over the library's
networks. With XGI's default weight, `incidence_matrix` takes its CSR structure from the Rust core
(`_incidence_structure`) instead of looping over the members in Python; the matrix is the one XGI's loop builds
(canonical CSR, `int64`, the same index dtypes), and a test checks it against the loop. The old Rust matrix
bindings are removed; the core's `hypergraph_rs::linalg` is unchanged for Rust callers.

`communities/spectral.py` is XGI's code: XGI's normalized Laplacian, `eigsh` with the start vector of the same
seed, and XGI's Forgy start and random draws, so a `numpy.random.Generator` seed advances as in XGI. The
k-means is corrected (D88). `algorithms/assortativity.py` is XGI's file. `katz_centrality` keeps the core's
series and returns `numpy.float64` values, in the function and in the stat. `single_source_shortest_path_length`
keeps the core's breadth-first search and returns XGI's `int` distances; `shortest_path_length` and
`connected_components` are XGI's generators over the core's searches; `powerset` is XGI's code. The Rust bindings
of `spectral_clustering`, the two assortativities, `connected_components`, `shortest_path_length` and `powerset`
are removed; `katz_centrality` and `single_source_shortest_path_length` stay as private bindings.

The core's own `communities::kmeans` compared its first assignment with an all-zero one and could stop before
any centroid moved; it now compares each assignment only with the one before it.

D1-ripple is kept and measured again on XGI 1.1's code: the guard is now in `laplacian_matrix.py`, the one change
from XGI's code there. With an empty edge, XGI's sparse matrix is finite (the sparse product never multiplies the
empty column's infinite `1 / De`) but warns, and its dense matrix is all NaN; the library's matrix is XGI's for
the network without that edge, sparse or dense, without a warning. With no nodes and only empty edges, XGI's
matrix products raise `ValueError`; the library gives the empty matrix XGI gives for a network without nodes.

D88: XGI's `_kmeans` is not Lloyd's algorithm. `np.mean(vectors[cluster_id])` has no axis, so each centroid is
one number, the mean of every coordinate of the cluster, and lies on the diagonal. The stopping test compares
each assignment with `previous_clusters`, random labels drawn at the start and never updated, so the loop runs
`max_iter` rounds unless an assignment happens to equal those labels. `k=1` labels every node 1, where the
docstring says the clusters begin at 0. An empty cluster's centroid is the mean of nothing, NaN with a
`RuntimeWarning`, and every distance to it is NaN. On `X = [[0, 10], [0, 11], [10, 0], [11, 0]]` with `k=2`,
XGI gives `{0: 0, 1: 1, 2: 0, 3: 1}` for seed 0 and puts every vector in one cluster, with two
`RuntimeWarning`s, for seeds 1 and 2; the library gives `{0: 0, 1: 0, 2: 1, 3: 1}` for every seed. Here each
centroid is its cluster's mean in every dimension, the loop stops when an assignment repeats the one before it,
the empty clusters take the vectors farthest from their centroids (one each, the farthest first), and `k=1`
labels every node 0. The random draws are XGI's, including the unused initial labels, so the generator state and
the first assignment are XGI's. `spectral_clustering` with `k` equal to the number of nodes, which XGI's
docstring allows (it raises only for more clusters than nodes), uses the full eigendecomposition where XGI's
`eigsh` raises `TypeError`.

## Measured

In the repository's `.venv` (Python 3.14.6, `xgi==1.1`, numpy 2.5.5, scipy 1.18.1), against the library built
with `maturin develop --release`.

- `tests/ported/test_linalg_types_differential.py` (1,696 cases) runs every matrix and Laplacian on both
  libraries over nine networks (int, str and edge ids, multi-edges, isolated nodes, nodes only, an empty edge,
  the empty network, a simplicial complex), sparse and dense, every order, `s`, `weighted`, `index`,
  `rescale_per_node`, four weight functions (int, float, bool and edge-size values) and edge weights. The type,
  format, dtype, index dtypes, `indptr`, `indices` and `data` (or the dense array), the index dictionaries in
  order, the warnings and the errors agree exactly; the default-weight incidence matrix equals the loop's.
  D1-ripple is checked against XGI's matrix for the network without the empty edge.
- `tests/ported/test_spectral_differential.py` (95 cases): the errors, the first assignment (`max_iter=1`) with
  its `numpy.int64` labels and the generator state are XGI's on a fixed network and three random ones for
  `k` = 2, 3, 4 and three seeds; each result is a fixed point of Lloyd's iteration, checked with independent
  numpy code; and D88's cases (`k=1`, `k` equal to the number of nodes, an empty cluster, convergence before
  `max_iter`).
- `tests/ported/test_algorithm_types_differential.py` (168 cases): the Katz centrality and its stat are
  `numpy.float64` in the same key order (values to 1e-12, as the core sums the series in another order); the
  dynamical and degree assortativities, every kind, exact or sampled, with int and Generator seeds, are XGI's bit
  for bit and leave the Generator in XGI's state; `_choose_degrees` agrees; the distances are XGI's values and
  types; `shortest_path_length` and `connected_components` are generators with XGI's items; `powerset` is a
  single-use `itertools.chain` with XGI's items for ten argument sets, `max_size=-1` included.
- XGI's own `communities/test_spectral.py` (`TestKMeans`, 3 tests) and `algorithms/test_assortativity.py`
  (`test_choose_degrees`, `test_degree_assortativity`) now run; 5 exclusions are removed.

### Ready-to-paste TOML

```toml
[[divergence]]
id = "D1-ripple"
api = "normalized_hypergraph_laplacian(H) when H has an empty edge"
ours = "The empty edge adds nothing: its column of the incidence matrix is zero, so the Laplacian is XGI's for H without that edge, sparse or dense, with no warning. With no nodes and only empty edges, the empty 0 x 0 matrix that XGI gives for a network without nodes."
xgi = "1 / De is infinite for the empty edge: the dense matrix (sparse=False) is all NaN, and the sparse one is finite (the product never reaches the empty column) with a RuntimeWarning for the division. With no nodes and only empty edges, ValueError from the product of the 0 x 0 incidence matrix with the 1 x 1 edge weights."
class = "upstream-bug"
reason = "The Laplacian sums a term over each edge's members, and an empty edge has none; XGI's NaN is 0 * inf, not the formula. The guard is the one change from XGI's code in linalg/laplacian_matrix.py. Measured again on XGI 1.1's code by the 2026-12-01 return-types pass."
[[divergence]]
id = "D88"
api = "spectral_clustering(H, k, max_iter, seed) and communities.spectral._kmeans(X, k, max_iter, seed)"
ours = "Lloyd's k-means from XGI's Forgy centroids: each centroid is its cluster's mean in every dimension, the loop stops when an assignment repeats the one before it, the empty clusters take the vectors farthest from their centroids, and k=1 labels every node 0. _kmeans([[0, 10], [0, 11], [10, 0], [11, 0]], 2) gives {0: 0, 1: 0, 2: 1, 3: 1} for every seed. spectral_clustering with k equal to the number of nodes uses the full eigendecomposition. The random draws, the first assignment, the numpy.int64 labels and the errors are XGI's."
xgi = "Each centroid is np.mean of its cluster without an axis, one number on the diagonal; the stopping test compares with random initial labels that are never updated, so the loop runs max_iter rounds; k=1 labels every node 1; an empty cluster's centroid is NaN, with a RuntimeWarning. The same _kmeans gives {0: 0, 1: 1, 2: 0, 3: 1} for seed 0 and one cluster for seeds 1 and 2. spectral_clustering with k equal to the number of nodes raises TypeError from eigsh."
class = "upstream-bug"
reason = "XGI's docstrings describe k-means and clusters that begin at 0, and raise only for more clusters than nodes; the code averages each cluster into a scalar and never updates its stopping test. The corrected algorithm keeps every random draw, so a Generator seed advances as in XGI. Found by the 2026-12-01 return-types pass."
```

## Verdicts

63 entries ship: D24, D25, D36 and D37 retired, D1-ripple reworded, D88 new.
