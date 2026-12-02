# Register changes from the 2026-12-02 documentation-examples pass

A pass that followed the id-validation pass. It runs every example in XGI 1.1's docstrings against the library,
and rewords D43. No entry is added or retired.

## What was missing

XGI's documentation examples (the `>>>` lines of its docstrings) did not run against the library, so an example
whose output the library does not give went unnoticed. One did: `Hypergraph.random_edge_shuffle` draws from the
library's own random stream, as the generators of D43 do, but D43 named only generators.

## What changed

`tests/ported/test_xgi_doc_examples_differential.py` runs every docstring example of XGI 1.1 with
`import xgi` read as `import hypergraph_rs as xgi`, in a fresh interpreter, and compares what it prints with
what XGI's documentation says. An exception is compared by its class name and message; the class is the
library's own (`hypergraph_rs.exception.XGIError` for XGI's `xgi.exception.XGIError`, D35). D43 now lists every
seeded function bound from Rust by name, the method `random_edge_shuffle` among them, in place of "and the
rest". `random_edge_shuffle` lost an unreachable fallback that seeded from the clock: the seed rule already
draws an unseeded call's seed from `os.urandom`.

## Measured

In the repository's `.venv` (Python 3.14.6, `xgi==1.1`), against the library built with
`maturin develop --release`:

- 116 docstrings hold 645 examples. Run on XGI itself, all of them pass.
- Run on the library, 644 print what XGI documents. The one that does not is the members after
  `H.random_edge_shuffle(seed=42)` (D43).
- The seeded functions bound from Rust, each called with the same seed in both libraries, give other networks
  than XGI's; the layouts, the generators ported in Python and the seeded algorithms give XGI's.

### Ready-to-paste TOML

```toml
[[divergence]]
id = "D43"
api = "Every seeded random function bound from Rust: chung_lu_hypergraph, fast_random_hypergraph, random_hypergraph, random_nested_hypergraph, random_simplicial_complex, simplicial_chung_lu_hypergraph, uniform_configuration_model, uniform_erdos_renyi_model, watts_strogatz_hypergraph, network_geometry_flavor, and the method Hypergraph.random_edge_shuffle"
ours = "The same seed gives the same result in the library, but not XGI's result: the draws come from a PCG64 stream, not numpy's. seed=None draws a fresh seed from os.urandom, so two unseeded calls differ, as in XGI. Hypergraph([[1, 2, 3], [3, 4], [4, 5]]).random_edge_shuffle(seed=42) leaves the edges {1, 3, 5}, {3, 4} and {2, 4}."
xgi = "numpy.random.default_rng(seed): the same seed gives numpy's stream; seed=None draws fresh entropy, so two unseeded calls differ. For that random_edge_shuffle XGI's documentation shows {2, 4, 5}, {3, 4} and {1, 3}."
class = "divergence"
reason = "Seeded parity with numpy's streams is not a goal for the Rust generators: the library promises the same statistical properties, which tests/test_generator_statistics.py checks against XGI 1.1 over 200 seeds per parameter set. The generators ported in Python (uniform_stochastic_block_model, uniform_planted_partition_model, degree_corrected_stochastic_block_model_hypergraph, shuffle_hyperedges and the four flag complexes) draw from numpy.random.default_rng(seed) as XGI does and give XGI's network for the same seed, D80 and D82 aside. Rust and Python users of 0.3.0 also get other hypergraphs than 0.2.0 gave for watts_strogatz_hypergraph. Until the 2026-11-30 parity audit the Python layer read seed=None as seed 0, so unseeded ensembles were N copies of one sample; that half is gone. The Rust crate keeps None as seed 0. On 2026-12-02 the maintainer chose to keep the library's own streams rather than run XGI's numpy draws in Python. The 2026-12-02 documentation-examples pass found the method random_edge_shuffle missing from this entry: its example is the one of the 645 in XGI's docstrings whose output differs here."
```

## Verdicts

67 entries ship: D43 reworded.
