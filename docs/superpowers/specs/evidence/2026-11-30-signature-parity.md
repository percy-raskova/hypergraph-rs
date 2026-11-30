# Register changes from the 2026-11-30 signature-parity pass

The parity audit (`2026-11-30-parity-audit-fixes.md`) noted that `tools/audit_symbols.py` and `tools/audit_methods.py`
compare names only. This pass added `tools/audit_signatures.py`, which compares `inspect.signature` of every bound
top-level function, the three class constructors and every public method both libraries have on the audited views
and stats. Against `main` at 2f377e1 it found 268 differences. 196 are fixed; the 72 left are registered in
`compat/signature_gaps.toml` (68 are the `draw` family, D39; 4 are the spring layouts' `k` and `**kwargs`), and
`tests/test_signature_audit.py` holds the register to the audit both ways.

Measured in the repository's `.venv` (Python 3.14, `xgi==1.1`, xopen 2.1.0) against the library built with
`maturin develop --release`, each probe run on both libraries side by side. `tests/test_signature_parity.py` repeats
the probes as differential tests.

## Fixes with no register entry

Each of these now agrees with XGI.

- **Parameter names.** 58 functions named the network `h` (XGI: `H`), and `equal` took `h1`/`h2`,
  `from_bipartite_graph` `g`, `random_simplicial_complex` `n`, `get_network_type` `obj`. A call by XGI's keyword
  (`density(H=H)`) raised `TypeError`. Methods: `add_node(node)`, `remove_edge(idx)`, `double_edge_swap(n_id1, n_id2,
  e_id1, e_id2)`, `edges.lookup(neighbors)`, `has_simplex(simplex)`, `remove_simplex_ids_from(ebunch)`.
- **`nodes.neighbors(n, s=1)` and `edges.neighbors(e, s=1)`.** `s` was missing on node views; on edge views `s=0`
  returned edges sharing no node. Both now count shared memberships, as XGI does.
- **Stat re-parametrization.** `H.nodes.degree(order=1)(weight="w")` kept `order=1`; XGI's `IDStat.__call__` builds
  the new stat from exactly the arguments given, so `order` returns to its default. Both node and edge stats now
  replace. `H.edges.attrs` was a method returning a stat of `None` for `attrs()`; it is now the stat XGI has
  (`H.edges.attrs.asdict()` gives each edge's attribute dict) and takes `attr` and `missing`. The partial-symbol
  entry for `H.edges.attrs(key)()` (it raised `NotImplementedError`) is gone.
- **`create_using` and `default`** on `empty_hypergraph`, `trivial_hypergraph`, `from_hyperedge_list` (with
  `max_order`), `from_hyperedge_dict`, the three edgelist parsers/readers and `read_incidence_matrix`, read as
  XGI's `_empty_network` reads them: an instance is cleared and filled, a class is called.
  `Hypergraph.clear(remove_net_attr=True)` and `DiHypergraph.clear` are bound for it; as in XGI they keep the
  edge-id counter.
- **Files.** Readers and writers take `str`, `bytes`, `os.PathLike` or a file object (`pathlib.Path` raised
  `TypeError`). Writers take `encoding` and xopen's `compresslevel`, `format` and `threads`, and compress by
  extension or `format=` with gzip, bzip2, xz or zstd; readers take `encoding` and decompress by extension or by
  the first bytes. `write_hif` takes the same keywords. Four ported tests excluded for this
  (`test_write_edgelist_compressed`, `_compressed_format`, and the two bipartite ones) now pass.
- **`parse_edgelist` / `read_edgelist` node ids are `str`** without `nodetype`. They were `int` whenever an entry
  looked like one: `parse_edgelist(["1 2"])` gave nodes `{1, 2}`, XGI `{"1", "2"}`. Silent.
- **Edgelist line rules.** A line holding only a newline is an empty edge (XGI's writer stores an empty edge that
  way; the library skipped it). With a delimiter, entries are split literally: `"1, 2"` gives `"1"` and `" 2"`,
  `"3,,4"` an entry `""`, and a multi-character delimiter splits on the whole string (the core used its first
  character). `comments=None` turns comment stripping off (it raised `TypeError`). A whitespace-only line in a
  bipartite edgelist raises XGI's `XGIError("Each line must contain at least two entries!")`.
- **Constructors read every `add_edges_from` format.** `Hypergraph([([1, 2], {"c": 1})])` and
  `DiHypergraph([(([1], [2]), {"c": 1})])` raised `TypeError: unhashable type: 'list'`; XGI's constructors pass a
  list to `add_edges_from`.
- **`SimplicialComplex.nodes(bunch)`** works; the view was not callable.
- **`random_layout(H, center=None, seed=None)`**: `center` added at XGI's position.

The core crate's edgelist, bipartite and incidence readers changed with the binding: delimiters and comment markers
are `Option<&str>` (they were `Option<char>` and `&str`), each reader has a `*_from(impl Read)` and each writer a
`*_to(impl Write)` variant, and `parse_incidence_matrix` replaces the binding's temporary-file workaround.

## Verdicts

42 entries ship: 5 new (D45 to D49), none reworded or retired.

- **D45**, new. Writers put an edge's members in insertion order; XGI in the iteration order of a `set`, which for
  `str` ids depends on `PYTHONHASHSEED`. Measured under seeds 0 and 1.
- **D46**, new, upstream-bug. An empty line read with `delimiter=","` is an empty edge in the library and an edge
  with a node `""` in XGI, so XGI's own writer and reader do not round-trip an empty edge with that delimiter.
- **D47**, new, upstream-bug. `read_incidence_matrix` keeps all-zero rows as isolated nodes and orders edges by
  column. XGI's `write_incidence_matrix` then `read_incidence_matrix` turns nodes `[0, 1, 2, 3]` into `[0, 1, 2]`.
- **D48**, new. `write_incidence_matrix` writes `1`/`0`; XGI writes `%.18e` floats. Each reads the other's files.
- **D49**, new. A stat re-parametrized with arguments its function does not take raises at the call in the library
  and at evaluation in XGI, with the same exception type.

### Ready-to-paste TOML

The new entries, exactly as `compat/divergences.toml` carries them.

```toml
[[divergence]]
id = "D45"
api = "write_edgelist / write_bipartite_edgelist: the order of an edge's members in the file"
ours = "Insertion order, the same in every run: Hypergraph([[3, 1, 2], ['b', 'a', 'c']]) writes '3 1 2\\nb a c\\n'."
xgi = "The iteration order of the member set: '1 2 3\\nc a b\\n' under PYTHONHASHSEED=0 and '1 2 3\\na b c\\n' under PYTHONHASHSEED=1, since str hashes are salted."
class = "divergence"
reason = "Both readers take a line as a set, so either file reads back to the same hypergraph. Insertion order makes the output reproducible from run to run; matching XGI would mean copying an order that depends on the hash seed. Found by the 2026-11-30 signature-parity pass."

[[divergence]]
id = "D46"
api = "parse_edgelist / read_edgelist with a delimiter, on a line that is empty after stripping"
ours = "An empty edge: parse_edgelist(['1,2\\n', '\\n'], delimiter=',') gives {0: {'1', '2'}, 1: set()}."
xgi = "An edge holding one node named '': ''.split(',') is [''], so the same call gives {0: {'1', '2'}, 1: {''}}."
class = "upstream-bug"
reason = "XGI's write_edgelist writes an empty edge as an empty line, so with delimiter=',' its own reader turns the empty edge into a node ''. With delimiter=None both give an empty edge and agree, as they do on every other line (comments, empty and unstripped entries, multi-character delimiters). Found by the 2026-11-30 signature-parity pass."

[[divergence]]
id = "D47"
api = "read_incidence_matrix: rows without a nonzero cell, and the order of the edges"
ours = "Every row is a node, an all-zero row an isolated node, and edges come in column order: a hypergraph with nodes [0, 1, 2, 3] (3 isolated) written by write_incidence_matrix reads back with nodes [0, 1, 2, 3]; the matrix [[0, 1], [1, 0]] gives edges [0, 1]."
xgi = "from_incidence_matrix adds node-edge pairs in row-major order of the nonzero cells (scipy coo_array), so an all-zero row gives no node: the same file reads back with nodes [0, 1, 2], and [[0, 1], [1, 0]] gives edges [1, 0]."
class = "upstream-bug"
reason = "XGI's own write_incidence_matrix then read_incidence_matrix loses isolated nodes, which the matrix records as zero rows. The memberships agree. Since the 2026-11-30 signature-parity pass the library also raises ValueError for a cell that is not a number or a ragged row, as numpy.loadtxt does; it used to read such a cell as 0."

[[divergence]]
id = "D48"
api = "write_incidence_matrix: the format of a cell"
ours = "Integers: '1 0\\n1 1\\n'."
xgi = "numpy.savetxt's default '%.18e': '1.000000000000000000e+00 0.000000000000000000e+00\\n...'."
class = "divergence"
reason = "Each library reads the other's files, so they cross over. Integer cells are exact and about 20 times smaller. The core's readwrite/incidence.rs has documented this since Phase 4; the 2026-11-30 signature-parity pass registered it."

[[divergence]]
id = "D49"
api = "Re-parametrizing a stat with arguments its function does not take: H.nodes.degree(1, 2, 3), H.nodes.degree(bogus=1), H.nodes.attrs(3), H.edges.attrs(3)"
ours = "The call raises: TypeError for too many arguments or an unknown keyword, ValueError('\"attr\" must be str or None') for a non-str attr."
xgi = "The call returns a stat (NodeStat('degree', args=(1, 2, 3))); the same TypeError or ValueError comes when it is evaluated (.asdict(), .aslist(), ...)."
class = "divergence"
reason = "The library binds a stat's arguments when the stat is made, so a bad argument fails on the line that passes it. Code that evaluates the stat gets the same exception type from both; the TypeError messages name __call__ rather than the stat function. Found by the 2026-11-30 signature-parity pass."
```

## Left for later batches

Found while measuring, not changed here:

- `pairwise_spring_layout` and `bipartite_spring_layout` take no `k` or networkx keywords (registered in
  `compat/signature_gaps.toml`; D21 for the bipartite layout).
- The directed stats `D.nodes.in_degree(...)` and `out_degree(...)` still raise on any call (partial-symbol
  register).
- The audit cannot see the signature of a callable PyO3 instance (`H.nodes(bunch)`, a stat's `__call__`), which
  shows `(*args, **kwargs)`; those are covered by `tests/test_signature_parity.py` instead.
