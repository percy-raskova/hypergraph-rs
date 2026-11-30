# Register changes from the 2026-11-30 parity audit

The audit compared `main` at 215b997 (0.3.0) with XGI 1.1 (`xgi==1.1` from PyPI, still the latest release; the
upstream repository has no commit after tag `v1.1`). It found five silent differences that the binding could fix
without touching the core. This document records the register changes those fixes made; the previous pass is
`2026-11-21-xgi-1-1-register-pass.md`, whose ready-to-paste block still holds the text of every entry this one
does not touch. Measured in the repository's `.venv` (Python 3.14) against the library built with
`maturin develop --release`, each probe run on both libraries side by side.

## Fixes with no register entry

Neither was in the register; both now agree with XGI.

- `H.edges.maximal()` and `S.edges.maximal()` defaulted to `strict=True`; XGI's default is `strict=False`. On
  `[[1, 2, 3], [1, 2, 3], [1, 2]]` the default call gave `[]`, XGI `[0, 1]`; now `[0, 1]` on both. The ported
  `core/test_views.py::test_maximal` was excluded with a reason that had gone stale (it named the simplicial view's
  `maximal` as unported); it now passes and its exclusion is gone.
- `SimplicialComplex(incoming_data=...)`: the parameter was named `incoming_simplices`, so XGI's keyword fell into
  `**attr` and the complex came out empty with a network attribute holding the data. `SimplicialComplex(
  incoming_data=[[1, 2, 3]])` gave 0 simplices, XGI 4; now 4 on both.

## Verdicts

37 entries ship: 1 retired (D34), 1 reworded (D43), 1 new (D44).

- **D34**, retired. `cleanup()` and `cleanup(in_place=True)` now return the network itself, as XGI's `return _H`
  (`hypergraph.py:1602`) does: `H.cleanup() is H` is `True` on both. `DiHypergraph.cleanup` had the same gap
  (XGI's `return _DH`, `dihypergraph.py:1125`), never registered, and is fixed with it.
- **D43**, reworded. Two unseeded `random_hypergraph(20, [0.1, 0.01])` calls: ours now differ, as XGI's do (before:
  identical, seed 0). The same for `watts_strogatz_hypergraph` and `random_layout`. A seeded call still repeats in
  the library and still differs from XGI's stream. The Python layer now reads `seed=None` as 64 bits from
  `os.urandom`; the Rust crate keeps `None` as seed 0.
- **D44**, new. `add_simplices_from([[1, 2, 3, 4]], max_order=k)`. With `k = 3` and `k = 2` both libraries give the
  same 10 or 11 simplices. With `k = 1` ours gives 6 edges of size 2 and `_edge_uid` 7, XGI 6 edges and 4 triangles
  and `_edge_uid` 11; with `k = 0` ours gives the 4 nodes and no simplex, XGI the same 10 simplices. Before this
  audit the binding had no `max_order` at all: the keyword was stored as an attribute on every simplex.

### Ready-to-paste TOML

The reworded and new entries, exactly as `compat/divergences.toml` carries them.

```toml
[[divergence]]
id = "D43"
api = "Every seeded random generator (watts_strogatz_hypergraph, network_geometry_flavor, simplicial_chung_lu_hypergraph, random_nested_hypergraph, and the rest)"
ours = "The same seed gives the same result in the library, but not XGI's result: the draws come from a PCG64 stream, not numpy's. seed=None draws a fresh seed from os.urandom, so two unseeded calls differ, as in XGI."
xgi = "numpy.random.default_rng(seed): the same seed gives numpy's stream; seed=None draws fresh entropy, so two unseeded calls differ."
class = "divergence"
reason = "Seeded parity with numpy's streams is not a goal: the library promises the same statistical properties, which tests/test_generator_statistics.py checks against XGI 1.1 over 200 seeds per parameter set. Rust and Python users of 0.3.0 also get other hypergraphs than 0.2.0 gave for watts_strogatz_hypergraph. Until the 2026-11-30 parity audit the Python layer read seed=None as seed 0, so unseeded ensembles were N copies of one sample; that half is gone. The Rust crate keeps None as seed 0."

[[divergence]]
id = "D44"
api = "SimplicialComplex.add_simplices_from(ebunch, max_order=k) and add_weighted_simplices_from(..., max_order=k), for a simplex of more than k + 2 members"
ours = "The simplex is dropped and its faces of order at most k are added without attributes (with k < 1, only its nodes): add_simplices_from([[1, 2, 3, 4]], max_order=1) gives the 6 edges of size 2, _edge_uid 7."
xgi = "The simplex is dropped and every proper face of size >= 2 is added whatever k is (simplicialcomplex.py:496 and :591, powerset(members, include_singletons=False)): the same call also adds the 4 triangles, order 2 > max_order, _edge_uid 11. With k = len - 2 the two agree."
class = "upstream-bug"
reason = "XGI's docstring says the subfaces are added up to max_order; its code ignores k once a simplex is too large. The library follows the docstring. XGI's own test (test_add_simplices_from) uses only k = len - 2, where both agree. Found by the 2026-11-30 parity audit."
```
