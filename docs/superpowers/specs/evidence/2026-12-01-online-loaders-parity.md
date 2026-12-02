# Register changes from the 2026-12-01 online-loaders pass

A pass that followed the drawing pass. It makes XGI's online data loaders and their HTTP helpers the library's
code, gives the network properties a DiHypergraph, rewords D69 and adds D89 and D90. No entry is retired.

## What was wrong

`load_xgi_data`, `download_xgi_data`, `load_ahorn_data`, `load_bigg_data`, `load_hypergraphx_data`,
`request_from_url` and `request_from_url_cached` were deferred stubs that raised `NotImplementedError`, and
XGI's tests of them were excluded: four whole files (`readwrite/test_xgi_data.py`, `test_bigg_data.py`,
`test_ahorn_data.py`, `test_hypergraphx_data.py`, 41 tests) and four tests of `utils/test_utilities.py`. The
network properties (`num_edges_order`, `max_edge_order`, `is_uniform`, `is_possible_order`,
`edge_neighborhood`, `degree_counts`, `degree_histogram`, `unique_edge_sizes`, `density`,
`incidence_density`) took only a Hypergraph and raised `TypeError` for a DiHypergraph, which XGI accepts;
`cut_to_order`, which the loaders call for `max_order`, did the same (D69 recorded the refusal of
`max_edge_order` and `cut_to_order`).

## What changed

`hypergraph_rs/readwrite/xgi_data.py`, `ahorn_data.py`, `bigg_data.py` and `hypergraphx_data.py` are XGI's
files over the library's networks and HIF conversion, and `hypergraph_rs/utils/_http.py` holds XGI's
`request_from_url`, `request_from_url_cached` and their private helpers, re-exported at XGI's path
`utils.utilities`. A request is a GET with `requests`, imported when a request is made, as XGI does;
`requests` is an optional `online` extra, and without it each loader raises `ImportError` naming the extra
(`compat/partial_symbols.toml` records the seven symbols). Three of XGI's behaviours are not kept:

- D89: XGI's `_download` turns certificate checks off by default (`verify_ssl=False`, and
  `load_hypergraphx_data` does not pass it), so hypergraphx-data is downloaded over a connection that accepts
  any certificate. The library checks certificates by default, as the owner ruled on 2026-11-21, and keeps
  XGI's switch. Whether `cricca.disi.unitn.it` serves a certificate that verifies could not be measured: the
  cloud session's network policy does not reach it.
- D90: XGI's hypergraphx loader tests an edge record's id for truth, so an edge with id 0 gets a fresh id.
- D69, reworded: XGI's `max_edge_order` counts the two sides of a directed edge, so it is 1 for every
  DiHypergraph, `is_possible_order` follows it, and `max_order` never trims a directed data set. The library
  refused a DiHypergraph there; it now counts the edge's nodes, as `D.edges.order` does.

The network properties are XGI's code in `algorithms/properties.py`: a Hypergraph or SimplicialComplex goes to
the Rust core as before, and a DiHypergraph runs XGI's Python over its stats. The BiGG loader's URLs are XGI's
plain `http://` ones; they are kept, since no `https://` endpoint could be measured from the session.

## Measured

In the repository's `.venv` (Python 3.14.6, `xgi==1.1`, requests 2.34.2), against the library built with
`maturin develop --release`. `tests/ported/test_loaders_differential.py` (47 cases) gives both libraries the
same responses, from a stand-in for `requests.get` (xgi-data's index, HIF data sets and a collection; AHORN's
catalog with HIF, text, revision-less and csv-only data sets; BiGG's index and a model with forward, reverse,
reversible, one-sided, empty and closed reactions) and a stand-in for `urlopen` (hypergraphx-data's catalog
and a data set). Every loader returns the same network (type, attributes, nodes, edge ids, members), prints
the same text, warns the same warnings and raises the same errors, for every `cache`, `nodetype`, `edgetype`
and `max_order` tried; `download_xgi_data` writes the same HIF files (their lists compared as sets: a
directed edge's tail is written in set order in both); `request_from_url` and its cached form return the same
for each mode, fail the same for 404, 503 and connection errors, and retry on XGI's schedule (1, 2 and 4
seconds for four attempts). The three entries are pinned there, in
`tests/ported/test_convert_differential.py` (D69) and in
`tests/ported/test_directed_properties_differential.py` (86 cases), which compares every property on four
DiHypergraphs (mixed orders, uniform, one-sided edges, edgeless) with XGI's.

XGI's own `test_hypergraphx_data.py` (18 tests), the other 15 test functions of `test_ahorn_data.py` and the four
request tests of `test_utilities.py` now run and pass. Eleven of XGI's tests download real data sets and are
skipped, by the owner's decision of 2026-12-01 that the gate does not depend on servers outside the repository
and the loaders are verified by the stubbed comparison above: the two tests of `test_xgi_data.py`, the three of
`test_bigg_data.py`, `test_load_ahorn_data`, and `test_fix_649` and the two `*_xgi_data` centrality tests, all
of which download (zenodo.org, bigg.ucsd.edu, ahorn.rwth-aachen.de), classed `env`; and `test_get_dataset_data`
and `test_get_dataset_data_invalid_dataset`, classed `upstream-bug`: they patch `utils.request_from_url`, a
name `ahorn_data` bound when it was imported, so the patch does not reach it and the test downloads AHORN's
real catalog, in XGI 1.1 as here. None of these hosts is reachable from the cloud sessions, so no test of the
real servers ran in this pass.

### Ready-to-paste TOML

```toml
[[divergence]]
id = "D69"
api = "max_edge_order(D), is_possible_order(D, d) and cut_to_order(D, order) for a DiHypergraph D, and so the max_order of load_xgi_data and load_ahorn_data for a directed data set"
ours = "A directed edge's order is the number of its nodes, tail and head together, less one, as D.edges.order gives it: DiHypergraph([([1, 2], [3]), ([1], [2]), ([4], [1, 2, 3])]) has max_edge_order 3, is_possible_order(D, 2) is True, and cut_to_order(D, 1) keeps only ([1], [2]). With no edges it is 0, or None with no nodes, as in XGI."
xgi = "max_edge_order reads each edge's {'in': ..., 'out': ...} record as a two-member edge, so it is 1 for any DiHypergraph with an edge: the same D has max_edge_order 1, is_possible_order(D, 2) is False, cut_to_order(D, 1) keeps every edge and cut_to_order(D, 2) raises XGIError, so max_order never trims a directed data set."
class = "upstream-bug"
reason = "The order of a directed edge is the size of its tail and head together, less one, as XGI's own D.edges.order gives it; a wrong maximum lets cut_to_order keep edges above the order asked for. The other properties of a DiHypergraph (num_edges_order, unique_edge_sizes, density and the rest) count a directed edge's nodes in both libraries and run XGI's code. Found by the 2026-12-01 convert pass (it refused a DiHypergraph then); reworded by the 2026-12-01 online-loaders pass, which wrote the directed versions."
[[divergence]]
id = "D89"
api = "load_hypergraphx_data(dataset) and readwrite.hypergraphx_data._download(url, timeout=30, verify_ssl=True)"
ours = "The data set is downloaded over a connection that checks the server's certificate and host name (ssl.create_default_context, with certifi's bundle when certifi is installed); a server whose certificate does not verify raises URLError 'Could not reach <url>: ...'. _download(url, verify_ssl=False) turns the check off, as XGI's default does."
xgi = "_download defaults to verify_ssl=False and load_hypergraphx_data does not pass it, so every data set is downloaded over a connection that accepts any certificate (ssl._create_unverified_context)."
class = "upstream-bug"
reason = "An unverified connection lets anyone on the path substitute the data set, and a scientific result loaded that way cannot be trusted. The owner ruled on 2026-11-21 that certificates are checked by default, keeping XGI's switch to turn the check off. The catalog and the other loaders go through requests, which checks certificates in both libraries. Found by the 2026-12-01 online-loaders pass."
[[divergence]]
id = "D90"
api = "load_hypergraphx_data(dataset, edgetype) and readwrite.hypergraphx_data._load_hypergraph(jsondata, nodetype, edgetype) for an edge record whose id is falsy"
ours = "An edge record keeps the id in its metadata whenever it has one: records with ids 1 and 0, in that order, give edges 1 and 0, and with edgetype=int the ids '1' and '0' give the same. A record without an id gets a fresh id, as in XGI."
xgi = "The id is tested for truth, so an id of 0 (or '0' cast by edgetype=int) is dropped and the edge gets a fresh id: the same records give edges 1 and 2."
class = "upstream-bug"
reason = "The loader's job is to reproduce the data set's edge ids; an edge renamed by the truth test of its id is a different edge from the one the data set names. Found by the 2026-12-01 online-loaders pass."
```

## Verdicts

64 entries ship: D69 reworded, D89 and D90 added.
