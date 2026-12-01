# Register changes from the 2026-12-01 generators pass

The parity audit's eighth batch: the generators that were still deferred. Before it,
`uniform_stochastic_block_model`, `uniform_planted_partition_model`,
`degree_corrected_stochastic_block_model_hypergraph`, `shuffle_hyperedges`, `node_swap`, `flag_complex`,
`flag_complex_d2`, `random_flag_complex` and `random_flag_complex_d2` were deferred stubs.

Now they are XGI's Python over the library's classes, in `generators/uniform.py`, `generators/random.py`,
`generators/randomizing.py` and `generators/simplicial_complexes.py`. They draw from
`numpy.random.default_rng(seed)` as XGI does, so the same seed gives XGI's network, id for id, except where
a register entry below says otherwise. networkx stays optional: the flag complexes raise `XGIError` naming it
when it is missing.

Porting the degree-corrected SBM led to the skip sampler it shares with `chung_lu_hypergraph`, and from there
to the Rust crate's skip sampler, which `fast_random_hypergraph`, `uniform_erdos_renyi_model` and
`chung_lu_hypergraph` use. Four defects were found there and fixed (D80, D81, D83).

Measured in the repository's `.venv` (Python 3.14.6, `xgi==1.1`, numpy 2.5.5, networkx 3.7) against the
library built with `maturin develop --release`, each probe run on both libraries side by side.
`tests/ported/test_generators_differential.py` (172 cases) repeats the comparisons. Twelve of XGI's own tests
are no longer excluded and pass: the nine generator tests except `test_node_swap`, the spectral clustering
test on a stochastic block model, and the three layout tests that build a flag complex. `test_node_swap` is
now excluded under D33: it sets node attributes with `H.nodes[n][key] = value`.

## Fixes with no register entry

Each of these now agrees with XGI.

- **`uniform_stochastic_block_model` and `uniform_planted_partition_model`** equal XGI's networks for the same
  seed on 1 to 3 blocks and m = 2, 3 and 4, and raise XGI's errors with XGI's messages.
- **`degree_corrected_stochastic_block_model_hypergraph`** equals XGI's code with the one-line correction of
  D80, for the same seed, id for id, and warns as XGI warns. A group whose degrees or sizes sum to 0 joins
  nothing; XGI's `except ZeroDivisionError` never fires for a numpy `omega` entry, which divides to `inf` or
  `nan` with a `RuntimeWarning`, and its walk then draws nothing either.
- **The flag complexes** equal XGI's simplicial complexes, simplex ids included, for networkx graphs with
  integer and string nodes, every `max_order` from 1 to 4, and with `ps`, `p2` and seeds.
- **`node_swap`** gives XGI's members for every edge, orders `None` to 3 (D79 for order 0, positions and
  attributes).
- **`shuffle_hyperedges`** equals XGI's network for the same seed on sparse networks with integer or string
  ids, where XGI's draws repeat no edge (D82 otherwise).

## Fixed in the library

- **`chung_lu_hypergraph`** skipped one candidate too many, as XGI does (D80), and gave every node every
  edge when all degrees were 0 (D83).
- **The Rust skip sampler** (`generators::rng::geometric`) divided by `ln(1 - p)`, which is 0 below
  `p = 2^-53`, and read the infinite quotient as a skip of 1: `fast_random_hypergraph(30, [0, 1e-17])` drew
  all 4060 candidates, and `uniform_erdos_renyi_model(1500, 8, 10, p_type="degree")` did not finish (it would
  walk 6.2e20 candidates). It now divides by `ln_1p(-p)` and returns a `u128`.
- **Candidate counts above 2^64.** `comb` saturated at `u64::MAX`, so the candidates past it were never drawn,
  and `n^m` for `multiedges=True` overflowed `u64` (a panic in debug builds, a wrapped count in release
  builds). The samplers now index candidates in `u128` with an exact binomial (`comb_u128`), and refuse a
  count above 2^128 (D81).
- **`uniform_erdos_renyi_model` with m = 0** computed `m - 1` in `usize`: a panic in debug builds (D84).

## Found, not changed

- **Candidate spaces above 2^128.** XGI's Python integers index any count; the library raises (D81). A
  sampler that draws the number of edges from its binomial and then distinct uniform m-sets would need no
  index and has no limit; it is left for a later pass.
- **`density` and `incidence_density` with large binomials.** `algorithms::properties` computes `C(n, k)` as
  `n! / (n - k)!` over `k!` in `u128` without overflow checks, which wraps in release builds: on 99 nodes,
  `density(H, order=20)` is 6.3e-17 where XGI's is 4.9e-20, and `density(H, max_order=40)` 5.3e-19 where
  XGI's is 2.3e-27. `algorithms::simpliciality` has the same binomial and `2^max_size` in `i128`. This
  belongs to the next pass.

## Verdicts

70 entries ship: 7 new (D78 to D84), and D43 reworded.

- **D43**, reworded, divergence. The generators bound from Rust draw from PCG64; the ones this pass ported in
  Python draw from numpy, as XGI does.
- **D78**, new, upstream-bug. A block of probability 1 in the uniform SBM takes every tuple of distinct
  nodes; XGI raises `TypeError`.
- **D79**, new, upstream-bug. `node_swap` swaps in place, so edges keep ids, positions and attributes, and
  order 0 means the singletons.
- **D80**, new, upstream-bug. Chung-Lu and the DCSBM draw each node-edge pair with the model's probability;
  XGI's skip draws 23% and 38% fewer incidences than the model in the cases measured.
- **D81**, new, upstream-bug. The skip sampler draws below `p = 2^-53` and over more than 2^64 candidates;
  XGI draws no edge below `p = 1.1e-16`.
- **D82**, new, upstream-bug. `shuffle_hyperedges` redraws a repeated edge and keeps id types.
- **D83**, new, upstream-bug. Chung-Lu with all-zero degrees or no edge gives the nodes; invalid values raise.
- **D84**, new, divergence. `uniform_erdos_renyi_model` refuses m = 0.

### Ready-to-paste TOML

```toml
[[divergence]]
id = "D43"
api = "Every seeded random generator bound from Rust (watts_strogatz_hypergraph, network_geometry_flavor, simplicial_chung_lu_hypergraph, random_nested_hypergraph, chung_lu_hypergraph, fast_random_hypergraph, uniform_erdos_renyi_model, and the rest)"
ours = "The same seed gives the same result in the library, but not XGI's result: the draws come from a PCG64 stream, not numpy's. seed=None draws a fresh seed from os.urandom, so two unseeded calls differ, as in XGI."
xgi = "numpy.random.default_rng(seed): the same seed gives numpy's stream; seed=None draws fresh entropy, so two unseeded calls differ."
class = "divergence"
reason = "Seeded parity with numpy's streams is not a goal for the Rust generators: the library promises the same statistical properties, which tests/test_generator_statistics.py checks against XGI 1.1 over 200 seeds per parameter set. The generators ported in Python (uniform_stochastic_block_model, uniform_planted_partition_model, degree_corrected_stochastic_block_model_hypergraph, shuffle_hyperedges and the four flag complexes) draw from numpy.random.default_rng(seed) as XGI does and give XGI's network for the same seed, D80 and D82 aside. Rust and Python users of 0.3.0 also get other hypergraphs than 0.2.0 gave for watts_strogatz_hypergraph. Until the 2026-11-30 parity audit the Python layer read seed=None as seed 0, so unseeded ensembles were N copies of one sample; that half is gone. The Rust crate keeps None as seed 0."

[[divergence]]
id = "D78"
api = "uniform_stochastic_block_model(n, m, p, sizes) with an entry of p equal to 1"
ours = "The block contributes every m-tuple of distinct nodes taken one from each of its communities, as the general branch does when every trial succeeds: sizes [3, 2], m = 2 and p = [[1, 0], [0, 1]] give the 6 ordered pairs of the first community and the 2 of the second, 8 edges, each pair twice."
xgi = "The shortcut for p == 1 takes the product over the communities' lists rather than their members and raises TypeError(\"cannot use 'list' as a set element (unhashable type: 'list')\")."
class = "upstream-bug"
reason = "XGI checks that the entries of p are in [0, 1], so 1 is accepted, and the general branch, which XGI runs for every other value, tends to this result as p tends to 1: p = 1 - 2**-53 draws the same 8 edges. Found by the 2026-12-01 generators pass."

[[divergence]]
id = "D79"
api = "node_swap(H, nid1, nid2, order)"
ours = "Each edge of the order that holds one of the two nodes gains the other and then loses the first, in place, so it keeps its id, its position and its attributes; order=0 swaps in the singletons only. For [[1], [2], [1, 3], [2, 4], [2, 3, 4]] with w=5 on edge 2, node_swap(H, 1, 2, order=1) keeps the edge order [0, 1, 2, 3, 4] and gives edge 2 = {2, 3} with w=5; node_swap(H, 1, 2, order=0) changes edges 0 and 1 only."
xgi = "Removes every edge of the order and adds it back under its id, swapped, so those edges move to the end and lose their attributes (with order=None, every edge loses them): the order=1 call gives the edge order [0, 1, 4, 2, 3] and edge 2 without w. order=0 is read as no order (`if order:`), so the order=0 call swaps in every edge: {0: {2}, 1: {1}, 2: {2, 3}, 3: {1, 4}, 4: {1, 3, 4}}, while its check that both nodes are in an edge of the order counts singletons."
class = "upstream-bug"
reason = "The docstring says an integer order selects the edges of that order, and 0 is one; XGI's own degree check reads it so. Swapping two node labels changes no edge's identity, so nothing calls for new positions or lost attributes; node attributes stay with the nodes in both libraries. tests/ported/generators/test_randomizing.py::test_node_swap passes up to its node-attribute check, which D33 excludes. Found by the 2026-12-01 generators pass."

[[divergence]]
id = "D80"
api = "chung_lu_hypergraph(k1, k2, seed) and degree_corrected_stochastic_block_model_hypergraph(k1, k2, g1, g2, omega, seed)"
ours = "Node u joins edge v with the model's probability: min(k1[u] * k2[v] / S, 1) for Chung-Lu, S the sum of k1, and min(k1[u] * k2[v] * omega[a, b] / (kappa1[a] * kappa2[b]), 1) for the DCSBM. Each node walks the edges in decreasing size and skips geometric(p) - 1 failures before the candidate it keeps with probability q / p. With every degree and size 5 on 20 nodes and 20 edges, the mean degree over 400 seeds is 4.996 for a target of 5 and the largest edge is joined in 399 runs. The DCSBM case of tests/ported/test_generators_differential.py averages 23.71 incidences for the model's 23.64 over 3000 seeds."
xgi = "Steps with j += geometric(p), which skips the failures and the success, so a node never draws its first candidate (the largest edge, or the largest of the edge group) unless p is 1, nor the candidate after one it drew. The same Chung-Lu case has a mean degree of 3.84 and never joins the largest edge; the DCSBM case averages 14.59 incidences."
class = "upstream-bug"
reason = "The docstrings cite the Chung-Lu model and Larremore et al.'s DCSBM, whose incidence probabilities these are. The skip of Miller and Hagberg, which XGI's walk follows, adds floor(log r / log(1 - p)) failures, which is geometric(p) - 1 with XGI's ceil. XGI's fast_random_hypergraph, uniform_erdos_renyi_model and uniform_stochastic_block_model step with geometric(p) between candidates that are all tried, and are right. XGI's code with the skip corrected gives the port's DCSBM for the same seed, id for id. The Rust crate's chung_lu_hypergraph had copied XGI's skip. Found by the 2026-12-01 generators pass."

[[divergence]]
id = "D81"
api = "fast_random_hypergraph, uniform_erdos_renyi_model and chung_lu_hypergraph (the Rust skip sampler) for a probability below 2**-53 or more than 2**64 candidate edges"
ours = "The skip is ceil(log r / log1p(-p)) in 128 bits, and the candidates are indexed exactly in 128 bits. uniform_erdos_renyi_model(1500, 8, 10, p_type='degree'), a wiring probability of 3.0e-18 over C(1500, 8) = 6.2e20 sets, gives 1901 edges for 1875 expected in 0.1 s, and the smallest member of an edge averages 165.7, the uniform model's 165.8. A count above 2**128 raises ValueError('invalid parameter: the candidate edges of size 10 on 1000000 nodes number more than 2^128')."
xgi = "Below p = 1.1e-16, log(1 - p) is 0 and XGI's geometric returns inf, so no edge is drawn: the same call gives 0 edges, as does fast_random_hypergraph with that probability. Python's integers index any count."
class = "upstream-bug"
reason = "Each candidate is an edge with probability p, so the expected number of edges is p times the candidate count, which a probability below 2**-53 does not make 0. Before this pass the library's sampler also divided by log(1 - p), but read the infinite quotient as a skip of 1 and drew every candidate (fast_random_hypergraph(30, [0, 1e-17]) gave all 4060; the call above did not finish), and it saturated counts at 2**64, so candidates past it were never drawn. Above 2**128 a refusal replaces a silently truncated sample. Found by the 2026-12-01 generators pass."

[[divergence]]
id = "D82"
api = "shuffle_hyperedges(S, order, p, seed)"
ours = "A shuffled edge that repeats an edge of the network is drawn again, and members are drawn by position, so each id keeps its object: for [[0, 1], [1, 2], [2, 3], [3, 4], [0, 4], [0, 2]], order=1 and p=1, no seed from 0 to 99 repeats an edge, and [[0, 'a'], [1, 'b'], ['a', 'b']] keeps its 4 nodes. The draws are otherwise XGI's: the same seed gives XGI's hypergraph whenever XGI's draws repeat no edge and the ids are all numbers or all strings."
xgi = "Redraws while `tuple in H._edge.values()`, a tuple tested against sets, which is never true, so it never redraws: the first case repeats an edge for 172 of 200 seeds. rng.choice over the node list builds a numpy array, which turns a mix of int and str ids into numpy strings: the second case gains the nodes '0' and '1'."
class = "upstream-bug"
reason = "The redraw loop is there to keep the network free of repeated edges, and the module's docstring calls its results simple hypergraphs. The shuffle of Zhang, Lucas and Battiston (2023) moves an edge onto other nodes of the network, not onto new ones. Found by the 2026-12-01 generators pass."

[[divergence]]
id = "D83"
api = "chung_lu_hypergraph(k1, k2) with every degree 0, no edge, or a negative, NaN or infinite degree or size"
ours = "Every degree 0, or an empty k2, gives the nodes of k1 and no edge: every probability is 0. A negative, NaN or infinite value raises ValueError('invalid parameter: degrees and sizes must be finite and nonnegative, got -1')."
xgi = "Every degree 0 raises ZeroDivisionError, an empty k2 IndexError and a negative degree IndexError; a NaN or infinite degree gives no edge."
class = "upstream-bug"
reason = "Degrees and sizes are counts, and with every degree 0 the model joins nothing; simplicial_chung_lu_hypergraph already returned the nodes without edges there. Before this pass the library gave every node every edge for all-zero degrees: 0 / 0 is NaN, and NaN.min(1.0) is 1.0 in Rust. Found by the 2026-12-01 generators pass."

[[divergence]]
id = "D84"
api = "uniform_erdos_renyi_model(n, 0, p)"
ours = "ValueError('invalid parameter: the edge size m must be at least 1')."
xgi = "With p_type='prob', the n nodes and, with probability p, one empty edge: uniform_erdos_renyi_model(10, 0, 0.5, seed=1) gives {0: set()}. With p_type='degree', a RuntimeWarning for the division by 0 and ValueError('Probability not in [0, 1].')."
class = "divergence"
reason = "An m-uniform hypergraph's edges have m nodes, and the degree reading divides by m; m = 0 is read as a mistaken argument. Before this pass the library computed m - 1 in an unsigned integer, which panicked in debug builds. Found by the 2026-12-01 generators pass."
```
