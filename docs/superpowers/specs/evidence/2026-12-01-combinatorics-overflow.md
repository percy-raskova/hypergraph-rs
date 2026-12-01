# Register changes from the 2026-12-01 combinatorics overflow pass

A pass that followed the generators pass, which found that `generators::rng::comb` saturated at `u64::MAX`.
The same kind of defect sat in `algorithms::properties`. There, `density` computed `C(n, k)` as `n! / (n - k)!`
over `k!` in two unchecked `u128` products. These wrap silently in release builds, which is what the Python
wheel is, and panic in debug builds. `katz_centrality` computed XGI's `1 / 2**n` as `1.0 / 2f64.powi(n)`,
which is 0 from 1024 nodes, where XGI's integer division is a subnormal number.

Now `utils::combinatorics` counts without overflow:

- `binomial_u128` is exact, or `None` when the count exceeds `u128`. Its gcd step never forms a value above
  the result.
- `Scaled` carries a count past `u128` and past `f64`'s range, as a mantissa times a power of two.

`density` divides the exact count while it fits and the scaled count past that. The binomial of
`generators::rng::comb_u128` is the same function.

Measured in the repository's `.venv` (Python 3.14.6, `xgi==1.1`) against the library built with
`maturin develop --release`. `tests/ported/test_density_differential.py` (51 cases) compares `density` with the
exact rational (Python's `Fraction` of `math.comb` counts) and with XGI on random hypergraphs of 6 to 300 nodes,
for every reading of `order`, `max_order` and `ignore_singletons`. The library's value equals the rational's
float when both counts are below 2^53, and is within n units of 2^-52 of it otherwise.

## Fixes with no register entry

Each of these now agrees with XGI.

- **`density` on networks of 50 nodes or more**, where `n! / (n - k)!` can pass `u128` long before `C(n, k)`
  does. On 99 nodes, with edges of 21 nodes:
  - `density(H, order=20)` was 6.3e-17. XGI's value and the rational are 4.897540007672861e-20.
  - `density(H, max_order=40)` was 5.3e-19 where both are 2.322090004443226e-27.

  Both now equal XGI's float.
- **`katz_centrality` on 1024 nodes or more.** The attenuation is `0.5^n`, XGI's correctly rounded `1 / 2**n`:
  subnormal from 1023 nodes and 0 from 1075.

## Found, not changed

The simpliciality measures enumerate every subset of an edge with a `u64` mask
(`algorithms::simpliciality::powerset`). For an edge of 64 or more nodes the shift overflows: release builds
count the empty set only, and debug builds stop at a `debug_assert`. `max_number_of_subfaces` computes `2^n` in
`i128`. XGI enumerates the same subsets, so it does not finish on such an edge. Counting the subfaces that are
present, rather than enumerating the missing ones, would be exact at any size. That belongs to the
simpliciality pass, with XGI's `Trie`.

## Verdicts

71 entries ship: 1 new.

- **D85**, new, upstream-bug. `density` with more possible edges than a float holds gives the rational; XGI
  raises `OverflowError`.

### Ready-to-paste TOML

```toml
[[divergence]]
id = "D85"
api = "density(H, order, max_order, ignore_singletons) when the network has more possible edges than a float holds, above 1.8e308: C(n, order + 1) for an order near n / 2 from about 1030 nodes, or 2**n - 1 from 1024 nodes"
ours = "The quotient of exact counts: the possible edges are counted exactly in 128 bits and as a scaled float past that, so the density is the rational's value within n units of 2**-52, subnormal or 0. For 1040 nodes and an edge of 520 nodes, density(H, order=519) is 3.431511947555e-312, which is 1 / C(1040, 520)."
xgi = "float(numer) / denom converts the integer count to a float and raises OverflowError('int too large to convert to float'), whether or not an edge has the order."
class = "upstream-bug"
reason = "The density is a number in [0, 1], and XGI counts the possible edges with exact integers; only its final conversion fails. Before this pass the library computed C(n, k) as two unchecked 128-bit products, which wrap in release builds: on 99 nodes, density(H, order=20) was 6.3e-17 where the density is 4.9e-20. Found by the 2026-12-01 combinatorics overflow pass."
```
