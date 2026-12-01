# Register changes from the 2026-12-01 linalg and centrality pass

The parity audit's seventh batch: the linear algebra and spectral centralities that were still deferred. Before
it, `boundary_matrix`, `hodge_laplacian`, `adjacency_tensor`, `pairwise_incidence`, `ttsv1`, `ttsv2`,
`h_eigenvector_centrality`, `z_eigenvector_centrality`, `uniform_h_eigenvector_centrality`,
`node_edge_centrality`, `line_vector_centrality`, `find_triangles` and `binomial_sequence` were deferred stubs,
the node and edge views had no `h_eigenvector_centrality`, `z_eigenvector_centrality` or
`node_edge_centrality` stat, and `clique_eigenvector_centrality` was a power iteration.

Now the computations are in the Rust core: `utils::tensor` (the Banerjee tensor products by generating
functions, edge by edge, with XGI's choice of method), `linalg::hodge` (boundary matrices and Hodge
Laplacians, each simplex oriented by its sorted members), `linalg::adjacency_tensor`, a Lanczos eigensolver
for the Perron vectors (`linalg::eigen`, crate-private) and the five iterations in `algorithms::centrality`.
The Python modules `algorithms/centrality.py`, `linalg/hodge_matrix.py`, `linalg/hypergraph_matrix.py` and
`utils/tensor.py` keep XGI's signatures and docstrings, draw XGI's random starts from `seed` with numpy, and
warn as XGI warns. XGI's tensor code carries the Battelle Memorial Institute license, which
`LICENSE-XGI.md` reproduces.

Measured in the repository's `.venv` (Python 3.14.6, `xgi==1.1`, numpy 2.5.5, scipy 1.18.1, networkx 3.7)
against the library built with `maturin develop --release`, each probe run on both libraries side by side.
`tests/ported/test_linalg_centrality_differential.py` repeats the comparisons on random connected hypergraphs
(nonuniform and 2-, 3- and 4-uniform) and simplicial complexes with integer, string and mixed ids (429 cases),
under `PYTHONHASHSEED` 0, 1, 42 and random, and checks the tensor products against the Banerjee tensor built
entry by entry with exact weights. Eight of XGI's own tests are no longer excluded and pass; the two that pin
XGI's answers where they are wrong are now excluded as divergences (D70, D77).

## Fixes with no register entry

Each of these now agrees with XGI.

- **`boundary_matrix` and `hodge_laplacian`** equal XGI's exactly, index dictionaries included, for every
  order from -1 to past the top, with and without orientations, and raise XGI's `KeyError` for a missing
  orientation and its `AttributeError` for a `Hypergraph` of order 2 or more. In Rust, `boundary_matrix` orients
  each simplex by node insertion order, and `boundary_matrix_with` takes the reference order as a function; the
  binding passes XGI's (numbers before strings, each sorted). `B_k B_{k+1} = 0` holds.
- **`adjacency_tensor`** equals XGI's exactly when the network has an edge of the order (D75 otherwise). The
  dense tensor is allocated by numpy, so one too large for memory raises numpy's `MemoryError`; the Rust
  function returns `LinalgError::TensorTooLarge` before allocating.
- **`ttsv1`, `ttsv2` and `pairwise_incidence`.** `ttsv1` and the off-diagonal of `ttsv2` agree with XGI to
  1e-12 relatively on hypergraphs whose largest edge has up to 5 nodes, and both agree with a sum over the
  tensor's entries to rounding, diagonal included (D70). Node keys index `a` as numpy indexes it.
  `pairwise_incidence` leaves out XGI's second pass, which adds `(n, n)` pairs to sets that already hold them.
- **`h_eigenvector_centrality`, `uniform_h_eigenvector_centrality` and `node_edge_centrality`** run XGI's
  iterations from the same start (drawn from the same `seed`) and agree with XGI to 1e-12, warnings included,
  on every random case. Both libraries keep XGI's unshifted iteration, which does not converge on a bipartite
  graph; both warn there.
- **`z_eigenvector_centrality`** agrees with XGI to 1e-5, the tolerance of XGI's inner eigensolver
  (`eigsh(tol=1e-5)`), on uniform hypergraphs that are not bipartite graphs; the library's inner solve runs to
  1e-12. Where it converges, the result is a Z-eigenvector of the tensor to a relative residual below 1e-5. When
  a duplicated edge takes all the weight, the limit has zero entries and both stopping rules compare ratios of
  entries at the solver's noise floor, so the values agree and the warnings may not.
- **`line_vector_centrality`** agrees with XGI to 1e-5 (networkx's tolerance) on hypergraphs with the ids 0 to
  n - 1 and no duplicate edges (D77 otherwise).
- **The stats.** `H.nodes.h_eigenvector_centrality`, `H.nodes.z_eigenvector_centrality` (10 iterations, as in
  XGI), and `H.nodes.node_edge_centrality` and `H.edges.node_edge_centrality` are bound; 8 entries of
  `compat/method_gaps.toml` are closed.
- **`find_triangles` and `binomial_sequence`** are XGI's Python.

## Fixed in the library

- **`clique_eigenvector_centrality` on a bipartite clique graph.** The library's power iteration oscillated
  between the two eigenvectors of `rho` and `-rho`; the Lanczos solver returns the Perron vector (D71 for
  XGI's own behaviour there).

## Known limit, not a divergence

The tensor products evaluate the generating functions in `f64`, term by term as XGI does, so they are
accurate while the terms `a_u^k / k!` stay in range. Against exact rational arithmetic, for a hypergraph with
one large edge plus two small ones and `a` summing to 1 (as the centralities iterate it), the relative error of
`ttsv1` is at most 1.3e-14 for an edge of up to 80 nodes, 4.3e-5 at 100, and there is no correct digit from
about 110 nodes, where the terms underflow; from 171 nodes `(r - 1)!` overflows and the products are NaN.
XGI's products are wrong from about 20 nodes (D72) and raise `OverflowError` from 171. Rescaling the series
variable per edge, with the weights in logarithms, would carry the range to any edge whose product is a normal
`f64`; that is left for a later pass. The limit is stated in the `utils::tensor` module documentation.

## Found, not changed

`Hypergraph`, `SimplicialComplex` and their `add_edges_from` / `add_simplices_from` read the input format from
the first item, and both libraries refuse a first edge of mixed ids whose first member is a `str`:
`Hypergraph([['a', 1, 2]])` raises `XGIError("Members cannot be specified as a string")` in both. For a first
edge of four or more members the library raises `XGIError("Invalid ebunch format")` where XGI raises that
message (`TypeError` for a `SimplicialComplex`). The edge is valid in both; this belongs to the constructors'
pass, not this one, and the differential test builds its first simplex with numbers first.

## Verdicts

63 entries ship: 8 new (D70 to D77).

- **D70**, new, upstream-bug. `ttsv2`'s diagonal is the tensor's; XGI's convolution branch reads `a[v1]` for
  every member. The Z-eigenvector centrality of a nonuniform hypergraph follows it.
- **D71**, new, upstream-bug. The clique and Z-eigenvector centralities of a bipartite graph are the Perron
  vector; XGI's `eigsh(which="LM")` returns the eigenvector of `-rho` at random.
- **D72**, new, upstream-bug. `banerjee_coeff` is exact; XGI's cancels from edges of about 14 nodes, and is off
  by a factor of 516 at 37.
- **D73**, new, upstream-bug. A single node scores 1; XGI raises.
- **D74**, new, upstream-bug. `max_iter=0` returns the start; XGI raises `UnboundLocalError`.
- **D75**, new, divergence. `adjacency_tensor` with no edge of the order keeps the dtype and the index.
- **D76**, new, upstream-bug. Singleton edges are left out of the uniform H-eigenvector update.
- **D77**, new, upstream-bug. `line_vector_centrality` takes any ids, counts every edge and converges.

### Ready-to-paste TOML

```toml
[[divergence]]
id = "D70"
api = "utils.tensor.ttsv2(pair_dict, edge_dict, r, a, n) on its diagonal, and z_eigenvector_centrality (and H.nodes.z_eigenvector_centrality), which iterates it, for a hypergraph with edges smaller than its largest"
ours = "T a^(r-2) of the Banerjee tensor: the diagonal entry (v, v) of an edge of l < r nodes is built from each other member u's series in a[u]. For the edges [[0, 1], [1, 2, 3]] and a = (0.1, 0.2, 0.3, 0.4) the diagonal is (a1/3, a0/3, 0, 0), as the sum over the tensor's entries gives. For [[1, 2], [2, 3, 4]] and max_iter=10000, z_eigenvector_centrality gives {1: 0.49218, 2: 0.49225, 3: 0.00779, 4: 0.00779}, a Z-eigenvector of the tensor to a relative residual of 7.9e-7."
xgi = "When 2**(l - 1) >= (r - 2)(l - 1), as for every edge smaller than r when r <= 4 and every edge of r - 1 nodes from r = 6, the diagonal's convolution branch builds every other member's series from a[v1]: the example's diagonal is (a0/3, a1/3, 0, 0). Its test pins z_eigenvector_centrality of [[1, 2], [2, 3, 4]] at {1: 0.45497, 2: 0.45900, 3: 0.04301, 4: 0.04301}, whose residual against the tensor is 2.9e-3. Neither library converges there in 10000 iterations; both warn."
class = "upstream-bug"
reason = "Aksoy, Amburg and Young define the diagonal by the same generating function as the other entries, with each member's own entry of a; XGI's subset-expansion branch and its off-diagonal branch do so, and only the diagonal's convolution branch reads a[v1]. A uniform hypergraph is not affected, as an edge of r nodes adds nothing to the diagonal. tests/ported/algorithms/test_centrality.py::test_z_eigenvector_centrality pins XGI's value and is excluded. Found by the 2026-12-01 linalg and centrality pass."

[[divergence]]
id = "D71"
api = "clique_eigenvector_centrality(H) and z_eigenvector_centrality(H) when the clique graph is bipartite (every edge of two nodes and no odd cycle, as in a tree)"
ours = "The Perron vector, the eigenvector of the largest eigenvalue rho, positive for a connected network: Lanczos with full reorthogonalization to a residual of tol * rho. The same answer in every run."
xgi = "eigsh(which='LM') returns an eigenvector of the eigenvalue of largest magnitude, and a bipartite graph has two, rho and -rho; ARPACK's random start picks one. On 200 random trees of 6 to 12 nodes, clique_eigenvector_centrality returned the -rho vector, with negative entries, 81 times, and z_eigenvector_centrality ended more than 1e-3 from the Perron vector 195 times."
class = "upstream-bug"
reason = "Eigenvector centrality is the Perron vector, and XGI's own inner function asks for the largest real eigenvalue (LR_evec). The library's previous clique_eigenvector_centrality, a power iteration, oscillated on the same graphs. Found by the 2026-12-01 linalg and centrality pass."

[[divergence]]
id = "D72"
api = "utils.tensor.banerjee_coeff(size, max_size), and ttsv1, ttsv2, h_eigenvector_centrality and z_eigenvector_centrality through it, for a hypergraph whose largest edge has about 14 nodes or more"
ours = "The number of surjections of max_size positions onto size elements, from the recurrence Surj(r, l) = l * (Surj(r - 1, l) + Surj(r - 1, l - 1)) of nonnegative terms: exact while it fits 53 bits, and within 2r units of 2**-53 relatively beyond (at most 0.12 r measured, for r up to 60). ttsv1 of one edge of 37 nodes with a = 1 gives every node 1, as the tensor does."
xgi = "The alternating sum of (-1)**j * scipy.special.comb(l, j) * (l - j)**r in floating point, which cancels. The largest relative error over l is 4.6e-11 at r = 14, 2.1e-7 at r = 20, 1.3e-4 at r = 25, 5.4% at r = 30, a factor of 516 at r = l = 37 and 3.2e4 at r = l = 40. ttsv1 of one edge of 37 nodes with a = 1 gives 0.0019; of 60 nodes, 3.1e-16; of 120 nodes, -7.0e-49; from 171 nodes it raises OverflowError."
class = "upstream-bug"
reason = "The coefficient is an integer count, and every weight l / alpha of the tensor products comes from it. XGI's own test_h_eigenvector_centrality_xgi_data runs the H-eigenvector centrality on email-enron, a dataset of email recipients (not measured here: the loader needs the network). Found by the 2026-12-01 linalg and centrality pass."

[[divergence]]
id = "D73"
api = "h_eigenvector_centrality, z_eigenvector_centrality and clique_eigenvector_centrality of a network with one node; line_vector_centrality of one node and no edge"
ours = "{n: 1.0}, the only 1-normalized score. line_vector_centrality gives {n: []}, as both libraries give for a node whose only edges are singletons."
xgi = "h_eigenvector_centrality raises ZeroDivisionError, z_eigenvector_centrality ValueError('factorial() not defined for negative values'), clique_eigenvector_centrality TypeError (scipy's eigsh needs k < N), and line_vector_centrality of a lone node NetworkXPointlessConcept."
class = "upstream-bug"
reason = "A network of one node is connected, and a 1-normalized centrality gives its node 1; XGI's node_edge_centrality does. Found by the 2026-12-01 linalg and centrality pass."

[[divergence]]
id = "D74"
api = "uniform_h_eigenvector_centrality(H, max_iter=0) and node_edge_centrality(H, max_iter=0) on a connected network"
ours = "No iteration: the start, 1-normalized (the random start drawn from seed; for node_edge_centrality the uniform vectors), with the warning 'Iteration did not converge!'."
xgi = "UnboundLocalError(\"cannot access local variable 'x_new' where it is not associated with a value\"), and 'new_x' for node_edge_centrality: the loop never runs and its result is read."
class = "upstream-bug"
reason = "max_iter is the maximum number of iterations, and 0 is one; h_eigenvector_centrality and z_eigenvector_centrality return their start for it in both libraries. Found by the 2026-12-01 linalg and centrality pass."

[[divergence]]
id = "D75"
api = "adjacency_tensor(H, order, normalized, index) when H has no edge of order + 1 nodes"
ours = "Zeros of the tensor's shape, float when normalized and int otherwise, as when there are edges; with index=True the node index {0: n0, 1: n1, ...}."
xgi = "Integer zeros whatever normalized is, and an empty dict for the index."
class = "divergence"
reason = "The dtype and the index follow the arguments and the network, not whether an edge of that order exists, so code that indexes the tensor by node needs no special case. Found by the 2026-12-01 linalg and centrality pass."

[[divergence]]
id = "D76"
api = "uniform_h_eigenvector_centrality(H) when H has singleton edges (is_uniform leaves them out)"
ours = "Singleton edges are left out of the update, as is_uniform leaves them out: adding the singleton [0] to [[0, 1, 2], [1, 2, 3], [2, 3, 4], [0, 3, 4]] leaves the centrality at {0: 0.1837, 1: 0.1893, 2: 0.2188, 3: 0.2188, 4: 0.1893}."
xgi = "Each singleton adds 1, the empty product, to its node's update, a constant that makes the update inhomogeneous, so the result depends on the normalization: the same singleton moves node 0 to 0.4589 and the others to {1: 0.1305, 2: 0.1400, 3: 0.1400, 4: 0.1305}."
class = "upstream-bug"
reason = "Benson's H-eigenvector equation for an m-uniform hypergraph has a term of degree m - 1 for each edge; a singleton has no other member and no such term, and is_uniform already counts the hypergraph uniform without it. Found by the 2026-12-01 linalg and centrality pass."

[[divergence]]
id = "D77"
api = "line_vector_centrality(H)"
ours = "Any node ids, and every edge counted, duplicates included: [[0, 1], [1, 2], [1, 2]] gives {0: [0.2887], 1: [0.8660], 2: [0.5774]}. The line graph's eigenvector centrality is its Perron vector, L2-normalized as networkx normalizes it, from the Lanczos solver: a path of 31 nodes gives its middle node 0.2537."
xgi = "The ids must be 0 to n - 1, else ValueError('Nodes must be written with the Pythonic indexing (0,1,2...)'): [[1, 2], [2, 3]] raises. Edges are keyed by their member tuple, so of two equal edges only the last is counted: the example gives {0: [0.2887], 1: [0.5774], 2: [0.2887]}. networkx.eigenvector_centrality stops after 100 power iterations: a path of 31 nodes raises PowerIterationFailedConvergence."
class = "upstream-bug"
reason = "XGI's docstring takes any hypergraph, and the line graph it builds has a node for every edge, duplicates included; only the lookup that maps edges back to nodes is keyed by members. tests/ported/algorithms/test_centrality.py::test_line_vector_centrality expects string ids to raise and is excluded. Found by the 2026-12-01 linalg and centrality pass."
```
