# Register changes from the 2026-12-01 exact simpliciality pass

A pass on the five simpliciality measures (`simplicial_fraction`, `edit_simpliciality`,
`simplicial_edit_distance`, `face_edit_simpliciality`, `mean_face_edit_distance`) and the three local
stats built on them. It closes the last item the 2026-11-30 audit raised about them: edges of 64 or more
nodes.

## The defect

The measures listed every subset of a face with a 64-bit mask, `for mask in 0u64..(1u64 << n)`. The debug
assertion `n < 64` was the only guard. In a release build, which is what the Python wheel is, a shift of 64
or more is taken modulo 64:

- an edge of 64 nodes looped over the empty mask alone, so it counted as a simplex with no missing subface;
- an edge of 65 nodes looped over two masks;
- an edge of 100 nodes looped over 2^36 masks, all of them subsets of its first 36 nodes.

Every result for such an edge was wrong, with no error. XGI is no help past this size either. It looks up
each subset in a trie, `2^n` lookups per face, and does not finish past about 30 nodes.

## The method

The measures now count subfaces instead of listing them (`crates/hypergraph-rs/src/algorithms/
simpliciality.rs`):

- **Present subfaces.** The subfaces of a face `F` that are edges are the distinct edges inside `F`. They are
  found from the faces at the least-shared node of each edge. Maximality is found the same way; it was a
  comparison of every pair of edges.
- **Possible subfaces.** These are sums of binomial coefficients, in exact integers of any size
  (`num_bigint::BigUint`).
- **Edit distance.** XGI corrects a per-face count by the missing subfaces of intersections with earlier
  faces. The total of that is the number of distinct missing subfaces. That number is the size of the
  down-closure of the maximal faces, less the edges inside them. The down-closure of a family
  `A_1, …, A_k` is counted as the sum over `j` of the subsets of `A_j` not inside an earlier member, that is
  `Σ_j (subsets of A_j) − (down-closure of {A_j ∩ A_i : i < j})`. This recursion is exact, with no
  cancelling floating-point subtraction. A family over 12 nodes or fewer is counted directly over bit masks.
- **Floating point.** Where XGI divides two Python integers, the library gives the same correctly rounded
  `f64`. That is `ns / ps`, `ms / (s - mf + ms)`, and `d / count` when not normalized. Where XGI multiplies
  by a reciprocal (`d * (1.0 / m) / count`), it takes the same steps.
- **Types.** The Python functions return XGI's types:
  - `simplicial_edit_distance(normalize=False)` gives the exact `int`. It gave a `float`.
  - `mean_face_edit_distance` gives the `int` 0 and `face_edit_simpliciality` the `int` 1 when there is no
    face to measure. The local stats do the same.

Measured in the repository's `.venv` (Python 3.14.6, `xgi==1.1`) against the library built with
`maturin develop --release`:

- On 1500 random hypergraphs of up to 8 nodes, every measure agrees with XGI in value and type, for each
  `min_size` from 1 to 3, both `exclude_min_size` and both `normalize`.
- On 60 random hypergraphs with faces of up to 15 nodes, the measures and the three local stats agree with
  XGI bit for bit. They took 0.14 s, where XGI took 7.4 s.

`tests/ported/test_simpliciality_differential.py` (84 cases) runs this comparison on 40 seeded
hypergraphs. It also checks exact counts for faces of 70 and 100 nodes against closed forms, a full simplex
of 12 nodes, and the local stats' types. The Rust unit tests compare the counts with enumeration on 400
random hypergraphs for `min_size` from 0 to 3.

XGI's own `algorithms/test_simpliciality.py` now runs whole. Its six tests of the private helpers were
excluded:

- `test_is_simplex`, `test_count_simplices`, `test_potential_simplices` and `test_count_missing_subfaces`
  needed `Trie`;
- `test_powerset` and `test_max_number_of_subfaces` import private helpers.

`utils.trie.Trie` is ported as is. `hypergraph_rs.algorithms.simpliciality` is a module, as in XGI, with
XGI's private helpers ported as is over it.

## Fixes with no register entry

- **Edges of 64 or more nodes** gave wrong results in release builds, as above. XGI does not finish on them,
  so there is no XGI result to differ from.
- **`simplicial_edit_distance(normalize=False)` returned a `float`.** XGI returns the `int`, which is exact
  at any size.
- **`mean_face_edit_distance` and `face_edit_simpliciality` of a network with no face to measure** returned
  `0.0` and `1.0`. XGI returns the `int`s `0` and `1`, and the local stats hold them.
- **`mean_face_edit_distance(normalize=True)`** divided by the number of possible subfaces. XGI multiplies
  by its reciprocal, which can differ in the last bit; `local_face_edit_simpliciality` was compared to the
  last few bits only. It is now compared bit for bit.

## Beyond XGI

On faces of 1024 nodes or more, `float(d)` in XGI's `mean_face_edit_distance` would raise `OverflowError`,
if the enumeration before it ever finished. There the library divides the exact counts. A normalized
distance is then in [0, 1]. An unnormalized mean past `f64::MAX` is `inf`.

### Ready-to-paste TOML

```toml
[[divergence]]
id = "D86"
api = "simplicial_edit_distance(H, min_size=0, ...) and edit_simpliciality(H, min_size=0, ...) when the empty set is missing (H has no empty edge) and two maximal faces share no node"
ours = "The empty set is a subface of every face, and is counted missing once, as any other subface: the number of subfaces to add to make H a simplicial complex. Hypergraph([[1, 2], [0], [1], [1, 2]]) with min_size=0, exclude_min_size=False gives 2 missing (the empty set and {2}) and a distance of 2 / (4 - 3 + 2) = 0.6666666666666666."
xgi = "The empty set is counted once for each maximal face that shares no node with an earlier one in edge order, so the count depends on the order of the edges: the same call gives 3 and 0.75. With no such face, or with min_size >= 1, the two agree."
class = "upstream-bug"
reason = "XGI's correction for subfaces shared between maximal faces looks only at faces that share a node (maxH.edges.neighbors), and the empty set is shared by all of them. The library counts each missing subface once, which for min_size >= 1 is exactly XGI's total. Found by the 2026-12-01 exact simpliciality pass."
```

## Verdicts

66 entries ship: 1 new.

- **D86**, new, upstream-bug. With `min_size=0`, the empty set is counted missing once, not once per face
  that shares no node with an earlier one.
